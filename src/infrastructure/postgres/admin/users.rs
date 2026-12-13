use crate::application::admin::{
    AdminError, AdminUserRow, AdminUsersPage, IssuedPasswordReset, RevokedSessions, UserFilter,
    UserFilterCounts, UserUpdate,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest as _, Sha256};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use std::io;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

const FILTER_COUNTS_SQL: &str = "SELECT
    count(*)::bigint AS all,
    count(*) FILTER (WHERE is_active AND NOT is_bot)::bigint AS active,
    count(*) FILTER (WHERE NOT is_active)::bigint AS deactivated,
    count(*) FILTER (WHERE is_active AND is_admin AND NOT is_bot)::bigint AS admins,
    count(*) FILTER (WHERE is_bot)::bigint AS bots
FROM users";

const USER_ROW_BY_ID_SQL: &str = "SELECT
    u.id,
    u.name,
    u.login,
    u.email,
    u.avatar_url,
    u.is_active,
    u.is_admin,
    u.is_bot,
    u.created_at,
    u.last_seen_at,
    (SELECT count(*)::bigint FROM sessions s WHERE s.user_id = u.id AND s.expires_at > statement_timestamp()) AS active_sessions,
    ((SELECT count(*)::bigint FROM task_attachments a WHERE a.uploaded_by = u.id)
        + CASE WHEN u.avatar_url LIKE '/api/avatars/%' THEN 1 ELSE 0 END)::bigint AS file_count,
    (SELECT COALESCE(SUM(a.size_bytes), 0)::bigint FROM task_attachments a WHERE a.uploaded_by = u.id) AS storage_bytes,
    (SELECT count(*)::bigint FROM space_members sm WHERE sm.user_id = u.id) AS spaces_count
FROM users u
WHERE u.id = $1";

const LIST_USERS_SQL: &str = "SELECT
    u.id,
    u.name,
    u.login,
    u.email,
    u.avatar_url,
    u.is_active,
    u.is_admin,
    u.is_bot,
    u.created_at,
    u.last_seen_at,
    (SELECT count(*)::bigint FROM sessions s WHERE s.user_id = u.id AND s.expires_at > statement_timestamp()) AS active_sessions,
    ((SELECT count(*)::bigint FROM task_attachments a WHERE a.uploaded_by = u.id)
        + CASE WHEN u.avatar_url LIKE '/api/avatars/%' THEN 1 ELSE 0 END)::bigint AS file_count,
    (SELECT COALESCE(SUM(a.size_bytes), 0)::bigint FROM task_attachments a WHERE a.uploaded_by = u.id) AS storage_bytes,
    (SELECT count(*)::bigint FROM space_members sm WHERE sm.user_id = u.id) AS spaces_count
FROM users u
WHERE ($1 = 'all'
    OR ($1 = 'active' AND u.is_active AND NOT u.is_bot)
    OR ($1 = 'deactivated' AND NOT u.is_active)
    OR ($1 = 'admins' AND u.is_active AND u.is_admin AND NOT u.is_bot)
    OR ($1 = 'bots' AND u.is_bot))
  AND ($2 = ''
    OR lower(u.name) LIKE $2 ESCAPE '\\'
    OR lower(u.login) LIKE $2 ESCAPE '\\'
    OR lower(COALESCE(u.email, '')) LIKE $2 ESCAPE '\\')
ORDER BY u.is_admin DESC, u.is_active DESC, u.is_bot ASC, u.created_at DESC, u.id
LIMIT 500";

#[derive(Clone, Copy)]
struct NextFlags {
    active: bool,
    admin: bool,
}

struct ResetRecord<'token> {
    actor: Uuid,
    target: Uuid,
    token: &'token str,
    expires_at: OffsetDateTime,
}

#[derive(FromRow)]
struct ResetFlags {
    active: bool,
    bot: bool,
}

#[derive(FromRow)]
struct LockedUser {
    id: Uuid,
    is_active: bool,
    is_admin: bool,
    is_bot: bool,
}

