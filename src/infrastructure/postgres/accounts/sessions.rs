use crate::application::shutdown::Shutdown;
use sqlx::PgPool;
use std::time::Duration;

pub(super) const AUTHENTICATE: &str = "WITH valid AS (
    SELECT s.id AS session_id,u.id,u.name,u.login,u.avatar_url,u.locale,u.is_admin
    FROM sessions s JOIN users u ON u.id=s.user_id
    WHERE s.token_hash=$1 AND s.expires_at>statement_timestamp() AND u.is_active AND NOT u.is_bot
), activity AS (
    UPDATE users u SET last_seen_at=greatest(u.created_at,statement_timestamp()),
        updated_at=greatest(u.updated_at,u.created_at,statement_timestamp())
    FROM valid WHERE u.id=valid.id AND u.is_active AND
        (u.last_seen_at IS NULL OR u.last_seen_at <= statement_timestamp()-interval '5 minutes')
), refreshed AS (
    UPDATE sessions s SET expires_at=statement_timestamp()+make_interval(secs=>$2)
    FROM valid WHERE s.id=valid.session_id
        AND s.expires_at>statement_timestamp()
        AND s.expires_at<statement_timestamp()+make_interval(secs=>$3)
    RETURNING s.id
) SELECT v.id,v.name,v.login,v.avatar_url,v.locale,v.is_admin,
    EXISTS (SELECT 1 FROM refreshed) AS refreshed
FROM valid v";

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
