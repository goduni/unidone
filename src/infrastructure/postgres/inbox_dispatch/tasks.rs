use super::{
    Delivery, TaskAudience, TaskMeta, Tx,
    channels::{TeamEvent, enqueue_team},
    deliver, load_task_meta, notify_task,
};
use serde_json::{Map, Value, json};
use sqlx::FromRow;
use std::collections::{BTreeMap, BTreeSet};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

type ReasonMap = BTreeMap<u8, &'static str>;
type UpdateAudience = BTreeMap<Uuid, ReasonMap>;
type CreationAudience = BTreeMap<Uuid, Vec<&'static str>>;

pub(in crate::infrastructure::postgres) struct TaskSnapshot {
    pub title: String,
    pub description: Option<String>,
    pub assignee_id: Option<Uuid>,
    pub column_id: Uuid,
    pub due_at: Option<OffsetDateTime>,
}

pub(in crate::infrastructure::postgres) struct TaskDiff<'snap> {
    pub before: &'snap TaskSnapshot,
    pub after: &'snap TaskSnapshot,
}

pub(in crate::infrastructure::postgres) struct CreatedTaskNotice {
    pub actor: Uuid,
    pub task_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub due_at: Option<OffsetDateTime>,
}

pub(in crate::infrastructure::postgres) struct CommentCreatedNotice<'mentions> {
    pub task_id: Uuid,
    pub comment_id: Uuid,
    pub author_id: Uuid,
    pub mentions: &'mentions [Uuid],
    pub reply_to_id: Option<Uuid>,
}

pub(in crate::infrastructure::postgres) struct CommentEditNotice<'mentions> {
    pub actor: Uuid,
    pub task_id: Uuid,
    pub comment_id: Uuid,
    pub previous: &'mentions [Uuid],
    pub current: &'mentions [Uuid],
}

pub(in crate::infrastructure::postgres) struct CommentRemovedNotice {
    pub actor: Uuid,
    pub task_id: Uuid,
    pub comment_id: Uuid,
    pub author_id: Uuid,
}

pub(in crate::infrastructure::postgres) struct AttachmentNotice<'name> {
    pub actor: Uuid,
    pub task_id: Uuid,
    pub attachment_id: Uuid,
    pub event: &'static str,
    pub file_name: &'name str,
}

pub(in crate::infrastructure::postgres) struct DeadlineNotice {
    pub recipient: Uuid,
    pub kind: &'static str,
    pub due_at: OffsetDateTime,
}

#[derive(Clone, Copy)]
struct CompletionFlags {
    was_done: bool,
    now_done: bool,
}

#[derive(FromRow)]
struct SubscriptionRow {
    user_id: Uuid,
    categories: Vec<String>,
    warning_minutes: Option<i32>,
}

pub(in crate::infrastructure::postgres) async fn created(
    tx: &mut Tx,
    notice: &CreatedTaskNotice,
) -> Result<(), sqlx::Error> {
    let task = load_task_meta(tx, notice.task_id).await?;
    let parent = load_optional_meta(tx, notice.parent_id).await?;
    let audience = creation_audience(tx, &task, notice.parent_id).await?;
    let context = CreationContext {
        task: &task,
        parent: parent.as_ref(),
        notice,
    };
    deliver_creation_audience(tx, &context, audience).await?;
    let team_notice = TaskTeamNotice {
        task: &task,
        actor: Some(notice.actor),
        kind: "task_created",
    };
    enqueue_task_team(tx, &team_notice, task.base_details()).await
}

struct CreationContext<'meta> {
    task: &'meta TaskMeta,
    parent: Option<&'meta TaskMeta>,
    notice: &'meta CreatedTaskNotice,
}

struct TaskTeamNotice<'meta> {
    task: &'meta TaskMeta,
    actor: Option<Uuid>,
    kind: &'static str,
}

async fn deliver_creation_audience(
    tx: &mut Tx,
    context: &CreationContext<'_>,
    audience: CreationAudience,
) -> Result<(), sqlx::Error> {
    for (recipient, reasons) in audience {
        let kind = reasons.first().copied().unwrap_or("task_assigned");
        let detail = creation_detail(context.task, context.parent, context.notice, &reasons);
        let delivery = Delivery {
            recipient,
            actor: Some(context.notice.actor),
            kind,
            space_id: Some(context.task.space_id),
            project_id: Some(context.task.project_id),
            details: Value::Object(detail),
        };
        deliver(tx, delivery).await?;
    }
    Ok(())
}

