use super::super::session::CurrentAccount;
use super::response::{BatchAddResponse, CandidateResponse, MemberResponse};
use crate::presentation::http::extract::{Input, Path, Query};
use crate::{
    ProjectRole, SpaceRole,
    application::spaces::{BatchAddition, SharedSpaces, SpaceFailure, StarterProject},
};
use axum::{Extension, Json, http::StatusCode};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StarterProjectDraft {
    project_id: Uuid,
    role: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddMember {
    login: String,
    role: String,
    #[serde(default)]
    projects: Vec<StarterProjectDraft>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddMembersBatch {
    logins: Vec<String>,
    role: String,
    #[serde(default)]
    projects: Vec<StarterProjectDraft>,
}

#[derive(Deserialize)]
pub(super) struct CandidateQuery {
    #[serde(rename = "q")]
    search: Option<String>,
    limit: Option<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChangeRole {
    role: String,
}

#[derive(Deserialize)]
pub(super) struct MemberPath {
    space: Uuid,
    user: Uuid,
}

fn parse_role(role: &str) -> Result<SpaceRole, SpaceFailure> {
    SpaceRole::parse(role).ok_or(SpaceFailure::InvalidRole)
}

type StarterList = Result<Vec<StarterProject>, SpaceFailure>;

fn parse_starter_projects(drafts: Vec<StarterProjectDraft>) -> StarterList {
    drafts
        .into_iter()
        .map(|draft| {
            let role = ProjectRole::parse(&draft.role).ok_or(SpaceFailure::InvalidProjectRole)?;
            Ok(StarterProject {
                project_id: draft.project_id,
                role,
            })
        })
        .collect()
}

pub(super) async fn list(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<Json<Vec<MemberResponse>>, SpaceFailure> {
    let members = store.members(actor.access(space)).await?;
    Ok(Json(
        members.into_iter().map(MemberResponse::from).collect(),
    ))
}

pub(super) async fn candidates(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(query): Query<CandidateQuery>,
) -> Result<Json<Vec<CandidateResponse>>, SpaceFailure> {
    let limit = query.limit.unwrap_or(50);
    let found = store
        .member_candidates(actor.access(space), query.search.as_deref(), limit)
        .await?;
    Ok(Json(
        found.into_iter().map(CandidateResponse::from).collect(),
    ))
}

pub(super) async fn add(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Input(input): Input<AddMember>,
) -> Result<StatusCode, SpaceFailure> {
    let role = parse_role(&input.role)?;
    if input.projects.is_empty() {
        store.add(actor.access(space), &input.login, role).await?;
    } else {
        let projects = parse_starter_projects(input.projects)?;
        let logins = [input.login];
        let batch = BatchAddition {
            logins: &logins,
            role,
            projects: &projects,
        };
        let _ = store.add_batch(actor.access(space), batch).await?;
    }
    Ok(StatusCode::CREATED)
}

pub(super) async fn add_batch(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Input(input): Input<AddMembersBatch>,
) -> Result<(StatusCode, Json<BatchAddResponse>), SpaceFailure> {
    let role = parse_role(&input.role)?;
    let projects = parse_starter_projects(input.projects)?;
    let batch = BatchAddition {
        logins: &input.logins,
        role,
        projects: &projects,
    };
    let outcome = store.add_batch(actor.access(space), batch).await?;
    Ok((StatusCode::CREATED, Json(BatchAddResponse::from(outcome))))
}

pub(super) async fn change(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(member): Path<MemberPath>,
    Input(input): Input<ChangeRole>,
) -> Result<StatusCode, SpaceFailure> {
    store
        .change_role(
            actor.access(member.space),
            member.user,
            parse_role(&input.role)?,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn remove(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(member): Path<MemberPath>,
) -> Result<StatusCode, SpaceFailure> {
    store
        .remove(actor.access(member.space), member.user)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
