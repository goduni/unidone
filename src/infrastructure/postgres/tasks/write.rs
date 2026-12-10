use super::{ProjectFailure, Write, order, read};
use crate::application::field::Field;
use crate::application::projects::ProjectAccess;
use crate::domain::task::{ProjectItem, TaskWork};
use crate::infrastructure::postgres::{
    activity::{self, LabelDelta, TaskChange, TaskState},
    cleanup_queue,
    inbox_dispatch::tasks::{self as task_notices, TaskDiff, TaskSnapshot},
};
use crate::{
    BoardColumn, Project, Task, TaskError, TaskPriority,
    application::{
        spaces::Deletion,
        tasks::{ActivityEvent, CreateTask, EditTask, TaskView},
    },
};
use sqlx::types::Decimal;
use std::{mem, time::SystemTime};
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) async fn create(
    tx: &mut Write,
    project: &mut Project,
    actor: Uuid,
    input: CreateTask,
) -> Result<Uuid, ProjectFailure> {
    let column = read::column(tx, project.id(), input.column_id).await?;
    let parent = match input.parent_id {
        Some(id) => Some(read_parent(tx, project.id(), id).await?),
        None => None,
    };
    if let Some(user) = input.assignee_id {
        read::assignee(tx, project.id(), user).await?;
    }
    let prepared = input.into_draft(project.id(), &column, parent);
    let task = Task::create(project, actor, prepared.draft)?;
    let position = order::next_position(tx, task.board_id(), task.column_id()).await?;
    insert(tx, &task, position).await?;
    if !prepared.label_ids.is_empty() {
        let _ = order::replace_labels(tx, project.id(), task.id(), &prepared.label_ids).await?;
    }
    notify_created(tx, actor, &task, column.name()).await?;
    Ok(task.id())
}

async fn notify_created(
    tx: &mut Write,
    actor: Uuid,
    task: &Task,
    column_name: &str,
) -> Result<(), ProjectFailure> {
    let created = ActivityEvent::Created {
        column: column_name,
    };
    activity::record_event(tx, task.id(), actor, &created).await?;
    task_notices::created(
        tx,
        &task_notices::CreatedTaskNotice {
            actor,
            task_id: task.id(),
            parent_id: task.parent_id(),
            due_at: task.due_at().map(OffsetDateTime::from),
        },
    )
    .await
    .map_err(ProjectFailure::storage("notify task creation"))
}

async fn read_parent(
    tx: &mut Write,
    project_id: Uuid,
    id: Uuid,
) -> Result<ProjectItem, ProjectFailure> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM tasks WHERE project_id=$1 AND id=$2")
        .bind(project_id)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("read task parent"))?
        .map(|parent_id| ProjectItem {
            project_id,
            id: parent_id,
        })
        .ok_or(ProjectFailure::Task(TaskError::UnknownParent))
}