async fn enqueue_task_team(
    tx: &mut Tx,
    notice: &TaskTeamNotice<'_>,
    details: Map<String, Value>,
) -> Result<(), sqlx::Error> {
    let payload = Value::Object(details);
    let event = TeamEvent {
        space_id: notice.task.space_id,
        project_id: Some(notice.task.project_id),
        actor: notice.actor,
        kind: notice.kind,
        details: &payload,
    };
    enqueue_team(tx, &event).await
}

async fn load_optional_meta(
    tx: &mut Tx,
    task_id: Option<Uuid>,
) -> Result<Option<TaskMeta>, sqlx::Error> {
    match task_id {
        Some(id) => Ok(Some(load_task_meta(tx, id).await?)),
        None => Ok(None),
    }
}

fn creation_detail(
    task: &TaskMeta,
    parent: Option<&TaskMeta>,
    notice: &CreatedTaskNotice,
    reasons: &[&'static str],
) -> Map<String, Value> {
    let lead = reasons.first().copied().unwrap_or("task_assigned");
    let due_json = notice.due_at.as_ref().and_then(format_rfc3339);
    let mut detail = if lead == "task_assigned" {
        let mut map = task.base_details();
        let _ = map.insert(String::from("due_at"), json!(due_json));
        let _ = map.insert(String::from("parent_id"), json!(notice.parent_id));
        map
    } else {
        let mut map = parent.map_or_else(Map::new, TaskMeta::base_details);
        let _ = map.insert(String::from("subtask_id"), json!(task.id));
        map
    };
    let _ = detail.insert(String::from("changes"), json!(reasons));
    detail
}

async fn creation_audience(
    tx: &mut Tx,
    task: &TaskMeta,
    parent_id: Option<Uuid>,
) -> Result<CreationAudience, sqlx::Error> {
    let mut grouped: CreationAudience = BTreeMap::new();
    if let Some(assignee) = task.assignee_id {
        grouped.entry(assignee).or_default().push("task_assigned");
    }
    if let Some(pid) = parent_id {
        for sub in super::subscribers_for_category(tx, pid, "subtasks").await? {
            grouped.entry(sub).or_default().push("subtask_created");
        }
    }
    Ok(grouped)
}

pub(in crate::infrastructure::postgres) struct ColumnTarget {
    pub project: Uuid,
    pub board: Uuid,
    pub column: Uuid,
}

const DISMISS_FORMER_ASSIGNEE_SQL: &str = "
UPDATE notifications SET read_at = clock_timestamp()
WHERE project_id = $1
  AND recipient = $2
  AND read_at IS NULL
  AND details->>'task_id' = $3
  AND (
    kind = 'task_overdue'
    OR (
      kind = 'deadline_approaching'
      AND NOT EXISTS (
        SELECT FROM task_subscriptions s
        WHERE s.task_id = $4 AND s.user_id = $2 AND s.warning_minutes IS NOT NULL
      )
    )
  )";

pub(in crate::infrastructure::postgres) async fn dismiss_deadline_timers(
    tx: &mut Tx,
    project_id: Uuid,
    task_id: Uuid,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE notifications SET read_at = clock_timestamp()
         WHERE project_id = $1
           AND read_at IS NULL
           AND kind IN ('deadline_approaching', 'task_overdue')
           AND details->>'task_id' = $2",
    )
    .bind(project_id)
    .bind(task_id.to_string())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn dismiss_column_deadline_timers(
    tx: &mut Tx,
    target: ColumnTarget,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE notifications n SET read_at = clock_timestamp()
         FROM tasks t
         WHERE t.project_id = $1
           AND t.board_id = $2
           AND t.column_id = $3
           AND n.project_id = $1
           AND n.read_at IS NULL
           AND n.kind IN ('deadline_approaching', 'task_overdue')
           AND n.details->>'task_id' = t.id::text",
    )
    .bind(target.project)
    .bind(target.board)
    .bind(target.column)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn dismiss_project_deadline_timers(
    tx: &mut Tx,
    project_id: Uuid,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE notifications SET read_at = clock_timestamp()
         WHERE project_id = $1
           AND read_at IS NULL
           AND kind IN ('deadline_approaching', 'task_overdue')",
    )
    .bind(project_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn dismiss_former_assignee_timers(
    tx: &mut Tx,
    project_id: Uuid,
    task_id: Uuid,
    previous_assignee: Uuid,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(DISMISS_FORMER_ASSIGNEE_SQL)
        .bind(project_id)
        .bind(previous_assignee)
        .bind(task_id.to_string())
        .bind(task_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn sync_deadline_timers(
    tx: &mut Tx,
    task: &TaskMeta,
    diff: &TaskDiff<'_>,
    flags: CompletionFlags,
) -> Result<(), sqlx::Error> {
    let due_changed = diff.before.due_at != diff.after.due_at;
    if due_changed {
        let _ = sqlx::query("DELETE FROM deadline_deliveries WHERE task_id=$1")
            .bind(task.id)
            .execute(&mut **tx)
            .await?;
    }
    if due_changed || (!flags.was_done && flags.now_done) {
        return dismiss_deadline_timers(tx, task.project_id, task.id).await;
    }
    if let Some(prev) = diff.before.assignee_id
        && diff.after.assignee_id != Some(prev)
    {
        dismiss_former_assignee_timers(tx, task.project_id, task.id, prev).await?;
    }
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn updated(
    tx: &mut Tx,
    actor: Uuid,
    task_id: Uuid,
    diff: TaskDiff<'_>,
) -> Result<(), sqlx::Error> {
    let task = load_task_meta(tx, task_id).await?;
    let flags = column_completion_flags(tx, diff.before.column_id, diff.after.column_id).await?;
    sync_deadline_timers(tx, &task, &diff, flags).await?;
    let events = diff_events(&task, &diff, flags);
    let audience = build_update_audience(tx, task_id, &events).await?;
    let base = update_detail(&task, &diff);
    let batch = UpdateBatch {
        base: &base,
        audience,
    };
    deliver_update_audience(tx, &task, actor, batch).await?;
    let team_update = UpdateTeamSummary {
        events: &events,
        base,
    };
    enqueue_update_team(tx, &task, actor, team_update).await
}

struct UpdateTeamSummary<'events> {
    events: &'events [TaskEvent],
    base: Map<String, Value>,
}

async fn enqueue_update_team(
    tx: &mut Tx,
    task: &TaskMeta,
    actor: Uuid,
    summary: UpdateTeamSummary<'_>,
) -> Result<(), sqlx::Error> {
    if let Some(lead) = summary.events.iter().min_by_key(|event| event.priority) {
        let notice = TaskTeamNotice {
            task,
            actor: Some(actor),
            kind: lead.kind,
        };
        enqueue_task_team(tx, &notice, summary.base).await?;
    }
    Ok(())
}

struct UpdateBatch<'base> {
    base: &'base Map<String, Value>,
    audience: UpdateAudience,
}

async fn deliver_update_audience(
    tx: &mut Tx,
    task: &TaskMeta,
    actor: Uuid,
    batch: UpdateBatch<'_>,
) -> Result<(), sqlx::Error> {
    for (recipient, reasons) in batch.audience {
        if let Some(target) = build_change_target(batch.base, recipient, reasons) {
            deliver_task_change(tx, task, actor, target).await?;
        }
    }
    Ok(())
}

fn build_change_target(
    base: &Map<String, Value>,
    recipient: Uuid,
    reasons: BTreeMap<u8, &'static str>,
) -> Option<ChangeTarget> {
    let kinds: Vec<&'static str> = reasons.into_values().collect();
    let &lead = kinds.first()?;
    let mut detail = base.clone();
    let _ = detail.insert(String::from("changes"), json!(kinds));
    Some(ChangeTarget {
        recipient,
        lead,
        detail,
    })
}

struct ChangeTarget {
    recipient: Uuid,
    lead: &'static str,
    detail: Map<String, Value>,
}

async fn deliver_task_change(
    tx: &mut Tx,
    task: &TaskMeta,
    actor: Uuid,
    target: ChangeTarget,
) -> Result<(), sqlx::Error> {
    deliver(
        tx,
        Delivery {
            recipient: target.recipient,
            actor: Some(actor),
            kind: target.lead,
            space_id: Some(task.space_id),
            project_id: Some(task.project_id),
            details: Value::Object(target.detail),
        },
    )
    .await
}

async fn column_completion_flags(
    tx: &mut Tx,
    before_column: Uuid,
    after_column: Uuid,
) -> Result<CompletionFlags, sqlx::Error> {
    if before_column == after_column {
        return Ok(CompletionFlags {
            was_done: false,
            now_done: false,
        });
    }
    let was_done: bool = sqlx::query_scalar("SELECT is_complete FROM board_columns WHERE id=$1")
        .bind(before_column)
        .fetch_one(&mut **tx)
        .await?;
    let now_done: bool = sqlx::query_scalar("SELECT is_complete FROM board_columns WHERE id=$1")
        .bind(after_column)
        .fetch_one(&mut **tx)
        .await?;
    Ok(CompletionFlags { was_done, now_done })
}

struct TaskEvent {
    priority: u8,
    kind: &'static str,
    category: Option<&'static str>,
    targets: Vec<Uuid>,
}

fn diff_events(task: &TaskMeta, diff: &TaskDiff<'_>, flags: CompletionFlags) -> Vec<TaskEvent> {
    let mut events = Vec::new();
    push_assignee_events(diff, &mut events);
    push_state_events(task, diff, flags, &mut events);
    push_content_events(diff, flags, &mut events);
    events
}

fn push_assignee_events(diff: &TaskDiff<'_>, events: &mut Vec<TaskEvent>) {
    if diff.before.assignee_id == diff.after.assignee_id {
        return;
    }
    if let Some(next_assignee) = diff.after.assignee_id {
        events.push(TaskEvent {
            priority: 1,
            kind: "task_assigned",
            category: None,
            targets: vec![next_assignee],
        });
    }
    if let Some(prev_assignee) = diff.before.assignee_id {
        events.push(TaskEvent {
            priority: 2,
            kind: "task_unassigned",
            category: None,
            targets: vec![prev_assignee],
        });
    }
}

fn push_state_events(
    task: &TaskMeta,
    diff: &TaskDiff<'_>,
    flags: CompletionFlags,
    events: &mut Vec<TaskEvent>,
) {
    if diff.before.column_id != diff.after.column_id && flags.was_done != flags.now_done {
        push_completion_event(task, diff.after.assignee_id, flags, events);
    }
    if diff.before.due_at != diff.after.due_at {
        events.push(TaskEvent {
            priority: 4,
            kind: "deadline_changed",
            category: Some("deadlines"),
            targets: diff.after.assignee_id.into_iter().collect(),
        });
    }
}

fn push_completion_event(
    task: &TaskMeta,
    assignee: Option<Uuid>,
    flags: CompletionFlags,
    events: &mut Vec<TaskEvent>,
) {
    let mut targets = vec![task.created_by];
    if let Some(member) = assignee {
        targets.push(member);
    }
    let kind = if flags.now_done {
        "task_completed"
    } else {
        "task_reopened"
    };
    events.push(TaskEvent {
        priority: 3,
        kind,
        category: Some("status"),
        targets,
    });
}

fn push_content_events(diff: &TaskDiff<'_>, flags: CompletionFlags, events: &mut Vec<TaskEvent>) {
    if diff.before.column_id != diff.after.column_id && !flags.was_done && !flags.now_done {
        events.push(TaskEvent {
            priority: 5,
            kind: "task_moved",
            category: Some("moves"),
            targets: Vec::new(),
        });
    }
    if diff.before.title != diff.after.title || diff.before.description != diff.after.description {
        events.push(TaskEvent {
            priority: 6,
            kind: "task_edited",
            category: Some("content"),
            targets: Vec::new(),
        });
    }
}

async fn build_update_audience(
    tx: &mut Tx,
    task_id: Uuid,
    events: &[TaskEvent],
) -> Result<UpdateAudience, sqlx::Error> {
    let mut grouped: UpdateAudience = BTreeMap::new();
    if events.is_empty() {
        return Ok(grouped);
    }
    let subs = load_subscriptions(tx, task_id).await?;
    for event in events {
        for &target in &event.targets {
            let _ = grouped
                .entry(target)
                .or_default()
                .insert(event.priority, event.kind);
        }
        if let Some(category) = event.category {
            add_event_subscribers(&mut grouped, &subs, event, category);
        }
    }
    Ok(grouped)
}

async fn load_subscriptions(
    tx: &mut Tx,
    task_id: Uuid,
) -> Result<Vec<SubscriptionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT user_id, categories, warning_minutes FROM task_subscriptions WHERE task_id=$1",
    )
    .bind(task_id)
    .fetch_all(&mut **tx)
    .await
}

fn add_event_subscribers(
    grouped: &mut UpdateAudience,
    subs: &[SubscriptionRow],
    event: &TaskEvent,
    category: &str,
) {
    for sub in subs {
        let subscribed = sub.categories.iter().any(|cat| cat == category)
            || (category == "deadlines" && sub.warning_minutes.is_some());
        if subscribed {
            let _ = grouped
                .entry(sub.user_id)
                .or_default()
                .insert(event.priority, event.kind);
        }
    }
}

fn update_detail(task: &TaskMeta, diff: &TaskDiff<'_>) -> Map<String, Value> {
    let mut detail = task.base_details();
    if diff.before.column_id != diff.after.column_id {
        let _ = detail.insert(String::from("column_id"), json!(diff.after.column_id));
    }
    if diff.before.due_at != diff.after.due_at {
        let _ = detail.insert(
            String::from("previous_due_at"),
            json!(diff.before.due_at.as_ref().and_then(format_rfc3339)),
        );
        let _ = detail.insert(
            String::from("due_at"),
            json!(diff.after.due_at.as_ref().and_then(format_rfc3339)),
        );
    }
    detail
}

const DELETED_SUBTREE_SQL: &str = "WITH RECURSIVE removed(id) AS (
     SELECT id FROM tasks WHERE project_id=$1 AND id=$2
     UNION ALL
     SELECT child.id FROM tasks child JOIN removed parent ON child.parent_id=parent.id
     WHERE child.project_id=$1
 )
 SELECT t.id, t.project_id, p.space_id, p.key || '-' || t.number::text AS task_key,
        t.title, t.created_by, t.assignee_id
 FROM removed r JOIN tasks t ON t.id = r.id JOIN projects p ON p.id = t.project_id
 ORDER BY t.number";

