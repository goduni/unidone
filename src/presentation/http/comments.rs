use super::{attachments::Location, session::CurrentAccount};
use crate::application::{
    attachments::TaskAccess,
    auth::Auth,
    comments::{
        Comment, CommentChanges, CommentPage, CommentReaction, NewComment, PageRequest,
        ReactionEmoji, SharedComments,
    },
    projects::ProjectFailure,
};
use crate::presentation::http::extract::{Input, Path, Query};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct Item {
    space: Uuid,
    project: Uuid,
    task: Uuid,
    comment: Uuid,
}
impl Item {
    const fn scope(&self, actor: &CurrentAccount) -> TaskAccess {
        TaskAccess {
            project: actor.project_access(self.space, self.project),
            task: self.task,
        }
    }
}
pub(crate) fn routes(store: SharedComments) -> Router<Auth> {
    Router::new().nest(
        "/api/spaces/{space}/projects/{project}/tasks/{task}/comments",
        Router::new()
            .route("/", get(list).post(create))
            .route("/{comment}", get(one).patch(update).delete(delete))
            .route("/{comment}/reactions", post(toggle_reaction))
            .layer(Extension(store)),
    )
}

async fn list(
    Extension(store): Extension<SharedComments>,
    actor: CurrentAccount,
    Path(path): Path<Location>,
    Query(page): Query<PageRequest>,
) -> Result<Json<CommentPage>, ProjectFailure> {
    Ok(Json(store.list(path.scope(&actor), page).await?))
}
async fn one(
    Extension(store): Extension<SharedComments>,
    actor: CurrentAccount,
    Path(path): Path<Item>,
) -> Result<Json<Comment>, ProjectFailure> {
    Ok(Json(store.get(path.scope(&actor), path.comment).await?))
}

async fn create(
    Extension(store): Extension<SharedComments>,
    actor: CurrentAccount,
    Path(path): Path<Location>,
    Input(draft): Input<NewComment>,
) -> Result<(StatusCode, Json<Comment>), ProjectFailure> {
    Ok((
        StatusCode::CREATED,
        Json(store.create(path.scope(&actor), draft).await?),
    ))
}
async fn update(
    Extension(store): Extension<SharedComments>,
    actor: CurrentAccount,
    Path(path): Path<Item>,
    Input(changes): Input<CommentChanges>,
) -> Result<Json<Comment>, ProjectFailure> {
    Ok(Json(
        store
            .update(path.scope(&actor), path.comment, changes)
            .await?,
    ))
}
async fn delete(
    Extension(store): Extension<SharedComments>,
    actor: CurrentAccount,
    Path(path): Path<Item>,
) -> Result<StatusCode, ProjectFailure> {
    store.delete(path.scope(&actor), path.comment).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReactionInput {
    emoji: String,
}

async fn toggle_reaction(
    Extension(store): Extension<SharedComments>,
    actor: CurrentAccount,
    Path(path): Path<Item>,
    Input(input): Input<ReactionInput>,
) -> Result<Json<Vec<CommentReaction>>, ProjectFailure> {
    let emoji = ReactionEmoji::parse(&input.emoji)?;
    Ok(Json(
        store
            .toggle_reaction(path.scope(&actor), path.comment, emoji)
            .await?,
    ))
}
