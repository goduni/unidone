use super::{USER_COUNTS_SQL, settings};
use crate::application::admin::{
    ActivityStats, AdminError, DailyActivityPoint, InstanceOverview, RuntimeConfig, RuntimeStatus,
    StorageConsumer, StorageQuota, StorageStats, SystemHealth, UserStats, WorkspaceStats,
};
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(FromRow)]
struct UserTotals {
    total: i64,
    active: i64,
    deactivated: i64,
    admins: i64,
    bots: i64,
}

#[derive(FromRow)]
struct WorkspaceTotals {
    spaces: i64,
    projects: i64,
    archived_projects: i64,
    tasks: i64,
    completed_tasks: i64,
}

#[derive(FromRow)]
struct ActiveWindows {
    dau: i64,
    wau: i64,
    mau: i64,
}

#[derive(FromRow)]
struct HealthTotals {
    database_bytes: i64,
    push_devices: i64,
    telegram_channels: i64,
    email_channels: i64,
    channels_with_errors: i64,
    pending_deliveries: i64,
    failed_deliveries: i64,
    last_channel_error: Option<String>,
    telegram_last_sync_at: Option<OffsetDateTime>,
    active_api_tokens: i64,
    active_oauth_grants: i64,
}

#[derive(FromRow)]
struct StorageTotals {
    task_attachment_files: i64,
    task_attachment_bytes: i64,
    comment_attachment_files: i64,
    comment_attachment_bytes: i64,
    avatar_files: i64,
    pending_uploads: i64,
    pending_upload_bytes: i64,
    pending_cleanup: i64,
    stale_cleanup: i64,
}

const WORKSPACE_STATS_SQL: &str = "SELECT
    (SELECT count(*)::bigint FROM spaces) AS spaces,
    (SELECT count(*)::bigint FROM projects WHERE archived_at IS NULL) AS projects,
    (SELECT count(*)::bigint FROM projects WHERE archived_at IS NOT NULL) AS archived_projects,
    (SELECT count(*)::bigint FROM tasks) AS tasks,
    (SELECT count(*)::bigint FROM tasks t JOIN board_columns c ON c.id = t.column_id WHERE c.is_complete) AS completed_tasks";

const ACTIVE_WINDOWS_SQL: &str = "SELECT
    count(*) FILTER (WHERE is_active AND NOT is_bot AND last_seen_at >= now() - interval '1 day')::bigint AS dau,
    count(*) FILTER (WHERE is_active AND NOT is_bot AND last_seen_at >= now() - interval '7 days')::bigint AS wau,
    count(*) FILTER (WHERE is_active AND NOT is_bot AND last_seen_at >= now() - interval '30 days')::bigint AS mau
FROM users";

