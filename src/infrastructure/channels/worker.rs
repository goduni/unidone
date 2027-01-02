use super::registry::ChannelRegistry;
use crate::{
    application::{
        channels::{ChannelConfig, ChannelKind, ChannelMessage, DeliveryOutcome},
        shutdown::Shutdown,
    },
    domain::locale::Locale,
    infrastructure::postgres::inbox_dispatch::summary,
};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use std::time::Duration;
use uuid::Uuid;

const MAX_ATTEMPTS: i32 = 6;

const CLAIM_DELIVERY: &str = "WITH stale AS (
        DELETE FROM channel_deliveries
        WHERE created_at < now() - interval '3 days'
           OR channel_id IN (SELECT id FROM notification_channels WHERE NOT enabled)
    ), candidate AS (
        SELECT d.id
        FROM channel_deliveries d
        JOIN notification_channels c ON c.id = d.channel_id
        WHERE c.enabled AND d.available_at <= now()
        ORDER BY d.available_at, d.id
        LIMIT 1
        FOR UPDATE OF d SKIP LOCKED
    ), claimed AS (
        UPDATE channel_deliveries d
        SET lease = uuidv4(),
            available_at = now() + interval '1 minute'
        FROM candidate
        WHERE d.id = candidate.id
        RETURNING d.id, d.channel_id, d.event_kind, d.summary, d.details,
                  d.space_id, d.project_id, d.attempts, d.lease
    )
    SELECT cl.id, cl.channel_id, cl.event_kind, cl.summary, cl.details,
           cl.space_id, cl.project_id, cl.attempts, cl.lease,
           c.kind, c.config, c.owner_user_id, c.space_id AS channel_space_id,
           owner.locale AS owner_locale
    FROM claimed cl
    JOIN notification_channels c ON c.id = cl.channel_id
    JOIN users owner ON owner.id = c.owner_user_id";

#[derive(FromRow)]
struct ClaimedDelivery {
    id: Uuid,
    channel_id: Uuid,
    event_kind: String,
    summary: String,
    details: Value,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
    attempts: i32,
    lease: Uuid,
    kind: String,
    config: Value,
    owner_user_id: Uuid,
    channel_space_id: Option<Uuid>,
    owner_locale: String,
}

pub(super) async fn run(
    pool: PgPool,
    registry: ChannelRegistry,
    public_base_url: Option<String>,
    mut shutdown: Shutdown,
) {
    while !pool.is_closed() && !shutdown.is_triggered() {
        if step(&pool, &registry, public_base_url.as_deref()).await {
            continue;
        }
        if shutdown.sleep(Duration::from_secs(2)).await {
            break;
        }
    }
}

async fn step(pool: &PgPool, registry: &ChannelRegistry, public_base_url: Option<&str>) -> bool {
    match deliver_next(pool, registry, public_base_url).await {
        Ok(more) => more,
        Err(error) => {
            tracing::error!(error = %error, "process external notification channel queue failed");
            false
        }
    }
}

async fn deliver_next(
    pool: &PgPool,
    registry: &ChannelRegistry,
    public_base_url: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let Some(job) = sqlx::query_as::<_, ClaimedDelivery>(CLAIM_DELIVERY)
        .fetch_optional(pool)
        .await?
    else {
        return Ok(false);
    };
    let outcome = dispatch(&job, registry, public_base_url).await;
    finish(pool, &job, outcome).await?;
    Ok(true)
}

async fn dispatch(
    job: &ClaimedDelivery,
    registry: &ChannelRegistry,
    public_base_url: Option<&str>,
) -> DeliveryOutcome {
    let Some(sender) = resolve_sender(&job.kind, registry) else {
        return DeliveryOutcome::PermanentFailure(String::from(
            "Channel provider is not configured on this server.",
        ));
    };
    let Ok(config) = serde_json::from_value::<ChannelConfig>(job.config.clone()) else {
        return DeliveryOutcome::PermanentFailure(String::from(
            "Stored channel config is invalid.",
        ));
    };
    let message = build_message(job, public_base_url);
    sender.send(&config, &message).await
}

fn resolve_sender(kind: &str, registry: &ChannelRegistry) -> Option<super::registry::SharedSender> {
    ChannelKind::parse(kind)
        .and_then(|parsed| registry.get(parsed))
        .filter(|provider| provider.is_configured())
}

fn build_message(job: &ClaimedDelivery, public_base_url: Option<&str>) -> ChannelMessage {
    let locale = Locale::from_db(&job.owner_locale);
    ChannelMessage {
        delivery_id: job.id,
        event_kind: job.event_kind.clone(),
        summary: localized_summary(job, locale),
        details: job.details.clone(),
        space_id: job.space_id,
        project_id: job.project_id,
        public_base_url: public_base_url.map(str::to_owned),
        locale,
    }
}

fn localized_summary(job: &ClaimedDelivery, locale: Locale) -> String {
    let recipient = if job.channel_space_id.is_none() {
        job.owner_user_id
    } else {
        Uuid::nil()
    };
    let localized = summary::format(recipient, &job.event_kind, &job.details, locale);
    if localized.is_empty() {
        job.summary.clone()
    } else {
        localized
    }
}

async fn finish(
    pool: &PgPool,
    job: &ClaimedDelivery,
    outcome: DeliveryOutcome,
) -> Result<(), sqlx::Error> {
    match outcome {
        DeliveryOutcome::Sent => {
            delete_delivery(pool, job).await?;
            mark_channel_success(pool, job.channel_id).await
        }
        DeliveryOutcome::PermanentFailure(reason) => {
            delete_delivery(pool, job).await?;
            mark_channel_error(pool, job.channel_id, &reason).await
        }
        DeliveryOutcome::Retry(reason) => handle_retry(pool, job, &reason).await,
    }
}

async fn handle_retry(
    pool: &PgPool,
    job: &ClaimedDelivery,
    reason: &str,
) -> Result<(), sqlx::Error> {
    let next_attempts = job.attempts.saturating_add(1);
    if next_attempts >= MAX_ATTEMPTS {
        delete_delivery(pool, job).await?;
    } else {
        reschedule(pool, job, next_attempts).await?;
    }
    mark_channel_error(pool, job.channel_id, reason).await
}

async fn delete_delivery(pool: &PgPool, job: &ClaimedDelivery) -> Result<(), sqlx::Error> {
    let _ = sqlx::query("DELETE FROM channel_deliveries WHERE id = $1 AND lease = $2")
        .bind(job.id)
        .bind(job.lease)
        .execute(pool)
        .await?;
    Ok(())
}

async fn reschedule(
    pool: &PgPool,
    job: &ClaimedDelivery,
    next_attempts: i32,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE channel_deliveries
         SET attempts = $3,
             lease = NULL,
             available_at = now() + (interval '15 seconds' * (1 << least($3, 6)))
         WHERE id = $1 AND lease = $2",
    )
    .bind(job.id)
    .bind(job.lease)
    .bind(next_attempts)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_channel_success(pool: &PgPool, channel_id: Uuid) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE notification_channels
         SET last_delivered_at = now(), last_error = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(channel_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_channel_error(
    pool: &PgPool,
    channel_id: Uuid,
    reason: &str,
) -> Result<(), sqlx::Error> {
    let truncated: String = reason.chars().take(300).collect();
    let _ = sqlx::query(
        "UPDATE notification_channels
         SET last_error = $2, updated_at = now()
         WHERE id = $1",
    )
    .bind(channel_id)
    .bind(truncated)
    .execute(pool)
    .await?;
    Ok(())
}
