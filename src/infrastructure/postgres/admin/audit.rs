use crate::application::admin::{AdminError, AuditLogEntry, AuditLogPage};
use serde_json::Value;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

pub(super) struct AuditEvent<'act> {
    pub actor: Uuid,
    pub action: &'act str,
    pub target: Option<Uuid>,
    pub details: Value,
}

const INSERT_AUDIT_SQL: &str =
    "INSERT INTO admin_audit_log (actor_id, action, target_user_id, details)
VALUES ($1, $2, $3, $4)";

const LIST_AUDIT_SQL: &str = "SELECT
    l.id,
    l.action,
    l.actor_id,
    actor.name AS actor_name,
    actor.login AS actor_login,
    actor.avatar_url AS actor_avatar_url,
    l.target_user_id,
    target.name AS target_name,
    target.login AS target_login,
    l.details,
    l.created_at
FROM admin_audit_log l
LEFT JOIN users actor ON actor.id = l.actor_id
LEFT JOIN users target ON target.id = l.target_user_id
ORDER BY l.created_at DESC, l.id DESC
LIMIT $1";

pub(super) async fn record<'exec, Exec: PgExecutor<'exec>>(
    exec: Exec,
    event: AuditEvent<'_>,
) -> Result<(), AdminError> {
    let _ = sqlx::query(INSERT_AUDIT_SQL)
        .bind(event.actor)
        .bind(event.action)
        .bind(event.target)
        .bind(event.details)
        .execute(exec)
        .await
        .map_err(AdminError::internal("record admin audit log"))?;
    Ok(())
}

pub(super) async fn list(pool: &PgPool, limit: i64) -> Result<AuditLogPage, AdminError> {
    let clamped = limit.clamp(1, 200);
    let rows: Vec<AuditLogEntry> = sqlx::query_as(LIST_AUDIT_SQL)
        .bind(clamped)
        .fetch_all(pool)
        .await
        .map_err(AdminError::internal("load admin audit log"))?;
    Ok(AuditLogPage { entries: rows })
}
