use super::Sender;
use crate::application::shutdown::Shutdown;
use reqwest::StatusCode;
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Delivery {
    id: Uuid,
    endpoint: String,
    position: i64,
    lease: Uuid,
}

pub(super) async fn run(pool: PgPool, sender: Arc<Sender>, mut shutdown: Shutdown) {
    while !pool.is_closed() && !shutdown.is_triggered() {
        if step(&pool, &sender).await {
            continue;
        }
        if shutdown.sleep(Duration::from_secs(2)).await {
            break;
        }
    }
}

async fn step(pool: &PgPool, sender: &Sender) -> bool {
    match deliver(pool, sender).await {
        Ok(more) => more,
        Err(error) => {
            tracing::error!(error = %error, "process Web Push queue failed");
            false
        }
    }
}

async fn deliver(pool: &PgPool, sender: &Sender) -> Result<bool, sqlx::Error> {
    let Some(job) = sqlx::query_as::<_, Delivery>(include_str!("claim.sql"))
        .fetch_optional(pool)
        .await?
    else {
        return Ok(false);
    };
    let status = match sender.send(&job.endpoint).await {
        Ok(code) => Some(code),
        Err(error) => {
            tracing::warn!(error = %error, "deliver Web Push failed");
            None
        }
    };
    job.finish(pool, status).await?;
    Ok(true)
}

impl Delivery {
    async fn finish(&self, pool: &PgPool, status: Option<StatusCode>) -> Result<(), sqlx::Error> {
        match status {
            Some(code) if code.is_success() => self.mark_delivered(pool).await,
            Some(StatusCode::NOT_FOUND | StatusCode::GONE) => self.retire(pool).await,
            _ => self.schedule_retry(pool, status).await,
        }
    }

    async fn mark_delivered(&self, pool: &PgPool) -> Result<(), sqlx::Error> {
        let _ = sqlx::query(
            "UPDATE push_devices SET delivered_through=$3,pending_position=NULL,attempts=0,lease=NULL,available_at=now() WHERE id=$1 AND lease=$2",
        )
        .bind(self.id)
        .bind(self.lease)
        .bind(self.position)
        .execute(pool)
        .await?;
        Ok(())
    }

    async fn retire(&self, pool: &PgPool) -> Result<(), sqlx::Error> {
        let _ = sqlx::query(
            "UPDATE push_devices SET retired_at=now(),lease=NULL WHERE id=$1 AND lease=$2",
        )
        .bind(self.id)
        .bind(self.lease)
        .execute(pool)
        .await?;
        Ok(())
    }

    async fn schedule_retry(
        &self,
        pool: &PgPool,
        status: Option<StatusCode>,
    ) -> Result<(), sqlx::Error> {
        if let Some(code) = status {
            tracing::warn!(status = %code, "Web Push service returned non-success status");
        }
        let _ = sqlx::query(
            "UPDATE push_devices SET attempts=least(attempts+1,7),lease=NULL,
             available_at=now()+(interval '30 seconds' * (1 << least(attempts,7))) WHERE id=$1 AND lease=$2",
        )
        .bind(self.id)
        .bind(self.lease)
        .execute(pool)
        .await?;
        Ok(())
    }
}
