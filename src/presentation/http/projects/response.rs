use crate::application::projects::{MemberView, VisibleProject};
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Serialize)]
pub(super) struct ProjectResponse {
    id: Uuid,
    space_id: Uuid,
    key: String,
    name: String,
    avatar_url: Option<String>,
    description: Option<String>,
    role: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    archived_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}
impl From<VisibleProject> for ProjectResponse {
    fn from(visible: VisibleProject) -> Self {
        let project = visible.project;
        Self {
            id: project.id(),
            space_id: project.space_id(),
            key: project.key().into(),
            name: project.name().into(),
            avatar_url: project.avatar_url().map(str::to_owned),
            description: project.description().map(str::to_owned),
            role: visible.role.as_str(),
            archived_at: project.archived_at().map(Into::into),
            created_at: project.created_at().into(),
            updated_at: project.updated_at().into(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct MemberResponse {
    id: Uuid,
    space_id: Uuid,
    project_id: Uuid,
    user_id: Uuid,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_active: bool,
    is_bot: bool,
    role: String,
    #[serde(with = "time::serde::rfc3339")]
    joined_at: OffsetDateTime,
}
impl From<MemberView> for MemberResponse {
    fn from(member: MemberView) -> Self {
        Self {
            id: member.id,
            space_id: member.space_id,
            project_id: member.project_id,
            user_id: member.user_id,
            name: member.name,
            login: member.login,
            avatar_url: member.avatar_url,
            is_active: member.is_active,
            is_bot: member.is_bot,
            role: member.role,
            joined_at: member.joined_at,
        }
    }
}
