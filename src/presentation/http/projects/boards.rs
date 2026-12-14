use crate::presentation::http::extract::{Input, Path};
mod columns;
mod response;

use self::response::BoardResponse;
use super::{CurrentAccount, input::ProjectPath};
use crate::application::{
    auth::Auth,
    projects::{BoardChange, ColumnSpec, ProjectFailure, SharedBoards},
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    routing::{get, post, put},
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct BoardPath {
    space: Uuid,
    project: Uuid,
    board: Uuid,
}

pub(super) fn routes() -> Router<Auth> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{board}", get(one).patch(rename).delete(remove))
        .route("/{board}/columns", post(columns::add))
        .route("/{board}/columns/batch", post(columns::add_batch))
        .route(
            "/{board}/columns/{column}",
            put(columns::edit)
                .patch(columns::patch)
                .delete(columns::remove),
        )
        .route(
            "/{board}/columns/{column}/position",
            put(columns::reposition),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateBoard {
    name: String,
    #[serde(default)]
    columns: Vec<ColumnSpec>,
}

async fn list(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
) -> Result<Json<Vec<BoardResponse>>, ProjectFailure> {
    let boards = store.boards(path.access(&actor)).await?;
    Ok(Json(boards.iter().map(BoardResponse::from).collect()))
}

async fn create(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Input(input): Input<CreateBoard>,
) -> Result<(StatusCode, Json<BoardResponse>), ProjectFailure> {
    let board = store
        .create_board(path.access(&actor), input.name, input.columns)
        .await?;
    Ok((StatusCode::CREATED, Json(BoardResponse::from(&board))))
}

async fn one(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<BoardPath>,
) -> Result<Json<BoardResponse>, ProjectFailure> {
    let found = store
        .board(actor.project_access(path.space, path.project), path.board)
        .await?;
    Ok(Json(BoardResponse::from(&found)))
}

async fn rename(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<BoardPath>,
    Input(input): Input<Name>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .change_board(
            actor.project_access(path.space, path.project),
            path.board,
            BoardChange::Rename(input.name),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<BoardPath>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .delete_board(actor.project_access(path.space, path.project), path.board)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
