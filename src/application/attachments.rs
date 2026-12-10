use super::projects::{ProjectAccess, ProjectFailure};
use crate::{NewAttachment, TaskAttachment};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::SystemTime;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(crate) struct TaskAccess {
    pub project: ProjectAccess,
    pub task: Uuid,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Attachment {
    pub id: Uuid,
    pub task_id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub uploaded_by: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub created_at: OffsetDateTime,
}

pub(crate) type SharedAttachments = Arc<dyn Attachments>;

#[async_trait]
pub(crate) trait Attachments: Send + Sync {
    async fn begin(
        &self,
        scope: TaskAccess,
        details: UploadDetails,
    ) -> Result<UploadTicket, ProjectFailure>;
    async fn complete(&self, scope: TaskAccess, id: Uuid) -> Result<Attachment, ProjectFailure>;
    async fn list(&self, scope: TaskAccess) -> Result<Vec<Attachment>, ProjectFailure>;
    async fn download(&self, scope: TaskAccess, id: Uuid) -> Result<String, ProjectFailure>;
    async fn remove(&self, scope: TaskAccess, id: Uuid) -> Result<(), ProjectFailure>;
}

pub(crate) struct UploadDetails {
    pub purpose: UploadPurpose,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: u64,
}

impl UploadDetails {
    pub(crate) fn size(&self, limit: i64) -> Result<i64, ProjectFailure> {
        i64::try_from(self.size_bytes)
            .ok()
            .filter(|size| *size <= limit)
            .ok_or(ProjectFailure::UploadTooLarge(limit))
    }
    pub(crate) fn prepare(self, scope: TaskAccess) -> Result<TaskAttachment, ProjectFailure> {
        for (field, text) in [
            ("file_name", &self.file_name),
            ("content_type", &self.content_type),
        ] {
            if text.chars().any(char::is_control) {
                return Err(ProjectFailure::AttachmentControl(field));
            }
        }
        let file = NewAttachment {
            file_name: self.file_name,
            storage_key: format!("attachments/{}", Uuid::new_v4()),
            content_type: self.content_type,
            size_bytes: self.size_bytes,
        };
        Ok(TaskAttachment::new(
            scope.task,
            file,
            scope.project.scope.actor,
            SystemTime::now(),
        )?)
    }
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct UploadTicket {
    pub id: Uuid,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub expires_at: OffsetDateTime,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UploadPurpose {
    #[default]
    Task,
    Comment,
}
impl UploadPurpose {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Comment => "comment",
        }
    }
}
