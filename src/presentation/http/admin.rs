use super::{
    extract::{Input, Path},
    session::CurrentAccount,
};
use crate::{
    application::{
        admin::{
            AdminUserRow, AdminUsersPage, InstanceOverview, IssuedPasswordReset,
            RegistrationPolicyStatus, RegistrationPolicyUpdate, RevokedSessions, UserFilter,
            UserUpdate,
        },
        auth::Auth,
    },
    infrastructure::postgres::admin::PgAdmin,
    presentation::problem::Problem,
};
use axum::{
    Extension, Json, Router,
    extract::Query,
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

pub(crate) fn routes(admin: Arc<PgAdmin>) -> Router<Auth> {
    Router::new()
        .route("/api/admin/overview", get(overview))
        .route("/api/admin/users", get(list_users))
        .route("/api/admin/users/{id}", patch(update_user))
        .route(
            "/api/admin/users/{id}/revoke-sessions",
            post(revoke_sessions),
        )
        .route(
            "/api/admin/users/{id}/password-reset",
            post(issue_password_reset),
        )
        .route("/api/admin/settings", patch(update_settings))
        .layer(Extension(admin))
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
    Input(update): Input<RegistrationPolicyUpdate>,
) -> Result<Json<RegistrationPolicyStatus>, Problem> {
    Ok(Json(
        admin
            .update_registration_mode(account.id, update.registration_mode)
            .await?,
    ))
}
