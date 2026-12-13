use super::{
    USER_COUNTS_SQL,
    audit::{self, AuditEvent},
};
use crate::{
    UserProfile,
    application::admin::{
        AdminError, AdminUserRow, AdminUsersPage, CreateAdminUser, CreatedAdminUser,
        IssuedPasswordReset, MAX_QUOTA_BYTES, QuotaMode, RevokedSessions, RevokedTokens,
        StorageQuota, UserFilter, UserFilterCounts, UserQuotaUpdate, UserUpdate,
    },
    infrastructure::passwords,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use sqlx::{Error as SqlxError, Executor, FromRow, PgPool, Postgres, Transaction};
use std::io;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

const MAX_USERS_PAGE: usize = 500;

const USERS_SELECT_SQL: &str = "SELECT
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
    (SELECT count(*)::bigint FROM api_tokens t WHERE t.user_id = u.id) AS api_tokens_count,
    (SELECT count(*)::bigint FROM oauth_grants g
     WHERE g.user_id = u.id
       AND g.access_hash IS NOT NULL
       AND g.expires_at > statement_timestamp()
       AND (g.access_expires_at > statement_timestamp()
            OR EXISTS (SELECT 1 FROM oauth_grant_secrets s WHERE s.grant_id = g.id AND NOT s.spent))
    ) AS oauth_grants_count,
    ((SELECT count(*)::bigint FROM task_attachments a WHERE a.uploaded_by = u.id)
        + CASE WHEN u.avatar_url LIKE '/api/avatars/%' THEN 1 ELSE 0 END)::bigint AS file_count,
    (SELECT COALESCE(SUM(a.size_bytes), 0)::bigint FROM task_attachments a WHERE a.uploaded_by = u.id) AS storage_bytes,
    u.storage_quota_bytes,
    u.storage_quota_unlimited,
    (SELECT count(*)::bigint FROM space_members sm WHERE sm.user_id = u.id) AS spaces_count
FROM users u
WHERE ($3::uuid IS NULL OR u.id = $3)
  AND ($1 = 'all'
    OR ($1 = 'active' AND u.is_active AND NOT u.is_bot)
    OR ($1 = 'deactivated' AND NOT u.is_active)
    OR ($1 = 'admins' AND u.is_active AND u.is_admin AND NOT u.is_bot)
    OR ($1 = 'bots' AND u.is_bot))
  AND ($2 = ''
    OR lower(u.name) LIKE $2 ESCAPE '\\'
    OR lower(u.login) LIKE $2 ESCAPE '\\'
    OR lower(COALESCE(u.email, '')) LIKE $2 ESCAPE '\\')
ORDER BY u.is_admin DESC, u.is_active DESC, u.is_bot ASC, u.created_at DESC, u.id
LIMIT 501";

#[derive(Clone, Copy)]
struct NextFlags {
    active: bool,
    admin: bool,
    quota_bytes: Option<i64>,
    quota_unlimited: bool,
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "Mirrors independent boolean columns from the users table"
)]
struct LockedUser {
    id: Uuid,
    is_active: bool,
    is_admin: bool,
    is_bot: bool,
    storage_quota_bytes: Option<i64>,
    storage_quota_unlimited: bool,
}

async fn load_filter_counts(pool: &PgPool) -> Result<UserFilterCounts, AdminError> {
    sqlx::query_as(USER_COUNTS_SQL)
        .fetch_one(pool)
        .await
        .map_err(AdminError::internal("load admin user filter counts"))
}

pub(super) async fn list(
    pool: &PgPool,
    query: Option<&str>,
    filter: UserFilter,
) -> Result<AdminUsersPage, AdminError> {
    let counts = load_filter_counts(pool).await?;
    let default_quota = load_default_quota(pool).await?;
    let mut users: Vec<AdminUserRow> = sqlx::query_as(USERS_SELECT_SQL)
        .bind(filter_key(filter))
        .bind(search_pattern(query))
        .bind(Option::<Uuid>::None)
        .fetch_all(pool)
        .await
        .map_err(AdminError::internal("list admin users"))?;
    let truncated = users.len() > MAX_USERS_PAGE;
    users.truncate(MAX_USERS_PAGE);
    apply_effective_quotas(&mut users, default_quota);
    Ok(AdminUsersPage {
        users,
        counts,
        truncated,
    })
}

fn apply_effective_quotas(users: &mut [AdminUserRow], default_quota: Option<i64>) {
    for row in users {
        apply_effective_quota(row, default_quota);
    }
}