pub(super) async fn list(
    pool: &PgPool,
    query: Option<&str>,
    filter: UserFilter,
) -> Result<AdminUsersPage, AdminError> {
    let counts: UserFilterCounts = sqlx::query_as(FILTER_COUNTS_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin user filter counts"))?;
    let pattern = search_pattern(query);
    let users: Vec<AdminUserRow> = sqlx::query_as(LIST_USERS_SQL)
        .bind(filter_key(filter))
        .bind(pattern)
        .fetch_all(pool)
        .await
        .map_err(AdminError::internal("list admin users"))?;
    Ok(AdminUsersPage { users, counts })
}

pub(super) async fn update(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
    patch: UserUpdate,
) -> Result<AdminUserRow, AdminError> {
    if patch.active.is_none() && patch.admin.is_none() {
        return Err(AdminError::EmptyUpdate);
    }
    let failure = AdminError::internal("update user account");
    let mut tx = pool.begin().await.map_err(&failure)?;
    require_admin_tx(&mut tx, actor).await?;
    apply_user_update(&mut tx, actor, target, patch).await?;
    let updated = load_user_row(&mut tx, target).await?;
    tx.commit().await.map_err(failure)?;
    Ok(updated)
}

pub(super) async fn revoke_sessions(
    pool: &PgPool,
    target: Uuid,
) -> Result<RevokedSessions, AdminError> {
    ensure_user_exists(pool, target).await?;
    let failure = AdminError::internal("revoke user sessions");
    let outcome = sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(target)
        .execute(pool)
        .await
        .map_err(&failure)?;
    let _ = sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = $1 AND used_at IS NULL")
        .bind(target)
        .execute(pool)
        .await
        .map_err(failure)?;
    Ok(RevokedSessions {
        revoked_sessions: outcome.rows_affected(),
    })
}

async fn ensure_user_exists(pool: &PgPool, target: Uuid) -> Result<(), AdminError> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id = $1)")
        .bind(target)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("check user exists"))?;
    if exists {
        Ok(())
    } else {
        Err(AdminError::UserNotFound)
    }
}

pub(super) async fn issue_password_reset(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
) -> Result<IssuedPasswordReset, AdminError> {
    if !check_reset_eligibility(pool, target).await? {
        return Err(AdminError::ResetUnavailable);
    }
    let token = generate_reset_token()?;
    let expires_at = reset_expiry()?;
    let record = ResetRecord {
        actor,
        target,
        token: &token,
        expires_at,
    };
    store_reset_token(pool, &record).await?;
    Ok(IssuedPasswordReset { token, expires_at })
}

fn reset_expiry() -> Result<OffsetDateTime, AdminError> {
    OffsetDateTime::now_utc()
        .checked_add(Duration::hours(24))
        .ok_or_else(|| AdminError::Internal {
            operation: "compute password reset expiry",
            source: Box::new(io::Error::other("expiry timestamp overflow")),
        })
}

async fn check_reset_eligibility(pool: &PgPool, target: Uuid) -> Result<bool, AdminError> {
    let flags: Option<ResetFlags> =
        sqlx::query_as("SELECT is_active AS active, is_bot AS bot FROM users WHERE id = $1")
            .bind(target)
            .fetch_optional(pool)
            .await
            .map_err(AdminError::internal("check password reset target"))?;
    let target_flags = flags.ok_or(AdminError::UserNotFound)?;
    Ok(target_flags.active && !target_flags.bot)
}

fn generate_reset_token() -> Result<String, AdminError> {
    let mut secret = [0_u8; 32];
    getrandom::fill(&mut secret).map_err(AdminError::internal("generate password reset token"))?;
    Ok(URL_SAFE_NO_PAD.encode(secret))
}

const INSERT_RESET_TOKEN_SQL: &str = "INSERT INTO password_reset_tokens (user_id, created_by, token_hash, expires_at) VALUES ($1, $2, $3, $4)";

async fn store_reset_token(pool: &PgPool, record: &ResetRecord<'_>) -> Result<(), AdminError> {
    let failure = AdminError::internal("store password reset token");
    let digest = Sha256::digest(record.token.as_bytes());
    let mut tx = pool.begin().await.map_err(&failure)?;
    let _ = sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = $1 AND used_at IS NULL")
        .bind(record.target)
        .execute(&mut *tx)
        .await
        .map_err(&failure)?;
    let _ = sqlx::query(INSERT_RESET_TOKEN_SQL)
        .bind(record.target)
        .bind(record.actor)
        .bind(digest.as_slice())
        .bind(record.expires_at)
        .execute(&mut *tx)
        .await
        .map_err(&failure)?;
    tx.commit().await.map_err(failure)
}

async fn require_admin_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
) -> Result<(), AdminError> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE id = $1 AND is_active AND is_admin AND NOT is_bot)",
    )
    .bind(actor)
    .fetch_one(&mut **tx)
    .await
    .map_err(AdminError::internal("verify server administrator"))?;
    if allowed {
        Ok(())
    } else {
        Err(AdminError::Forbidden)
    }
}

