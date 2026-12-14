use super::BoardPath;
use crate::presentation::http::extract::{Input, Path};
use crate::{
    Completion,
    application::projects::{
        BoardChange, ColumnBatchOutcome, ColumnSpec, EditColumn, ProjectFailure, SharedBoards,
    },
    presentation::http::session::CurrentAccount,
};
use axum::{Extension, Json, http::StatusCode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct ColumnPath {
    space: Uuid,
    project: Uuid,
    board: Uuid,
    column: Uuid,
}

#[derive(Serialize)]
pub(super) struct CreatedColumn {
    id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    name: String,
    is_complete: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub(super) enum ColumnPatch {
    Name(String),
    IsComplete(bool),
}

pub(super) async fn patch(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<ColumnPath>,
    Input(input): Input<ColumnPatch>,
) -> Result<StatusCode, ProjectFailure> {
    let (name, completion) = match input {
        ColumnPatch::Name(name) => (Some(name), None),
        ColumnPatch::IsComplete(done) => (None, Some(Completion::from(done))),
    };
    store
        .edit_column(
            actor.project_access(path.space, path.project),
            path.board,
            EditColumn {
                id: path.column,
                name,
                completion,
                position: None,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Position {
    position: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewColumn {
    name: String,
    #[serde(default)]
    is_complete: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ColumnBatch {
    columns: Vec<ColumnSpec>,
}

pub(super) async fn add_batch(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<BoardPath>,
    Input(input): Input<ColumnBatch>,
) -> Result<Json<ColumnBatchOutcome>, ProjectFailure> {
    let outcome = store
        .apply_columns(
            actor.project_access(path.space, path.project),
            path.board,
            input.columns,
        )
        .await?;
    Ok(Json(outcome))
}

pub(super) async fn add(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<BoardPath>,
    Input(input): Input<NewColumn>,
) -> Result<(StatusCode, Json<CreatedColumn>), ProjectFailure> {
    let (id, change) = BoardChange::new_column(input.name, Completion::from(input.is_complete));
    store
        .change_board(
            actor.project_access(path.space, path.project),
            path.board,
            change,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedColumn { id })))
}

pub(super) async fn edit(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<ColumnPath>,
    Input(input): Input<Settings>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .edit_column(
            actor.project_access(path.space, path.project),
            path.board,
            EditColumn {
                id: path.column,
                name: Some(input.name),
                completion: Some(Completion::from(input.is_complete)),
                position: None,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn reposition(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<ColumnPath>,
    Input(input): Input<Position>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .change_board(
            actor.project_access(path.space, path.project),
            path.board,
            BoardChange::Move(path.column, input.position),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn remove(
    Extension(store): Extension<SharedBoards>,
    actor: CurrentAccount,
    Path(path): Path<ColumnPath>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .change_board(
            actor.project_access(path.space, path.project),
            path.board,
            BoardChange::Remove(path.column),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