fn text_error(operation: &'static str) -> impl FnOnce(sqlx::Error) -> ProjectFailure {
    move |error| {
        if error
            .as_database_error()
            .is_some_and(|db| db.code().as_deref() == Some("22021"))
        {
            ProjectFailure::InvalidText
        } else {
            ProjectFailure::storage(operation)(error)
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Binds all persisted columns of a newly created task row"
)]
async fn insert(tx: &mut Write, task: &Task, position: i64) -> Result<(), ProjectFailure> {
    let number = Decimal::from(task.number());
    let _ = sqlx::query(INSERT_TASK)
        .bind(task.id())
        .bind(task.project_id())
        .bind(number)
        .bind(task.title())
        .bind(task.description())
        .bind(task.board_id())
        .bind(task.column_id())
        .bind(position)
        .bind(task.priority().as_str())
        .bind(task.parent_id())
        .bind(task.created_by())
        .bind(task.assignee_id())
        .bind(OffsetDateTime::from(task.created_at()))
        .bind(task.due_at().map(OffsetDateTime::from))
        .execute(&mut **tx)
        .await
        .map_err(text_error("create task"))?;
    Ok(())
}

fn snapshot(work: &TaskWork) -> TaskSnapshot {
    TaskSnapshot {
        title: work.title.clone(),
        description: work.description.clone(),
        assignee_id: work.assignee_id,
        column_id: work.column_id,
        due_at: work.due_at.map(OffsetDateTime::from),
    }
}

struct EditSideEffects {
    project_id: Uuid,
    old_board: Uuid,
    new_board: Uuid,
    task_id: Uuid,
    old_column: Uuid,
    new_column: Uuid,
    requested_position: Option<u64>,
    requested_labels: Field<Vec<Uuid>>,
    at: SystemTime,
}

#[derive(Clone, Copy)]
enum WorkState {
    Updated,
    Unchanged,
}

struct PersistedEdit {
    state: WorkState,
    before: TaskSnapshot,
    before_priority: TaskPriority,
    after_priority: TaskPriority,
}

pub(super) struct BulkTaskEdit<'col> {
    pub actor: Uuid,
    pub task: TaskView,
    pub input: EditTask,
    pub column: Option<&'col BoardColumn>,
}

pub(super) async fn edit(
    tx: &mut Write,
    actor: Uuid,
    task: TaskView,
    input: EditTask,
) -> Result<(), ProjectFailure> {
    let column = resolve_edit_refs(tx, &task, &input).await?;
    let pending = build_pending_edit(task, input, column.as_ref())?;
    finish_edit(tx, actor, pending).await
}

pub(super) async fn edit_prevalidated(
    tx: &mut Write,
    target: BulkTaskEdit<'_>,
) -> Result<(), ProjectFailure> {
    let pending = build_pending_edit(target.task, target.input, target.column)?;
    finish_edit(tx, target.actor, pending).await
}

fn build_pending_edit(
    mut task: TaskView,
    mut input: EditTask,
    column: Option<&BoardColumn>,
) -> Result<PendingEdit, ProjectFailure> {
    let requested_position = mem::take(&mut input.position).into_option();
    let requested_labels = mem::replace(&mut input.label_ids, Field::Keep);
    let (old_board, old_column) = (task.work.board_id, task.work.column_id);
    let (before_priority, before, at) =
        (task.work.priority, snapshot(&task.work), SystemTime::now());
    input.apply(&mut task.work, column, at)?;
    Ok(PendingEdit {
        task,
        before,
        before_priority,
        old_board,
        old_column,
        requested_position,
        requested_labels,
        at,
    })
}

struct PendingEdit {
    task: TaskView,
    before: TaskSnapshot,
    before_priority: TaskPriority,
    old_board: Uuid,
    old_column: Uuid,
    requested_position: Option<u64>,
    requested_labels: Field<Vec<Uuid>>,
    at: SystemTime,
}

async fn finish_edit(
    tx: &mut Write,
    actor: Uuid,
    pending: PendingEdit,
) -> Result<(), ProjectFailure> {
    let (after, task_id) = (snapshot(&pending.task.work), pending.task.id);
    let (persisted, effects) = persist_work_and_effects(tx, pending).await?;
    let labels = apply_edit_side_effects(tx, effects, persisted.state).await?;
    let outcome = EditOutcome {
        actor,
        task_id,
        after: &after,
        labels,
    };
    record_edit_outcome(tx, &persisted, outcome).await
}

async fn record_edit_outcome(
    tx: &mut Write,
    persisted: &PersistedEdit,
    outcome: EditOutcome<'_>,
) -> Result<(), ProjectFailure> {
    let (actor, task_id, after) = (outcome.actor, outcome.task_id, outcome.after);
    if matches!(persisted.state, WorkState::Updated) || outcome.labels.is_some() {
        let change = build_task_change(persisted, outcome);
        activity::record_edit(tx, &change).await?;
    }
    if matches!(persisted.state, WorkState::Updated) {
        let diff = TaskDiff {
            before: &persisted.before,
            after,
        };
        notify_updated(tx, actor, task_id, diff).await?;
    }
    Ok(())
}

