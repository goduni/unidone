use crate::{
    TaskPriority,
    application::{
        calendar::{
            CalendarFeedError, CalendarFeedReminder, CalendarFeedSnapshot, CalendarFeedStatus,
            CalendarFeedStore, CalendarFeedTask, IssueCalendarFeed, MAX_FEED_ITEMS,
            UpdateCalendarFeed,
        },
        tasks::DeadlineScope,
    },
    domain::locale::Locale,
};
use async_trait::async_trait;
use sqlx::{FromRow, PgExecutor, PgPool};
use std::io;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) struct PgCalendarFeed {
    pool: PgPool,
}

impl PgCalendarFeed {
    pub(crate) const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct TokenStatusRow {
    id: Uuid,
    scope: String,
    include_reminders: bool,
    created_at: OffsetDateTime,
}

#[derive(FromRow)]
struct ActiveFeedRow {
    user_id: Uuid,
    scope: String,
    include_reminders: bool,
    locale: String,
}

#[derive(FromRow)]
struct FeedTaskRow {
    id: Uuid,
    space_id: Uuid,
    project_id: Uuid,
    project_name: String,
    reference: String,
    title: String,
    description: Option<String>,
    due_at: OffsetDateTime,
    updated_at: OffsetDateTime,
    #[sqlx(try_from = "String")]
    priority: TaskPriority,
    status_name: String,
}

#[derive(FromRow)]
struct FeedReminderRow {
    id: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
    task_id: Option<Uuid>,
    task_key: Option<String>,
    title: String,
    remind_at: OffsetDateTime,
    note: Option<String>,
}

const SELECT_ACTIVE_SQL: &str = "SELECT id, scope, include_reminders, created_at
    FROM calendar_feed_tokens
    WHERE user_id = $1 AND revoked_at IS NULL";

const REVOKE_ACTIVE_SQL: &str = "UPDATE calendar_feed_tokens
    SET revoked_at = CURRENT_TIMESTAMP
    WHERE user_id = $1 AND revoked_at IS NULL";

const INSERT_TOKEN_SQL: &str = "INSERT INTO calendar_feed_tokens
    (user_id, token_hash, scope, include_reminders)
    SELECT id, $2, $3, $4 FROM users WHERE id = $1 AND is_active
    RETURNING id, scope, include_reminders, created_at";

const UPDATE_ACTIVE_SQL: &str = "UPDATE calendar_feed_tokens
    SET scope = COALESCE($2, scope),
        include_reminders = COALESCE($3, include_reminders)
    WHERE user_id = $1 AND revoked_at IS NULL
    RETURNING id, scope, include_reminders, created_at";

const LOOKUP_BY_HASH_SQL: &str = "SELECT cft.user_id, cft.scope, cft.include_reminders, u.locale
    FROM calendar_feed_tokens cft
    JOIN users u ON u.id = cft.user_id
    WHERE cft.token_hash = $1
      AND cft.revoked_at IS NULL
      AND u.is_active";

const fn scope_as_str(scope: DeadlineScope) -> &'static str {
    match scope {
        DeadlineScope::Mine => "mine",
        DeadlineScope::All => "all",
    }
}

fn parse_scope(raw: &str) -> Result<DeadlineScope, CalendarFeedError> {
    match raw {
        "mine" => Ok(DeadlineScope::Mine),
        "all" => Ok(DeadlineScope::All),
        _ => Err(CalendarFeedError::storage("decode calendar feed scope")(
            io::Error::other("unknown calendar feed scope"),
        )),
    }
}

impl TokenStatusRow {
    fn into_status(self) -> Result<CalendarFeedStatus, CalendarFeedError> {
        Ok(CalendarFeedStatus {
            id: self.id,
            scope: parse_scope(&self.scope)?,
            include_reminders: self.include_reminders,
            created_at: self.created_at,
        })
    }
}

impl From<FeedTaskRow> for CalendarFeedTask {
    fn from(row: FeedTaskRow) -> Self {
        Self {
            id: row.id,
            space_id: row.space_id,
            project_id: row.project_id,
            project_name: row.project_name,
            reference: row.reference,
            title: row.title,
            description: row.description,
            due_at: row.due_at,
            updated_at: row.updated_at,
            priority: row.priority,
            status_name: row.status_name,
        }
    }
}

impl From<FeedReminderRow> for CalendarFeedReminder {
    fn from(row: FeedReminderRow) -> Self {
        Self {
            id: row.id,
            space_id: row.space_id,
            project_id: row.project_id,
            task_id: row.task_id,
            task_key: row.task_key,
            title: row.title,
            remind_at: row.remind_at,
            note: row.note,
        }
    }
}

#[async_trait]
impl CalendarFeedStore for PgCalendarFeed {
    async fn active_status(
        &self,
        user_id: Uuid,
    ) -> Result<Option<CalendarFeedStatus>, CalendarFeedError> {
        let row: Option<TokenStatusRow> = sqlx::query_as(SELECT_ACTIVE_SQL)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(CalendarFeedError::storage("load active calendar feed"))?;
        row.map(TokenStatusRow::into_status).transpose()
    }

