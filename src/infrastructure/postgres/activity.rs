use super::{inbox_dispatch::tasks::TaskSnapshot, projects::access::Write};
use crate::TaskPriority;
use crate::application::{
    comments::{Author, TimelineKey, format_timeline_cursor},
    projects::ProjectFailure,
    tasks::{ActivityEvent, ActivityPage, ActivityPageRequest, TaskActivity},
};
use serde_json::Value;
use sqlx::FromRow;
use std::collections::HashMap;
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) struct LabelDelta {
    pub added: Vec<Uuid>,
    pub removed: Vec<Uuid>,
}

pub(super) struct TaskState<'snap> {
    pub snapshot: &'snap TaskSnapshot,
    pub priority: TaskPriority,
}

pub(super) struct TaskChange<'snap> {
    pub task_id: Uuid,
    pub actor_id: Uuid,
    pub before: TaskState<'snap>,
    pub after: TaskState<'snap>,
    pub labels: Option<LabelDelta>,
}

#[derive(FromRow)]
struct ActivityRow {
    id: Uuid,
    kind: String,
    actor_id: Uuid,
    login: String,
    name: String,
    is_bot: bool,
    details: Value,
    created_at: OffsetDateTime,
}

impl ActivityRow {
    fn into_activity(self) -> TaskActivity {
        TaskActivity {
            id: self.id,
            kind: self.kind,
            actor: Author {
                user_id: self.actor_id,
                login: self.login,
                name: self.name,
                is_bot: self.is_bot,
            },
            details: self.details,
            created_at: self.created_at,
        }
    }
}

pub(super) async fn page(
    tx: &mut Write,
    task_id: Uuid,
    request: &ActivityPageRequest,
) -> Result<ActivityPage, ProjectFailure> {
    let limit = request.limit()?;
    let start = request.start()?;
    let mut rows = fetch_timeline(tx, task_id, limit, start).await?;
    let has_more = rows.len() > usize::from(limit);
    rows.truncate(usize::from(limit));
    let activities: Vec<TaskActivity> = rows.into_iter().map(ActivityRow::into_activity).collect();
    let next_cursor = has_more.then(|| {
        activities
            .last()
            .map(|tail| format_timeline_cursor(tail.created_at, tail.id))
    });
    Ok(ActivityPage {
        activities,
        next_cursor: next_cursor.flatten(),
    })
}

async fn fetch_timeline(
    tx: &mut Write,
    task_id: Uuid,
    limit: u8,
    start: Option<TimelineKey>,
) -> Result<Vec<ActivityRow>, ProjectFailure> {
    sqlx::query_as::<_, ActivityRow>(
        "SELECT a.id, a.kind, a.actor_id, u.login, u.name, u.is_bot, a.details, a.created_at
         FROM task_activities a
         JOIN users u ON u.id = a.actor_id
         WHERE a.task_id = $1
           AND ($2::timestamptz IS NULL OR (a.created_at, a.id) < ($2, $3::uuid))
         ORDER BY a.created_at DESC, a.id DESC
         LIMIT $4",
    )
    .bind(task_id)
    .bind(start.map(|pair| pair.0))
    .bind(start.map(|pair| pair.1))
    .bind(i64::from(limit.saturating_add(1)))
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("list task activity"))
}

pub(super) async fn record_event(
    tx: &mut Write,
    task_id: Uuid,
    actor_id: Uuid,
    event: &ActivityEvent<'_>,
) -> Result<(), ProjectFailure> {
    let _ = sqlx::query(
        "INSERT INTO task_activities (task_id, actor_id, kind, details)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(task_id)
    .bind(actor_id)
    .bind(event.kind())
    .bind(event.details())
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("record task activity"))?;
    Ok(())
}

pub(super) async fn record_edit(
    tx: &mut Write,
    change: &TaskChange<'_>,
) -> Result<(), ProjectFailure> {
    record_title_and_description(tx, change).await?;
    record_status_change(tx, change).await?;
    record_assignee_change(tx, change).await?;
    record_priority_and_due(tx, change).await?;
    if let Some(labels) = &change.labels {
        record_label_changes(tx, change.task_id, change.actor_id, labels).await?;
    }
    Ok(())
}

