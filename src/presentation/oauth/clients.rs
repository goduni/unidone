use super::{OAuth, error::Error, registration::Metadata};
use crate::{application::oauth::secret, infrastructure::postgres::oauth::RegisteredClient};
use axum::extract::rejection::JsonRejection;
use axum::{Json, extract::State, http::StatusCode};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(super) async fn register(
    State(oauth): State<OAuth>,
    input: RegistrationBody,
) -> Result<(StatusCode, Json<Value>), Error> {
    let Json(metadata) = input?;
    metadata.validate()?;
    let method = metadata
        .token_endpoint_auth_method
        .as_deref()
        .unwrap_or("client_secret_basic");
    let credential = match method {
        "none" => None,
        "client_secret_basic" | "client_secret_post" => Some(secret("cs_")?),
        _ => return Err(Error::Protocol("invalid_client_metadata")),
    };
    admit_registration(&oauth).await?;
    let registration = metadata.registration(method, credential.as_deref());
    let id = oauth.store.register(registration).await?;
    let reply = registration_reply(&metadata, id, method, credential);
    Ok((StatusCode::CREATED, Json(reply)))
}

pub(super) async fn lookup(oauth: &OAuth, id: &str) -> Result<RegisteredClient, Error> {
    if let Ok(uuid) = Uuid::parse_str(id) {
        return oauth
            .store
            .registered(uuid)
            .await?
            .ok_or(Error::Protocol("invalid_client"));
    }
    oauth.documents.fetch(id).await
}

async fn admit_registration(oauth: &OAuth) -> Result<(), Error> {
    let mut window = oauth.registrations.lock().await;
    if window.start.elapsed() >= Duration::from_mins(1) {
        window.start = Instant::now();
        window.count = 0;
    }
    if window.count >= 60 {
        return Err(Error::Busy);
    }
    window.count = window.count.saturating_add(1);
    drop(window);
    Ok(())
}

fn registration_reply(
    metadata: &Metadata,
    id: Uuid,
    method: &str,
    credential: Option<String>,
) -> Value {
    let mut reply = json!({"client_id":id,"client_name": metadata.client_name.as_deref().unwrap_or("MCP client"),"redirect_uris":metadata.redirect_uris,
        "token_endpoint_auth_method":method,"grant_types":["authorization_code","refresh_token"],"response_types":["code"]});
    if let (Some(fields), Some(password)) = (reply.as_object_mut(), credential) {
        let _ = fields.insert("client_secret".into(), json!(password));
        let _ = fields.insert("client_secret_expires_at".into(), json!(0));
    }
    reply
}

type RegistrationBody = Result<Json<Metadata>, JsonRejection>;
