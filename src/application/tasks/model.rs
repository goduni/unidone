use crate::application::{field::Field, moment::Moment, projects::ProjectFailure};
use crate::{
    BoardColumn, TaskError, TaskPriority,
    domain::task::{ProjectItem, TaskDraft, TaskWork},
};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeSet;
use std::time::SystemTime;
use uuid::Uuid;

pub(crate) const MAX_BULK_TASKS: usize = 100;

#[derive(Clone, Copy, Default)]
pub(crate) enum ColumnMove {
    #[default]
    Same,
    Any,
}

pub(crate) type TaskIds = Vec<Uuid>;

pub(crate) struct CreateTask {
    pub title: String,
    pub due_at: Option<Moment>,
    pub description: Option<String>,
    pub expected_board_id: Option<Uuid>,
    pub column_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub assignee_id: Option<Uuid>,
    pub priority: TaskPriority,
    pub label_ids: Vec<Uuid>,
}

pub(crate) struct EditTask {
    pub title: Field<String>,
    pub due_at: Field<Option<Moment>>,
    pub description: Field<Option<String>>,
    pub assignee_id: Field<Option<Uuid>>,
    pub column_id: Field<Uuid>,
    pub column_move: ColumnMove,
    pub position: Field<u64>,
    pub priority: Field<TaskPriority>,
    pub label_ids: Field<Vec<Uuid>>,
    pub dependencies: DependencyEdits,
}

#[derive(Default)]
pub(crate) struct DependencyEdits {
    pub add_blocked_by: Vec<Uuid>,
    pub remove_blocked_by: Vec<Uuid>,
    pub add_blocks: Vec<Uuid>,
    pub remove_blocks: Vec<Uuid>,
}

impl DependencyEdits {
    pub(crate) const fn is_empty(&self) -> bool {
        self.add_blocked_by.is_empty()
            && self.remove_blocked_by.is_empty()
            && self.add_blocks.is_empty()
            && self.remove_blocks.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema, sqlx::FromRow)]
pub(crate) struct TaskDependencySummary {
    pub id: Uuid,
    pub reference: String,
    pub title: String,
    pub is_complete: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct TaskDependencies {
    pub blocked_by: Vec<TaskDependencySummary>,
    pub blocks: Vec<TaskDependencySummary>,
}

impl EditTask {
    pub(crate) const fn changes_order(&self) -> bool {
        matches!(self.column_id, Field::Set(_)) || matches!(self.position, Field::Set(_))
    }

    pub(crate) fn apply(
        self,
        work: &mut TaskWork,
        column: Option<&BoardColumn>,
        at: SystemTime,
    ) -> Result<(), TaskError> {
        if let Field::Set(due_at) = self.due_at {
            work.set_due_at(due_at.map(|deadline| deadline.0.into()), at);
        }
        if let Field::Set(title) = self.title {
            work.rename(title, at)?;
        }
        if let Field::Set(description) = self.description {
            work.set_description(description, at);
        }
        if let Field::Set(assignee) = self.assignee_id {
            work.set_assignee(assignee, at);
        }
        if let Field::Set(priority) = self.priority {
            work.set_priority(priority, at);
        }
        if let Field::Set(_) = self.column_id {
            apply_column(work, self.column_move, column, at)?;
        }
        Ok(())
    }
}

fn apply_column(
    work: &mut TaskWork,
    scope: ColumnMove,
    column: Option<&BoardColumn>,
    at: SystemTime,
) -> Result<(), TaskError> {
    let destination = column.ok_or(TaskError::UnknownColumn)?;
    match scope {
        ColumnMove::Same => work.move_to_column(destination, at)?,
        ColumnMove::Any => work.move_to_board_column(destination, at),
    }
    Ok(())
}

pub(crate) enum BulkLabelEdit {
    Keep,
    Replace(Vec<Uuid>),
    Modify { add: Vec<Uuid>, remove: Vec<Uuid> },
}

pub(crate) enum BulkEditTarget {
    Ids(Vec<Uuid>),
    Numbers(Vec<u64>),
}

pub(crate) struct BulkEditTasks {
    pub target: BulkEditTarget,
    pub column_id: Field<Uuid>,
    pub priority: Field<TaskPriority>,
    pub assignee_id: Field<Option<Uuid>>,
    pub due_at: Field<Option<Moment>>,
    pub labels: BulkLabelEdit,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct BulkEditOutcome {
    pub updated: usize,
}

impl BulkEditTasks {
    pub(crate) fn unique_target(&self) -> Result<BulkEditTarget, ProjectFailure> {
        match &self.target {
            BulkEditTarget::Ids(ids) => {
                dedup_bulk_targets(ids, "task_ids").map(BulkEditTarget::Ids)
            }
            BulkEditTarget::Numbers(numbers) => {
                dedup_bulk_targets(numbers, "task_keys").map(BulkEditTarget::Numbers)
            }
        }
    }

