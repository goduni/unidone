use super::{
    auth::Account,
    extract::{Path, unreadable_body},
    projects::ProjectPath,
    session::CurrentAccount,
};
use crate::{
    application::{
        auth::{Auth, AuthError},
        avatars::{AvatarOwner, SharedAvatars, Thumbnail},
    },
    presentation::problem::Problem,
};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, rejection::BytesRejection},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{MethodRouter, get, put},
};
use serde::Deserialize;
use uuid::Uuid;
#[derive(Deserialize)]
struct AvatarPath {
    owner: Uuid,
    version: Uuid,
}

type PhotoBody = (HeaderMap, Result<Bytes, BytesRejection>);
fn uploads() -> Router<Auth> {
    Router::new()
        .route("/api/auth/avatar", put(replace))
        .route(
            "/api/auth/bots/{id}/avatar",
            put(replace_bot).delete(clear_bot),
        )
        .route(
            "/api/spaces/{space}/projects/{project}/avatar",
            put(replace_project),
        )
        .route(
            "/api/spaces/{space}/avatar",
            put(replace_space).delete(clear_space),
        )
        .layer(DefaultBodyLimit::max(Thumbnail::LIMIT))
}
pub(crate) fn routes() -> Router<Auth> {
    uploads()
        .route("/api/avatars/{owner}/{version}", reader(AvatarOwner::User))
        .route(
            "/api/project-avatars/{owner}/{version}",
            reader(AvatarOwner::Project),
        )
        .route(
            "/api/space-avatars/{owner}/{version}",
            reader(AvatarOwner::Space),
        )
}
fn reader(kind: OwnerKind) -> MethodRouter<Auth> {
    get(read).layer(Extension(kind))
}

async fn replace(
    Extension(store): Extension<SharedAvatars>,
    CurrentAccount(user): CurrentAccount,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Account>, Problem> {
    let thumbnail = decode(&headers, body).await?;
    Ok(Json(store.replace(user.id, thumbnail).await?.into()))
}

async fn replace_bot(
    Extension(store): Extension<SharedAvatars>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
    (headers, body): PhotoBody,
) -> Result<StatusCode, Problem> {
    let thumbnail = decode(&headers, body).await?;
    store.change_bot(user.id, id, Some(thumbnail)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_bot(
    Extension(store): Extension<SharedAvatars>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    store.change_bot(user.id, id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn decode(
    headers: &HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Thumbnail, Problem> {
    if headers
        .get(header::CONTENT_TYPE)
        .and_then(|mime| mime.to_str().ok())
        != Some("image/png")
    {
        return Err(AuthError::InvalidAvatar.into());
    }
    let bytes = body.map_err(|error| unreadable_body(error.status(), Thumbnail::LIMIT))?;
    Ok(Thumbnail::prepare(move || Thumbnail::decode(&bytes)).await?)
}

async fn replace_project(
    Extension(store): Extension<SharedAvatars>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    (headers, body): PhotoBody,
) -> Result<StatusCode, Problem> {
    store
        .replace_project(path.access(&actor), decode(&headers, body).await?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn replace_space(
    Extension(store): Extension<SharedAvatars>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    (headers, body): PhotoBody,
) -> Result<StatusCode, Problem> {
    store
        .change_space(actor.access(space), Some(decode(&headers, body).await?))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn clear_space(
    Extension(store): Extension<SharedAvatars>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    store.change_space(actor.access(space), None).await?;
    Ok(StatusCode::NO_CONTENT)
}
type OwnerKind = fn(Uuid) -> AvatarOwner;
async fn read(
    Extension(store): Extension<SharedAvatars>,
    Extension(kind): Extension<OwnerKind>,
    CurrentAccount(user): CurrentAccount,
    Path(path): Path<AvatarPath>,
) -> Result<impl IntoResponse, Problem> {
    image_response(store.read(user.id, kind(path.owner), path.version).await?)
}
fn image_response(image: Option<Vec<u8>>) -> Result<impl IntoResponse, Problem> {
    let bytes = image.ok_or_else(|| {
        Problem::new(
            StatusCode::NOT_FOUND,
            "avatar_not_found",
            "Avatar unavailable.",
        )
    })?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        bytes,
    ))
}
