mod channels;
pub(in crate::infrastructure::postgres) mod mentions;
pub(in crate::infrastructure) mod summary;
pub(in crate::infrastructure::postgres) mod tasks;
pub(in crate::infrastructure::postgres) mod team;

use serde_json::{Map, Value, json};
use sqlx::{FromRow, Postgres, Transaction};
use std::collections::BTreeMap;
use uuid::Uuid;

pub(in crate::infrastructure::postgres) type Tx = Transaction<'static, Postgres>;
type ChosenRecipients = BTreeMap<Uuid, (u8, &'static str)>;

pub(in crate::infrastructure) struct Delivery {
    pub recipient: Uuid,
    pub actor: Option<Uuid>,
    pub kind: &'static str,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub details: Value,
}

#[derive(Clone, FromRow)]
pub(in crate::infrastructure::postgres) struct TaskMeta {
    pub id: Uuid,
    pub project_id: Uuid,
    pub space_id: Uuid,
    pub task_key: String,
    pub title: String,
    pub created_by: Uuid,
    pub assignee_id: Option<Uuid>,
}

impl TaskMeta {
    pub(super) fn base_details(&self) -> Map<String, Value> {
        let mut map = Map::new();
        let _ = map.insert(String::from("task_id"), json!(self.id));
        let _ = map.insert(String::from("task_key"), json!(self.task_key));
        let _ = map.insert(String::from("title"), json!(self.title));
        map
    }
}

pub(in crate::infrastructure) async fn deliver(
    tx: &mut Tx,
    notice: Delivery,
) -> Result<(), sqlx::Error> {
    if notice.actor == Some(notice.recipient) || !recipient_eligible(tx, &notice).await? {
        return Ok(());
    }
    let position = next_inbox_position(tx, notice.recipient).await?;
    channels::enqueue_personal(tx, &notice).await?;
    insert_notification(tx, notice, position).await
}

async fn next_inbox_position(tx: &mut Tx, recipient: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO inbox_heads (user_id, position) VALUES ($1, 1)
         ON CONFLICT (user_id) DO UPDATE SET position = inbox_heads.position + 1
         RETURNING position",
    )
    .bind(recipient)
    .fetch_one(&mut **tx)
    .await
}

async fn insert_notification(
    tx: &mut Tx,
    notice: Delivery,
    position: i64,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "INSERT INTO notifications (recipient, position, kind, actor_id, space_id, project_id, details)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(notice.recipient)
    .bind(position)
    .bind(notice.kind)
    .bind(notice.actor)
    .bind(notice.space_id)
    .bind(notice.project_id)
    .bind(notice.details)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn recipient_eligible(tx: &mut Tx, notice: &Delivery) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM users WHERE id=$1 AND is_active)
            AND ($2::uuid IS NULL OR EXISTS(SELECT FROM space_members WHERE space_id=$2 AND user_id=$1))
            AND ($3::uuid IS NULL OR EXISTS(SELECT FROM project_members WHERE project_id=$3 AND user_id=$1))",
    )
    .bind(notice.recipient)
    .bind(notice.space_id)
    .bind(notice.project_id)
    .fetch_one(&mut **tx)
    .await
}

pub(in crate::infrastructure::postgres) async fn load_task_meta(
    tx: &mut Tx,
    task_id: Uuid,
) -> Result<TaskMeta, sqlx::Error> {
    sqlx::query_as(
        "SELECT t.id, t.project_id, p.space_id, p.key || '-' || t.number::text AS task_key,
                t.title, t.created_by, t.assignee_id
         FROM tasks t JOIN projects p ON p.id = t.project_id
         WHERE t.id = $1",
    )
    .bind(task_id)
    .fetch_one(&mut **tx)
    .await
}

pub(super) async fn subscribers_for_category(
    tx: &mut Tx,
    task_id: Uuid,
    category: &str,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT user_id FROM task_subscriptions
         WHERE task_id = $1 AND $2 = ANY(categories)
         ORDER BY user_id",
    )
    .bind(task_id)
    .bind(category)
    .fetch_all(&mut **tx)
    .await
}

pub(super) struct TaskAudience {
    pub actor: Option<Uuid>,
    pub event: &'static str,
    pub category: Option<&'static str>,
    pub direct: Vec<Uuid>,
    pub mentions: Vec<Uuid>,
    pub reply_author: Option<Uuid>,
    pub extra: Map<String, Value>,
}

pub(super) async fn notify_task(
    tx: &mut Tx,
    task: &TaskMeta,
    audience: TaskAudience,
) -> Result<(), sqlx::Error> {
    let chosen = collect_chosen(tx, task.id, &audience).await?;
    let mut details = task.base_details();
    details.extend(audience.extra);
    let payload = Value::Object(details);
    for (recipient, (_, kind)) in chosen {
        let delivery = Delivery {
            recipient,
            actor: audience.actor,
            kind,
            space_id: Some(task.space_id),
            project_id: Some(task.project_id),
            details: payload.clone(),
        };
        deliver(tx, delivery).await?;
    }
    Ok(())
}

async fn collect_chosen(
    tx: &mut Tx,
    task_id: Uuid,
    audience: &TaskAudience,
) -> Result<ChosenRecipients, sqlx::Error> {
    let mut chosen = ChosenRecipients::new();
    for &recipient in &audience.mentions {
        record_reason(&mut chosen, recipient, 1, "comment_mentioned");
    }
    if let Some(author) = audience.reply_author {
        record_reason(&mut chosen, author, 2, "comment_replied");
    }
    for &recipient in &audience.direct {
        record_reason(&mut chosen, recipient, 3, audience.event);
    }
    if let Some(category) = audience.category {
        for subscriber in subscribers_for_category(tx, task_id, category).await? {
            record_reason(&mut chosen, subscriber, 3, audience.event);
        }
    }
    Ok(chosen)
}

fn record_reason(chosen: &mut ChosenRecipients, recipient: Uuid, priority: u8, kind: &'static str) {
    if chosen
        .get(&recipient)
        .is_none_or(|&(existing, _)| priority < existing)
    {
        let _ = chosen.insert(recipient, (priority, kind));
    }
}