    pub(crate) const fn has_changes(&self) -> bool {
        matches!(self.column_id, Field::Set(_))
            || matches!(self.priority, Field::Set(_))
            || matches!(self.assignee_id, Field::Set(_))
            || matches!(self.due_at, Field::Set(_))
            || !matches!(self.labels, BulkLabelEdit::Keep)
    }

    pub(crate) fn referenced_label_ids(&self) -> Vec<Uuid> {
        let mut collected = BTreeSet::new();
        match &self.labels {
            BulkLabelEdit::Keep => {}
            BulkLabelEdit::Replace(ids) => collected.extend(ids.iter().copied()),
            BulkLabelEdit::Modify { add, remove } => {
                collected.extend(add.iter().copied());
                collected.extend(remove.iter().copied());
            }
        }
        collected.into_iter().collect()
    }

    pub(crate) fn labels_for_task(&self, existing: &[Uuid]) -> Field<Vec<Uuid>> {
        match &self.labels {
            BulkLabelEdit::Keep => Field::Keep,
            BulkLabelEdit::Replace(ids) => Field::Set(ids.clone()),
            BulkLabelEdit::Modify { add, remove } => {
                let mut next: BTreeSet<Uuid> = existing.iter().copied().collect();
                for removed in remove {
                    let _ = next.remove(removed);
                }
                for added in add {
                    let _ = next.insert(*added);
                }
                Field::Set(next.into_iter().collect())
            }
        }
    }
}

type BulkResult<T> = Result<Vec<T>, ProjectFailure>;

fn dedup_bulk_targets<T: Copy + Ord>(targets: &[T], field: &'static str) -> BulkResult<T> {
    if targets.is_empty() || targets.len() > MAX_BULK_TASKS {
        return Err(ProjectFailure::InvalidBulkEdit(
            field,
            "Select between 1 and 100 tasks for a bulk edit.",
        ));
    }
    Ok(targets
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect())
}

#[derive(Default)]
pub(crate) struct TaskSearch {
    pub query: Option<String>,
    pub assignee_id: Option<Uuid>,
    pub is_complete: Option<bool>,
    pub board_id: Option<Uuid>,
    pub column_id: Option<Uuid>,
    pub parent_id: Option<Uuid>,
    pub priority: Option<TaskPriority>,
    pub label_id: Option<Uuid>,
    pub after_number: u64,
}

pub(crate) const SEARCH_PAGE_SIZE: u16 = 30;

pub(crate) struct TaskView {
    pub id: Uuid,
    pub project_id: Uuid,
    pub number: u64,
    pub reference: String,
    pub parent_reference: Option<String>,
    pub parent_id: Option<Uuid>,
    pub created_by: Uuid,
    pub created_at: SystemTime,
    pub work: TaskWork,
    pub is_complete: bool,
    pub is_blocked: bool,
    pub comment_count: i64,
    pub label_ids: Vec<Uuid>,
}

pub(crate) struct PreparedTask<'column> {
    pub draft: TaskDraft<'column>,
    pub label_ids: Vec<Uuid>,
}

impl CreateTask {
    pub(crate) fn into_draft(
        self,
        project_id: Uuid,
        column: &BoardColumn,
        parent: Option<ProjectItem>,
    ) -> PreparedTask<'_> {
        let draft = TaskDraft {
            title: self.title,
            description: self.description,
            board: ProjectItem {
                project_id,
                id: self.expected_board_id.unwrap_or_else(|| column.board_id()),
            },
            column,
            parent,
            assignee_id: self.assignee_id,
            priority: self.priority,
            due_at: self.due_at.map(|deadline| deadline.0.into()),
            created_at: SystemTime::now(),
        };
        PreparedTask {
            draft,
            label_ids: self.label_ids,
        }
    }
}
