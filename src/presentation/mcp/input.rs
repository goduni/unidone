pub(super) mod admin;
pub(super) mod boards;
pub(super) mod bots;
pub(super) mod comments;
pub(super) mod files;
pub(super) mod members;
pub(super) mod projects;
pub(super) mod spaces;
pub(super) mod tasks;
use crate::application::moment::Moment;
use crate::application::tasks::{DeadlineScope, TaskSort};
use crate::presentation::task_changes::TaskChanges;
use crate::{LabelColor, TaskPriority};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Space {
    pub space_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectLookup {
    pub space_id: Uuid,
    /// Project key returned by `list_projects`, for example WEB.
    pub project_key: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Members {
    pub space_id: Uuid,
    pub project_key: String,
    /// Optional case-insensitive substring of a name or login.
    pub query: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct TaskLookup {
    pub space_id: Uuid,
    /// Project key and task number, for example WEB-42.
    pub task_key: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Create {
    pub space_id: Uuid,
    pub project_key: String,
    pub title: String,
    pub due_at: Option<Moment>,
    /// Destination column ID from board discovery.
    pub column_id: Uuid,
    pub description: Option<String>,
    pub parent_task_key: Option<String>,
    /// Active participant’s `user_id` from the project member list.
    pub assignee_id: Option<Uuid>,
    #[serde(default)]
    pub priority: TaskPriority,
    #[serde(default)]
    pub label_ids: Vec<Uuid>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Update {
    pub space_id: Uuid,
    pub task_key: String,
    /// Supply changed fields only. Null clears the description or assignee.
    pub changes: TaskChanges,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Deadlines {
    /// "mine" (default) returns tasks assigned to you or unassigned in solo projects; "all" returns all open tasks with due dates across visible projects.
    #[serde(default)]
    pub scope: DeadlineScope,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SpaceSearch {
    pub space_id: Uuid,
    /// Optional case-insensitive substring matching title, description or task key (for example WEB-42).
    pub query: Option<String>,
    /// Optional project key to narrow search to one project.
    pub project_key: Option<String>,
    /// Optional assignee `user_id` (use `whoami` to filter by your own tasks).
    pub assignee_id: Option<Uuid>,
    /// Optional priority filter (`none`, `low`, `medium`, `high`, `urgent`).
    pub priority: Option<TaskPriority>,
    /// Optional completion filter (`false` for open tasks, `true` for completed tasks).
    pub is_complete: Option<bool>,
    /// Optional sort order: `default`, `priority`, `due_at`, or `updated_at`.
    #[serde(default)]
    pub sort: TaskSort,
    /// Maximum hits to return (1-50, default 20).
    pub limit: Option<u16>,
    pub offset: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Search {
    pub space_id: Uuid,
    pub project_key: String,
    /// Case-insensitive substring of title or description.
    pub query: Option<String>,
    pub assignee_id: Option<Uuid>,
    pub is_complete: Option<bool>,
    pub board_id: Option<Uuid>,
    pub column_id: Option<Uuid>,
    pub parent_task_key: Option<String>,
    pub priority: Option<TaskPriority>,
    pub label_id: Option<Uuid>,
    /// Pass the previous page's `next_cursor` with the same project and filters.
    pub cursor: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
pub(super) struct ManageLabel {
    pub space_id: Uuid,
    pub project_key: String,
    #[serde(flatten)]
    pub command: LabelCommand,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum LabelCommand {
    Create {
        name: String,
        #[serde(default)]
        color: LabelColor,
    },
    Update {
        label_id: Uuid,
        name: Option<String>,
        color: Option<LabelColor>,
    },
    Delete {
        label_id: Uuid,
    },
}
