mod preferences;
mod reminders;
mod worker;
use crate::{
    application::{
        events::LiveHub,
        notifications::{
            Inbox, InboxFilter, InboxPage, InboxResult, MarkRead, Marked, Preference, Reminder,
            ReminderCommand, ReminderFilter, Subscription, TaskTarget,
        },
        projects::ProjectFailure,
        shutdown::Shutdown,
        tasks::TaskKey,
    },
    domain::locale::Locale,
};
use async_trait::async_trait;
use sqlx::types::Decimal;
use sqlx::{PgPool, types::Json};
use std::sync::Arc;
use uuid::Uuid;

pub(crate) struct PgInbox {
    pool: PgPool,
    events: LiveHub,
}
const LOCK_TASK: &str = "SELECT t.project_id,t.id FROM tasks t JOIN projects p ON p.id=t.project_id
    JOIN project_members m ON m.project_id=p.id WHERE p.space_id=$1 AND m.user_id=$2
    AND p.key=$3 AND t.number=$4 FOR SHARE OF t,m";

impl PgInbox {
    pub(crate) fn new(pool: PgPool, events: LiveHub, shutdown: Shutdown) -> Arc<Self> {
        let inbox = Arc::new(Self { pool, events });
        worker::start(Arc::downgrade(&inbox), shutdown);
        inbox
    }
    async fn task(&self, actor: Uuid, target: &TaskTarget) -> InboxResult<PersonalTask> {
        let key = TaskKey::parse(&target.task_key, "task_key")?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(ProjectFailure::storage("begin personal task operation"))?;
        let (project, id) = sqlx::query_as(LOCK_TASK)
            .bind(target.space_id)
            .bind(actor)
            .bind(key.project.to_ascii_uppercase())
            .bind(Decimal::from(key.number))
            .fetch_optional(&mut *tx)
            .await
            .map_err(ProjectFailure::storage("find reminder task"))?
            .ok_or(ProjectFailure::TaskUnavailable)?;
        Ok(PersonalTask { tx, project, id })
    }
}

struct PersonalTask {
    tx: super::projects::access::Write,
    project: Uuid,
    id: Uuid,
}
#[async_trait]
impl Inbox for PgInbox {
    async fn list(&self, actor: Uuid, filter: InboxFilter) -> InboxResult<InboxPage> {
        let limit = filter.limit.unwrap_or(20);
        if !(1..=100).contains(&limit) {
            return Err(ProjectFailure::InboxInput(
                "limit",
                "Choose a page size from 1 to 100.",
            ));
        }
        let locale = load_user_locale(&self.pool, actor).await?;
        let mut page = fetch_inbox_page(&self.pool, actor, filter, limit).await?;
        for notice in &mut page.notifications {
            notice.summary = super::inbox_dispatch::summary::format(
                actor,
                &notice.kind,
                &notice.details,
                locale,
            );
        }
        Ok(page)
    }
    async fn mark(&self, actor: Uuid, selection: MarkRead) -> InboxResult<Marked> {
        let (ids, through) = match selection {
            MarkRead::Selected { ids } => (ids, None),
            MarkRead::Through { through } => (Vec::new(), Some(through)),
        };
        let marked = sqlx::query(
            "UPDATE notifications SET read_at=clock_timestamp()
             WHERE recipient=$1 AND read_at IS NULL AND (id=ANY($2) OR position<=$3)",
        )
        .bind(actor)
        .bind(ids)
        .bind(through)
        .execute(&self.pool)
        .await
        .map_err(ProjectFailure::storage("mark notifications read"))?
        .rows_affected();
        if marked > 0 {
            self.events.inbox_changed(actor);
        }
        Ok(Marked { marked })
    }
    async fn reminders(&self, actor: Uuid, filter: ReminderFilter) -> InboxResult<Vec<Reminder>> {
        reminders::list(self, actor, filter).await
    }
    async fn manage(&self, actor: Uuid, command: ReminderCommand) -> InboxResult<Uuid> {
        let id = reminders::manage(self, actor, command).await?;
        self.events.inbox_changed(actor);
        Ok(id)
    }
    async fn subscription(&self, actor: Uuid, command: Subscription) -> InboxResult<Preference> {
        preferences::apply(self, actor, command).await
    }
}
impl PersonalTask {
    async fn commit(self) -> InboxResult<()> {
        super::projects::access::commit(self.tx).await
    }
}

async fn load_user_locale(pool: &PgPool, actor: Uuid) -> InboxResult<Locale> {
    let raw = sqlx::query_scalar::<_, String>("SELECT locale FROM users WHERE id=$1")
        .bind(actor)
        .fetch_optional(pool)
        .await
        .map_err(ProjectFailure::storage("load user locale"))?;
    Ok(raw.as_deref().map_or(Locale::Ru, Locale::from_db))
}

async fn fetch_inbox_page(
    pool: &PgPool,
    actor: Uuid,
    filter: InboxFilter,
    limit: u8,
) -> InboxResult<InboxPage> {
    sqlx::query_scalar::<_, Json<InboxPage>>(include_str!("notifications/page.sql"))
        .bind(actor)
        .bind(filter.unread_only)
        .bind(filter.before)
        .bind(i64::from(limit))
        .bind(filter.read_through)
        .fetch_one(pool)
        .await
        .map(|row| row.0)
        .map_err(ProjectFailure::storage("read personal inbox"))
}
