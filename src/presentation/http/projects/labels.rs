use super::ProjectPath;
use crate::{
    LabelColor, ProjectLabel,
    application::projects::{CreateLabel, EditLabel, ProjectFailure, SharedProjects},
    presentation::http::{
        extract::{Input, Path},
        session::CurrentAccount,
    },
};
use axum::{Extension, Json, http::StatusCode};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct LabelPath {
    space: Uuid,
    project: Uuid,
    label: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LabelDraft {
    name: String,
    #[serde(default)]
    color: LabelColor,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LabelPatch {
    name: Option<String>,
    color: Option<LabelColor>,
}

pub(super) async fn list(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
) -> Result<Json<Vec<ProjectLabel>>, ProjectFailure> {
    Ok(Json(store.labels(path.access(&actor)).await?))
}

pub(super) async fn create(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Input(draft): Input<LabelDraft>,
) -> Result<(StatusCode, Json<ProjectLabel>), ProjectFailure> {
    let label = store
        .create_label(
            path.access(&actor),
            CreateLabel {
                name: draft.name,
                color: draft.color,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(label)))
}

pub(super) async fn update(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<LabelPath>,
    Input(changes): Input<LabelPatch>,
) -> Result<Json<ProjectLabel>, ProjectFailure> {
    let access = actor.project_access(path.space, path.project);
    let updated = store
        .update_label(
            access,
            path.label,
            EditLabel {
                name: changes.name,
                color: changes.color,
            },
        )
        .await?;
    Ok(Json(updated))
}

pub(super) async fn remove(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<LabelPath>,
) -> Result<StatusCode, ProjectFailure> {
    let access = actor.project_access(path.space, path.project);
    store.delete_label(access, path.label).await?;
    Ok(StatusCode::NO_CONTENT)
}