async fn lock_target_and_admins(
    tx: &mut Transaction<'_, Postgres>,
    target: Uuid,
) -> Result<Vec<LockedUser>, AdminError> {
    sqlx::query_as(
        "SELECT id, is_active, is_admin, is_bot FROM users
         WHERE id = $1 OR (is_admin AND is_active AND NOT is_bot)
         ORDER BY id FOR UPDATE",
    )
    .bind(target)
    .fetch_all(&mut **tx)
    .await
    .map_err(AdminError::internal("lock user and active admins"))
}

async fn apply_user_update(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    target: Uuid,
    patch: UserUpdate,
) -> Result<(), AdminError> {
    let locked = lock_target_and_admins(tx, target).await?;
    let current = locked
        .iter()
        .find(|row| row.id == target)
        .ok_or(AdminError::UserNotFound)?;
    let next = NextFlags {
        active: patch.active.unwrap_or(current.is_active),
        admin: patch.admin.unwrap_or(current.is_admin),
    };
    validate_user_transition(actor, current, next, &locked)?;
    persist_user_flags(tx, target, next).await
}

fn validate_user_transition(
    actor: Uuid,
    current: &LockedUser,
    next: NextFlags,
    locked: &[LockedUser],
) -> Result<(), AdminError> {
    if actor == current.id && !next.active {
        return Err(AdminError::CannotDeactivateSelf);
    }
    if actor == current.id && !next.admin {
        return Err(AdminError::CannotDemoteSelf);
    }
    if current.is_bot && next.admin {
        return Err(AdminError::BotCannotBeAdmin);
    }
    let losing_admin = current.is_active && current.is_admin && (!next.active || !next.admin);
    if losing_admin && remaining_admins(locked, current.id) == 0 {
        return Err(AdminError::LastAdminRequired);
    }
    Ok(())
}

fn remaining_admins(locked: &[LockedUser], excluded: Uuid) -> usize {
    locked
        .iter()
        .filter(|row| row.id != excluded && row.is_active && row.is_admin && !row.is_bot)
        .count()
}

async fn persist_user_flags(
    tx: &mut Transaction<'_, Postgres>,
    target: Uuid,
    next: NextFlags,
) -> Result<(), AdminError> {
    let failure = AdminError::internal("persist user flags");
    let _ = sqlx::query(
        "UPDATE users SET is_active = $2, is_admin = $3, updated_at = now() WHERE id = $1",
    )
    .bind(target)
    .bind(next.active)
    .bind(next.admin)
    .execute(&mut **tx)
    .await
    .map_err(&failure)?;
    if !next.active {
        revoke_all_credentials(tx, target).await?;
    }
    Ok(())
}

async fn revoke_all_credentials(
    tx: &mut Transaction<'_, Postgres>,
    target: Uuid,
) -> Result<(), AdminError> {
    let failure = AdminError::internal("revoke deactivated user credentials");
    for statement in [
        "DELETE FROM sessions WHERE user_id = $1",
        "DELETE FROM api_tokens WHERE user_id = $1",
        "DELETE FROM oauth_grants WHERE user_id = $1",
        "DELETE FROM password_reset_tokens WHERE user_id = $1",
    ] {
        let _ = sqlx::query(statement)
            .bind(target)
            .execute(&mut **tx)
            .await
            .map_err(&failure)?;
    }
    Ok(())
}

async fn load_user_row(
    tx: &mut Transaction<'_, Postgres>,
    target: Uuid,
) -> Result<AdminUserRow, AdminError> {
    sqlx::query_as(USER_ROW_BY_ID_SQL)
        .bind(target)
        .fetch_optional(&mut **tx)
        .await
        .map_err(AdminError::internal("reload updated user"))?
        .ok_or(AdminError::UserNotFound)
}

const fn filter_key(filter: UserFilter) -> &'static str {
    match filter {
        UserFilter::All => "all",
        UserFilter::Active => "active",
        UserFilter::Deactivated => "deactivated",
        UserFilter::Admins => "admins",
        UserFilter::Bots => "bots",
    }
}

fn search_pattern(query: Option<&str>) -> String {
    let trimmed = query.map_or("", str::trim);
    if trimmed.is_empty() {
        return String::new();
    }
    let escaped = trimmed
        .to_lowercase()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}