async fn load_default_quota<'exec, E>(executor: E) -> Result<Option<i64>, AdminError>
where
    E: Executor<'exec, Database = Postgres>,
{
    sqlx::query_scalar("SELECT default_user_quota_bytes FROM instance_settings WHERE singleton")
        .fetch_optional(executor)
        .await
        .map_err(AdminError::internal("load default storage quota"))
        .map(Option::flatten)
}

const fn apply_effective_quota(row: &mut AdminUserRow, default_quota: Option<i64>) {
    let quota = StorageQuota {
        user_bytes: row.storage_quota_bytes,
        unlimited: row.storage_quota_unlimited,
    };
    row.effective_quota_bytes = quota.effective(default_quota);
}

const INSERT_ADMIN_USER_SQL: &str = "INSERT INTO users
    (id, name, login, email, password_hash, is_admin, created_at, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)";

pub(super) async fn create_user(
    pool: &PgPool,
    actor: Uuid,
    draft: CreateAdminUser,
) -> Result<CreatedAdminUser, AdminError> {
    let profile = validate_new_profile(&draft)?;
    let placeholder = passwords::hash_random_unusable()
        .await
        .map_err(AdminError::internal("hash placeholder password"))?;
    let reset = IssuedPasswordReset {
        token: generate_reset_token()?,
        expires_at: reset_expiry()?,
    };
    let user_id = Uuid::new_v4();
    let failure = AdminError::internal("create user from admin");
    let mut tx = pool.begin().await.map_err(&failure)?;
    insert_new_user(&mut tx, user_id, &profile, (&placeholder, draft.is_admin)).await?;
    finish_created_user(&mut tx, actor, (user_id, &profile, draft.is_admin), &reset).await?;
    let user = load_user_row(&mut tx, user_id).await?;
    tx.commit().await.map_err(failure)?;
    Ok(CreatedAdminUser { user, reset })
}

async fn finish_created_user(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    created: (Uuid, &UserProfile, bool),
    reset: &IssuedPasswordReset,
) -> Result<(), AdminError> {
    let record = ResetRecord {
        actor,
        target: created.0,
        token: &reset.token,
        expires_at: reset.expires_at,
    };
    insert_reset_row(tx, &record).await?;
    let details = json!({ "login": created.1.login, "is_admin": created.2 });
    audit::record(
        &mut **tx,
        AuditEvent {
            actor,
            action: "user.created",
            target: Some(created.0),
            details,
        },
    )
    .await
}

fn validate_new_profile(draft: &CreateAdminUser) -> Result<UserProfile, AdminError> {
    let email = draft
        .email
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let profile = UserProfile {
        name: draft.name.trim().to_owned(),
        login: draft.login.trim().to_owned(),
        avatar_url: None,
        email,
    };
    profile
        .validate()
        .map_err(|issue| AdminError::InvalidInput(issue.to_string()))?;
    let login = UserProfile::canonical_login(&profile.login)
        .map_err(|issue| AdminError::InvalidInput(issue.to_string()))?;
    Ok(UserProfile { login, ..profile })
}

async fn insert_new_user(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    profile: &UserProfile,
    security: (&str, bool),
) -> Result<(), AdminError> {
    let _ = sqlx::query(INSERT_ADMIN_USER_SQL)
        .bind(user_id)
        .bind(&profile.name)
        .bind(&profile.login)
        .bind(&profile.email)
        .bind(security.0)
        .bind(security.1)
        .execute(&mut **tx)
        .await
        .map_err(map_insert_user_error)?;
    Ok(())
}

fn map_insert_user_error(error: SqlxError) -> AdminError {
    if let Some(db) = error.as_database_error()
        && db.code().as_deref() == Some("23505")
    {
        return AdminError::UserConflict;
    }
    AdminError::internal("create user account")(error)
}

pub(super) async fn update(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
    patch: UserUpdate,
) -> Result<AdminUserRow, AdminError> {
    if patch.active.is_none() && patch.admin.is_none() && patch.quota.is_none() {
        return Err(AdminError::EmptyUpdate);
    }
    validate_quota_patch(patch.quota)?;
    let failure = AdminError::internal("update user account");
    let mut tx = pool.begin().await.map_err(&failure)?;
    apply_user_update(&mut tx, actor, target, patch).await?;
    let updated = load_user_row(&mut tx, target).await?;
    tx.commit().await.map_err(failure)?;
    Ok(updated)
}

fn validate_quota_patch(quota: Option<UserQuotaUpdate>) -> Result<(), AdminError> {
    let Some(update) = quota else {
        return Ok(());
    };
    if update.mode == QuotaMode::Custom
        && update
            .bytes
            .is_none_or(|bytes| !(0..=MAX_QUOTA_BYTES).contains(&bytes))
    {
        return Err(AdminError::InvalidInput(
            "custom quota must be between 0 bytes and 1 TiB".to_owned(),
        ));
    }
    Ok(())
}

