use crate::application::{
    admin::{
        AdminError, InstanceOverview, RuntimeConfig, RuntimeStatus, StorageConsumer, StorageStats,
        UserStats, WorkspaceStats,
    },
    auth::RegistrationMode,
};
use sqlx::{FromRow, PgPool};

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
struct StorageTotals {
    task_attachment_files: i64,
    task_attachment_bytes: i64,
    comment_attachment_files: i64,
    comment_attachment_bytes: i64,
    avatar_files: i64,
    pending_uploads: i64,
    pending_cleanup: i64,
}

const USER_STATS_SQL: &str = "SELECT
    count(*)::bigint AS total,
    count(*) FILTER (WHERE is_active AND NOT is_bot)::bigint AS active,
    count(*) FILTER (WHERE NOT is_active AND NOT is_bot)::bigint AS deactivated,
    count(*) FILTER (WHERE is_active AND is_admin AND NOT is_bot)::bigint AS admins,
    count(*) FILTER (WHERE is_bot AND is_active)::bigint AS bots
FROM users";

const WORKSPACE_STATS_SQL: &str = "SELECT
    (SELECT count(*)::bigint FROM spaces) AS spaces,
    (SELECT count(*)::bigint FROM projects WHERE archived_at IS NULL) AS projects,
    (SELECT count(*)::bigint FROM projects WHERE archived_at IS NOT NULL) AS archived_projects,
    (SELECT count(*)::bigint FROM tasks) AS tasks,
    (SELECT count(*)::bigint FROM tasks t JOIN board_columns c ON c.id = t.column_id WHERE c.is_complete) AS completed_tasks";

const STORAGE_STATS_SQL: &str = "SELECT
    (SELECT count(*)::bigint FROM task_attachments WHERE comment_id IS NULL) AS task_attachment_files,
    (SELECT COALESCE(SUM(size_bytes), 0)::bigint FROM task_attachments WHERE comment_id IS NULL) AS task_attachment_bytes,
    (SELECT count(*)::bigint FROM task_attachments WHERE comment_id IS NOT NULL) AS comment_attachment_files,
    (SELECT COALESCE(SUM(size_bytes), 0)::bigint FROM task_attachments WHERE comment_id IS NOT NULL) AS comment_attachment_bytes,
    (
        (SELECT count(*)::bigint FROM users WHERE avatar_url LIKE '/api/avatars/%') +
        (SELECT count(*)::bigint FROM spaces WHERE avatar_url LIKE '/api/avatars/%') +
        (SELECT count(*)::bigint FROM projects WHERE avatar_url LIKE '/api/avatars/%')
    ) AS avatar_files,
    (SELECT count(*)::bigint FROM attachment_uploads) AS pending_uploads,
    (SELECT count(*)::bigint FROM attachment_cleanup) AS pending_cleanup";

const TOP_CONSUMERS_SQL: &str = "SELECT
    u.id AS user_id,
    u.name,
    u.login,
    u.avatar_url,
    u.is_active,
    u.is_bot,
    (count(a.id) + CASE WHEN u.avatar_url LIKE '/api/avatars/%' THEN 1 ELSE 0 END)::bigint AS file_count,
    COALESCE(SUM(a.size_bytes), 0)::bigint AS total_bytes
FROM users u
LEFT JOIN task_attachments a ON a.uploaded_by = u.id
GROUP BY u.id
HAVING count(a.id) > 0 OR u.avatar_url LIKE '/api/avatars/%'
ORDER BY total_bytes DESC, file_count DESC, u.created_at ASC
LIMIT 8";

pub(super) async fn load(
    pool: &PgPool,
    runtime: RuntimeConfig,
) -> Result<InstanceOverview, AdminError> {
    let users = load_users(pool).await?;
    let workspace = load_workspace(pool).await?;
    let storage = load_storage(pool).await?;
    let status = load_runtime(pool, runtime).await?;
    Ok(InstanceOverview {
        users,
        workspace,
        storage,
        runtime: status,
    })
}

async fn load_users(pool: &PgPool) -> Result<UserStats, AdminError> {
    let totals: UserTotals = sqlx::query_as(USER_STATS_SQL)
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

async fn load_storage(pool: &PgPool) -> Result<StorageStats, AdminError> {
    let totals: StorageTotals = sqlx::query_as(STORAGE_STATS_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin storage stats"))?;
    let top_users: Vec<StorageConsumer> =
        sqlx::query_as(TOP_CONSUMERS_SQL)
            .fetch_all(pool)
            .await
            .map_err(AdminError::internal("load top storage consumers"))?;
    Ok(build_storage_stats(&totals, top_users))
}

const fn build_storage_stats(
    totals: &StorageTotals,
    top_users: Vec<StorageConsumer>,
) -> StorageStats {
    let total_files = totals
        .task_attachment_files
        .saturating_add(totals.comment_attachment_files)
        .saturating_add(totals.avatar_files);
    let total_bytes = totals
        .task_attachment_bytes
        .saturating_add(totals.comment_attachment_bytes);
    StorageStats {
        total_files,
        total_bytes,
        task_attachment_files: totals.task_attachment_files,
        task_attachment_bytes: totals.task_attachment_bytes,
        comment_attachment_files: totals.comment_attachment_files,
        comment_attachment_bytes: totals.comment_attachment_bytes,
        avatar_files: totals.avatar_files,
        pending_uploads: totals.pending_uploads,
        pending_cleanup: totals.pending_cleanup,
        top_users,
    }
}

async fn load_mode_override(pool: &PgPool) -> Result<Option<RegistrationMode>, AdminError> {
    let raw_mode: Option<Option<String>> =
        sqlx::query_scalar("SELECT registration_mode FROM instance_settings WHERE singleton")
            .fetch_optional(pool)
            .await
            .map_err(AdminError::internal("load instance registration override"))?;
    Ok(raw_mode
        .flatten()
        .and_then(|mode| RegistrationMode::parse(&mode)))
}

async fn load_runtime(pool: &PgPool, runtime: RuntimeConfig) -> Result<RuntimeStatus, AdminError> {
    let overridden = load_mode_override(pool).await?;
    let has_db_vapid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM web_push_vapid_keys)")
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("check web push vapid key"))?;
    Ok(RuntimeStatus {
        effective_registration_mode: overridden.unwrap_or(runtime.env_registration_mode),
        env_registration_mode: runtime.env_registration_mode,
        registration_mode_overridden: overridden.is_some(),
        upload_limit_mib: runtime.upload_limit_mib,
        telegram_configured: runtime.telegram_configured,
        web_push_ready: has_db_vapid || runtime.vapid_file_configured,
        version: env!("CARGO_PKG_VERSION"),
    })
}
