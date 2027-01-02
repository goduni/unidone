use super::{
    extract::{Input, Path, Query},
    rate_limit,
    session::CurrentAccount,
};
use crate::{
    application::{
        admin::{
            AdminSettingsStatus, AdminSettingsUpdate, AdminSmtpTestInput, AdminSmtpTestResult,
            AdminUserRow, AdminUsersPage, AnnouncementBanner, AuditLogPage, CleanupSweepReport,
            CreateAdminUser, CreatedAdminUser, InstanceOverview, IssuedPasswordReset,
            RevokedSessions, RevokedTokens, UserFilter, UserUpdate,
        },
        auth::Auth,
    },
    infrastructure::postgres::admin::PgAdmin,
    presentation::problem::Problem,
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    middleware,
    routing::{get, patch, post},
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
struct UsersQuery {
    #[serde(rename = "q")]
    search: Option<String>,
    #[serde(default)]
    filter: UserFilter,
}

#[derive(Deserialize)]
struct AuditQuery {
    #[serde(default = "default_audit_limit")]
    limit: i64,
}

const fn default_audit_limit() -> i64 {
    60
}

pub(crate) fn routes(admin: Arc<PgAdmin>) -> Router<Auth> {
    Router::new()
        .route("/api/announcement", get(announcement))
        .route("/api/admin/overview", get(overview))
        .route("/api/admin/settings", patch(update_settings))
        .route("/api/admin/storage/cleanup", post(trigger_storage_cleanup))
        .route("/api/admin/audit", get(list_audit))
        .merge(admin_user_routes())
        .merge(admin_smtp_routes())
        .layer(Extension(admin))
}

fn admin_user_routes() -> Router<Auth> {
    Router::new()
        .route("/api/admin/users", get(list_users).post(create_user))
        .route("/api/admin/users/{id}", patch(update_user))
        .route(
            "/api/admin/users/{id}/revoke-sessions",
            post(revoke_sessions),
        )
        .route("/api/admin/users/{id}/revoke-tokens", post(revoke_tokens))
        .route(
            "/api/admin/users/{id}/password-reset",
            post(issue_password_reset),
        )
}

fn admin_smtp_routes() -> Router<Auth> {
    Router::new().route(
        "/api/admin/smtp/test",
        post(test_smtp).route_layer(middleware::from_fn_with_state(
            ("admin_smtp_test", 10_usize),
            rate_limit::route_middleware,
        )),
    )
}

async fn announcement(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(_account): CurrentAccount,
) -> Result<Json<Option<AnnouncementBanner>>, Problem> {
    Ok(Json(admin.active_announcement().await?))
}

async fn overview(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
) -> Result<Json<InstanceOverview>, Problem> {
    Ok(Json(admin.overview(account.id).await?))
}

async fn list_users(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Query(query): Query<UsersQuery>,
) -> Result<Json<AdminUsersPage>, Problem> {
    let page = admin
        .list_users(account.id, query.search.as_deref(), query.filter)
        .await?;
    Ok(Json(page))
}

async fn create_user(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Input(draft): Input<CreateAdminUser>,
) -> Result<(StatusCode, Json<CreatedAdminUser>), Problem> {
    let created = admin.create_user(account.id, draft).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_user(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Path(target): Path<Uuid>,
    Input(patch_body): Input<UserUpdate>,
) -> Result<Json<AdminUserRow>, Problem> {
    Ok(Json(
        admin.update_user(account.id, target, patch_body).await?,
    ))
}

async fn revoke_sessions(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Path(target): Path<Uuid>,
) -> Result<Json<RevokedSessions>, Problem> {
    Ok(Json(admin.revoke_sessions(account.id, target).await?))
}

async fn revoke_tokens(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Path(target): Path<Uuid>,
) -> Result<Json<RevokedTokens>, Problem> {
    Ok(Json(admin.revoke_tokens(account.id, target).await?))
}

async fn issue_password_reset(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Path(target): Path<Uuid>,
) -> Result<Json<IssuedPasswordReset>, Problem> {
    Ok(Json(admin.issue_password_reset(account.id, target).await?))
}

async fn update_settings(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Input(update): Input<AdminSettingsUpdate>,
) -> Result<Json<AdminSettingsStatus>, Problem> {
    Ok(Json(admin.update_settings(account.id, update).await?))
}

async fn trigger_storage_cleanup(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
) -> Result<Json<CleanupSweepReport>, Problem> {
    Ok(Json(admin.trigger_storage_cleanup(account.id).await?))
}

async fn test_smtp(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Input(input): Input<AdminSmtpTestInput>,
) -> Result<Json<AdminSmtpTestResult>, Problem> {
    Ok(Json(
        admin
            .send_test_email(account.id, &input.to, account.locale)
            .await?,
    ))
}

async fn list_audit(
    Extension(admin): Extension<Arc<PgAdmin>>,
    CurrentAccount(account): CurrentAccount,
    Query(query): Query<AuditQuery>,
) -> Result<Json<AuditLogPage>, Problem> {
    Ok(Json(admin.list_audit_log(account.id, query.limit).await?))
}
