use super::{Delivery, Tx, summary};
use crate::{application::channels::event_category, domain::locale::Locale};
use serde_json::Value;
use uuid::Uuid;

pub(super) struct TeamEvent<'details> {
    pub space_id: Uuid,
    pub project_id: Option<Uuid>,
    pub actor: Option<Uuid>,
    pub kind: &'static str,
    pub details: &'details Value,
}

const ENQUEUE_PERSONAL_SQL: &str =
    "INSERT INTO channel_deliveries (channel_id, event_kind, summary, details, space_id, project_id)
     SELECT c.id, $2, $3,
            CASE
                WHEN a.login IS NOT NULL THEN $4 || jsonb_build_object('actor_login', a.login, 'actor_name', a.name)
                ELSE $4
            END,
            $5, $6
     FROM notification_channels c
     LEFT JOIN users a ON a.id = $7
     WHERE c.owner_user_id = $1
       AND c.space_id IS NULL
       AND c.enabled
       AND (cardinality(c.events) = 0 OR $8 = ANY(c.events))";

const ENQUEUE_TEAM_SQL: &str =
    "INSERT INTO channel_deliveries (channel_id, event_kind, summary, details, space_id, project_id)
     SELECT c.id, $3, $4,
            CASE
                WHEN a.login IS NOT NULL THEN $5 || jsonb_build_object('actor_login', a.login, 'actor_name', a.name)
                ELSE $5
            END,
            $1, $2
     FROM notification_channels c
     LEFT JOIN users a ON a.id = $6
     WHERE c.space_id = $1
       AND (c.project_id IS NULL OR c.project_id = $2)
       AND c.enabled
       AND (cardinality(c.events) = 0 OR $7 = ANY(c.events))";

pub(super) async fn enqueue_personal(tx: &mut Tx, notice: &Delivery) -> Result<(), sqlx::Error> {
    let text = summary::format(notice.recipient, notice.kind, &notice.details, Locale::Ru);
    let _ = sqlx::query(ENQUEUE_PERSONAL_SQL)
        .bind(notice.recipient)
        .bind(notice.kind)
        .bind(text)
        .bind(&notice.details)
        .bind(notice.space_id)
        .bind(notice.project_id)
        .bind(notice.actor)
        .bind(event_category(notice.kind))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub(super) async fn enqueue_team(tx: &mut Tx, event: &TeamEvent<'_>) -> Result<(), sqlx::Error> {
    let text = summary::format(Uuid::nil(), event.kind, event.details, Locale::Ru);
    let _ = sqlx::query(ENQUEUE_TEAM_SQL)
        .bind(event.space_id)
        .bind(event.project_id)
        .bind(event.kind)
        .bind(text)
        .bind(event.details)
        .bind(event.actor)
        .bind(event_category(event.kind))
        .execute(&mut **tx)
        .await?;
    Ok(())
}
