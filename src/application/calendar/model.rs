use crate::{TaskPriority, domain::locale::Locale};
use time::OffsetDateTime;
use uuid::Uuid;

/// Open task with a deadline exported as a `VEVENT` in a user's calendar feed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CalendarFeedTask {
    pub id: Uuid,
    pub space_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub reference: String,
    pub title: String,
    pub description: Option<String>,
    pub due_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub priority: TaskPriority,
    pub status_name: String,
}

/// Pending personal reminder exported as a `VEVENT` when `include_reminders` is enabled.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CalendarFeedReminder {
    pub id: Uuid,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub task_key: Option<String>,
    pub title: String,
    pub remind_at: OffsetDateTime,
    pub note: Option<String>,
}

/// Authorized snapshot loaded for a valid, non-revoked feed token belonging to an active user.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CalendarFeedSnapshot {
    pub locale: Locale,
    pub tasks: Vec<CalendarFeedTask>,
    pub reminders: Vec<CalendarFeedReminder>,
}
