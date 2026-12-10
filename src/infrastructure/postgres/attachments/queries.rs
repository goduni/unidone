use super::{Attachment, ProjectFailure, TaskAccess, Write};
use crate::infrastructure::postgres::models::task_attachment::TaskAttachmentRow;
use uuid::Uuid;

pub(super) async fn lock(
    tx: &mut Write,
    scope: TaskAccess,
    statement: &'static str,
) -> Result<(), ProjectFailure> {
    sqlx::query_scalar::<_, Uuid>(statement)
        .bind(scope.project.project)
        .bind(scope.task)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("lock attachment task"))?
        .ok_or(ProjectFailure::TaskUnavailable)
        .map(drop)
}

pub(super) async fn list(tx: &mut Write, task: Uuid) -> Result<Vec<Attachment>, ProjectFailure> {
    let rows = sqlx::query_as::<_, TaskAttachmentRow>(
        "SELECT * FROM task_attachments WHERE task_id=$1 AND comment_id IS NULL ORDER BY created_at,id",
    )
    .bind(task)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("list attachments"))?;
    Ok(rows
        .into_iter()
        .map(TaskAttachmentRow::into_metadata)
        .collect())
}

pub(super) async fn one(
    tx: &mut Write,
    task: Uuid,
    id: Uuid,
) -> Result<TaskAttachmentRow, ProjectFailure> {
    sqlx::query_as("SELECT * FROM task_attachments WHERE task_id=$1 AND id=$2")
        .bind(task)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("read attachment"))?
        .ok_or(ProjectFailure::AttachmentUnavailable(id))
}

pub(super) async fn claim(tx: &mut Write, key: &str) -> Result<(), ProjectFailure> {
    sqlx::query_scalar::<_, String>(
        "DELETE FROM attachment_cleanup WHERE storage_key=$1 AND NOT removing RETURNING storage_key",
    )
    .bind(key)
    .fetch_one(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("claim attachment upload"))
    .map(drop)
}

pub(super) async fn touch(tx: &mut Write, task: Uuid) -> Result<(), ProjectFailure> {
    let _ = sqlx::query(
        "UPDATE tasks SET updated_at=greatest(updated_at,clock_timestamp()) WHERE id=$1",
    )
    .bind(task)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("update attachment task timestamp"))?;
    Ok(())
}