pub(in crate::infrastructure::postgres) async fn deleted_subtree(
    tx: &mut Tx,
    actor: Uuid,
    project_id: Uuid,
    root_task_id: Uuid,
) -> Result<(), sqlx::Error> {
    let rows: Vec<TaskMeta> = sqlx::query_as(DELETED_SUBTREE_SQL)
        .bind(project_id)
        .bind(root_task_id)
        .fetch_all(&mut **tx)
        .await?;
    dismiss_deleted_deadline_timers(tx, project_id, &rows).await?;
    for task in &rows {
        notify_single_deletion(tx, actor, task).await?;
    }
    Ok(())
}

async fn dismiss_deleted_deadline_timers(
    tx: &mut Tx,
    project_id: Uuid,
    rows: &[TaskMeta],
) -> Result<(), sqlx::Error> {
    let deleted_ids: Vec<String> = rows.iter().map(|row| row.id.to_string()).collect();
    if deleted_ids.is_empty() {
        return Ok(());
    }
    let _ = sqlx::query(
        "UPDATE notifications SET read_at = clock_timestamp()
         WHERE project_id = $1
           AND read_at IS NULL
           AND kind IN ('deadline_approaching', 'task_overdue')
           AND details->>'task_id' = ANY($2)",
    )
    .bind(project_id)
    .bind(&deleted_ids)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn notify_single_deletion(
    tx: &mut Tx,
    actor: Uuid,
    task: &TaskMeta,
) -> Result<(), sqlx::Error> {
    let audience = deletion_audience(tx, actor, task).await?;
    notify_task(tx, task, audience).await?;
    let notice = TaskTeamNotice {
        task,
        actor: Some(actor),
        kind: "task_deleted",
    };
    enqueue_task_team(tx, &notice, task.base_details()).await
}

async fn deletion_audience(
    tx: &mut Tx,
    actor: Uuid,
    task: &TaskMeta,
) -> Result<TaskAudience, sqlx::Error> {
    let mut direct = vec![task.created_by];
    direct.extend(task.assignee_id);
    direct.extend(load_any_subscribers(tx, task.id).await?);
    Ok(TaskAudience {
        actor: Some(actor),
        event: "task_deleted",
        category: None,
        direct,
        mentions: Vec::new(),
        reply_author: None,
        extra: Map::new(),
    })
}

async fn load_any_subscribers(tx: &mut Tx, task_id: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT user_id FROM task_subscriptions
         WHERE task_id=$1 AND (cardinality(categories) > 0 OR warning_minutes IS NOT NULL)",
    )
    .bind(task_id)
    .fetch_all(&mut **tx)
    .await
}

