pub(super) mod admin;
pub(super) mod boards;
pub(super) mod bots;
pub(super) mod comments;
pub(super) mod files;
pub(super) mod members;
pub(super) mod projects;
pub(super) mod spaces;
pub(super) mod tasks;
use crate::application::field::{Field, specified};
use crate::application::moment::Moment;
use crate::application::tasks::{ColumnMove, DeadlineScope, DependencyEdits, EditTask};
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
    pub changes: McpTaskChanges,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct McpTaskChanges {
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "String")]
    title: Field<String>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<String>")]
    due_at: Field<Option<Moment>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<String>")]
    description: Field<Option<String>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<Uuid>")]
    assignee_id: Field<Option<Uuid>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Uuid")]
    column_id: Field<Uuid>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "u64")]
    position: Field<u64>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "TaskPriority")]
    priority: Field<TaskPriority>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Vec<Uuid>")]
    label_ids: Field<Vec<Uuid>>,
    /// Task keys in this project that block this task, for example `["WEB-1"]`.
    #[serde(default)]
    add_blocked_by: Vec<String>,
    /// Blocker task keys to unlink from this task.
    #[serde(default)]
    remove_blocked_by: Vec<String>,
    /// Task keys in this project that are blocked by this task.
    #[serde(default)]
    add_blocks: Vec<String>,
    /// Downstream task keys no longer blocked by this task.
    #[serde(default)]
    remove_blocks: Vec<String>,
}

pub(super) struct DependencyKeys {
    pub add_blocked_by: Vec<String>,
    pub remove_blocked_by: Vec<String>,
    pub add_blocks: Vec<String>,
    pub remove_blocks: Vec<String>,
}

impl McpTaskChanges {
    pub(super) fn into_parts(self) -> (EditTask, DependencyKeys) {
        let edit = EditTask {
            title: self.title,
            due_at: self.due_at,
            description: self.description,
            assignee_id: self.assignee_id,
            column_id: self.column_id,
            column_move: ColumnMove::Same,
            position: self.position,
            priority: self.priority,
            label_ids: self.label_ids,
            dependencies: DependencyEdits::default(),
        };
        let keys = DependencyKeys {
            add_blocked_by: self.add_blocked_by,
            remove_blocked_by: self.remove_blocked_by,
            add_blocks: self.add_blocks,
            remove_blocks: self.remove_blocks,
        };
        (edit, keys)
    }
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
