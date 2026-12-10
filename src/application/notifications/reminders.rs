use crate::application::moment::Moment;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct TaskTarget {
    pub space_id: Uuid,
    pub task_key: String,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReminderFilter {
    pub space_id: Option<Uuid>,
    pub task_key: Option<String>,
}
impl ReminderFilter {
    pub(crate) fn into_target(self) -> super::InboxResult<Option<TaskTarget>> {
        match (self.space_id, self.task_key) {
            (Some(space_id), Some(task_key)) => Ok(Some(TaskTarget { space_id, task_key })),
            (None, None) => Ok(None),
            _ => Err(super::ProjectFailure::InboxInput(
                "task_key",
                "Supply space_id and task_key together.",
            )),
        }
    }
}
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
pub(crate) enum ReminderCommand {
    Create(Schedule),
    Reschedule {
        reminder_id: Uuid,
        remind_at: Moment,
    },
    Cancel {
        reminder_id: Uuid,
    },
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Schedule {
    #[serde(flatten)]
    pub target: ReminderFilter,
    /// Required without a task. A linked reminder defaults to the current task title.
    pub title: Option<String>,
    pub remind_at: Moment,
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct Reminder {
    pub id: Uuid,
    pub space_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub task_key: Option<String>,
    pub title: String,
    pub remind_at: Moment,
    pub note: Option<String>,
}
