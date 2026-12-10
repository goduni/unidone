use super::{super::session::CurrentAccount, input::ProjectPath, response::MemberResponse};
use crate::presentation::http::extract::{Input, Path};
use crate::{
    ProjectRole,
    application::projects::{MemberChange, ProjectAccess, ProjectFailure, SharedProjects},
};
use axum::{Extension, Json, http::StatusCode};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddMember {
    login: String,
    role: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChangeRole {
    role: String,
}

#[derive(Deserialize)]
pub(super) struct MemberPath {
    space: Uuid,
    project: Uuid,
    user: Uuid,
}
impl MemberPath {
    const fn access(&self, actor: &CurrentAccount) -> ProjectAccess {
        actor.project_access(self.space, self.project)
    }
}

fn parse_role(role: &str) -> Result<ProjectRole, ProjectFailure> {
    ProjectRole::parse(role).ok_or(ProjectFailure::InvalidRole)
}

pub(super) async fn list(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
) -> Result<Json<Vec<MemberResponse>>, ProjectFailure> {
    let members = store.members(path.access(&actor), None).await?;
    Ok(Json(
        members.into_iter().map(MemberResponse::from).collect(),
    ))
}

pub(super) async fn add(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Input(input): Input<AddMember>,
) -> Result<StatusCode, ProjectFailure> {
    let change = MemberChange::Add {
        login: input.login,
        role: parse_role(&input.role)?,
    };
    store.manage_member(path.access(&actor), change).await?;
    Ok(StatusCode::CREATED)
}

pub(super) async fn change(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<MemberPath>,
    Input(input): Input<ChangeRole>,
) -> Result<StatusCode, ProjectFailure> {
    let change = MemberChange::Change {
        user: path.user,
        role: parse_role(&input.role)?,
    };
    store.manage_member(path.access(&actor), change).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn remove(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<MemberPath>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .manage_member(
            path.access(&actor),
            MemberChange::Remove { user: path.user },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
