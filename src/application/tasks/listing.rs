use crate::TaskPriority;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::types::Decimal;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(sqlx::FromRow, Serialize)]
pub(crate) struct BoardTask {
    id: Uuid,
    title: String,
    reference: String,
    #[sqlx(try_from = "Decimal")]
    number: u64,
    board_id: Uuid,
    column_id: Uuid,
    #[sqlx(try_from = "i64")]
    position: u64,
    #[sqlx(try_from = "String")]
    priority: TaskPriority,
    label_ids: Vec<Uuid>,
    parent_id: Option<Uuid>,
    assignee_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339::option")]
    due_at: Option<OffsetDateTime>,
    is_complete: bool,
    comment_count: i64,
    child_count: i64,
    cover_id: Option<Uuid>,
    cover_name: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TaskSort {
    #[default]
    Default,
    Priority,
    #[serde(rename = "due_at")]
    Deadline,
    #[serde(rename = "updated_at")]
    Updated,
}

impl TaskSort {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Priority => "priority",
            Self::Deadline => "due_at",
            Self::Updated => "updated_at",
        }
    }
}

#[derive(sqlx::FromRow, Serialize)]
pub(crate) struct SearchHit {
    pub id: Uuid,
    pub reference: String,
    pub title: String,
    pub space_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub board_id: Uuid,
    pub status_name: String,
    pub is_complete: bool,
    #[sqlx(try_from = "String")]
    pub priority: TaskPriority,
    #[serde(with = "time::serde::rfc3339::option")]
    pub due_at: Option<OffsetDateTime>,
    pub assignee_id: Option<Uuid>,
}

#[derive(sqlx::FromRow, Serialize)]
pub(crate) struct RelatedTask {
    pub id: Uuid,
    pub reference: String,
    pub title: String,
    pub column_id: Uuid,
    pub is_complete: bool,
}

pub(crate) struct TaskDetail {
    pub task: super::TaskView,
    pub parent: Option<RelatedTask>,
    pub children: Vec<RelatedTask>,
}

#[derive(sqlx::FromRow, Serialize)]
pub(crate) struct TaskReferenceHit {
    id: Uuid,
    project_id: Uuid,
    reference: String,
    title: String,
    status_name: String,
    is_complete: bool,
}

pub(crate) struct HitSearch {
    pub project: Option<Uuid>,
    pub query: String,
    pub assignee_id: Option<Uuid>,
    pub priority: Option<TaskPriority>,
    pub is_complete: Option<bool>,
    pub sort: TaskSort,
    pub offset: u32,
    pub limit: u16,
}

pub(crate) struct MyTasksFilter {
    pub project: Option<Uuid>,
    pub priority: Option<TaskPriority>,
    pub is_complete: Option<bool>,
    pub sort: TaskSort,
    pub offset: u32,
    pub limit: u16,
}

#[derive(Serialize)]
pub(crate) struct MyTaskList {
    pub tasks: Vec<SearchHit>,
    pub has_more: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DeadlineScope {
    #[default]
    Mine,
    All,
}

#[derive(sqlx::FromRow, Serialize)]
pub(crate) struct DeadlineTask {
    pub id: Uuid,
    pub space_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub reference: String,
    pub title: String,
    #[serde(with = "time::serde::rfc3339")]
    pub due_at: OffsetDateTime,
    #[sqlx(try_from = "String")]
    pub priority: TaskPriority,
    pub assignee_id: Option<Uuid>,
    pub status_name: String,
}

#[derive(Serialize)]
pub(crate) struct DeadlineTaskList {
    pub tasks: Vec<DeadlineTask>,
    pub truncated: bool,
}
