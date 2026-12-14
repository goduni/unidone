use super::CurrentAccount;
use crate::{
    application::{
        auth::Auth,
        projects::{
            ColumnTemplateView, CreateColumnTemplate, ProjectFailure, SharedBoards,
            SpaceColumnTemplates,
        },
    },
    presentation::http::extract::{Input, Path},
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    routing::{delete, get},
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct TemplatePath {
    space: Uuid,
    template: Uuid,
}

pub(super) fn routes() -> Router<Auth> {
    Router::new()
        .route(
            "/api/spaces/{space}/column-templates",
            get(list).post(create),
        )
        .route(
            "/api/spaces/{space}/column-templates/{template}",
            delete(remove),
        )
}

async fn list(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<Json<SpaceColumnTemplates>, ProjectFailure> {
    Ok(Json(store.column_templates(actor.access(space)).await?))
}

async fn create(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Input(input): Input<CreateColumnTemplate>,
) -> Result<(StatusCode, Json<ColumnTemplateView>), ProjectFailure> {
    let created = store
        .create_column_template(actor.access(space), input)
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn remove(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<TemplatePath>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .delete_column_template(actor.access(path.space), path.template)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