pub(super) async fn revoke_sessions(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
) -> Result<RevokedSessions, AdminError> {
    ensure_user_exists(pool, target).await?;
    let failure = AdminError::internal("revoke user sessions");
    let mut tx = pool.begin().await.map_err(&failure)?;
    let count =
        delete_user_rows(&mut tx, "DELETE FROM sessions WHERE user_id = $1", target).await?;
    let event = AuditEvent {
        actor,
        action: "user.sessions_revoked",
        target: Some(target),
        details: json!({ "revoked_sessions": count }),
    };
    audit::record(&mut *tx, event).await?;
    tx.commit().await.map_err(failure)?;
    Ok(RevokedSessions {
        revoked_sessions: count,
    })
}

pub(super) async fn revoke_tokens(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
) -> Result<RevokedTokens, AdminError> {
    ensure_user_exists(pool, target).await?;
    let failure = AdminError::internal("revoke user tokens");
    let mut tx = pool.begin().await.map_err(&failure)?;
    let revoked = revoke_tokens_in_tx(&mut tx, actor, target).await?;
    tx.commit().await.map_err(failure)?;
    Ok(revoked)
}

async fn revoke_tokens_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    target: Uuid,
) -> Result<RevokedTokens, AdminError> {
    let api_tokens =
        delete_user_rows(tx, "DELETE FROM api_tokens WHERE user_id = $1", target).await?;
    let oauth_grants =
        delete_user_rows(tx, "DELETE FROM oauth_grants WHERE user_id = $1", target).await?;
    let details = json!({ "revoked_api_tokens": api_tokens, "revoked_oauth_grants": oauth_grants });
    let event = AuditEvent {
        actor,
        action: "user.tokens_revoked",
        target: Some(target),
        details,
    };
    audit::record(&mut **tx, event).await?;
    Ok(RevokedTokens {
        api_tokens,
        oauth_grants,
    })
}

