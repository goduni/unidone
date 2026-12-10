mod preferences;
mod reminders;
use super::{moment::Moment, projects::ProjectFailure};
use async_trait::async_trait;
pub(crate) use preferences::{Preference, Subscription, TaskSettings, TeamScope};
pub(crate) use reminders::{Reminder, ReminderCommand, ReminderFilter, Schedule, TaskTarget};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InboxFilter {
    #[serde(default)]
    pub unread_only: bool,
    pub before: Option<i64>,
    /// Boundary from the first page of this inbox traversal.
    pub read_through: Option<i64>,
    pub limit: Option<u8>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct Notice {
    pub id: Uuid,
    pub position: i64,
    pub kind: String,
    pub summary: String,
    pub actor_id: Option<Uuid>,
    pub actor_login: Option<String>,
    #[serde(default)]
    pub actor_is_bot: bool,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub details: Value,
    pub created_at: Moment,
    pub read_at: Option<Moment>,
}
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct InboxPage {
    pub notifications: Vec<Notice>,
    pub unread_count: i64,
    pub read_through: i64,
    pub next_before: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
pub(crate) enum MarkRead {
    Selected { ids: Vec<Uuid> },
    Through { through: i64 },
}
#[derive(Serialize, JsonSchema)]
pub(crate) struct Marked {
    pub marked: u64,
}

pub(crate) type SharedInbox = Arc<dyn Inbox>;
pub(crate) type InboxResult<T> = Result<T, ProjectFailure>;
#[async_trait]
pub(crate) trait Inbox: Send + Sync {
    async fn list(&self, actor: Uuid, filter: InboxFilter) -> InboxResult<InboxPage>;
    async fn mark(&self, actor: Uuid, selection: MarkRead) -> InboxResult<Marked>;
    async fn reminders(&self, actor: Uuid, filter: ReminderFilter) -> InboxResult<Vec<Reminder>>;
    async fn manage(&self, actor: Uuid, command: ReminderCommand) -> InboxResult<Uuid>;
    async fn subscription(&self, actor: Uuid, command: Subscription) -> InboxResult<Preference>;
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ReminderList {
    pub reminders: Vec<Reminder>,
}
#[derive(Serialize, JsonSchema)]
pub(crate) struct ReminderId {
    pub reminder_id: Uuid,
}
