mod authorize;
mod clients;
mod documents;
mod error;
mod registration;
mod token;
mod view;

use super::http::{
    extract::BODY_LIMIT,
    method_not_allowed,
    rate_limit::{self, AuthRateLimiter},
};
use crate::{
    application::{
        auth::{Auth, AuthError},
        oauth::{MANAGE, McpAccess, McpActor, SCOPE},
    },
    infrastructure::postgres::oauth::PgOAuth,
};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderValue, header},
    middleware,
    response::Response,
    routing::{delete, get, post},
};
use documents::Documents;
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};
use tokio::sync::Mutex;
use url::Url;

struct RegistrationWindow {
    start: Instant,
    count: u32,
}

#[derive(Clone)]
pub(crate) struct OAuth {
    auth: Auth,
    store: PgOAuth,
    resource: String,
    issuer: String,
    documents: Arc<Documents>,
    registrations: Arc<Mutex<RegistrationWindow>>,
}

impl OAuth {
    pub(crate) fn new(
        auth: Auth,
        store: PgOAuth,
        host: Option<&str>,
    ) -> Result<Self, &'static str> {
        let origin = host.map_or_else(
            || String::from("http://localhost:3000"),
            |hostname| format!("https://{hostname}"),
        );
        let url = Url::parse(&origin).map_err(|_invalid| "invalid MCP_PUBLIC_HOST")?;
        if url.origin().ascii_serialization() != origin || url.host().is_none() {
            return Err("MCP_PUBLIC_HOST must be a canonical hostname with an optional port");
        }
        Ok(Self {
            auth,
            store,
            resource: format!("{origin}/mcp"),
            issuer: origin,
            documents: Arc::new(Documents::new()),
            registrations: Arc::new(Mutex::new(RegistrationWindow {
                start: Instant::now(),
                count: 0,
            })),
        })
    }

    pub(crate) fn challenge(&self) -> String {
        format!(
            "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\", scope=\"{SCOPE} {MANAGE}\"",
            self.issuer
        )
    }

    pub(crate) fn invalid_token_challenge(&self) -> String {
        format!("{}, error=\"invalid_token\"", self.challenge())
    }

    pub(crate) fn auth(&self) -> Auth {
        self.auth.clone()
    }

    pub(crate) async fn actor(&self, token: &str) -> Result<McpActor, AuthError> {
        if token.starts_with("oa_") {
            self.store.actor(token, &self.resource).await
        } else {
            self.auth.token_actor(token).await.map(|actor| McpActor {
                user: actor.user,
                access: McpAccess::for_management(actor.role),
            })
        }
    }

    pub(crate) fn routes(self, limiter: AuthRateLimiter) -> Router {
        let connections = Router::new()
            .route("/api/auth/connections", get(authorize::connections))
            .route("/api/auth/connections/{id}", delete(authorize::disconnect))
            .method_not_allowed_fallback(async || method_not_allowed());
        connections
            .merge(throttled_oauth(limiter.clone()))
            .route("/.well-known/oauth-protected-resource/mcp", get(resource))
            .route("/.well-known/oauth-protected-resource", get(resource))
            .route("/.well-known/oauth-authorization-server", get(metadata))
            .route("/oauth/revoke", post(token::revoke))
            .layer(Extension(limiter))
            .layer(DefaultBodyLimit::max(BODY_LIMIT))
            .layer(middleware::map_response(secure_response))
            .with_state(self)
    }
}

fn throttled_oauth(limiter: AuthRateLimiter) -> Router<OAuth> {
    Router::new()
        .route(
            "/oauth/authorize",
            get(authorize::page).post(authorize::decide),
        )
        .route("/oauth/register", post(clients::register))
        .route("/oauth/token", post(token::exchange))
        .layer(middleware::from_fn_with_state(
            limiter,
            rate_limit::middleware,
        ))
}

async fn resource(State(oauth): State<OAuth>) -> Json<Value> {
    Json(
        json!({"resource":oauth.resource,"resource_name":"Unidone MCP","authorization_servers":[oauth.issuer],
        "scopes_supported":[SCOPE,MANAGE],"bearer_methods_supported":["header"]}),
    )
}

async fn metadata(State(oauth): State<OAuth>) -> Json<Value> {
    let root = oauth.issuer;
    Json(
        json!({"issuer":root,"authorization_endpoint":format!("{root}/oauth/authorize"),
        "token_endpoint":format!("{root}/oauth/token"),"registration_endpoint":format!("{root}/oauth/register"),
        "revocation_endpoint":format!("{root}/oauth/revoke"),"response_types_supported":["code"],
        "grant_types_supported":["authorization_code","refresh_token"],"code_challenge_methods_supported":["S256"],
        "scopes_supported":[SCOPE,MANAGE,"offline_access"],"token_endpoint_auth_methods_supported":["none","client_secret_basic","client_secret_post"],
        "revocation_endpoint_auth_methods_supported":["none","client_secret_basic","client_secret_post"],
        "client_id_metadata_document_supported":true,"authorization_response_iss_parameter_supported":true}),
    )
}

async fn secure_response(mut response: Response) -> Response {
    let headers = response.headers_mut();
    let _ = headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let _ = headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    let _ = headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'"),
    );
    let _ = headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}
