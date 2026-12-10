use super::{
    Attachment, ProjectFailure, TaskAccess, TaskAttachment, TaskAttachmentRow, UploadPurpose, Write,
};
use time::OffsetDateTime;
use uuid::Uuid;

const RESERVE: &str = "WITH reserved AS (
    INSERT INTO attachment_cleanup(storage_key,due_at) VALUES ($1,$8::timestamptz+interval '1 hour') RETURNING storage_key)
    INSERT INTO attachment_uploads(id,task_id,uploaded_by,storage_key,file_name,content_type,size_bytes,expires_at,purpose)
    SELECT $2,$3,$4,storage_key,$5,$6,$7,$8,$9 FROM reserved";

pub(super) async fn reserve(
    tx: &mut Write,
    file: &TaskAttachment,
    reservation: (i64, OffsetDateTime),
    purpose: UploadPurpose,
) -> Result<(), ProjectFailure> {
    let _ = sqlx::query(RESERVE)
        .bind(file.storage_key())
        .bind(file.id())
        .bind(file.task_id())
        .bind(file.uploaded_by())
        .bind(file.file_name())
        .bind(file.content_type())
        .bind(reservation.0)
        .bind(reservation.1)
        .bind(purpose.as_str())
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("reserve upload"))?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub(super) struct Pending {
    pub id: Uuid,
    pub storage_key: String,
    pub size_bytes: i64,
}

pub(super) async fn pending(
    tx: &mut Write,
    scope: TaskAccess,
    id: Uuid,
    purpose: UploadPurpose,
) -> Result<Pending, ProjectFailure> {
    sqlx::query_as(
        "SELECT id,storage_key,size_bytes FROM attachment_uploads
        WHERE id=$1 AND task_id=$2 AND uploaded_by=$3 AND purpose=$4 AND expires_at>clock_timestamp()",
    )
    .bind(id)
    .bind(scope.task)
    .bind(scope.project.scope.actor)
    .bind(purpose.as_str())
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("find pending upload"))?
    .ok_or(ProjectFailure::UploadUnavailable(id))
}

pub(super) async fn completed(
    tx: &mut Write,
    scope: TaskAccess,
    id: Uuid,
) -> Result<Option<Attachment>, ProjectFailure> {
    let row = sqlx::query_as::<_, TaskAttachmentRow>(
        "SELECT * FROM task_attachments WHERE id=$1 AND task_id=$2 AND uploaded_by=$3 AND comment_id IS NULL",
    )
    .bind(id)
    .bind(scope.task)
    .bind(scope.project.scope.actor)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("look up completed upload"))?;
    Ok(row.map(TaskAttachmentRow::into_metadata))
}

const PUBLISH: &str = "WITH claimed AS (
    DELETE FROM attachment_uploads
    WHERE id=$1 AND task_id=$2 AND uploaded_by=$3 AND purpose=$4 AND expires_at>clock_timestamp()
    RETURNING *)
    INSERT INTO task_attachments(id,task_id,uploaded_by,storage_key,file_name,content_type,size_bytes,upload_expires_at,comment_id)
    SELECT id,task_id,uploaded_by,storage_key,file_name,content_type,size_bytes,expires_at,$5 FROM claimed
    RETURNING *";

pub(super) async fn publish(
    tx: &mut Write,
    scope: TaskAccess,
    id: Uuid,
    comment: Option<Uuid>,
) -> Result<Attachment, ProjectFailure> {
    let row = sqlx::query_as::<_, TaskAttachmentRow>(PUBLISH)
        .bind(id)
        .bind(scope.task)
        .bind(scope.project.scope.actor)
        .bind(if comment.is_some() {
            UploadPurpose::Comment.as_str()
        } else {
            UploadPurpose::Task.as_str()
        })
        .bind(comment)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("publish attachment"))?
        .ok_or(ProjectFailure::UploadUnavailable(id))?;
    super::queries::claim(tx, &row.storage_key).await?;
    Ok(row.into_metadata())
}