const DAILY_ACTIVITY_SQL: &str = "WITH days AS (
    SELECT generate_series(
        (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date - 13,
        (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date,
        interval '1 day'
    )::date AS day
)
SELECT
    to_char(days.day, 'YYYY-MM-DD') AS date,
    (SELECT count(*)::bigint FROM users u
     WHERE NOT u.is_bot AND (u.created_at AT TIME ZONE 'UTC')::date = days.day) AS signups,
    (SELECT count(*)::bigint FROM tasks t
     WHERE (t.created_at AT TIME ZONE 'UTC')::date = days.day) AS tasks_created
FROM days
ORDER BY days.day ASC";

const SYSTEM_HEALTH_SQL: &str = "SELECT
    pg_database_size(current_database())::bigint AS database_bytes,
    (SELECT count(*)::bigint FROM push_devices WHERE retired_at IS NULL) AS push_devices,
    (SELECT count(*)::bigint FROM notification_channels WHERE kind = 'telegram' AND enabled) AS telegram_channels,
    (SELECT count(*)::bigint FROM notification_channels WHERE kind = 'email' AND enabled) AS email_channels,
    (SELECT count(*)::bigint FROM notification_channels WHERE enabled AND last_error IS NOT NULL) AS channels_with_errors,
    (SELECT count(*)::bigint FROM channel_deliveries) AS pending_deliveries,
    (SELECT count(*)::bigint FROM channel_deliveries WHERE attempts > 0) AS failed_deliveries,
    (SELECT last_error FROM notification_channels
     WHERE enabled AND last_error IS NOT NULL
     ORDER BY updated_at DESC LIMIT 1) AS last_channel_error,
    (SELECT updated_at FROM telegram_bot_state WHERE singleton) AS telegram_last_sync_at,
    (SELECT count(*)::bigint FROM api_tokens) AS active_api_tokens,
    (SELECT count(*)::bigint FROM oauth_grants g
     WHERE g.access_hash IS NOT NULL
       AND g.expires_at > statement_timestamp()
       AND (g.access_expires_at > statement_timestamp()
            OR EXISTS (SELECT 1 FROM oauth_grant_secrets s WHERE s.grant_id = g.id AND NOT s.spent))
    ) AS active_oauth_grants";

const STORAGE_STATS_SQL: &str = "SELECT
    (SELECT count(*)::bigint FROM task_attachments WHERE comment_id IS NULL) AS task_attachment_files,
    (SELECT COALESCE(SUM(size_bytes), 0)::bigint FROM task_attachments WHERE comment_id IS NULL) AS task_attachment_bytes,
    (SELECT count(*)::bigint FROM task_attachments WHERE comment_id IS NOT NULL) AS comment_attachment_files,
    (SELECT COALESCE(SUM(size_bytes), 0)::bigint FROM task_attachments WHERE comment_id IS NOT NULL) AS comment_attachment_bytes,
    (
        (SELECT count(*)::bigint FROM users WHERE avatar_url LIKE '/api/avatars/%') +
        (SELECT count(*)::bigint FROM spaces WHERE avatar_url LIKE '/api/space-avatars/%') +
        (SELECT count(*)::bigint FROM projects WHERE avatar_url LIKE '/api/project-avatars/%')
    ) AS avatar_files,
    (
        (SELECT count(*)::bigint FROM attachment_uploads) +
        (SELECT count(*)::bigint FROM attachment_cleanup WHERE avatar_pending)
    ) AS pending_uploads,
    (SELECT COALESCE(SUM(size_bytes), 0)::bigint FROM attachment_uploads) AS pending_upload_bytes,
    (SELECT count(*)::bigint FROM attachment_cleanup c
     WHERE NOT c.avatar_pending
       AND NOT EXISTS (SELECT 1 FROM attachment_uploads u WHERE u.storage_key = c.storage_key)
    ) AS pending_cleanup,
    (SELECT count(*)::bigint FROM attachment_cleanup c
     WHERE NOT c.avatar_pending
       AND c.due_at <= now() - interval '10 minutes'
       AND NOT EXISTS (SELECT 1 FROM attachment_uploads u WHERE u.storage_key = c.storage_key)
    ) AS stale_cleanup";

const TOP_CONSUMERS_SQL: &str = "SELECT
    u.id AS user_id,
    u.name,
    u.login,
    u.avatar_url,
    u.is_active,
    u.is_bot,
    (count(a.id) + CASE WHEN u.avatar_url LIKE '/api/avatars/%' THEN 1 ELSE 0 END)::bigint AS file_count,
    COALESCE(SUM(a.size_bytes), 0)::bigint AS total_bytes,
    u.storage_quota_bytes,
    u.storage_quota_unlimited
FROM users u
LEFT JOIN task_attachments a ON a.uploaded_by = u.id
GROUP BY u.id
HAVING count(a.id) > 0 OR u.avatar_url LIKE '/api/avatars/%'
ORDER BY total_bytes DESC, file_count DESC, u.created_at ASC
LIMIT 8";

#[derive(FromRow)]
struct ConsumerRow {
    user_id: Uuid,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_active: bool,
    is_bot: bool,
    file_count: i64,
    total_bytes: i64,
    storage_quota_bytes: Option<i64>,
    storage_quota_unlimited: bool,
}

impl ConsumerRow {
    fn into_consumer(self, default_quota: Option<i64>) -> StorageConsumer {
        let quota = StorageQuota {
            user_bytes: self.storage_quota_bytes,
            unlimited: self.storage_quota_unlimited,
        };
        StorageConsumer {
            user_id: self.user_id,
            name: self.name,
            login: self.login,
            avatar_url: self.avatar_url,
            is_active: self.is_active,
            is_bot: self.is_bot,
            file_count: self.file_count,
            total_bytes: self.total_bytes,
            effective_quota_bytes: quota.effective(default_quota),
        }
    }
}

pub(super) async fn load(
    pool: &PgPool,
    runtime: RuntimeConfig,
) -> Result<InstanceOverview, AdminError> {
    let users = load_users(pool).await?;
    let workspace = load_workspace(pool).await?;
    let activity = load_activity(pool).await?;
    let health = load_health(pool, runtime).await?;
    let status = load_runtime(pool, runtime).await?;
    let storage = load_storage(pool, status.default_user_quota_bytes).await?;
    Ok(InstanceOverview {
        users,
        workspace,
        activity,
        health,
        storage,
        runtime: status,
    })
}

async fn load_users(pool: &PgPool) -> Result<UserStats, AdminError> {
    let totals: UserTotals = sqlx::query_as(USER_COUNTS_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin user stats"))?;
    Ok(UserStats {
        total: totals.total,
        active: totals.active,
        deactivated: totals.deactivated,
        admins: totals.admins,
        bots: totals.bots,
    })
}

async fn load_workspace(pool: &PgPool) -> Result<WorkspaceStats, AdminError> {
    let totals: WorkspaceTotals = sqlx::query_as(WORKSPACE_STATS_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin workspace stats"))?;
    Ok(WorkspaceStats {
        spaces: totals.spaces,
        projects: totals.projects,
        archived_projects: totals.archived_projects,
        tasks: totals.tasks,
        completed_tasks: totals.completed_tasks,
    })
}

async fn load_activity(pool: &PgPool) -> Result<ActivityStats, AdminError> {
    let windows: ActiveWindows = sqlx::query_as(ACTIVE_WINDOWS_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin active user windows"))?;
    let daily: Vec<DailyActivityPoint> =
        sqlx::query_as(DAILY_ACTIVITY_SQL)
            .fetch_all(pool)
            .await
            .map_err(AdminError::internal("load admin daily activity"))?;
    Ok(ActivityStats {
        dau: windows.dau,
        wau: windows.wau,
        mau: windows.mau,
        daily,
    })
}

async fn load_health(pool: &PgPool, runtime: RuntimeConfig) -> Result<SystemHealth, AdminError> {
    let totals: HealthTotals = sqlx::query_as(SYSTEM_HEALTH_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin system health"))?;
    let uptime_seconds = OffsetDateTime::now_utc()
        .unix_timestamp()
        .saturating_sub(runtime.started_at.unix_timestamp())
        .max(0);
    Ok(build_system_health(totals, uptime_seconds, runtime))
}

fn build_system_health(
    totals: HealthTotals,
    uptime_seconds: i64,
    runtime: RuntimeConfig,
) -> SystemHealth {
    SystemHealth {
        database_bytes: totals.database_bytes,
        uptime_seconds,
        push_devices: totals.push_devices,
        telegram_channels: totals.telegram_channels,
        email_channels: totals.email_channels,
        smtp_configured: runtime.smtp_configured,
        channels_with_errors: totals.channels_with_errors,
        pending_deliveries: totals.pending_deliveries,
        failed_deliveries: totals.failed_deliveries,
        last_channel_error: totals.last_channel_error,
        telegram_last_sync_at: totals.telegram_last_sync_at,
        active_api_tokens: totals.active_api_tokens,
        active_oauth_grants: totals.active_oauth_grants,
    }
}

async fn load_storage(
    pool: &PgPool,
    default_quota: Option<i64>,
) -> Result<StorageStats, AdminError> {
    let totals: StorageTotals = sqlx::query_as(STORAGE_STATS_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin storage stats"))?;
    let rows: Vec<ConsumerRow> = sqlx::query_as(TOP_CONSUMERS_SQL)
        .fetch_all(pool)
        .await
        .map_err(AdminError::internal("load top storage consumers"))?;
    let top_users = rows
        .into_iter()
        .map(|row| row.into_consumer(default_quota))
        .collect();
    Ok(build_storage_stats(&totals, top_users))
}

const fn build_storage_stats(
    totals: &StorageTotals,
    top_users: Vec<StorageConsumer>,
) -> StorageStats {
    let attachments = totals
        .task_attachment_files
        .saturating_add(totals.comment_attachment_files);
    StorageStats {
        total_files: attachments.saturating_add(totals.avatar_files),
        total_bytes: totals
            .task_attachment_bytes
            .saturating_add(totals.comment_attachment_bytes),
        task_attachment_files: totals.task_attachment_files,
        task_attachment_bytes: totals.task_attachment_bytes,
        comment_attachment_files: totals.comment_attachment_files,
        comment_attachment_bytes: totals.comment_attachment_bytes,
        avatar_files: totals.avatar_files,
        pending_uploads: totals.pending_uploads,
        pending_upload_bytes: totals.pending_upload_bytes,
        pending_cleanup: totals.pending_cleanup,
        stale_cleanup: totals.stale_cleanup,
        top_users,
    }
}

#[derive(Clone, Copy)]
struct WebPushReady(bool);

async fn load_runtime(pool: &PgPool, runtime: RuntimeConfig) -> Result<RuntimeStatus, AdminError> {
    let row = settings::load_row(pool).await?;
    let has_db_vapid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM web_push_vapid_keys)")
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("check web push vapid key"))?;
    let ready = WebPushReady(has_db_vapid || runtime.vapid_file_configured);
    Ok(assemble_runtime_status(row, runtime, ready))
}

fn assemble_runtime_status(
    row: Option<settings::SettingsRow>,
    runtime: RuntimeConfig,
    web_push: WebPushReady,
) -> RuntimeStatus {
    use settings::SettingsRow;
    let mode = row.as_ref().and_then(SettingsRow::registration_override);
    let upload = row.as_ref().and_then(SettingsRow::upload_limit_mib);
    let quota = row.as_ref().and_then(SettingsRow::default_user_quota_bytes);
    RuntimeStatus {
        effective_registration_mode: mode.unwrap_or(runtime.env_registration_mode),
        env_registration_mode: runtime.env_registration_mode,
        registration_mode_overridden: mode.is_some(),
        upload_limit_mib: upload.unwrap_or(runtime.env_upload_limit_mib),
        env_upload_limit_mib: runtime.env_upload_limit_mib,
        upload_limit_overridden: upload.is_some(),
        default_user_quota_bytes: quota,
        banner: row.and_then(SettingsRow::into_banner),
        telegram_configured: runtime.telegram_configured,
        smtp_configured: runtime.smtp_configured,
        web_push_ready: web_push.0,
        version: env!("CARGO_PKG_VERSION"),
    }
}
