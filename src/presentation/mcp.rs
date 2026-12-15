use super::problem::Problem;
mod input;
mod output;
mod permissions;
mod tools;
use super::oauth::OAuth;
use crate::application::TrackerStores;
use crate::application::auth::AuthError;
use crate::infrastructure::postgres::admin::PgAdmin;
use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse as _, Response},
    routing::any,
};

const MCP_BODY_LIMIT: usize = 1024 * 1024;
use rmcp::transport::{
    StreamableHttpServerConfig, StreamableHttpService,
    streamable_http_server::session::never::NeverSessionManager,
};
use std::sync::Arc;
use tools::Tracker;

#[derive(Clone)]
struct Endpoint {
    oauth: OAuth,
    stores: TrackerStores,
    admin: Arc<PgAdmin>,
    config: StreamableHttpServerConfig,
}

pub(crate) fn routes(
    oauth: OAuth,
    stores: TrackerStores,
    admin: Arc<PgAdmin>,
    public_host: Option<String>,
) -> Router {
    let mut config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .enforce_origin_validation();
    if let Some(host) = public_host {
        config = config
            .with_allowed_origins([format!("https://{host}")])
            .with_allowed_hosts([host]);
    }
    Router::new()
        .route("/mcp", any(handle))
        .layer(DefaultBodyLimit::max(MCP_BODY_LIMIT))
        .layer(middleware::map_response(no_store))
        .with_state(Endpoint {
            oauth,
            stores,
            admin,
            config,
        })
}

async fn no_store(mut response: Response) -> Response {
    let _ = response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn handle(State(endpoint): State<Endpoint>, request: Request) -> Response {
    let Some(token) = bearer(&request) else {
        return missing_token(endpoint.oauth.challenge());
    };
    let actor = match endpoint.oauth.actor(token).await {
        Ok(user) => user,
        Err(AuthError::Unauthorized) => {
            return invalid_token(endpoint.oauth.invalid_token_challenge());
        }
        Err(error) => return error.into_response(),
    };
    let auth = endpoint.oauth.auth();
    let tracker = Tracker::new(endpoint.stores, auth, endpoint.admin, actor);
    let service = StreamableHttpService::new(
        move || Ok(tracker.clone()),
        Arc::new(NeverSessionManager::default()),
        endpoint.config,
    );
    service.handle(request).await.into_response()
}

fn unauthorized(challenge: String, code: &'static str, message: &'static str) -> Response {
    (
        [(header::WWW_AUTHENTICATE, challenge)],
        Problem::new(StatusCode::UNAUTHORIZED, code, message),
    )
        .into_response()
}

fn bearer(request: &Request) -> Option<&str> {
    request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("Bearer"))
        .map(|(_, token)| token)
}

fn missing_token(challenge: String) -> Response {
    unauthorized(
        challenge,
        "authentication_required",
        "Supply a bearer API token or authorize this MCP client.",
    )
}
fn invalid_token(challenge: String) -> Response {
    unauthorized(
        challenge,
        "invalid_token",
        "The bearer token is unavailable. Authenticate again.",
    )
}
