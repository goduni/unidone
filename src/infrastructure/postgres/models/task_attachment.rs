use crate::application::attachments::Attachment;
use sqlx::FromRow;
use sqlx::types::Decimal;
use sqlx::types::time::OffsetDateTime;
use uuid::Uuid;

/// A row from the `task_attachments` table.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct TaskAttachmentRow {
    pub id: Uuid,
    pub task_id: Uuid,
    pub file_name: String,
    pub storage_key: String,
    pub content_type: String,
    #[sqlx(try_from = "Decimal")]
    pub size_bytes: u64,
    pub uploaded_by: Uuid,
    pub created_at: OffsetDateTime,
}

impl TaskAttachmentRow {
    pub(in crate::infrastructure::postgres) fn into_metadata(self) -> Attachment {
        Attachment {
            id: self.id,
            task_id: self.task_id,
            file_name: self.file_name,
            content_type: self.content_type,
            size_bytes: self.size_bytes,
            uploaded_by: self.uploaded_by,
            created_at: self.created_at,
        }
    }
}