    async fn issue_token(
        &self,
        user_id: Uuid,
        token_hash: [u8; 32],
        options: IssueCalendarFeed,
    ) -> Result<CalendarFeedStatus, CalendarFeedError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(CalendarFeedError::storage("begin calendar feed issue"))?;
        revoke_user_tokens(&mut *tx, user_id).await?;
        let row = insert_active_token(&mut *tx, user_id, token_hash, options).await?;
        tx.commit()
            .await
            .map_err(CalendarFeedError::storage("commit calendar feed issue"))?;
        row.into_status()
    }

    async fn update_settings(
        &self,
        user_id: Uuid,
        patch: UpdateCalendarFeed,
    ) -> Result<Option<CalendarFeedStatus>, CalendarFeedError> {
        let row: Option<TokenStatusRow> = sqlx::query_as(UPDATE_ACTIVE_SQL)
            .bind(user_id)
            .bind(patch.scope.map(scope_as_str))
            .bind(patch.include_reminders)
            .fetch_optional(&self.pool)
            .await
            .map_err(CalendarFeedError::storage("update calendar feed settings"))?;
        row.map(TokenStatusRow::into_status).transpose()
    }

    async fn revoke_active(&self, user_id: Uuid) -> Result<(), CalendarFeedError> {
        let _ = sqlx::query(REVOKE_ACTIVE_SQL)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(CalendarFeedError::storage("revoke calendar feed token"))?;
        Ok(())
    }

    async fn load_snapshot_by_hash(
        &self,
        token_hash: [u8; 32],
    ) -> Result<Option<CalendarFeedSnapshot>, CalendarFeedError> {
        let Some(active) = lookup_active_feed(&self.pool, token_hash).await? else {
            return Ok(None);
        };
        let scope = parse_scope(&active.scope)?;
        let locale = Locale::parse(&active.locale).unwrap_or_default();
        let tasks = load_feed_tasks(&self.pool, active.user_id, scope).await?;
        let reminders = if active.include_reminders {
            load_feed_reminders(&self.pool, active.user_id).await?
        } else {
            Vec::new()
        };
        Ok(Some(CalendarFeedSnapshot {
            locale,
            tasks,
            reminders,
        }))
    }
}

async fn revoke_user_tokens<'exec, E: PgExecutor<'exec>>(
    executor: E,
    user_id: Uuid,
) -> Result<(), CalendarFeedError> {
    let _ = sqlx::query(REVOKE_ACTIVE_SQL)
        .bind(user_id)
        .execute(executor)
        .await
        .map_err(CalendarFeedError::storage("revoke previous calendar feed"))?;
    Ok(())
}

async fn insert_active_token<'exec, E: PgExecutor<'exec>>(
    executor: E,
    user_id: Uuid,
    token_hash: [u8; 32],
    options: IssueCalendarFeed,
) -> Result<TokenStatusRow, CalendarFeedError> {
    sqlx::query_as(INSERT_TOKEN_SQL)
        .bind(user_id)
        .bind(token_hash.as_slice())
        .bind(scope_as_str(options.scope))
        .bind(options.include_reminders)
        .fetch_optional(executor)
        .await
        .map_err(CalendarFeedError::storage("insert calendar feed token"))?
        .ok_or(CalendarFeedError::NotFound)
}

async fn lookup_active_feed(
    pool: &PgPool,
    token_hash: [u8; 32],
) -> Result<Option<ActiveFeedRow>, CalendarFeedError> {
    sqlx::query_as(LOOKUP_BY_HASH_SQL)
        .bind(token_hash.as_slice())
        .fetch_optional(pool)
        .await
        .map_err(CalendarFeedError::storage("lookup calendar feed token"))
}

async fn load_feed_tasks(
    pool: &PgPool,
    user_id: Uuid,
    scope: DeadlineScope,
) -> Result<Vec<CalendarFeedTask>, CalendarFeedError> {
    let rows: Vec<FeedTaskRow> = sqlx::query_as(include_str!("calendar/tasks.sql"))
        .bind(user_id)
        .bind(scope == DeadlineScope::All)
        .bind(MAX_FEED_ITEMS)
        .fetch_all(pool)
        .await
        .map_err(CalendarFeedError::storage("load calendar feed tasks"))?;
    Ok(rows.into_iter().map(CalendarFeedTask::from).collect())
}

async fn load_feed_reminders(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<CalendarFeedReminder>, CalendarFeedError> {
    let rows: Vec<FeedReminderRow> = sqlx::query_as(include_str!("calendar/reminders.sql"))
        .bind(user_id)
        .bind(MAX_FEED_ITEMS)
        .fetch_all(pool)
        .await
        .map_err(CalendarFeedError::storage("load calendar feed reminders"))?;
    Ok(rows.into_iter().map(CalendarFeedReminder::from).collect())
}
