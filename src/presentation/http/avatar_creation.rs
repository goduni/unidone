// Ordinary JSON requests retain the shared metadata limit. The photo envelope grants
// extra room only to the encoded PNG, including when Content-Length is missing.
use super::extract::{BODY_LIMIT, Input, unreadable_body};
use crate::application::{
    auth::AuthError,
    avatars::{NewAvatar, SharedAvatars, Thumbnail},
};
use crate::presentation::problem::Problem;
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, FromRequest, Request},
    http::{StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, de::DeserializeOwned};

const PHOTO_TYPE: &str = "application/vnd.unidone.avatar+json";
const ENCODED_LIMIT: usize = Thumbnail::LIMIT.div_ceil(3) * 4;
const ENVELOPE_LIMIT: usize = BODY_LIMIT + ENCODED_LIMIT;

pub(super) struct Creation<T>(pub T, pub Photo);
struct EncodedPhoto {
    store: SharedAvatars,
    png: String,
}
pub(super) struct Photo(Option<EncodedPhoto>);
impl Photo {
    pub(super) const fn supplied(&self) -> bool {
        self.0.is_some()
    }
    pub(super) async fn prepare(self) -> Result<Option<NewAvatar>, Problem> {
        let Some(EncodedPhoto {
            store,
            png: encoded,
        }) = self.0
        else {
            return Ok(None);
        };
        Ok(Some(NewAvatar(
            store,
            Thumbnail::prepare(move || decode(&encoded)).await?,
        )))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    details: T,
    avatar_png: String,
}

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequest<S> for Creation<T> {
    type Rejection = Problem;
    async fn from_request(req: Request, state: &S) -> Result<Self, Problem> {
        if req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|mime| mime.to_str().ok())
            .and_then(|mime| mime.split(';').next())
            .is_some_and(|mime| mime.trim().eq_ignore_ascii_case(PHOTO_TYPE))
        {
            return photo_request(req).await;
        }
        let Input(details) = Input::from_request(req, state).await?;
        Ok(Self(details, Photo(None)))
    }
}

async fn photo_request<T: DeserializeOwned>(mut req: Request) -> Result<Creation<T>, Problem> {
    let store = req
        .extensions()
        .get::<SharedAvatars>()
        .cloned()
        .ok_or_else(unavailable)?;
    DefaultBodyLimit::max(ENVELOPE_LIMIT).apply(&mut req);
    let bytes = Bytes::from_request(req, &())
        .await
        .map_err(|error| unreadable_body(error.status(), ENVELOPE_LIMIT))?;
    let envelope: Envelope<T> = Envelope::parse(&bytes)?;
    Ok(Creation(
        envelope.details,
        Photo(Some(EncodedPhoto {
            store,
            png: envelope.avatar_png,
        })),
    ))
}

fn unavailable() -> Problem {
    Problem::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "avatars_unavailable",
        "Avatar storage is unavailable.",
    )
}
impl<T: DeserializeOwned> Envelope<T> {
    fn parse(bytes: &[u8]) -> Result<Self, Problem> {
        let envelope: Self = serde_json::from_slice(bytes).map_err(|_error| {
            Problem::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_request_body",
                "Supply the creation details and a PNG avatar.",
            )
        })?;
        if bytes.len().saturating_sub(envelope.avatar_png.len()) > BODY_LIMIT {
            return Err(unreadable_body(StatusCode::PAYLOAD_TOO_LARGE, BODY_LIMIT));
        }
        Ok(envelope)
    }
}

fn decode(encoded: &str) -> Result<Thumbnail, AuthError> {
    if encoded.len() > ENCODED_LIMIT {
        return Err(AuthError::InvalidAvatar);
    }
    let png = STANDARD
        .decode(encoded)
        .map_err(|_error| AuthError::InvalidAvatar)?;
    Thumbnail::decode(&png)
}
