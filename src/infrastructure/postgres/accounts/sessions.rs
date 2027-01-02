use crate::application::{
    auth::{ActiveSession, AuthError, SessionRevocation},
    shutdown::Shutdown,
};
use sha2::{Digest as _, Sha256};
use sqlx::{FromRow, PgPool, Row as _, postgres::PgRow};
use std::time::Duration;
use uuid::Uuid;

impl FromRow<'_, PgRow> for ActiveSession {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            created_at: row.try_get("created_at")?,
            last_seen_at: row.try_get("last_seen_at")?,
            expires_at: row.try_get("expires_at")?,
            user_agent: row.try_get("user_agent")?,
            is_current: row.try_get("is_current")?,
        })
    }
}

pub(super) const AUTHENTICATE: &str = "WITH valid AS (
    SELECT s.id AS session_id, s.expires_at AS session_expires_at,
        u.id, u.name, u.login, u.avatar_url, u.email, u.locale, u.is_admin
    FROM sessions s JOIN users u ON u.id=s.user_id
    WHERE s.token_hash=$1 AND s.expires_at>statement_timestamp() AND u.is_active AND NOT u.is_bot
), activity AS (
    UPDATE users u SET last_seen_at=greatest(u.created_at,statement_timestamp()),
        updated_at=greatest(u.updated_at,u.created_at,statement_timestamp())
    FROM valid WHERE u.id=valid.id AND u.is_active AND
        (u.last_seen_at IS NULL OR u.last_seen_at <= statement_timestamp()-interval '5 minutes')
), touched AS (
    UPDATE sessions s SET
        expires_at=CASE
            WHEN s.expires_at<statement_timestamp()+make_interval(secs=>$3)
            THEN statement_timestamp()+make_interval(secs=>$2)
            ELSE s.expires_at
        END,
        last_seen_at=greatest(s.last_seen_at,statement_timestamp())
    FROM valid WHERE s.id=valid.session_id
        AND s.expires_at>statement_timestamp()
        AND (s.expires_at<statement_timestamp()+make_interval(secs=>$3)
            OR s.last_seen_at<=statement_timestamp()-interval '5 minutes')
    RETURNING (s.expires_at > valid.session_expires_at) AS extended
) SELECT v.id,v.name,v.login,v.avatar_url,v.email,v.locale,v.is_admin,
    EXISTS (SELECT 1 FROM touched WHERE extended) AS refreshed
FROM valid v";

pub(super) async fn list(
    pool: &PgPool,
    user: Uuid,
    current_token: &str,
) -> Result<Vec<ActiveSession>, AuthError> {
    let digest = Sha256::digest(current_token.as_bytes());
    sqlx::query_as(
        "SELECT id, created_at, last_seen_at, expires_at, user_agent, (token_hash = $2) AS is_current
         FROM sessions
         WHERE user_id = $1 AND expires_at > statement_timestamp()
         ORDER BY (token_hash = $2) DESC, last_seen_at DESC, created_at DESC, id",
    )
    .bind(user)
    .bind(digest.as_slice())
    .fetch_all(pool)
    .await
    .map_err(AuthError::internal("list active sessions"))
}

pub(super) async fn revoke_others(
    pool: &PgPool,
    user: Uuid,
    current_token: &str,
) -> Result<(), AuthError> {
    let digest = Sha256::digest(current_token.as_bytes());
    let _ = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND token_hash <> $2")
        .bind(user)
        .bind(digest.as_slice())
        .execute(pool)
        .await
        .map_err(AuthError::internal("revoke other sessions"))?;
    Ok(())
}

pub(super) async fn revoke_one(
    pool: &PgPool,
    user: Uuid,
    session_id: Uuid,
    current_token: &str,
) -> Result<SessionRevocation, AuthError> {
    let digest = Sha256::digest(current_token.as_bytes());
    let revoked_current: Option<bool> = sqlx::query_scalar(
        "DELETE FROM sessions WHERE user_id = $1 AND id = $2
         RETURNING (token_hash = $3) AS revoked_current",
    )
    .bind(user)
    .bind(session_id)
    .bind(digest.as_slice())
    .fetch_optional(pool)
    .await
    .map_err(AuthError::internal("revoke session"))?;
    Ok(if revoked_current == Some(true) {
        SessionRevocation::Current
    } else {
        SessionRevocation::OtherOrMissing
    })
}

pub(super) async fn cleanup(pool: PgPool, mut shutdown: Shutdown) {
    while !pool.is_closed() && !shutdown.is_triggered() {
        if expire_batch(&pool).await {
            continue;
        }
        if shutdown.sleep(Duration::from_hours(1)).await {
            break;
        }
    }
}

async fn expire_batch(pool: &PgPool) -> bool {
    match sqlx::query_scalar::<_, bool>(EXPIRE).fetch_one(pool).await {
        Ok(more) => more,
        Err(error) => {
            tracing::error!(error = %error, "failed to expire sessions and OAuth grants");
            false
        }
    }
}

const EXPIRE:&str="WITH expired_grants AS (DELETE FROM oauth_grants WHERE id IN (
            SELECT id FROM oauth_grants WHERE expires_at<=now() ORDER BY expires_at LIMIT 1000 FOR UPDATE SKIP LOCKED) RETURNING id), expired_resets AS (
            DELETE FROM password_reset_tokens WHERE id IN (
            SELECT id FROM password_reset_tokens WHERE expires_at<=now() OR used_at IS NOT NULL
            ORDER BY expires_at LIMIT 1000 FOR UPDATE SKIP LOCKED) RETURNING id), expired_sessions AS (
            DELETE FROM sessions WHERE id IN (
            SELECT id FROM sessions WHERE expires_at<=now()
            ORDER BY expires_at LIMIT 1000 FOR UPDATE SKIP LOCKED) RETURNING id)
            SELECT (SELECT count(*) FROM expired_sessions)=1000 OR (SELECT count(*) FROM expired_grants)=1000 OR (SELECT count(*) FROM expired_resets)=1000";
