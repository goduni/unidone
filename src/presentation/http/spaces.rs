use crate::presentation::http::extract::{Input, Path, Query};
use crate::presentation::problem::Problem;
mod members;
mod response;

use super::deletion::DeleteOptions;
use super::session::CurrentAccount;
use crate::application::{
    auth::Auth,
    spaces::{self, SharedSpaces, SpaceFailure},
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, patch, post},
};
use response::SpaceResponse;
use serde::Deserialize;
use uuid::Uuid;

pub(crate) fn routes(store: SharedSpaces) -> Router<Auth> {
    Router::new()
        .route("/api/spaces", get(list).post(create))
        .route(
            "/api/spaces/{space}",
            get(get_space).patch(rename).delete(delete_space),
        )
        .merge(member_routes())
        .layer(Extension(store))
}

fn member_routes() -> Router<Auth> {
    Router::new()
        .route(
            "/api/spaces/{space}/members",
            get(members::list).post(members::add),
        )
        .route(
            "/api/spaces/{space}/members/batch",
            post(members::add_batch),
        )
        .route(
            "/api/spaces/{space}/member-candidates",
            get(members::candidates),
        )
        .route(
            "/api/spaces/{space}/members/{user}",
            patch(members::change).delete(members::remove),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpaceName {
    name: String,
}

async fn create(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    super::avatar_creation::Creation(input, avatar): super::avatar_creation::Creation<SpaceName>,
) -> Result<impl IntoResponse, Problem> {
    let space = spaces::create(
        store.as_ref(),
        actor.0.id,
        input.name,
        avatar.prepare().await?,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(SpaceResponse::from(space))))
}

async fn list(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
) -> Result<Json<Vec<SpaceResponse>>, SpaceFailure> {
    let spaces = store.list(actor.0.id).await?;
    Ok(Json(spaces.into_iter().map(SpaceResponse::from).collect()))
}

async fn get_space(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<Json<SpaceResponse>, SpaceFailure> {
    let visible = store.get(actor.access(space)).await?;
    Ok(Json(SpaceResponse::from(visible)))
}

async fn rename(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Input(input): Input<SpaceName>,
) -> Result<StatusCode, SpaceFailure> {
    spaces::rename(store.as_ref(), actor.access(space), &input.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_space(
    Extension(store): Extension<SharedSpaces>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(options): Query<DeleteOptions>,
) -> Result<StatusCode, SpaceFailure> {
    store.delete(actor.access(space), options.mode()).await?;
    Ok(StatusCode::NO_CONTENT)
}
