use super::PgAttachments;
use crate::application::shutdown::Shutdown;
use sqlx::{Error, PgPool};
use std::{sync::Weak, time::Duration};
use time::OffsetDateTime;

#[derive(Clone, Copy, Eq, PartialEq)]
enum SweepOutcome {
    Deleted,
    Skipped,
    Failed,
    Empty,
}

pub(super) fn start(store: Weak<PgAttachments>, mut shutdown: Shutdown) {
    drop(tokio::spawn(async move {
        while !shutdown.is_triggered()
            && let Some(active) = store.upgrade()
        {
            match sweep(&active).await {
                Ok(SweepOutcome::Deleted | SweepOutcome::Skipped | SweepOutcome::Failed) => {
                    continue;
                }
                Ok(SweepOutcome::Empty) => {}
                Err(error) => tracing::error!(error = %error, "attachment cleanup failed"),
            }
            drop(active);
            if shutdown.sleep(Duration::from_secs(5)).await {
                break;
            }
        }
    }));
}

const CLAIM: &str = "UPDATE attachment_cleanup SET removing=true,due_at=now()+interval '1 minute'
    WHERE storage_key=(SELECT storage_key FROM attachment_cleanup WHERE due_at<=now()
        ORDER BY due_at LIMIT 1 FOR UPDATE SKIP LOCKED) RETURNING storage_key,due_at";

pub(super) async fn sweep_due(store: &PgAttachments, max_items: usize) -> Result<u64, Error> {
    let mut processed: u64 = 0;
    for _step in 0..max_items {
        match sweep(store).await? {
            SweepOutcome::Deleted => processed = processed.saturating_add(1),
            SweepOutcome::Skipped | SweepOutcome::Failed => {}
            SweepOutcome::Empty => break,
        }
    }
    Ok(processed)
}

async fn sweep(store: &PgAttachments) -> Result<SweepOutcome, Error> {
    let lease = sqlx::query_as::<_, (String, OffsetDateTime)>(CLAIM)
        .fetch_optional(&store.pool)
        .await?;
    let Some((key, deadline)) = lease else {
        return Ok(SweepOutcome::Empty);
    };
    let outcome = if referenced(&store.pool, &key).await? {
        SweepOutcome::Skipped
    } else if let Err(error) = store.files.delete(&key).await {
        tracing::error!(error = %error, storage_key = %key, "failed to delete attachment object");
        return Ok(SweepOutcome::Failed);
    } else {
        SweepOutcome::Deleted
    };
    acknowledge(&store.pool, &key, deadline).await?;
    Ok(outcome)
}

async fn acknowledge(pool: &PgPool, key: &str, deadline: OffsetDateTime) -> Result<(), Error> {
    let _ = sqlx::query(
        "DELETE FROM attachment_cleanup WHERE storage_key=$1 AND due_at=$2 AND removing",
    )
    .bind(key)
    .bind(deadline)
    .execute(pool)
    .await?;
    Ok(())
}

async fn referenced(pool: &PgPool, key: &str) -> Result<bool, Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM task_attachments WHERE storage_key=$1)")
        .bind(key)
        .fetch_one(pool)
        .await
}
