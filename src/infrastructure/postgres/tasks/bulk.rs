use super::{ProjectFailure, Write, order, read, write};
use crate::{
    BoardColumn,
    application::{
        field::Field,
        projects::ProjectAccess,
        tasks::{
            BulkEditOutcome, BulkEditTarget, BulkEditTasks, ColumnMove, DependencyEdits, EditTask,
            TaskIds, TaskView,
        },
    },
};
use sqlx::types::Decimal;
use std::collections::BTreeSet;
use uuid::Uuid;

pub(super) async fn apply(
    tx: &mut Write,
    access: ProjectAccess,
    input: &BulkEditTasks,
) -> Result<BulkEditOutcome, ProjectFailure> {
    let target = validate_request(input)?;
    let target_column = validate_targets(tx, access.project, input).await?;
    let task_ids = resolve_target(tx, access.project, target).await?;
    if let Some(column) = target_column.as_ref() {
        lock_affected_boards(tx, access.project, &task_ids, column.board_id()).await?;
    }
    lock_tasks(tx, access.project, &task_ids).await?;
    let context = BulkContext {
        access,
        input,
        column: target_column.as_ref(),
    };
    for task_id in &task_ids {
        apply_one(tx, &context, *task_id).await?;
    }
    Ok(BulkEditOutcome {
        updated: task_ids.len(),
    })
}

struct BulkContext<'bulk> {
    access: ProjectAccess,
    input: &'bulk BulkEditTasks,
    column: Option<&'bulk BoardColumn>,
}

async fn apply_one(
    tx: &mut Write,
    context: &BulkContext<'_>,
    task_id: Uuid,
) -> Result<(), ProjectFailure> {
    let task = read::one(&mut **tx, context.access.project, task_id).await?;
    let changes = build_task_edit(context.input, &task);
    let target = write::BulkTaskEdit {
        actor: context.access.scope.actor,
        task,
        input: changes,
        column: context.column,
    };
    write::edit_prevalidated(tx, target).await
}

fn validate_request(input: &BulkEditTasks) -> Result<BulkEditTarget, ProjectFailure> {
    let target = input.unique_target()?;
    if !input.has_changes() {
        return Err(ProjectFailure::InvalidBulkEdit(
            "changes",
            "Choose at least one field to update.",
        ));
    }
    Ok(target)
}

async fn resolve_target(
    tx: &mut Write,
    project: Uuid,
    target: BulkEditTarget,
) -> Result<TaskIds, ProjectFailure> {
    match target {
        BulkEditTarget::Ids(ids) => Ok(ids),
        BulkEditTarget::Numbers(numbers) => resolve_numbers(tx, project, &numbers).await,
    }
}

async fn resolve_numbers(
    tx: &mut Write,
    project: Uuid,
    numbers: &[u64],
) -> Result<TaskIds, ProjectFailure> {
    let decimals: Vec<Decimal> = numbers.iter().copied().map(Decimal::from).collect();
    let ids: TaskIds = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE project_id = $1 AND number = ANY($2) ORDER BY id",
    )
    .bind(project)
    .bind(&decimals)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage(
        "resolve tasks by number for bulk edit",
    ))?;
    if ids.len() != numbers.len() {
        return Err(ProjectFailure::TaskUnavailable);
    }
    Ok(ids)
}

async fn validate_targets(
    tx: &mut Write,
    project: Uuid,
    input: &BulkEditTasks,
) -> Result<Option<BoardColumn>, ProjectFailure> {
    let target_column = match input.column_id {
        Field::Keep => None,
        Field::Set(column_id) => Some(read::column(tx, project, column_id).await?),
    };
    if let Field::Set(Some(user)) = input.assignee_id {
        read::assignee(tx, project, user).await?;
    }
    let labels = input.referenced_label_ids();
    order::verify_project_labels(tx, project, &labels).await?;
    Ok(target_column)
}

async fn lock_affected_boards(
    tx: &mut Write,
    project: Uuid,
    task_ids: &[Uuid],
    destination_board: Uuid,
) -> Result<(), ProjectFailure> {
    let source_boards = collect_source_boards(tx, project, task_ids).await?;
    let mut boards: BTreeSet<Uuid> = source_boards.into_iter().collect();
    let _ = boards.insert(destination_board);
    let ordered: Vec<Uuid> = boards.into_iter().collect();
    let _ = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM boards WHERE project_id = $1 AND id = ANY($2) ORDER BY id FOR UPDATE",
    )
    .bind(project)
    .bind(&ordered)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("lock boards for bulk edit"))?;
    Ok(())
}

async fn collect_source_boards(
    tx: &mut Write,
    project: Uuid,
    task_ids: &[Uuid],
) -> Result<TaskIds, ProjectFailure> {
    sqlx::query_scalar("SELECT DISTINCT board_id FROM tasks WHERE project_id = $1 AND id = ANY($2)")
        .bind(project)
        .bind(task_ids)
        .fetch_all(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("collect affected task boards"))
}

async fn lock_tasks(
    tx: &mut Write,
    project: Uuid,
    task_ids: &[Uuid],
) -> Result<(), ProjectFailure> {
    let locked: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE project_id = $1 AND id = ANY($2) ORDER BY id FOR UPDATE",
    )
    .bind(project)
    .bind(task_ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("lock tasks for bulk edit"))?;
    if locked.len() != task_ids.len() {
        return Err(ProjectFailure::TaskUnavailable);
    }
    Ok(())
}

fn build_task_edit(input: &BulkEditTasks, task: &TaskView) -> EditTask {
    EditTask {
        title: Field::Keep,
        due_at: input.due_at,
        description: Field::Keep,
        assignee_id: input.assignee_id,
        column_id: input.column_id,
        column_move: ColumnMove::Any,
        position: Field::Keep,
        priority: input.priority,
        label_ids: input.labels_for_task(&task.label_ids),
        dependencies: DependencyEdits::default(),
    }
}