pub(in crate::infrastructure::postgres) async fn comment_created(
    tx: &mut Tx,
    notice: &CommentCreatedNotice<'_>,
) -> Result<(), sqlx::Error> {
    let task = load_task_meta(tx, notice.task_id).await?;
    let reply_author = load_reply_author(tx, notice.reply_to_id).await?;
    let mut extra = Map::new();
    let _ = extra.insert(String::from("comment_id"), json!(notice.comment_id));
    let audience = comment_audience(&task, notice, reply_author, extra.clone());
    notify_task(tx, &task, audience).await?;
    let mut team_details = task.base_details();
    team_details.extend(extra);
    let team_notice = TaskTeamNotice {
        task: &task,
        actor: Some(notice.author_id),
        kind: "comment_created",
    };
    enqueue_task_team(tx, &team_notice, team_details).await
}

fn comment_audience(
    task: &TaskMeta,
    notice: &CommentCreatedNotice<'_>,
    reply_author: Option<Uuid>,
    extra: Map<String, Value>,
) -> TaskAudience {
    let mut direct = vec![task.created_by];
    direct.extend(task.assignee_id);
    TaskAudience {
        actor: Some(notice.author_id),
        event: "comment_created",
        category: Some("comments"),
        direct,
        mentions: notice.mentions.to_vec(),
        reply_author,
        extra,
    }
}

