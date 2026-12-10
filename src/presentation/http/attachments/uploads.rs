use super::{Attachment, CurrentAccount, Item, Location, ProjectFailure, SharedAttachments};
use crate::application::attachments::UploadPurpose;
use crate::application::attachments::{UploadDetails, UploadTicket};
use crate::presentation::http::extract::{Input, Path};
use axum::{Extension, Json, http::StatusCode};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    #[serde(default)]
    purpose: UploadPurpose,
    file_name: String,
    content_type: Option<String>,
    size_bytes: u64,
}

pub(super) async fn begin(
    Extension(store): Extension<SharedAttachments>,
    actor: CurrentAccount,
    Path(path): Path<Location>,
    Input(request): Input<Request>,
) -> Result<(StatusCode, Json<UploadTicket>), ProjectFailure> {
    let details = UploadDetails {
        purpose: request.purpose,
        file_name: request.file_name,
        content_type: request
            .content_type
            .unwrap_or_else(|| String::from("application/octet-stream")),
        size_bytes: request.size_bytes,
    };
    let ticket = store.begin(path.scope(&actor), details).await?;
    Ok((StatusCode::CREATED, Json(ticket)))
}

pub(super) async fn complete(
    Extension(store): Extension<SharedAttachments>,
    actor: CurrentAccount,
    Path(path): Path<Item>,
) -> Result<Json<Attachment>, ProjectFailure> {
    let file = store.complete(path.scope(&actor), path.attachment).await?;
    Ok(Json(file))
}
