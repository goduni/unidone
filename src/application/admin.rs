use crate::application::auth::RegistrationMode;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::error::Error;
use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) const MAX_QUOTA_BYTES: i64 = 1_024 * 1_024 * 1_024 * 1_024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct StorageQuota {
    pub user_bytes: Option<i64>,
    pub unlimited: bool,
}

impl StorageQuota {
    pub(crate) const fn effective(self, server_default: Option<i64>) -> Option<i64> {
        if self.unlimited {
            None
        } else if let Some(custom) = self.user_bytes {
            Some(custom)
        } else {
            server_default
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RuntimeConfig {
    pub env_registration_mode: RegistrationMode,
    pub env_upload_limit_mib: i64,
    pub telegram_configured: bool,
    pub smtp_configured: bool,
    pub vapid_file_configured: bool,
    pub started_at: OffsetDateTime,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum PatchField<T> {
    #[default]
    Keep,
    Clear,
    Set(T),
}

#[expect(
    clippy::type_complexity,
    reason = "Serde deserialize_with requires Result<PatchField<T>, D::Error>"
)]
fn deserialize_patch<'de, D, T>(deserializer: D) -> Result<PatchField<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.map_or_else(|| PatchField::Clear, PatchField::Set))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BannerTone {
    Info,
    Warning,
}

impl BannerTone {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
        }
    }

    pub(crate) fn parse(raw: &str) -> Self {
        if raw == "warning" {
            Self::Warning
        } else {
            Self::Info
        }
    }
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct AnnouncementBanner {
    pub message: String,
    pub tone: BannerTone,
    pub link_url: Option<String>,
    pub link_label: Option<String>,
    pub version: i64,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BannerDraft {
    pub message: String,
    #[serde(default = "default_banner_tone")]
    pub tone: BannerTone,
    pub link_url: Option<String>,
    pub link_label: Option<String>,
}

const fn default_banner_tone() -> BannerTone {
    BannerTone::Info
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct UserStats {
    pub total: i64,
    pub active: i64,
    pub deactivated: i64,
    pub admins: i64,
    pub bots: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct WorkspaceStats {
    pub spaces: i64,
    pub projects: i64,
    pub archived_projects: i64,
    pub tasks: i64,
    pub completed_tasks: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct DailyActivityPoint {
    pub date: String,
    pub signups: i64,
    pub tasks_created: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ActivityStats {
    pub dau: i64,
    pub wau: i64,
    pub mau: i64,
    pub daily: Vec<DailyActivityPoint>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SystemHealth {
    pub database_bytes: i64,
    pub uptime_seconds: i64,
    pub push_devices: i64,
    pub telegram_channels: i64,
    pub email_channels: i64,
    pub smtp_configured: bool,
    pub channels_with_errors: i64,
    pub pending_deliveries: i64,
    pub failed_deliveries: i64,
    pub last_channel_error: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>")]
    pub telegram_last_sync_at: Option<OffsetDateTime>,
    pub active_api_tokens: i64,
    pub active_oauth_grants: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct StorageConsumer {
    pub user_id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub is_active: bool,
    pub is_bot: bool,
    pub file_count: i64,
    pub total_bytes: i64,
    pub effective_quota_bytes: Option<i64>,
}

#[derive(Debug, Serialize, JsonSchema)]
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
    pub stale_cleanup: i64,
    pub top_users: Vec<StorageConsumer>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON payload exposes independent runtime status flags"
)]
pub(crate) struct RuntimeStatus {
    pub effective_registration_mode: RegistrationMode,
    pub env_registration_mode: RegistrationMode,
    pub registration_mode_overridden: bool,
    pub upload_limit_mib: i64,
    pub env_upload_limit_mib: i64,
    pub upload_limit_overridden: bool,
    pub default_user_quota_bytes: Option<i64>,
    pub banner: Option<AnnouncementBanner>,
    pub telegram_configured: bool,
    pub smtp_configured: bool,
    pub web_push_ready: bool,
    pub version: &'static str,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct InstanceOverview {
    pub users: UserStats,
    pub workspace: WorkspaceStats,
    pub activity: ActivityStats,
    pub health: SystemHealth,
    pub storage: StorageStats,
    pub runtime: RuntimeStatus,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UserFilter {
    #[default]
    All,
    Active,
    Deactivated,
    Admins,
    Bots,
}

#[derive(Debug, Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct UserFilterCounts {
    #[sqlx(rename = "total")]
    pub all: i64,
    pub active: i64,
    pub deactivated: i64,
    pub admins: i64,
    pub bots: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON row mirrors independent user account flags"
)]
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
    #[schemars(with = "String")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>")]
    pub last_seen_at: Option<OffsetDateTime>,
    pub active_sessions: i64,
    pub api_tokens_count: i64,
    pub oauth_grants_count: i64,
    pub file_count: i64,
    pub storage_bytes: i64,
    pub storage_quota_bytes: Option<i64>,
    pub storage_quota_unlimited: bool,
    #[sqlx(default)]
    pub effective_quota_bytes: Option<i64>,
    pub spaces_count: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct AdminUsersPage {
    pub users: Vec<AdminUserRow>,
    pub counts: UserFilterCounts,
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum QuotaMode {
    Default,
    Unlimited,
    Custom,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserQuotaUpdate {
    pub mode: QuotaMode,
    pub bytes: Option<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserUpdate {
    #[serde(rename = "is_active")]
    pub active: Option<bool>,
    #[serde(rename = "is_admin")]
    pub admin: Option<bool>,
    pub quota: Option<UserQuotaUpdate>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateAdminUser {
    pub name: String,
    pub login: String,
    pub email: Option<String>,
    #[serde(default)]
    pub is_admin: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct CreatedAdminUser {
    pub user: AdminUserRow,
    pub reset: IssuedPasswordReset,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct IssuedPasswordReset {
    pub token: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct RevokedSessions {
    pub revoked_sessions: u64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct RevokedTokens {
    #[serde(rename = "revoked_api_tokens")]
    pub api_tokens: u64,
    #[serde(rename = "revoked_oauth_grants")]
    pub oauth_grants: u64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct CleanupSweepReport {
    pub processed: u64,
    pub remaining: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AdminSmtpTestInput {
    pub to: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct AdminSmtpTestResult {
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AdminSettingsUpdate {
    #[serde(default, deserialize_with = "deserialize_patch")]
    #[schemars(with = "Option<RegistrationMode>")]
    pub registration_mode: PatchField<RegistrationMode>,
    #[serde(default, deserialize_with = "deserialize_patch")]
    #[schemars(with = "Option<i64>")]
    pub upload_limit_mib: PatchField<i64>,
    #[serde(default, deserialize_with = "deserialize_patch")]
    #[schemars(with = "Option<i64>")]
    pub default_user_quota_bytes: PatchField<i64>,
    #[serde(default, deserialize_with = "deserialize_patch")]
    #[schemars(with = "Option<BannerDraft>")]
    pub banner: PatchField<BannerDraft>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct AdminSettingsStatus {
    pub effective_registration_mode: RegistrationMode,
    pub env_registration_mode: RegistrationMode,
    pub registration_mode_overridden: bool,
    pub upload_limit_mib: i64,
    pub env_upload_limit_mib: i64,
    pub upload_limit_overridden: bool,
    pub default_user_quota_bytes: Option<i64>,
    pub banner: Option<AnnouncementBanner>,
}

#[derive(Debug, Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct AuditLogEntry {
    pub id: Uuid,
    pub action: String,
    pub actor_id: Option<Uuid>,
    pub actor_name: Option<String>,
    pub actor_login: Option<String>,
    pub actor_avatar_url: Option<String>,
    pub target_user_id: Option<Uuid>,
    pub target_name: Option<String>,
    pub target_login: Option<String>,
    pub details: Value,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub(crate) struct AuditLogPage {
    pub entries: Vec<AuditLogEntry>,
}

#[derive(Debug, Error)]
pub(crate) enum AdminError {
    #[error("server administrator privileges are required")]
    Forbidden,
    #[error("user account was not found")]
    UserNotFound,
    #[error("an account with that login or email already exists")]
    UserConflict,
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
    #[error("SMTP email delivery is not configured on this server")]
    SmtpNotConfigured,
    #[error("provide at least one field to update")]
    EmptyUpdate,
    #[error("{0}")]
    InvalidInput(String),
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
