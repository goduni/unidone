use super::PgInbox;
use crate::{
    application::shutdown::Shutdown,
    infrastructure::postgres::inbox_dispatch::{self, Delivery, TaskMeta},
};
use serde_json::{Map, Value, json};
use sqlx::FromRow;
use std::{sync::Weak, time::Duration};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

pub(super) fn start(inbox: Weak<PgInbox>, mut shutdown: Shutdown) {
    drop(tokio::spawn(async move {
        while !shutdown.is_triggered()
            && let Some(active) = inbox.upgrade()
        {
            let delivered = deliver(&active).await;
            drop(active);
            match delivered {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => {
                    tracing::error!(error = %error, "failed to deliver task timers");
                }
            }
            if shutdown.sleep(Duration::from_secs(2)).await {
                break;
            }
        }
    }));
}

async fn deliver(inbox: &PgInbox) -> Result<bool, sqlx::Error> {
    let personal = deliver_personal_timer(inbox).await?;
    let deadlines = deliver_deadline_timer(inbox).await?;
    Ok(personal || deadlines)
}

#[derive(FromRow)]
struct DueReminder {
    id: Uuid,
    owner_id: Uuid,
    project_id: Option<Uuid>,
    task_id: Option<Uuid>,
    title: Option<String>,
    remind_at: OffsetDateTime,
    note: Option<String>,
}

async fn next_due_reminder(
    tx: &mut inbox_dispatch::Tx,
) -> Result<Option<DueReminder>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, owner_id, project_id, task_id, title, remind_at, note
         FROM task_reminders WHERE remind_at <= now()
         ORDER BY remind_at, id LIMIT 1 FOR UPDATE SKIP LOCKED",
    )
    .fetch_optional(&mut **tx)
    .await
}

async fn deliver_personal_timer(inbox: &PgInbox) -> Result<bool, sqlx::Error> {
    let mut tx = inbox.pool.begin().await?;
    let Some(reminder) = next_due_reminder(&mut tx).await? else {
        return Ok(false);
    };
    let owner_id = reminder.owner_id;
    let linked = match resolve_linked_task(&mut tx, &reminder).await? {
        LinkState::Missing => {
            tx.rollback().await?;
            return Ok(false);
        }
        LinkState::Standalone => None,
        LinkState::Linked(found) => Some(found),
    };
    send_personal_reminder(&mut tx, &reminder, linked.as_ref()).await?;
    tx.commit().await?;
    inbox.events.inbox_changed(owner_id);
    Ok(true)
}

#[derive(FromRow)]
struct LinkedTask {
    space_id: Uuid,
    task_key: String,
    title: String,
}

#[derive(FromRow)]
struct DueTaskRow {
    id: Uuid,
    project_id: Uuid,
    due_at: Option<OffsetDateTime>,
}

#[derive(FromRow)]
struct DeadlineCandidate {
    user_id: Uuid,
    kind: String,
}

enum LinkState {
    Standalone,
    Linked(LinkedTask),
    Missing,
}

async fn resolve_linked_task(
    tx: &mut inbox_dispatch::Tx,
    reminder: &DueReminder,
) -> Result<LinkState, sqlx::Error> {
    let (Some(project_id), Some(task_id)) = (reminder.project_id, reminder.task_id) else {
        return Ok(LinkState::Standalone);
    };
    let found = lock_linked_task(tx, project_id, task_id).await?;
    Ok(found.map_or(LinkState::Missing, LinkState::Linked))
}

