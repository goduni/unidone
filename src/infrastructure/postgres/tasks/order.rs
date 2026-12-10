use super::{ProjectFailure, Write};
use crate::infrastructure::postgres::activity::LabelDelta;
use std::collections::BTreeSet;
use uuid::Uuid;

pub(super) struct ReorderTarget {
    pub old_board: Uuid,
    pub new_board: Uuid,
    pub task_id: Uuid,
    pub old_column: Uuid,
    pub new_column: Uuid,
    pub requested_position: Option<u64>,
}

pub(super) async fn next_position(
    tx: &mut Write,
    board_id: Uuid,
    column_id: Uuid,
) -> Result<i64, ProjectFailure> {
    sqlx::query_scalar(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM tasks WHERE board_id = $1 AND column_id = $2",
    )
    .bind(board_id)
    .bind(column_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("compute next task position"))
}

pub(super) async fn reorder(
    tx: &mut Write,
    target: &ReorderTarget,
) -> Result<bool, ProjectFailure> {
    if target.old_board == target.new_board && target.old_column == target.new_column {
        let Some(pos) = target.requested_position else {
            return Ok(false);
        };
        return reorder_same_column(tx, target, pos).await;
    }
    reorder_across_columns(tx, target).await
}

async fn reorder_same_column(
    tx: &mut Write,
    target: &ReorderTarget,
    requested_position: u64,
) -> Result<bool, ProjectFailure> {
    let current = lock_column_tasks(tx, target.new_board, target.new_column).await?;
    let mut updated = without_task(&current, target.task_id);
    let index = clamp_index(requested_position, updated.len());
    updated.insert(index, target.task_id);
    if updated == current {
        return Ok(false);
    }
    write_positions(tx, &updated).await?;
    Ok(true)
}

async fn reorder_across_columns(
    tx: &mut Write,
    target: &ReorderTarget,
) -> Result<bool, ProjectFailure> {
    let (old_rows, new_rows) = lock_two_columns(tx, target).await?;
    let compacted_old = without_task(&old_rows, target.task_id);
    write_positions(tx, &compacted_old).await?;
    let mut updated_new = without_task(&new_rows, target.task_id);
    let index = target
        .requested_position
        .map_or(updated_new.len(), |pos| clamp_index(pos, updated_new.len()));
    updated_new.insert(index, target.task_id);
    write_positions(tx, &updated_new).await?;
    Ok(true)
}

async fn lock_two_columns(
    tx: &mut Write,
    target: &ReorderTarget,
) -> Result<(Vec<Uuid>, Vec<Uuid>), ProjectFailure> {
    let old_key = (target.old_board, target.old_column);
    let new_key = (target.new_board, target.new_column);
    if old_key < new_key {
        let old_rows = lock_column_tasks(tx, target.old_board, target.old_column).await?;
        let new_rows = lock_column_tasks(tx, target.new_board, target.new_column).await?;
        Ok((old_rows, new_rows))
    } else {
        let new_rows = lock_column_tasks(tx, target.new_board, target.new_column).await?;
        let old_rows = lock_column_tasks(tx, target.old_board, target.old_column).await?;
        Ok((old_rows, new_rows))
    }
}

async fn lock_column_tasks(
    tx: &mut Write,
    board_id: Uuid,
    column_id: Uuid,
) -> Result<Vec<Uuid>, ProjectFailure> {
    sqlx::query_scalar(
        "SELECT id FROM tasks WHERE board_id = $1 AND column_id = $2
         ORDER BY position, number FOR UPDATE",
    )
    .bind(board_id)
    .bind(column_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("lock column tasks for ordering"))
}

async fn write_positions(tx: &mut Write, ordered: &[Uuid]) -> Result<(), ProjectFailure> {
    if ordered.is_empty() {
        return Ok(());
    }
    let _ = sqlx::query(
        "UPDATE tasks SET position = ordered.ord - 1
         FROM unnest($1::uuid[]) WITH ORDINALITY AS ordered(id, ord)
         WHERE tasks.id = ordered.id",
    )
    .bind(ordered)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("update task positions"))?;
    Ok(())
}

pub(super) async fn replace_labels(
    tx: &mut Write,
    project_id: Uuid,
    task_id: Uuid,
    requested: &[Uuid],
) -> Result<Option<LabelDelta>, ProjectFailure> {
    let unique: Vec<Uuid> = requested
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    verify_project_labels(tx, project_id, &unique).await?;
    let existing: Vec<Uuid> =
        sqlx::query_scalar("SELECT label_id FROM task_labels WHERE task_id = $1 ORDER BY label_id")
            .bind(task_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(ProjectFailure::storage("read task labels"))?;
    if existing == unique {
        return Ok(None);
    }
    apply_task_labels(tx, project_id, task_id, &unique).await?;
    Ok(Some(compute_label_delta(&existing, &unique)))
}

fn compute_label_delta(existing: &[Uuid], unique: &[Uuid]) -> LabelDelta {
    let added = unique
        .iter()
        .copied()
        .filter(|id| !existing.contains(id))
        .collect();
    let removed = existing
        .iter()
        .copied()
        .filter(|id| !unique.contains(id))
        .collect();
    LabelDelta { added, removed }
}

pub(super) async fn verify_project_labels(
    tx: &mut Write,
    project_id: Uuid,
    unique: &[Uuid],
) -> Result<(), ProjectFailure> {
    if unique.is_empty() {
        return Ok(());
    }
    let found: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM project_labels WHERE project_id = $1 AND id = ANY($2)",
    )
    .bind(project_id)
    .bind(unique)
    .fetch_one(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("verify project labels"))?;
    if usize::try_from(found).ok() != Some(unique.len()) {
        return Err(ProjectFailure::LabelUnavailable);
    }
    Ok(())
}

async fn apply_task_labels(
    tx: &mut Write,
    project_id: Uuid,
    task_id: Uuid,
    unique: &[Uuid],
) -> Result<(), ProjectFailure> {
    let _ = sqlx::query("DELETE FROM task_labels WHERE task_id = $1")
        .bind(task_id)
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("clear task labels"))?;
    if !unique.is_empty() {
        let _ = sqlx::query(
            "INSERT INTO task_labels (project_id, task_id, label_id)
             SELECT $1, $2, lid FROM unnest($3::uuid[]) AS lid ON CONFLICT DO NOTHING",
        )
        .bind(project_id)
        .bind(task_id)
        .bind(unique)
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("assign task labels"))?;
    }
    Ok(())
}

fn without_task(ids: &[Uuid], task_id: Uuid) -> Vec<Uuid> {
    ids.iter().copied().filter(|id| *id != task_id).collect()
}

fn clamp_index(position: u64, len: usize) -> usize {
    usize::try_from(position).unwrap_or(usize::MAX).min(len)
}
