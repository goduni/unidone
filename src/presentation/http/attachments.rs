use crate::presentation::http::extract::Path;
mod uploads;
use super::{rate_limit, session::CurrentAccount};
use crate::application::{
    attachments::{Attachment, SharedAttachments, TaskAccess},
    auth::Auth,
    projects::ProjectFailure,
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    middleware,
    response::Redirect,
    routing::{get, post},
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct Location {
    space: Uuid,
    project: Uuid,
    task: Uuid,
}
impl Location {
    pub(super) const fn scope(&self, actor: &CurrentAccount) -> TaskAccess {
        TaskAccess {
            project: actor.project_access(self.space, self.project),
            task: self.task,
        }
    }
}

#[derive(Deserialize)]
struct Item {
    space: Uuid,
    project: Uuid,
    task: Uuid,
    attachment: Uuid,
}

impl Item {
    const fn scope(&self, actor: &CurrentAccount) -> TaskAccess {
        TaskAccess {
            project: actor.project_access(self.space, self.project),
            task: self.task,
        }
    }
}

pub(crate) fn routes(store: SharedAttachments) -> Router<Auth> {
    let routes = Router::new()
        .route("/", get(list))
        .route("/{attachment}", get(download).delete(remove))
        .route(
            "/uploads",
            post(uploads::begin).route_layer(middleware::from_fn_with_state(
                ("upload_begin", 30_usize),
                rate_limit::route_middleware,
            )),
        )
        .route("/uploads/{attachment}/complete", post(uploads::complete))
        .layer(Extension(store));
    Router::new().nest(
        "/api/spaces/{space}/projects/{project}/tasks/{task}/attachments",
        routes,
    )
}

async fn list(
    Extension(store): Extension<SharedAttachments>,
    actor: CurrentAccount,
    Path(path): Path<Location>,
) -> Result<Json<Vec<Attachment>>, ProjectFailure> {
    let list = store.list(path.scope(&actor)).await?;
    Ok(Json(list))
}

async fn download(
    Extension(store): Extension<SharedAttachments>,
    actor: CurrentAccount,
    Path(path): Path<Item>,
) -> Result<Redirect, ProjectFailure> {
    let url = store.download(path.scope(&actor), path.attachment).await?;
    Ok(Redirect::temporary(&url))
}

async fn remove(
    Extension(store): Extension<SharedAttachments>,
    actor: CurrentAccount,
    Path(path): Path<Item>,
) -> Result<StatusCode, ProjectFailure> {
    store.remove(path.scope(&actor), path.attachment).await?;
    Ok(StatusCode::NO_CONTENT)
}
