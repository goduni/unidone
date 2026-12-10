use super::permissions::{Denial, Permissions};
use crate::application::attachments::Attachment;
use crate::application::moment::Moment;
use crate::application::oauth::McpAccess;
use crate::application::{projects, spaces};
use crate::{
    Board, Completion, ProjectLabel, TaskPriority,
    application::spaces::{SpaceFailure, SpaceView},
    application::{
        projects::{ProjectFailure, VisibleProject},
        tasks::TaskView,
    },
};
use schemars::JsonSchema;
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Serialize, JsonSchema)]
pub(super) struct Spaces {
    pub spaces: Vec<SpaceInfo>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct SpaceInfo {
    pub space_id: Uuid,
    pub name: String,
    pub role: String,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct Projects {
    pub projects: Vec<ProjectInfo>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct ProjectInfo {
    pub project_key: String,
    pub name: String,
    pub role: String,
    pub archived: bool,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct Context {
    project_key: String,
    name: String,
    avatar_url: Option<String>,
    description: Option<String>,
    role: &'static str,
    archived: bool,
    permissions: Permissions,
    boards: Vec<BoardInfo>,
    labels: Vec<ProjectLabel>,
}
impl Context {
    pub(super) fn new(
        visible: &VisibleProject,
        boards: &[Board],
        labels: Vec<ProjectLabel>,
    ) -> Result<Self, ProjectFailure> {
        Ok(Self {
            project_key: visible.project.key().into(),
            name: visible.project.name().into(),
            avatar_url: visible.project.avatar_url().map(str::to_owned),
            description: visible.project.description().map(str::to_owned),
            role: visible.role.as_str(),
            archived: visible.project.archived_at().is_some(),
            permissions: Permissions::for_project(visible, McpAccess::Tasks)?,
            boards: boards.iter().map(Into::into).collect(),
            labels,
        })
    }
}
#[derive(Serialize, JsonSchema)]
pub(super) struct BoardInfo {
    board_id: Uuid,
    name: String,
    columns: Vec<ColumnInfo>,
}
#[derive(Serialize, JsonSchema)]
struct ColumnInfo {
    column_id: Uuid,
    name: String,
    is_complete: bool,
}
impl From<&Board> for BoardInfo {
    fn from(board: &Board) -> Self {
        Self {
            board_id: board.id(),
            name: board.name().into(),
            columns: board
                .columns()
                .iter()
                .map(|col| ColumnInfo {
                    column_id: col.id(),
                    name: col.name().into(),
                    is_complete: col.completion() == Completion::Complete,
                })
                .collect(),
        }
    }
}
#[derive(Serialize, JsonSchema)]
pub(super) struct Members {
    pub members: Vec<Member>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct Member {
    pub user_id: Uuid,
    pub name: String,
    pub login: String,
    pub role: String,
    pub is_active: bool,
    pub is_bot: bool,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct Page {
    pub tasks: Vec<Summary>,
    pub next_cursor: Option<u64>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct Summary {
    due_at: Option<Moment>,
    task_key: String,
    title: String,
    board_id: Uuid,
    column_id: Uuid,
    position: u64,
    priority: TaskPriority,
    label_ids: Vec<Uuid>,
    is_complete: bool,
    assignee_id: Option<Uuid>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct Task {
    comment_count: i64,
    description: Option<String>,
    parent_task_key: Option<String>,
    created_by: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    updated_at: OffsetDateTime,
    #[serde(flatten)]
    summary: Summary,
}
impl From<TaskView> for Summary {
    fn from(task: TaskView) -> Self {
        Self {
            due_at: task.work.due_at.map(|at| Moment(at.into())),
            task_key: task.reference,
            title: task.work.title,
            board_id: task.work.board_id,
            column_id: task.work.column_id,
            position: task.work.position,
            priority: task.work.priority,
            label_ids: task.label_ids,
            is_complete: task.is_complete,
            assignee_id: task.work.assignee_id,
        }
    }
}
impl From<TaskView> for Task {
    fn from(mut task: TaskView) -> Self {
        Self {
            comment_count: task.comment_count,
            description: task.work.description.take(),
            parent_task_key: task.parent_reference.take(),
            created_by: task.created_by,
            created_at: task.created_at.into(),
            updated_at: task.work.updated_at.into(),
            summary: task.into(),
        }
    }
}

impl From<VisibleProject> for ProjectInfo {
    fn from(visible: VisibleProject) -> Self {
        Self {
            project_key: visible.project.key().into(),
            name: visible.project.name().into(),
            role: visible.role.as_str().into(),
            archived: visible.project.archived_at().is_some(),
        }
    }
}
#[derive(Serialize, JsonSchema)]
pub(super) struct SpaceContext {
    space_id: Uuid,
    name: String,
    role: String,
    permissions: Permissions,
}
impl SpaceContext {
    pub(super) fn from_view(view: SpaceView) -> Result<Self, SpaceFailure> {
        let role = view.effective_role()?;
        Ok(Self {
            space_id: view.id,
            name: view.name,
            role: view.role,
            permissions: Permissions::object(Denial::space_admin(role), Denial::owner(role)),
        })
    }
}

#[derive(JsonSchema, Serialize)]
pub(super) struct CreatedColumn {
    pub column_id: Uuid,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct TaskCard {
    #[serde(flatten)]
    pub task: Task,
    pub attachments: Vec<Attachment>,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct Download {
    pub url: String,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct SpaceList {
    pub permissions: Permissions,
    pub spaces: Vec<SpaceContext>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct ProjectList {
    pub permissions: Permissions,
    pub projects: Vec<ProjectCard>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct ProjectCard {
    pub description: Option<String>,
    pub avatar_url: Option<String>,
    #[serde(flatten)]
    pub project: ProjectInfo,
    pub permissions: Permissions,
}
impl ProjectCard {
    pub(super) fn from_visible(visible: VisibleProject) -> Result<Self, ProjectFailure> {
        let permissions = Permissions::for_project(&visible, McpAccess::Management)?;
        Ok(Self {
            description: visible.project.description().map(str::to_owned),
            avatar_url: visible.project.avatar_url().map(str::to_owned),
            project: visible.into(),
            permissions,
        })
    }
}
#[derive(Serialize, JsonSchema)]
pub(super) struct BoardList {
    pub permissions: Permissions,
    pub boards: Vec<BoardRow>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct BoardRow {
    pub board_id: Uuid,
    pub name: String,
    pub permissions: Permissions,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct ColumnList {
    pub permissions: Permissions,
    pub columns: Vec<ColumnRow>,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct ColumnRow {
    pub column_id: Uuid,
    pub name: String,
    pub is_complete: bool,
    pub position: usize,
    pub permissions: Permissions,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct SpaceId {
    pub space_id: Uuid,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct BoardId {
    pub board_id: Uuid,
}
#[derive(Serialize, JsonSchema)]
pub(super) struct ProjectKey {
    pub project_key: String,
}

impl From<spaces::MemberView> for Member {
    fn from(row: spaces::MemberView) -> Self {
        Self {
            user_id: row.user_id,
            name: row.name,
            login: row.login,
            role: row.role,
            is_active: row.is_active,
            is_bot: row.is_bot,
        }
    }
}

impl From<projects::MemberView> for Member {
    fn from(row: projects::MemberView) -> Self {
        Self {
            user_id: row.user_id,
            name: row.name,
            login: row.login,
            role: row.role,
            is_active: row.is_active,
            is_bot: row.is_bot,
        }
    }
}
#[derive(Serialize, JsonSchema)]
pub(super) struct CommentId {
    pub comment_id: Uuid,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct LabelsOutput {
    pub labels: Vec<ProjectLabel>,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct ManagedLabel {
    pub label: Option<ProjectLabel>,
    pub deleted: bool,
}
