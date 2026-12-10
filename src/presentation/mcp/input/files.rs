use crate::application::attachments::UploadPurpose;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct DeleteTask {
    pub space_id: Uuid,
    pub task_key: String,
    #[serde(default)]
    pub delete_contents: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct File {
    pub space_id: Uuid,
    pub task_key: String,
    pub attachment_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Upload {
    #[serde(default)]
    pub purpose: UploadPurpose,
    pub space_id: Uuid,
    pub task_key: String,
    pub file_name: String,
    pub content_type: Option<String>,
    pub size_bytes: u64,
}