async fn delete_user_rows(
    tx: &mut Transaction<'_, Postgres>,
    statement: &'static str,
    target: Uuid,
) -> Result<u64, AdminError> {
    Ok(sqlx::query(statement)
        .bind(target)
        .execute(&mut **tx)
        .await
        .map_err(AdminError::internal("revoke user credentials"))?
        .rows_affected())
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

async fn insert_reset_row(
    tx: &mut Transaction<'_, Postgres>,
    record: &ResetRecord<'_>,
) -> Result<(), AdminError> {
    let digest = Sha256::digest(record.token.as_bytes());
    let _ = sqlx::query(INSERT_RESET_TOKEN_SQL)
        .bind(record.target)
        .bind(record.actor)
        .bind(digest.as_slice())
        .bind(record.expires_at)
        .execute(&mut **tx)
        .await
        .map_err(AdminError::internal("store password reset token"))?;
    Ok(())
}

async fn store_reset_token(pool: &PgPool, record: &ResetRecord<'_>) -> Result<(), AdminError> {
    let failure = AdminError::internal("store password reset token");
    let mut tx = pool.begin().await.map_err(&failure)?;
    let _ = sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = $1 AND used_at IS NULL")
        .bind(record.target)
        .execute(&mut *tx)
        .await
        .map_err(&failure)?;
    insert_reset_row(&mut tx, record).await?;
    let event = AuditEvent {
        actor: record.actor,
        action: "user.password_reset_issued",
        target: Some(record.target),
        details: json!({}),
    };
    audit::record(&mut *tx, event).await?;
    tx.commit().await.map_err(failure)
}

async fn lock_actor_target_and_admins(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    target: Uuid,
) -> Result<Vec<LockedUser>, AdminError> {
    sqlx::query_as(
        "SELECT id, is_active, is_admin, is_bot, storage_quota_bytes, storage_quota_unlimited
         FROM users
         WHERE id IN ($1, $2) OR (is_admin AND is_active AND NOT is_bot)
         ORDER BY id FOR UPDATE",
    )
    .bind(actor)
    .bind(target)
    .fetch_all(&mut **tx)
    .await
    .map_err(AdminError::internal("lock user and active admins"))
}

fn ensure_locked_admin(locked: &[LockedUser], actor: Uuid) -> Result<(), AdminError> {
    let allowed = locked
        .iter()
        .any(|row| row.id == actor && row.is_active && row.is_admin && !row.is_bot);
    if allowed {
        Ok(())
    } else {
        Err(AdminError::Forbidden)
    }
}

struct QuotaFlags {
    bytes: Option<i64>,
    unlimited: bool,
}

const fn compute_next_flags(current: &LockedUser, patch: UserUpdate) -> NextFlags {
    let active = match patch.active {
        Some(flag) => flag,
        None => current.is_active,
    };
    let admin = if active {
        match patch.admin {
            Some(flag) => flag,
            None => current.is_admin,
        }
    } else {
        false
    };
    let quota = resolve_quota_flags(current, patch.quota);
    NextFlags {
        active,
        admin,
        quota_bytes: quota.bytes,
        quota_unlimited: quota.unlimited,
    }
}

const fn resolve_quota_flags(current: &LockedUser, quota: Option<UserQuotaUpdate>) -> QuotaFlags {
    match quota {
        None => QuotaFlags {
            bytes: current.storage_quota_bytes,
            unlimited: current.storage_quota_unlimited,
        },
        Some(update) => match update.mode {
            QuotaMode::Default => QuotaFlags {
                bytes: None,
                unlimited: false,
            },
            QuotaMode::Unlimited => QuotaFlags {
                bytes: None,
                unlimited: true,
            },
            QuotaMode::Custom => QuotaFlags {
                bytes: update.bytes,
                unlimited: false,
            },
        },
    }
}

async fn apply_user_update(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    target: Uuid,
    patch: UserUpdate,
) -> Result<(), AdminError> {
    let locked = lock_actor_target_and_admins(tx, actor, target).await?;
    ensure_locked_admin(&locked, actor)?;
    let current = locked
        .iter()
        .find(|row| row.id == target)
        .ok_or(AdminError::UserNotFound)?;
    let next = compute_next_flags(current, patch);
    validate_user_transition(actor, current, next, &locked)?;
    persist_user_flags(tx, target, next).await?;
    record_user_update_audit(tx, actor, current, next).await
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

const UPDATE_USER_FLAGS_SQL: &str = "UPDATE users
SET is_active = $2,
    is_admin = $3,
    storage_quota_bytes = $4,
    storage_quota_unlimited = $5,
    updated_at = now()
WHERE id = $1";

async fn persist_user_flags(
    tx: &mut Transaction<'_, Postgres>,
    target: Uuid,
    next: NextFlags,
) -> Result<(), AdminError> {
    let _ = sqlx::query(UPDATE_USER_FLAGS_SQL)
        .bind(target)
        .bind(next.active)
        .bind(next.admin)
        .bind(next.quota_bytes)
        .bind(next.quota_unlimited)
        .execute(&mut **tx)
        .await
        .map_err(AdminError::internal("persist user flags"))?;
    if !next.active {
        revoke_all_credentials(tx, target).await?;
    }
    Ok(())
}

async fn record_user_update_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    current: &LockedUser,
    next: NextFlags,
) -> Result<(), AdminError> {
    if let Some(action) = active_audit_action(current, next) {
        record_flag_audit(tx, actor, current.id, action).await?;
    }
    if let Some(action) = role_audit_action(current, next) {
        record_flag_audit(tx, actor, current.id, action).await?;
    }
    record_quota_audit(tx, actor, current, next).await
}

async fn record_flag_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    target: Uuid,
    action: &'static str,
) -> Result<(), AdminError> {
    let event = AuditEvent {
        actor,
        action,
        target: Some(target),
        details: json!({}),
    };
    audit::record(&mut **tx, event).await
}

const fn active_audit_action(current: &LockedUser, next: NextFlags) -> Option<&'static str> {
    if current.is_active == next.active {
        None
    } else if next.active {
        Some("user.reactivated")
    } else {
        Some("user.deactivated")
    }
}

const fn role_audit_action(current: &LockedUser, next: NextFlags) -> Option<&'static str> {
    if current.is_admin == next.admin {
        None
    } else if next.admin {
        Some("user.promoted")
    } else {
        Some("user.demoted")
    }
}

async fn record_quota_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    current: &LockedUser,
    next: NextFlags,
) -> Result<(), AdminError> {
    let changed = current.storage_quota_bytes != next.quota_bytes
        || current.storage_quota_unlimited != next.quota_unlimited;
    if !changed {
        return Ok(());
    }
    let details = json!({
        "storage_quota_bytes": next.quota_bytes,
        "storage_quota_unlimited": next.quota_unlimited,
    });
    let event = AuditEvent {
        actor,
        action: "user.quota_updated",
        target: Some(current.id),
        details,
    };
    audit::record(&mut **tx, event).await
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
    let default_quota = load_default_quota(&mut **tx).await?;
    let mut row: AdminUserRow = sqlx::query_as(USERS_SELECT_SQL)
        .bind("all")
        .bind("")
        .bind(Some(target))
        .fetch_optional(&mut **tx)
        .await
        .map_err(AdminError::internal("reload updated user"))?
        .ok_or(AdminError::UserNotFound)?;
    apply_effective_quota(&mut row, default_quota);
    Ok(row)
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
