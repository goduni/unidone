pub(super) mod extract;
use super::problem::Problem;
use axum::http::StatusCode;
mod admin;
mod calendar;
mod channels;
mod comments;
mod csrf;
pub(crate) mod events;
mod health;
mod notifications;
mod push;
pub(crate) mod rate_limit;
mod trace;
pub(crate) use admin::routes as admin_routes;
pub(crate) use calendar::routes as calendar_routes;
pub(crate) use channels::routes as channel_routes;
pub(crate) use comments::routes as comment_routes;
pub(crate) use events::routes as event_routes;
pub(crate) use health::routes as health_routes;
pub(crate) use notifications::routes as notification_routes;
pub(crate) use push::routes as push_routes;
mod attachments;
pub(crate) use attachments::routes as attachment_routes;
mod tasks;
pub(crate) use tasks::routes as task_routes;
mod auth;
mod avatar_creation;
mod avatars;
pub(crate) use avatars::routes as avatar_routes;
mod deletion;
mod projects;
pub(crate) mod session;
mod spaces;
pub(crate) use projects::routes as project_routes;

use crate::application::auth::Auth;
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    http::{HeaderValue, header},
    middleware,
    response::Response,
    routing::{delete, get, patch, post, put},
};
use rate_limit::AuthRateLimiter;
pub(crate) use spaces::routes as space_routes;

pub(crate) fn router(auth: Auth, routes: Router<Auth>, limiter: AuthRateLimiter) -> Router {
    let proxy_trust = limiter.proxy_trust();
    routes
        .merge(auth_routes(limiter.clone()))
        .fallback(async || route_not_found())
        .method_not_allowed_fallback(async || method_not_allowed())
        .layer(middleware::from_fn(session::attach_refreshed_cookie))
        .layer(middleware::from_fn_with_state(
            proxy_trust,
            csrf::verify_same_origin,
        ))
        .layer(Extension(limiter))
        .layer(DefaultBodyLimit::max(extract::BODY_LIMIT))
        .layer(middleware::map_response(no_store))
        .layer(middleware::from_fn(trace::request_id_and_log))
        .with_state(auth)
}

fn auth_routes(limiter: AuthRateLimiter) -> Router<Auth> {
    throttled_auth_routes(limiter)
        .route("/api/auth/registration", get(auth::registration_status))
        .route("/api/auth/session", get(auth::session).delete(auth::logout))
        .route(
            "/api/auth/sessions",
            get(auth::list_sessions).delete(auth::revoke_other_sessions),
        )
        .route("/api/auth/sessions/{id}", delete(auth::revoke_session))
        .route("/api/auth/profile", patch(auth::update_profile))
        .route(
            "/api/auth/tokens",
            get(auth::tokens).post(auth::issue_token),
        )
        .route("/api/auth/tokens/{id}", delete(auth::revoke_token))
        .merge(admin_auth_routes())
}

fn admin_auth_routes() -> Router<Auth> {
    Router::new()
        .route(
            "/api/auth/invites",
            get(auth::list_invites).post(auth::create_invite),
        )
        .route("/api/auth/invites/{id}", delete(auth::revoke_invite))
        .route(
            "/api/auth/bots",
            get(auth::list_bots).post(auth::create_bot),
        )
        .route(
            "/api/auth/bots/{id}",
            patch(auth::rename_bot).delete(auth::revoke_bot),
        )
        .route("/api/auth/bots/{id}/tokens", post(auth::issue_bot_token))
}

fn throttled_auth_routes(limiter: AuthRateLimiter) -> Router<Auth> {
    Router::new()
        .route("/api/auth/register", post(auth::register))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/password", put(auth::change_password))
        .merge(password_reset_routes())
        .route("/api/auth/invites/preview", post(auth::preview_invite))
        .route("/api/auth/invites/accept", post(auth::accept_invite))
        .route("/api/auth/bots/check-login", get(auth::check_bot_login))
        .layer(middleware::from_fn_with_state(
            limiter,
            rate_limit::middleware,
        ))
}

fn password_reset_routes() -> Router<Auth> {
    Router::new()
        .route(
            "/api/auth/password-reset/request",
            post(auth::request_password_reset),
        )
        .route(
            "/api/auth/password-reset/preview",
            post(auth::preview_password_reset),
        )
        .route(
            "/api/auth/password-reset/complete",
            post(auth::complete_password_reset),
        )
}

async fn no_store(mut response: Response) -> Response {
    if !response.headers().contains_key(header::CACHE_CONTROL) {
        let _ = response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

fn route_not_found() -> Problem {
    Problem::new(
        StatusCode::NOT_FOUND,
        "route_not_found",
        "Check the API path.",
    )
}

pub(super) fn method_not_allowed() -> Problem {
    Problem::new(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "Use one of the methods listed in the Allow header.",
    )
}
