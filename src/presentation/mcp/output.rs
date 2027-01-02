use super::permissions::{Denial, Permissions};
use crate::application::admin::{
    AdminUserRow, AuditLogEntry, CreatedAdminUser, InstanceOverview, IssuedPasswordReset,
    RevokedSessions, RevokedTokens,
};
use crate::application::attachments::Attachment;
use crate::application::auth::{IssuedServiceAccount, IssuedToken, ServiceAccount};
use crate::application::comments::CommentReaction;
use crate::application::moment::Moment;
use crate::application::oauth::McpAccess;
use crate::application::projects::ColumnBatchOutcome;
use crate::application::tasks::{DeadlineTask, DeadlineTaskList, SearchHit};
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
        access: McpAccess,
    ) -> Result<Self, ProjectFailure> {
        Ok(Self {
            project_key: visible.project.key().into(),
            name: visible.project.name().into(),
            avatar_url: visible.project.avatar_url().map(str::to_owned),
            description: visible.project.description().map(str::to_owned),
            role: visible.role.as_str(),
            archived: visible.project.archived_at().is_some(),
            permissions: Permissions::for_project(visible, access)?,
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
pub(super) struct ManagedColumn {
    #[serde(skip_serializing_if = "Option::is_none")]
    column_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    added: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skipped: Option<usize>,
}

impl ManagedColumn {
    pub(super) const fn single(column_id: Uuid) -> Self {
        Self {
            column_id: Some(column_id),
            added: None,
            skipped: None,
        }
    }

    pub(super) const fn batch(outcome: ColumnBatchOutcome) -> Self {
        Self {
            column_id: None,
            added: Some(outcome.added),
            skipped: Some(outcome.skipped),
        }
    }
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
pub(super) struct ManagedComment {
    comment_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    reactions: Option<Vec<CommentReaction>>,
}

impl ManagedComment {
    pub(super) const fn plain(comment_id: Uuid) -> Self {
        Self {
            comment_id,
            reactions: None,
        }
    }

    pub(super) const fn with_reactions(comment_id: Uuid, reactions: Vec<CommentReaction>) -> Self {
        Self {
            comment_id,
            reactions: Some(reactions),
        }
    }
}

#[derive(Serialize, JsonSchema)]
pub(super) struct TemplateId {
    pub template_id: Uuid,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct SpaceSearchHits {
    pub tasks: Vec<SpaceTaskHit>,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct SpaceTaskHit {
    task_key: String,
    project_key: String,
    project_name: String,
    title: String,
    board_id: Uuid,
    status_name: String,
    is_complete: bool,
    priority: TaskPriority,
    due_at: Option<Moment>,
    assignee_id: Option<Uuid>,
}

impl From<SearchHit> for SpaceTaskHit {
    fn from(hit: SearchHit) -> Self {
        let project_key = project_key_from_task_key(&hit.reference);
        Self {
            task_key: hit.reference,
            project_key,
            project_name: hit.project_name,
            title: hit.title,
            board_id: hit.board_id,
            status_name: hit.status_name,
            is_complete: hit.is_complete,
            priority: hit.priority,
            due_at: hit.due_at.map(Moment),
            assignee_id: hit.assignee_id,
        }
    }
}

#[derive(Serialize, JsonSchema)]
pub(super) struct DeadlineList {
    tasks: Vec<DeadlineSummary>,
    truncated: bool,
}

#[derive(Serialize, JsonSchema)]
struct DeadlineSummary {
    space_id: Uuid,
    project_key: String,
    project_name: String,
    task_key: String,
    title: String,
    due_at: Moment,
    priority: TaskPriority,
    assignee_id: Option<Uuid>,
    status_name: String,
}

impl From<DeadlineTaskList> for DeadlineList {
    fn from(list: DeadlineTaskList) -> Self {
        Self {
            tasks: list.tasks.into_iter().map(Into::into).collect(),
            truncated: list.truncated,
        }
    }
}

impl From<DeadlineTask> for DeadlineSummary {
    fn from(task: DeadlineTask) -> Self {
        let project_key = project_key_from_task_key(&task.reference);
        Self {
            space_id: task.space_id,
            project_key,
            project_name: task.project_name,
            task_key: task.reference,
            title: task.title,
            due_at: Moment(task.due_at),
            priority: task.priority,
            assignee_id: task.assignee_id,
            status_name: task.status_name,
        }
    }
}

fn project_key_from_task_key(task_key: &str) -> String {
    task_key
        .split_once('-')
        .map_or(task_key, |(prefix, _)| prefix)
        .to_owned()
}

#[derive(Serialize, JsonSchema)]
pub(super) struct AdminStatus {
    overview: InstanceOverview,
    #[serde(skip_serializing_if = "Option::is_none")]
    audit: Option<Vec<AuditLogEntry>>,
}

impl AdminStatus {
    pub(super) const fn new(overview: InstanceOverview, audit: Option<Vec<AuditLogEntry>>) -> Self {
        Self { overview, audit }
    }
}

#[derive(Default, Serialize, JsonSchema)]
pub(super) struct AdminUserOutcome {
    #[serde(skip_serializing_if = "Option::is_none")]
    created_user: Option<CreatedAdminUser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user: Option<AdminUserRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revoked_sessions: Option<RevokedSessions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revoked_tokens: Option<RevokedTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    password_reset: Option<IssuedPasswordReset>,
}

impl AdminUserOutcome {
    pub(super) fn created_user(created: CreatedAdminUser) -> Self {
        Self {
            created_user: Some(created),
            ..Self::default()
        }
    }

    pub(super) fn user(row: AdminUserRow) -> Self {
        Self {
            user: Some(row),
            ..Self::default()
        }
    }

    pub(super) fn revoked_sessions(report: RevokedSessions) -> Self {
        Self {
            revoked_sessions: Some(report),
            ..Self::default()
        }
    }

    pub(super) fn revoked_tokens(report: RevokedTokens) -> Self {
        Self {
            revoked_tokens: Some(report),
            ..Self::default()
        }
    }

    pub(super) fn password_reset(reset: IssuedPasswordReset) -> Self {
        Self {
            password_reset: Some(reset),
            ..Self::default()
        }
    }
}

#[derive(Serialize, JsonSchema)]
pub(super) struct ServiceAccounts {
    service_accounts: Vec<ServiceAccount>,
}

impl ServiceAccounts {
    pub(super) const fn new(service_accounts: Vec<ServiceAccount>) -> Self {
        Self { service_accounts }
    }
}

#[derive(Default, Serialize, JsonSchema)]
pub(super) struct ManagedServiceAccount {
    #[serde(skip_serializing_if = "Option::is_none")]
    created: Option<IssuedServiceAccount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<ServiceAccount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<IssuedToken>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revoked_bot_id: Option<Uuid>,
}

impl ManagedServiceAccount {
    pub(super) fn created(issued: IssuedServiceAccount) -> Self {
        Self {
            created: Some(issued),
            ..Self::default()
        }
    }

    pub(super) fn account(bot: ServiceAccount) -> Self {
        Self {
            account: Some(bot),
            ..Self::default()
        }
    }

    pub(super) fn token(issued: IssuedToken) -> Self {
        Self {
            token: Some(issued),
            ..Self::default()
        }
    }

    pub(super) fn revoked(bot_id: Uuid) -> Self {
        Self {
            revoked_bot_id: Some(bot_id),
            ..Self::default()
        }
    }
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
