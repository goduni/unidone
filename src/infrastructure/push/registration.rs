use sqlx::{FromRow, PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) type Tx = Transaction<'static, Postgres>;

const MAX_ACTIVE_DEVICES: i64 = 32;

pub(super) enum Outcome {
    Registered,
    Conflict,
    LimitReached,
}

#[derive(FromRow)]
struct DeviceRow {
    id: Uuid,
    user_id: Uuid,
    delivered_through: i64,
    pending_position: Option<i64>,
    retired_at: Option<OffsetDateTime>,
}

struct Rotation<'endpoint> {
    actor: Uuid,
    address: &'endpoint str,
    previous: &'endpoint str,
    existing: Option<DeviceRow>,
}

pub(super) async fn register(
    pool: &PgPool,
    actor: Uuid,
    device: &super::Registration,
) -> Result<Outcome, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let outcome = register_in_tx(&mut tx, actor, device).await?;
    tx.commit().await?;
    Ok(outcome)
}

pub(super) async fn register_in_tx(
    tx: &mut Tx,
    actor: Uuid,
    device: &super::Registration,
) -> Result<Outcome, sqlx::Error> {
    let _ = sqlx::query("SELECT id FROM users WHERE id=$1 FOR UPDATE")
        .bind(actor)
        .execute(&mut **tx)
        .await?;
    let Some(previous) = device.previous_endpoint.as_deref() else {
        return register_target(tx, actor, &device.endpoint, None).await;
    };
    register_with_previous(tx, actor, device, previous).await
}

async fn register_with_previous(
    tx: &mut Tx,
    actor: Uuid,
    device: &super::Registration,
    previous: &str,
) -> Result<Outcome, sqlx::Error> {
    let prior_retired: Option<bool> = sqlx::query_scalar(
        "SELECT retired_at IS NOT NULL FROM push_devices
         WHERE user_id=$1 AND endpoint=$2 FOR UPDATE",
    )
    .bind(actor)
    .bind(previous)
    .fetch_optional(&mut **tx)
    .await?;
    match prior_retired {
        None if device.resume => register_target(tx, actor, &device.endpoint, None).await,
        Some(true) if exceeds_limit_on_reactivate(tx, actor, &device.endpoint).await? => {
            Ok(Outcome::LimitReached)
        }
        _ => register_target(tx, actor, &device.endpoint, Some(previous)).await,
    }
}

async fn exceeds_limit_on_reactivate(
    tx: &mut Tx,
    actor: Uuid,
    address: &str,
) -> Result<bool, sqlx::Error> {
    let already_active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM push_devices WHERE user_id=$1 AND endpoint=$2 AND retired_at IS NULL)",
    )
    .bind(actor)
    .bind(address)
    .fetch_one(&mut **tx)
    .await?;
    if already_active {
        return Ok(false);
    }
    Ok(active_device_count(tx, actor).await? >= MAX_ACTIVE_DEVICES)
}

async fn active_device_count(tx: &mut Tx, actor: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM push_devices WHERE user_id=$1 AND retired_at IS NULL")
        .bind(actor)
        .fetch_one(&mut **tx)
        .await
}

async fn load_endpoint(tx: &mut Tx, address: &str) -> Result<Option<DeviceRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, delivered_through, pending_position, retired_at
         FROM push_devices WHERE endpoint=$1 FOR UPDATE",
    )
    .bind(address)
    .fetch_optional(&mut **tx)
    .await
}

async fn register_target(
    tx: &mut Tx,
    actor: Uuid,
    address: &str,
    previous: Option<&str>,
) -> Result<Outcome, sqlx::Error> {
    let existing = load_endpoint(tx, address).await?;
    if existing.as_ref().is_some_and(|row| row.user_id != actor) {
        return Ok(Outcome::Conflict);
    }
    if let Some(prev) = previous.filter(|prev| *prev != address) {
        return rotate_endpoint(tx, Rotation::new(actor, address, prev, existing)).await;
    }
    match existing {
        Some(row) => Ok(outcome_for_row(&row)),
        None if previous.is_some() => Ok(Outcome::Conflict),
        None => insert_new_device(tx, actor, address).await,
    }
}

impl<'endpoint> Rotation<'endpoint> {
    const fn new(
        actor: Uuid,
        address: &'endpoint str,
        previous: &'endpoint str,
        existing: Option<DeviceRow>,
    ) -> Self {
        Self {
            actor,
            address,
            previous,
            existing,
        }
    }
}

const fn outcome_for_row(row: &DeviceRow) -> Outcome {
    if row.retired_at.is_none() {
        Outcome::Registered
    } else {
        Outcome::Conflict
    }
}

async fn rotate_endpoint(tx: &mut Tx, rotation: Rotation<'_>) -> Result<Outcome, sqlx::Error> {
    let prior_row = load_prior_endpoint(tx, rotation.actor, rotation.previous).await?;
    let Some(mut found) = prior_row else {
        return Ok(rotation
            .existing
            .as_ref()
            .map_or(Outcome::Conflict, outcome_for_row));
    };
    if let Some(target) = rotation.existing {
        merge_rotated_row(tx, &mut found, &target).await?;
    }
    save_rotated_row(tx, &found, rotation.address).await?;
    Ok(Outcome::Registered)
}

