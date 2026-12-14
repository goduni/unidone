use crate::presentation::http::extract::{Input, Path, Query};
mod boards;
mod input;
mod labels;
pub(super) use input::ProjectPath;
mod members;
mod response;
mod templates;

use self::{
    input::{CreateProject, Settings},
    response::ProjectResponse,
};
use super::avatar_creation::Creation;
use crate::presentation::project_changes::Changes;
use crate::{application::spaces::SharedSpaces, presentation::problem::Problem};
type CreationStores = (Extension<SharedProjects>, Extension<SharedSpaces>);
use super::deletion::DeleteOptions;
use super::session::CurrentAccount;
use crate::application::{
    auth::Auth,
    projects::{self, ProjectChange, ProjectFailure, SharedBoards, SharedProjects},
};
use axum::routing::MethodRouter;
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    routing::{get, patch, post},
};
use uuid::Uuid;

pub(crate) fn routes(store: SharedProjects, boards: SharedBoards) -> Router<Auth> {
    let projects = Router::new()
        .nest(
            "/{project}/boards",
            boards::routes().layer(Extension(boards.clone())),
        )
        .route("/", get(list).post(create))
        .route("/{project}", settings_routes())
        .route("/{project}/archive", post(archive))
        .route("/{project}/restore", post(restore))
        .route("/{project}/members", get(members::list).post(members::add))
        .route(
            "/{project}/members/{user}",
            patch(members::change).delete(members::remove),
        )
        .merge(label_routes())
        .layer(Extension(store));
    Router::new()
        .nest("/api/spaces/{space}/projects", projects)
        .merge(templates::routes().layer(Extension(boards)))
}

fn label_routes() -> Router<Auth> {
    Router::new()
        .route("/{project}/labels", get(labels::list).post(labels::create))
        .route(
            "/{project}/labels/{label}",
            patch(labels::update).delete(labels::remove),
        )
}

fn settings_routes() -> MethodRouter<Auth> {
    get(get_project)
        .put(update)
        .patch(patch_settings)
        .delete(remove)
}
async fn create(
    (Extension(store), Extension(spaces)): CreationStores,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Creation(input, avatar): Creation<CreateProject>,
) -> Result<(StatusCode, Json<ProjectResponse>), Problem> {
    if avatar.supplied()
        && !spaces
            .get(actor.access(space))
            .await?
            .effective_role()?
            .manages_settings()
    {
        return Err(ProjectFailure::SpaceAdminRequired.into());
    }
    let creation = input.into_creation(avatar.prepare().await?);
    let project = projects::create(store.as_ref(), actor.access(space), creation).await?;
    Ok((StatusCode::CREATED, Json(project.into())))
}

async fn list(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<Json<Vec<ProjectResponse>>, ProjectFailure> {
    let visible = store.list(actor.access(space)).await?;
    Ok(Json(
        visible.into_iter().map(ProjectResponse::from).collect(),
    ))
}

async fn get_project(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
) -> Result<Json<ProjectResponse>, ProjectFailure> {
    Ok(Json(store.get(path.access(&actor)).await?.into()))
}

async fn update(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Input(input): Input<Settings>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .update(path.access(&actor), input.into_change())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn patch_settings(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Input(changes): Input<Changes>,
) -> Result<StatusCode, Problem> {
    store
        .update(path.access(&actor), ProjectChange::Patch(changes.patch()?))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn archive(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .update(path.access(&actor), ProjectChange::Archive)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn restore(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .update(path.access(&actor), ProjectChange::Restore)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(
    Extension(store): Extension<SharedProjects>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Query(options): Query<DeleteOptions>,
) -> Result<StatusCode, ProjectFailure> {
    store.delete(path.access(&actor), options.mode()).await?;
    Ok(StatusCode::NO_CONTENT)
}