struct EditOutcome<'snap> {
    actor: Uuid,
    task_id: Uuid,
    after: &'snap TaskSnapshot,
    labels: Option<LabelDelta>,
}

fn build_task_change<'snap>(
    persisted: &'snap PersistedEdit,
    outcome: EditOutcome<'snap>,
) -> TaskChange<'snap> {
    TaskChange {
        task_id: outcome.task_id,
        actor_id: outcome.actor,
        before: TaskState {
            snapshot: &persisted.before,
            priority: persisted.before_priority,
        },
        after: TaskState {
            snapshot: outcome.after,
            priority: persisted.after_priority,
        },
        labels: outcome.labels,
    }
}

async fn persist_work_and_effects(
    tx: &mut Write,
    pending: PendingEdit,
) -> Result<(PersistedEdit, EditSideEffects), ProjectFailure> {
    let effects = EditSideEffects::from_pending(&pending).with_labels(pending.requested_labels);
    let after_priority = pending.task.work.priority;
    let state = if save_work(tx, effects.task_id, pending.task.work).await? {
        WorkState::Updated
    } else {
        WorkState::Unchanged
    };
    let persisted = PersistedEdit {
        state,
        before: pending.before,
        before_priority: pending.before_priority,
        after_priority,
    };
    Ok((persisted, effects))
}

impl EditSideEffects {
    const fn from_pending(pending: &PendingEdit) -> Self {
        Self {
            project_id: pending.task.project_id,
            old_board: pending.old_board,
            new_board: pending.task.work.board_id,
            task_id: pending.task.id,
            old_column: pending.old_column,
            new_column: pending.task.work.column_id,
            requested_position: pending.requested_position,
            requested_labels: Field::Keep,
            at: pending.at,
        }
    }

    fn with_labels(mut self, labels: Field<Vec<Uuid>>) -> Self {
        self.requested_labels = labels;
        self
    }

    const fn reorder_target(&self) -> order::ReorderTarget {
        order::ReorderTarget {
            old_board: self.old_board,
            new_board: self.new_board,
            task_id: self.task_id,
            old_column: self.old_column,
            new_column: self.new_column,
            requested_position: self.requested_position,
        }
    }
}

async fn resolve_edit_refs(
    tx: &mut Write,
    task: &TaskView,
    input: &EditTask,
) -> Result<Option<BoardColumn>, ProjectFailure> {
    let column = match input.column_id {
        Field::Keep => None,
        Field::Set(id) => Some(read::column(tx, task.project_id, id).await?),
    };
    if let Field::Set(Some(user)) = input.assignee_id
        && task.work.assignee_id != Some(user)
    {
        read::assignee(tx, task.project_id, user).await?;
    }
    Ok(column)
}

async fn apply_edit_side_effects(
    tx: &mut Write,
    effects: EditSideEffects,
    state: WorkState,
) -> Result<Option<LabelDelta>, ProjectFailure> {
    let reordered = order::reorder(tx, &effects.reorder_target()).await?;
    let label_delta = match effects.requested_labels {
        Field::Keep => None,
        Field::Set(ids) => {
            order::replace_labels(tx, effects.project_id, effects.task_id, &ids).await?
        }
    };
    if matches!(state, WorkState::Unchanged) && (reordered || label_delta.is_some()) {
        touch_updated_at(tx, effects.task_id, effects.at).await?;
    }
    Ok(label_delta)
}

async fn notify_updated(
    tx: &mut Write,
    actor: Uuid,
    task_id: Uuid,
    diff: TaskDiff<'_>,
) -> Result<(), ProjectFailure> {
    task_notices::updated(tx, actor, task_id, diff)
        .await
        .map_err(ProjectFailure::storage("notify task edit"))
}