async fn load_reply_author(
    tx: &mut Tx,
    reply_to_id: Option<Uuid>,
) -> Result<Option<Uuid>, sqlx::Error> {
    match reply_to_id {
        Some(parent_id) => {
            sqlx::query_scalar("SELECT author_id FROM task_comments WHERE id=$1")
                .bind(parent_id)
                .fetch_optional(&mut **tx)
                .await
        }
        None => Ok(None),
    }
}

pub(in crate::infrastructure::postgres) async fn comment_edited(
    tx: &mut Tx,
    notice: &CommentEditNotice<'_>,
) -> Result<(), sqlx::Error> {
    let added = newly_mentioned(notice.previous, notice.current);
    if added.is_empty() {
        return Ok(());
    }
    let task = load_task_meta(tx, notice.task_id).await?;
    let mut extra = Map::new();
    let _ = extra.insert(String::from("comment_id"), json!(notice.comment_id));
    let audience = TaskAudience {
        actor: Some(notice.actor),
        event: "comment_mentioned",
        category: None,
        direct: added,
        mentions: Vec::new(),
        reply_author: None,
        extra,
    };
    notify_task(tx, &task, audience).await
}

fn newly_mentioned(previous: &[Uuid], current: &[Uuid]) -> Vec<Uuid> {
    let existing: BTreeSet<Uuid> = previous.iter().copied().collect();
    current
        .iter()
        .copied()
        .filter(|user_id| !existing.contains(user_id))
        .collect()
}

