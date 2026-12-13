use crate::application::auth::RegistrationMode;
use serde::{Deserialize, Serialize};
use std::error::Error;
use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RuntimeConfig {
    pub env_registration_mode: RegistrationMode,
    pub upload_limit_mib: i64,
    pub telegram_configured: bool,
    pub vapid_file_configured: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct UserStats {
    pub total: i64,
    pub active: i64,
    pub deactivated: i64,
    pub admins: i64,
    pub bots: i64,
}

#[derive(Debug, Serialize)]
pub(crate) struct WorkspaceStats {
    pub spaces: i64,
    pub projects: i64,
    pub archived_projects: i64,
    pub tasks: i64,
    pub completed_tasks: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub(crate) struct StorageConsumer {
    pub user_id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub is_active: bool,
    pub is_bot: bool,
    pub file_count: i64,
    pub total_bytes: i64,
}

#[derive(Debug, Serialize)]
pub(crate) struct StorageStats {
    pub total_files: i64,
    pub total_bytes: i64,
    pub task_attachment_files: i64,
    pub task_attachment_bytes: i64,
    pub comment_attachment_files: i64,
    pub comment_attachment_bytes: i64,
    pub avatar_files: i64,
    pub pending_uploads: i64,
    pub pending_upload_bytes: i64,
    pub pending_cleanup: i64,
    pub top_users: Vec<StorageConsumer>,
}

#[derive(Debug, Serialize)]
pub(crate) struct RuntimeStatus {
    pub effective_registration_mode: RegistrationMode,
    pub env_registration_mode: RegistrationMode,
    pub registration_mode_overridden: bool,
    pub upload_limit_mib: i64,
    pub telegram_configured: bool,
    pub web_push_ready: bool,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub(crate) struct InstanceOverview {
    pub users: UserStats,
    pub workspace: WorkspaceStats,
    pub storage: StorageStats,
    pub runtime: RuntimeStatus,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UserFilter {
    #[default]
    All,
    Active,
    Deactivated,
    Admins,
    Bots,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub(crate) struct UserFilterCounts {
    #[sqlx(rename = "total")]
    pub all: i64,
    pub active: i64,
    pub deactivated: i64,
    pub admins: i64,
    pub bots: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub(crate) struct AdminUserRow {
    pub id: Uuid,
    pub name: String,
    pub login: String,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub is_active: bool,
    pub is_admin: bool,
    pub is_bot: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_seen_at: Option<OffsetDateTime>,
    pub active_sessions: i64,
    pub file_count: i64,
    pub storage_bytes: i64,
    pub spaces_count: i64,
}

#[derive(Debug, Serialize)]
pub(crate) struct AdminUsersPage {
    pub users: Vec<AdminUserRow>,
    pub counts: UserFilterCounts,
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserUpdate {
    #[serde(rename = "is_active")]
    pub active: Option<bool>,
    #[serde(rename = "is_admin")]
    pub admin: Option<bool>,
}

#[derive(Debug, Serialize)]
pub(crate) struct IssuedPasswordReset {
    pub token: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub(crate) struct RevokedSessions {
    pub revoked_sessions: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistrationPolicyUpdate {
    pub registration_mode: Option<RegistrationMode>,
}

#[derive(Debug, Serialize)]
pub(crate) struct RegistrationPolicyStatus {
    pub effective_registration_mode: RegistrationMode,
    pub env_registration_mode: RegistrationMode,
    pub registration_mode_overridden: bool,
}

#[derive(Debug, Error)]
pub(crate) enum AdminError {
    #[error("server administrator privileges are required")]
    Forbidden,
    #[error("user account was not found")]
    UserNotFound,
    #[error("you cannot deactivate your own administrator account")]
    CannotDeactivateSelf,
    #[error("you cannot remove your own server administrator role")]
    CannotDemoteSelf,
    #[error("the server must keep at least one active administrator")]
    LastAdminRequired,
    #[error("service accounts cannot be granted server administrator privileges")]
    BotCannotBeAdmin,
    #[error("password reset is only available for active human accounts")]
    ResetUnavailable,
    #[error("provide at least one field to update")]
    EmptyUpdate,
    #[error("administrator operation failed")]
    Internal {
        operation: &'static str,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl AdminError {
    pub(crate) fn internal<E: Error + Send + Sync + 'static>(
        operation: &'static str,
    ) -> impl Fn(E) -> Self {
        move |source| Self::Internal {
            operation,
            source: Box::new(source),
        }
    }
}