async fn record_title_and_description(
    tx: &mut Write,
    change: &TaskChange<'_>,
) -> Result<(), ProjectFailure> {
    let (before, after) = (change.before.snapshot, change.after.snapshot);
    if before.title != after.title {
        let event = ActivityEvent::TitleChanged {
            from: &before.title,
            to: &after.title,
        };
        record_event(tx, change.task_id, change.actor_id, &event).await?;
    }
    if before.description != after.description {
        let event = ActivityEvent::DescriptionChanged {
            cleared: after.description.is_none(),
        };
        record_event(tx, change.task_id, change.actor_id, &event).await?;
    }
    Ok(())
}

const COLUMNS_QUERY: &str = "SELECT id, name FROM board_columns WHERE id = ANY($1)";
const USERS_QUERY: &str = "SELECT id, name FROM users WHERE id = ANY($1)";
const LABELS_QUERY: &str = "SELECT id, name FROM project_labels WHERE id = ANY($1)";

async fn record_status_change(
    tx: &mut Write,
    change: &TaskChange<'_>,
) -> Result<(), ProjectFailure> {
    let (from_col, to_col) = (
        change.before.snapshot.column_id,
        change.after.snapshot.column_id,
    );
    if from_col == to_col {
        return Ok(());
    }
    let names = fetch_names(tx, COLUMNS_QUERY, &[from_col, to_col], "read column names").await?;
    let event = ActivityEvent::StatusChanged {
        from: names.get(&from_col).map(String::as_str),
        to: names.get(&to_col).map(String::as_str),
    };
    record_event(tx, change.task_id, change.actor_id, &event).await
}

async fn record_assignee_change(
    tx: &mut Write,
    change: &TaskChange<'_>,
) -> Result<(), ProjectFailure> {
    let (from_id, to_id) = (
        change.before.snapshot.assignee_id,
        change.after.snapshot.assignee_id,
    );
    if from_id == to_id {
        return Ok(());
    }
    let ids: Vec<Uuid> = [from_id, to_id].into_iter().flatten().collect();
    let names = fetch_names(tx, USERS_QUERY, &ids, "read user names").await?;
    let event = ActivityEvent::AssigneeChanged {
        from_name: from_id.and_then(|id| names.get(&id).map(String::as_str)),
        to_name: to_id.and_then(|id| names.get(&id).map(String::as_str)),
    };
    record_event(tx, change.task_id, change.actor_id, &event).await
}

async fn record_priority_and_due(
    tx: &mut Write,
    change: &TaskChange<'_>,
) -> Result<(), ProjectFailure> {
    if change.before.priority != change.after.priority {
        let event = ActivityEvent::PriorityChanged {
            from: change.before.priority,
            to: change.after.priority,
        };
        record_event(tx, change.task_id, change.actor_id, &event).await?;
    }
    if change.before.snapshot.due_at != change.after.snapshot.due_at {
        let event = ActivityEvent::DueChanged {
            from: change.before.snapshot.due_at,
            to: change.after.snapshot.due_at,
        };
        record_event(tx, change.task_id, change.actor_id, &event).await?;
    }
    Ok(())
}

async fn record_label_changes(
    tx: &mut Write,
    task_id: Uuid,
    actor_id: Uuid,
    labels: &LabelDelta,
) -> Result<(), ProjectFailure> {
    if labels.added.is_empty() && labels.removed.is_empty() {
        return Ok(());
    }
    let mut ids = labels.added.clone();
    ids.extend(&labels.removed);
    let names = fetch_names(tx, LABELS_QUERY, &ids, "read label names").await?;
    let event = ActivityEvent::LabelsChanged {
        added: resolve_names(&labels.added, &names),
        removed: resolve_names(&labels.removed, &names),
    };
    record_event(tx, task_id, actor_id, &event).await
}

fn resolve_names(ids: &[Uuid], names: &HashMap<Uuid, String>) -> Vec<String> {
    ids.iter().filter_map(|id| names.get(id).cloned()).collect()
}

async fn fetch_names(
    tx: &mut Write,
    query: &'static str,
    ids: &[Uuid],
    operation: &'static str,
) -> Result<HashMap<Uuid, String>, ProjectFailure> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, (Uuid, String)>(query)
        .bind(ids)
        .fetch_all(&mut **tx)
        .await
        .map_err(ProjectFailure::storage(operation))?;
    Ok(rows.into_iter().collect())
}