async fn send_personal_reminder(
    tx: &mut inbox_dispatch::Tx,
    reminder: &DueReminder,
    linked: Option<&LinkedTask>,
) -> Result<(), sqlx::Error> {
    let notice = Delivery {
        recipient: reminder.owner_id,
        actor: None,
        kind: "personal_reminder",
        space_id: linked.map(|row| row.space_id),
        project_id: reminder.project_id,
        details: reminder_details(reminder, linked),
    };
    inbox_dispatch::deliver(tx, notice).await?;
    let _ = sqlx::query("DELETE FROM task_reminders WHERE id=$1")
        .bind(reminder.id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn lock_linked_task(
    tx: &mut inbox_dispatch::Tx,
    project_id: Uuid,
    task_id: Uuid,
) -> Result<Option<LinkedTask>, sqlx::Error> {
    sqlx::query_as(
        "SELECT p.space_id, p.key || '-' || t.number::text AS task_key, t.title
         FROM spaces s JOIN projects p ON p.space_id = s.id JOIN tasks t ON t.project_id = p.id
         WHERE p.id = $1 AND t.id = $2
         FOR SHARE OF s, p, t SKIP LOCKED",
    )
    .bind(project_id)
    .bind(task_id)
    .fetch_optional(&mut **tx)
    .await
}

fn reminder_details(reminder: &DueReminder, linked: Option<&LinkedTask>) -> Value {
    let mut map = Map::new();
    if let Some(task_id) = reminder.task_id {
        let _ = map.insert(String::from("task_id"), json!(task_id));
    }
    if let Some(found) = linked {
        let _ = map.insert(String::from("task_key"), json!(found.task_key));
    }
    let title = reminder
        .title
        .as_deref()
        .or_else(|| linked.map(|found| found.title.as_str()));
    if let Some(label) = title {
        let _ = map.insert(String::from("title"), json!(label));
    }
    let _ = map.insert(String::from("note"), json!(reminder.note));
    let _ = map.insert(
        String::from("remind_at"),
        json!(reminder.remind_at.format(&Rfc3339).ok()),
    );
    Value::Object(map)
}

const FIND_DUE_TASK: &str = "
WITH candidates(task_id, project_id, user_id, kind, column_id) AS (
    SELECT t.id, t.project_id, t.assignee_id,
           CASE WHEN t.due_at <= now() THEN 'task_overdue' ELSE 'deadline_approaching' END,
           t.column_id
    FROM tasks t
    WHERE t.assignee_id IS NOT NULL AND t.due_at <= now() + interval '24 hours'
      AND (t.due_at <= now() OR NOT EXISTS (
          SELECT FROM task_subscriptions s
          WHERE s.task_id = t.id AND s.user_id = t.assignee_id AND s.warning_minutes IS NOT NULL
      ))
    UNION ALL
    SELECT t.id, t.project_id, s.user_id, 'deadline_approaching', t.column_id
    FROM task_subscriptions s JOIN tasks t ON t.id = s.task_id
    WHERE s.warning_minutes IS NOT NULL AND t.due_at > now()
      AND t.due_at <= now() + s.warning_minutes * interval '1 minute'
)
SELECT task.id, task.project_id, task.due_at
FROM tasks task
WHERE EXISTS (
    SELECT FROM candidates d
    JOIN board_columns c ON c.id = d.column_id AND NOT c.is_complete
    JOIN projects p ON p.id = d.project_id AND p.archived_at IS NULL
    JOIN project_members pm ON pm.project_id = d.project_id AND pm.user_id = d.user_id
    JOIN users u ON u.id = d.user_id AND u.is_active
    WHERE d.task_id = task.id
      AND NOT EXISTS (
          SELECT FROM deadline_deliveries sent
          WHERE sent.task_id = d.task_id AND sent.user_id = d.user_id AND sent.kind = d.kind
      )
)
ORDER BY task.due_at, task.id
LIMIT 1 FOR UPDATE SKIP LOCKED";

const TASK_DEADLINE_CANDIDATES: &str = "
WITH candidates(user_id, kind) AS (
    SELECT t.assignee_id,
           CASE WHEN t.due_at <= now() THEN 'task_overdue' ELSE 'deadline_approaching' END
    FROM tasks t
    WHERE t.id = $1 AND t.assignee_id IS NOT NULL AND t.due_at <= now() + interval '24 hours'
      AND (t.due_at <= now() OR NOT EXISTS (
          SELECT FROM task_subscriptions s
          WHERE s.task_id = t.id AND s.user_id = t.assignee_id AND s.warning_minutes IS NOT NULL
      ))
    UNION ALL
    SELECT s.user_id, 'deadline_approaching'
    FROM task_subscriptions s JOIN tasks t ON t.id = s.task_id
    WHERE t.id = $1 AND s.warning_minutes IS NOT NULL AND t.due_at > now()
      AND t.due_at <= now() + s.warning_minutes * interval '1 minute'
)
SELECT DISTINCT d.user_id, d.kind
FROM candidates d
JOIN tasks t ON t.id = $1
JOIN board_columns c ON c.id = t.column_id AND NOT c.is_complete
JOIN projects p ON p.id = t.project_id AND p.archived_at IS NULL
JOIN project_members pm ON pm.project_id = t.project_id AND pm.user_id = d.user_id
JOIN users u ON u.id = d.user_id AND u.is_active
WHERE NOT EXISTS (
    SELECT FROM deadline_deliveries sent
    WHERE sent.task_id = $1 AND sent.user_id = d.user_id AND sent.kind = d.kind
)
ORDER BY d.user_id, d.kind";

struct DueDeadline {
    task_id: Uuid,
    project_id: Uuid,
    due_at: OffsetDateTime,
}

async fn deliver_deadline_timer(inbox: &PgInbox) -> Result<bool, sqlx::Error> {
    let mut tx = inbox.pool.begin().await?;
    let Some(due) = next_due_task(&mut tx).await? else {
        return Ok(false);
    };
    if !lock_project_scope(&mut tx, due.project_id).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    let recipients = deliver_task_deadlines(&mut tx, due.task_id, due.due_at).await?;
    tx.commit().await?;
    for user_id in &recipients {
        inbox.events.inbox_changed(*user_id);
    }
    Ok(!recipients.is_empty())
}

async fn next_due_task(tx: &mut inbox_dispatch::Tx) -> Result<Option<DueDeadline>, sqlx::Error> {
    let found: Option<DueTaskRow> = sqlx::query_as(FIND_DUE_TASK)
        .fetch_optional(&mut **tx)
        .await?;
    Ok(found.and_then(|row| {
        row.due_at.map(|due_at| DueDeadline {
            task_id: row.id,
            project_id: row.project_id,
            due_at,
        })
    }))
}

async fn lock_project_scope(
    tx: &mut inbox_dispatch::Tx,
    project_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM projects p JOIN spaces s ON s.id = p.space_id
         WHERE p.id = $1 FOR SHARE OF s, p SKIP LOCKED",
    )
    .bind(project_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(locked.is_some())
}

async fn deliver_task_deadlines(
    tx: &mut inbox_dispatch::Tx,
    task_id: Uuid,
    due_at: OffsetDateTime,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let task: TaskMeta = inbox_dispatch::load_task_meta(tx, task_id).await?;
    let candidates: Vec<DeadlineCandidate> = sqlx::query_as(TASK_DEADLINE_CANDIDATES)
        .bind(task_id)
        .fetch_all(&mut **tx)
        .await?;
    let mut recipients = Vec::new();
    for candidate in candidates {
        if deliver_one_deadline(tx, &task, &candidate, due_at).await? {
            recipients.push(candidate.user_id);
        }
    }
    Ok(recipients)
}

async fn deliver_one_deadline(
    tx: &mut inbox_dispatch::Tx,
    task: &TaskMeta,
    candidate: &DeadlineCandidate,
    due_at: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    let kind = if candidate.kind == "task_overdue" {
        "task_overdue"
    } else {
        "deadline_approaching"
    };
    if !record_deadline_delivery(tx, task.id, candidate.user_id, kind).await? {
        return Ok(false);
    }
    if kind == "task_overdue" {
        dismiss_approaching_notice(tx, candidate.user_id, task).await?;
    }
    let notice = inbox_dispatch::tasks::DeadlineNotice {
        recipient: candidate.user_id,
        kind,
        due_at,
    };
    inbox_dispatch::tasks::deadline_notice(tx, task, &notice).await?;
    Ok(true)
}

async fn dismiss_approaching_notice(
    tx: &mut inbox_dispatch::Tx,
    recipient: Uuid,
    task: &TaskMeta,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE notifications SET read_at = clock_timestamp()
         WHERE project_id = $1
           AND recipient = $2
           AND read_at IS NULL
           AND kind = 'deadline_approaching'
           AND details->>'task_id' = $3",
    )
    .bind(task.project_id)
    .bind(recipient)
    .bind(task.id.to_string())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn record_deadline_delivery(
    tx: &mut inbox_dispatch::Tx,
    task_id: Uuid,
    user_id: Uuid,
    kind: &str,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query(
        "INSERT INTO deadline_deliveries (task_id, user_id, kind)
         VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(task_id)
    .bind(user_id)
    .bind(kind)
    .execute(&mut **tx)
    .await?;
    Ok(inserted.rows_affected() == 1)
}