pub(in crate::infrastructure::postgres) async fn comment_removed(
    tx: &mut Tx,
    notice: &CommentRemovedNotice,
) -> Result<(), sqlx::Error> {
    let task = load_task_meta(tx, notice.task_id).await?;
    let mut extra = Map::new();
    let _ = extra.insert(String::from("comment_id"), json!(notice.comment_id));
    let audience = TaskAudience {
        actor: Some(notice.actor),
        event: "comment_removed",
        category: None,
        direct: vec![notice.author_id],
        mentions: Vec::new(),
        reply_author: None,
        extra,
    };
    notify_task(tx, &task, audience).await
}

pub(in crate::infrastructure::postgres) async fn attachment_changed(
    tx: &mut Tx,
    notice: &AttachmentNotice<'_>,
) -> Result<(), sqlx::Error> {
    let task = load_task_meta(tx, notice.task_id).await?;
    let mut extra = Map::new();
    let _ = extra.insert(String::from("attachment_id"), json!(notice.attachment_id));
    let _ = extra.insert(String::from("file_name"), json!(notice.file_name));
    let audience = TaskAudience {
        actor: Some(notice.actor),
        event: notice.event,
        category: Some("files"),
        direct: Vec::new(),
        mentions: Vec::new(),
        reply_author: None,
        extra,
    };
    notify_task(tx, &task, audience).await
}

pub(in crate::infrastructure::postgres) async fn deadline_notice(
    tx: &mut Tx,
    task: &TaskMeta,
    notice: &DeadlineNotice,
) -> Result<(), sqlx::Error> {
    let mut extra = Map::new();
    let _ = extra.insert(
        String::from("due_at"),
        json!(format_rfc3339(&notice.due_at)),
    );
    let audience = TaskAudience {
        actor: None,
        event: notice.kind,
        category: None,
        direct: vec![notice.recipient],
        mentions: Vec::new(),
        reply_author: None,
        extra,
    };
    notify_task(tx, task, audience).await
}

fn format_rfc3339(moment: &OffsetDateTime) -> Option<String> {
    moment.format(&Rfc3339).ok()
}
