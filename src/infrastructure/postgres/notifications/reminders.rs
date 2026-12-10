use super::{InboxResult, PgInbox, ProjectFailure, Reminder, ReminderCommand, ReminderFilter};
use crate::application::{moment::Moment, notifications::Schedule};
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

const LIST: &str = "SELECT to_jsonb(item) FROM (
    SELECT r.id, p.space_id, r.task_id,
           p.key || '-' || t.number AS task_key,
           coalesce(r.title, t.title) AS title,
           r.remind_at, r.note
    FROM task_reminders r
    LEFT JOIN tasks t ON t.id = r.task_id
    LEFT JOIN projects p ON p.id = r.project_id
    WHERE r.owner_id=$1 AND ($2::uuid IS NULL OR r.task_id=$2)) item ORDER BY remind_at,id";

pub(super) async fn list(
    store: &PgInbox,
    actor: Uuid,
    filter: ReminderFilter,
) -> InboxResult<Vec<Reminder>> {
    let query = sqlx::query_scalar::<_, Json<Reminder>>(LIST).bind(actor);
    let rows = match filter.into_target()? {
        Some(target) => {
            let mut task = store.task(actor, &target).await?;
            query.bind(task.id).fetch_all(&mut *task.tx).await
        }
        None => query.bind(None::<Uuid>).fetch_all(&store.pool).await,
    }
    .map_err(ProjectFailure::storage("list personal reminders"))?;
    Ok(rows.into_iter().map(|row| row.0).collect())
}

const MOVE: &str =
    "UPDATE task_reminders SET remind_at=$3 WHERE id=$1 AND owner_id=$2 RETURNING id";
const CANCEL: &str = "DELETE FROM task_reminders WHERE id=$1 AND owner_id=$2 RETURNING id";
pub(super) async fn manage(
    store: &PgInbox,
    actor: Uuid,
    command: ReminderCommand,
) -> InboxResult<Uuid> {
    let query = match command {
        ReminderCommand::Create(schedule) => return create(store, actor, schedule).await,
        ReminderCommand::Reschedule {
            reminder_id,
            remind_at,
        } => sqlx::query_scalar(MOVE)
            .bind(reminder_id)
            .bind(actor)
            .bind(future(remind_at)?),
        ReminderCommand::Cancel { reminder_id } => {
            sqlx::query_scalar(CANCEL).bind(reminder_id).bind(actor)
        }
    };
    query
        .fetch_optional(&store.pool)
        .await
        .map_err(ProjectFailure::storage("change personal reminder"))?
        .ok_or(ProjectFailure::ReminderUnavailable)
}
fn future(at: Moment) -> InboxResult<OffsetDateTime> {
    if at.0 <= OffsetDateTime::now_utc() {
        return Err(ProjectFailure::InboxInput(
            "remind_at",
            "Choose a future date and time with a UTC offset.",
        ));
    }
    Ok(at.0)
}
fn validate(schedule: &Schedule) -> InboxResult<OffsetDateTime> {
    if schedule
        .note
        .as_ref()
        .is_some_and(|text| text.chars().count() > 4000 || text.contains('\0'))
    {
        return Err(ProjectFailure::InboxInput(
            "note",
            "Use at most 4000 characters and remove null characters.",
        ));
    }
    future(schedule.remind_at)
}
const INSERT: &str = "INSERT INTO task_reminders(owner_id,remind_at,note,title,project_id,task_id)
    VALUES($1,$2,$3,$4,$5,$6) RETURNING id";
fn reminder_title<'subject>(
    title: Option<&'subject str>,
    target: Option<&super::TaskTarget>,
) -> InboxResult<Option<&'subject str>> {
    let trimmed = title.map(str::trim);
    if trimmed.is_some_and(|subject| subject.is_empty() || subject.contains('\0'))
        || (target.is_none() && trimmed.is_none())
    {
        return Err(ProjectFailure::InboxInput(
            "title",
            "Supply a nonblank reminder title.",
        ));
    }
    Ok(trimmed)
}

async fn create(store: &PgInbox, actor: Uuid, schedule: Schedule) -> InboxResult<Uuid> {
    let at = validate(&schedule)?;
    let target = schedule.target.into_target()?;
    let title = reminder_title(schedule.title.as_deref(), target.as_ref())?;
    let failed = |error| ProjectFailure::storage("schedule personal reminder")(error);
    let (mut tx, project, task_id) = scope(store, actor, target).await?;
    let id = sqlx::query_scalar(INSERT)
        .bind(actor)
        .bind(at)
        .bind(schedule.note)
        .bind(title)
        .bind(project)
        .bind(task_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(id)
}

async fn scope(
    store: &PgInbox,
    actor: Uuid,
    target: Option<super::TaskTarget>,
) -> InboxResult<(
    super::super::projects::access::Write,
    Option<Uuid>,
    Option<Uuid>,
)> {
    if let Some(link) = target {
        let task = store.task(actor, &link).await?;
        Ok((task.tx, Some(task.project), Some(task.id)))
    } else {
        Ok((
            store
                .pool
                .begin()
                .await
                .map_err(ProjectFailure::storage("begin personal reminder"))?,
            None,
            None,
        ))
    }
}