async fn touch_updated_at(
    tx: &mut Write,
    task_id: Uuid,
    at: SystemTime,
) -> Result<(), ProjectFailure> {
    let _ = sqlx::query("UPDATE tasks SET updated_at = GREATEST(updated_at, $2) WHERE id = $1")
        .bind(task_id)
        .bind(OffsetDateTime::from(at))
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("update task timestamp"))?;
    Ok(())
}

async fn save_work(tx: &mut Write, id: Uuid, work: TaskWork) -> Result<bool, ProjectFailure> {
    let updated = sqlx::query(UPDATE_TASK)
        .bind(id)
        .bind(work.title)
        .bind(work.description)
        .bind(work.assignee_id)
        .bind(work.board_id)
        .bind(work.column_id)
        .bind(work.priority.as_str())
        .bind(OffsetDateTime::from(work.updated_at))
        .bind(work.due_at.map(OffsetDateTime::from))
        .execute(&mut **tx)
        .await
        .map_err(text_error("edit task"))?;
    Ok(updated.rows_affected() > 0)
}

pub(super) async fn delete(
    tx: &mut Write,
    access: ProjectAccess,
    id: Uuid,
    deletion: Deletion,
) -> Result<(), ProjectFailure> {
    let project = access.project;
    let statement = delete_statement(tx, project, id, deletion).await?;
    task_notices::deleted_subtree(tx, access.scope.actor, project, id)
        .await
        .map_err(ProjectFailure::storage("notify task deletion"))?;
    cleanup_queue::enqueue_task_subtree_attachments(tx, project, id)
        .await
        .map_err(ProjectFailure::storage("queue task attachment cleanup"))?;
    let _ = sqlx::query(statement)
        .bind(project)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("delete task"))?;
    Ok(())
}

async fn delete_statement(
    tx: &mut Write,
    project: Uuid,
    id: Uuid,
    deletion: Deletion,
) -> Result<&'static str, ProjectFailure> {
    match deletion {
        Deletion::Empty => {
            require_empty(tx, project, id).await?;
            Ok("DELETE FROM tasks WHERE project_id=$1 AND id=$2")
        }
        Deletion::WithContents => Ok(DELETE_SUBTREE),
    }
}

async fn require_empty(tx: &mut Write, project: Uuid, id: Uuid) -> Result<(), ProjectFailure> {
    let occupied: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM tasks WHERE project_id=$1 AND parent_id=$2)
            OR EXISTS(SELECT FROM task_attachments WHERE task_id=$2)
            OR EXISTS(SELECT FROM task_comments WHERE task_id=$2)",
    )
    .bind(project)
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("check task contents"))?;
    if occupied {
        return Err(ProjectFailure::TaskOccupied);
    }
    Ok(())
}

const INSERT_TASK: &str = "WITH allocated AS (
    UPDATE projects SET last_task_number = $3 WHERE id = $2 RETURNING id
) INSERT INTO tasks (id, project_id, number, title, description, board_id, column_id,
                     position, priority, parent_id, created_by, assignee_id, created_at, updated_at, due_at)
  SELECT $1, id, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, $14 FROM allocated";

const UPDATE_TASK: &str = "UPDATE tasks
    SET title = $2, description = $3, assignee_id = $4, board_id = $5, column_id = $6,
        priority = $7, updated_at = $8, due_at = $9
    WHERE id = $1 AND (title, description, assignee_id, board_id, column_id, priority, due_at)
    IS DISTINCT FROM ($2, $3, $4, $5, $6, $7, $9)";

const DELETE_SUBTREE: &str = "WITH RECURSIVE subtree(id) AS (
    SELECT id FROM tasks WHERE project_id=$1 AND id=$2 UNION
    SELECT t.id FROM tasks t JOIN subtree s ON t.parent_id=s.id WHERE t.project_id=$1)
    DELETE FROM tasks USING subtree WHERE tasks.id=subtree.id";