async fn load_prior_endpoint(
    tx: &mut Tx,
    actor: Uuid,
    previous: &str,
) -> Result<Option<DeviceRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, delivered_through, pending_position, retired_at
         FROM push_devices WHERE user_id=$1 AND endpoint=$2 FOR UPDATE",
    )
    .bind(actor)
    .bind(previous)
    .fetch_optional(&mut **tx)
    .await
}

async fn merge_rotated_row(
    tx: &mut Tx,
    found: &mut DeviceRow,
    target: &DeviceRow,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query("DELETE FROM push_devices WHERE id=$1")
        .bind(target.id)
        .execute(&mut **tx)
        .await?;
    found.pending_position = max_opt(found.pending_position, target.pending_position);
    found.delivered_through = found.delivered_through.min(target.delivered_through);
    Ok(())
}

async fn save_rotated_row(
    tx: &mut Tx,
    found: &DeviceRow,
    address: &str,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE push_devices
         SET endpoint=$2, delivered_through=$3, pending_position=$4,
             lease=NULL, retired_at=NULL, available_at=now(), attempts=0
         WHERE id=$1",
    )
    .bind(found.id)
    .bind(address)
    .bind(found.delivered_through)
    .bind(found.pending_position)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_new_device(
    tx: &mut Tx,
    actor: Uuid,
    address: &str,
) -> Result<Outcome, sqlx::Error> {
    if active_device_count(tx, actor).await? >= MAX_ACTIVE_DEVICES {
        return Ok(Outcome::LimitReached);
    }
    let inserted = sqlx::query(
        "INSERT INTO push_devices (user_id, endpoint, delivered_through)
         VALUES ($1, $2, coalesce((SELECT position FROM inbox_heads WHERE user_id=$1), 0))
         ON CONFLICT (endpoint) DO NOTHING",
    )
    .bind(actor)
    .bind(address)
    .execute(&mut **tx)
    .await?;
    if inserted.rows_affected() == 1 {
        Ok(Outcome::Registered)
    } else {
        Ok(Outcome::Conflict)
    }
}

fn max_opt(left: Option<i64>, right: Option<i64>) -> Option<i64> {
    match (left, right) {
        (Some(first), Some(second)) => Some(first.max(second)),
        (Some(first), None) => Some(first),
        (None, Some(second)) => Some(second),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Outcome, Tx, register_in_tx};
    use crate::infrastructure::{
        postgres::inbox_dispatch::{self, Delivery},
        push::Registration,
    };
    use serde_json::json;
    use sqlx::{PgPool, Row as _};
    use std::env;
    use uuid::Uuid;

    async fn seed_user_and_devices(tx: &mut Tx) -> Uuid {
        let owner = Uuid::new_v4();
        let login = format!("push_{}", owner.simple());
        let user_sql =
            "INSERT INTO users (id, name, login, password_hash) VALUES ($1, 'Push', $2, 'hash')";
        let _ = sqlx::query(user_sql)
            .bind(owner)
            .bind(&login)
            .execute(&mut **tx)
            .await
            .expect("user");
        let dev_sql = "INSERT INTO push_devices(user_id,endpoint,delivered_through,available_at)
             VALUES($1,'old-test',0,'infinity'),($1,'new-test',0,'-infinity')";
        let _ = sqlx::query(dev_sql)
            .bind(owner)
            .execute(&mut **tx)
            .await
            .expect("devices");
        owner
    }

    async fn deliver_and_mark_read(tx: &mut Tx, owner: Uuid) -> i64 {
        let notice = Delivery {
            recipient: owner,
            actor: None,
            kind: "personal_reminder",
            space_id: None,
            project_id: None,
            details: json!({}),
        };
        inbox_dispatch::deliver(tx, notice).await.expect("deliver");
        let (_, claimed_pos) = claim_once(tx).await;
        let _ = sqlx::query("UPDATE notifications SET read_at=now() WHERE recipient=$1")
            .bind(owner)
            .execute(&mut **tx)
            .await
            .expect("mark read");
        claimed_pos
    }

    async fn claim_once(tx: &mut Tx) -> (String, i64) {
        let row = sqlx::query(include_str!("claim.sql"))
            .fetch_one(&mut **tx)
            .await
            .expect("claim delivery");
        (row.get("endpoint"), row.get("position"))
    }

    #[tokio::test]
    #[ignore = "requires migrated PostgreSQL"]
    async fn rotated_push_endpoint_retries_an_already_read_notification() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("AUTH_TEST_DATABASE_URL");
        let pool = PgPool::connect(&url).await.expect("test database");
        let mut tx = pool.begin().await.expect("start fixture");
        let owner = seed_user_and_devices(&mut tx).await;
        let claimed_pos = deliver_and_mark_read(&mut tx, owner).await;
        let request = Registration {
            endpoint: String::from("new-test"),
            previous_endpoint: Some(String::from("old-test")),
            resume: false,
        };
        let outcome = register_in_tx(&mut tx, owner, &request)
            .await
            .expect("rotate");
        assert!(matches!(outcome, Outcome::Registered), "rotation succeeded");
        let (retry_endpoint, retry_pos) = claim_once(&mut tx).await;
        assert_eq!(
            (claimed_pos, retry_endpoint.as_str()),
            (retry_pos, "new-test")
        );
        tx.rollback().await.expect("discard fixture");
    }
}
