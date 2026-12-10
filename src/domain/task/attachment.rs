use super::error::TaskError;
use std::time::SystemTime;
use uuid::Uuid;

/// Metadata of a file already placed in storage.
pub struct NewAttachment {
    /// Original file name shown to users.
    pub file_name: String,
    /// Opaque identifier of the file in storage.
    pub storage_key: String,
    /// MIME type of the file.
    pub content_type: String,
    /// File size in bytes.
    pub size_bytes: u64,
}

/// One attachment to a specific task.
pub struct TaskAttachment {
    id: Uuid,
    task_id: Uuid,
    file_name: String,
    storage_key: String,
    content_type: String,
    size_bytes: u64,
    uploaded_by: Uuid,
    created_at: SystemTime,
}

impl TaskAttachment {
    /// UUID v4 of this attachment.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// Task on which the file was attached.
    #[must_use]
    pub const fn task_id(&self) -> Uuid {
        self.task_id
    }

    /// Original display name.
    #[must_use]
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// Opaque key for retrieving the file.
    #[must_use]
    pub fn storage_key(&self) -> &str {
        &self.storage_key
    }

    /// MIME type.
    #[must_use]
    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    /// File size in bytes.
    #[must_use]
    pub const fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// Account that attached the file.
    #[must_use]
    pub const fn uploaded_by(&self) -> Uuid {
        self.uploaded_by
    }

    /// When the attachment was added.
    #[must_use]
    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    pub(crate) fn new(
        task_id: Uuid,
        file: NewAttachment,
        uploaded_by: Uuid,
        at: SystemTime,
    ) -> Result<Self, TaskError> {
        if file.file_name.trim().is_empty() {
            return Err(TaskError::BlankFileName);
        }
        if file.storage_key.trim().is_empty() {
            return Err(TaskError::BlankStorageKey);
        }
        if file.content_type.trim().is_empty() {
            return Err(TaskError::BlankContentType);
        }
        Ok(Self {
            id: Uuid::new_v4(),
            task_id,
            file_name: file.file_name,
            storage_key: file.storage_key,
            content_type: file.content_type,
            size_bytes: file.size_bytes,
            uploaded_by,
            created_at: at,
        })
    }
}
