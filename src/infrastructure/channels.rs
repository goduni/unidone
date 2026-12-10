mod registry;
mod telegram;
mod worker;

use crate::{
    application::{
        channels::{
            ChannelConfig, ChannelError, ChannelKind, ChannelMessage, ChannelProviderStatus,
            ChannelView, DeliveryOutcome, IssuedLinkToken, LinkTargetKind, TestDeliveryResult,
            UpdateChannel, validate_events, validate_label,
        },
        events::LiveHub,
        shutdown::Shutdown,
    },
    domain::locale::Locale,
};
use registry::ChannelRegistry;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use sqlx::{FromRow, PgPool};
use std::{error::Error, io, sync::Arc};
use telegram::{TelegramConfig, TelegramProvider};
use time::{Duration, OffsetDateTime};
use tokio::task::JoinHandle;
use uuid::Uuid;

type Setup<T> = Result<T, Box<dyn Error + Send + Sync>>;
type TelegramFields = (Option<String>, Option<String>, Option<String>, Option<i64>);

pub(crate) struct CreateLinkRequest {
    pub kind: ChannelKind,
    pub target_kind: LinkTargetKind,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
}

pub(crate) struct NotificationChannels {
    pool: PgPool,
    registry: ChannelRegistry,
    public_base_url: Option<String>,
    tasks: Vec<JoinHandle<()>>,
}

#[derive(FromRow)]
struct ChannelRow {
    id: Uuid,
    kind: String,
    owner_user_id: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
    label: String,
    enabled: bool,
    events: Vec<String>,
    config: Value,
    last_error: Option<String>,
    last_delivered_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
}

impl ChannelRow {
    fn into_view(self) -> Result<ChannelView, ChannelError> {
        let kind = decode_kind(&self.kind)?;
        let (chat_type, chat_title, chat_username, message_thread_id) =
            extract_telegram_fields(self.config);
        Ok(ChannelView {
            id: self.id,
            kind,
            space_id: self.space_id,
            project_id: self.project_id,
            label: self.label,
            enabled: self.enabled,
            events: self.events,
            chat_type,
            chat_title,
            chat_username,
            message_thread_id,
            last_error: self.last_error,
            last_delivered_at: self.last_delivered_at,
            created_at: self.created_at,
        })
    }
}

fn decode_kind(raw: &str) -> Result<ChannelKind, ChannelError> {
    ChannelKind::parse(raw).ok_or_else(|| {
        ChannelError::storage("decode channel kind")(io::Error::other(
            "unknown notification channel kind",
        ))
    })
}

fn extract_telegram_fields(config: Value) -> TelegramFields {
    match serde_json::from_value::<ChannelConfig>(config).ok() {
        Some(ChannelConfig::Telegram {
            chat_type,
            chat_title,
            chat_username,
            message_thread_id,
            ..
        }) => (
            Some(chat_type),
            chat_title,
            chat_username,
            message_thread_id,
        ),
        None => (None, None, None, None),
    }
}

impl NotificationChannels {
    pub(crate) fn configured(
        pool: PgPool,
        public_host: Option<&str>,
        events: LiveHub,
        shutdown: Shutdown,
    ) -> Setup<Arc<Self>> {
        let (registry, telegram) = setup_telegram_registry()?;
        let public_base_url = normalize_public_base(public_host);
        let tasks = telegram.map_or_else(Vec::new, |provider| {
            spawn_workers(WorkerSpawn {
                pool: &pool,
                registry: &registry,
                telegram: provider,
                public_base_url: public_base_url.as_deref(),
                events,
                shutdown,
            })
        });
        Ok(Arc::new(Self {
            pool,
            registry,
            public_base_url,
            tasks,
        }))
    }

    pub(crate) async fn providers(&self) -> Vec<ChannelProviderStatus> {
        self.registry.statuses().await
    }

    pub(crate) async fn list(
        &self,
        actor: Uuid,
        space_id: Option<Uuid>,
        project_id: Option<Uuid>,
    ) -> Result<Vec<ChannelView>, ChannelError> {
        verify_scope_permission(&self.pool, actor, space_id, project_id).await?;
        let rows = fetch_channels_for_scope(&self.pool, actor, space_id, project_id).await?;
        rows.into_iter().map(ChannelRow::into_view).collect()
    }

    pub(crate) async fn create_link(
        &self,
        actor: Uuid,
        request: CreateLinkRequest,
    ) -> Result<IssuedLinkToken, ChannelError> {
        verify_scope_permission(&self.pool, actor, request.space_id, request.project_id).await?;
        let sender = self
            .registry
            .get(request.kind)
            .filter(|provider| provider.is_configured())
            .ok_or(ChannelError::ProviderNotConfigured)?;
        let status = sender.status().await;
        let token = generate_link_token()?;
        let expires_at = link_expiry()?;
        let link = PendingToken {
            actor,
            request: &request,
            token: &token,
            expires_at,
        };
        let id = insert_link_token(&self.pool, &link).await?;
        Ok(build_issued_link(id, &link, status.bot_username))
    }

    pub(crate) async fn update(
        &self,
        actor: Uuid,
        channel_id: Uuid,
        patch: UpdateChannel,
    ) -> Result<ChannelView, ChannelError> {
        let existing = load_authorized_channel(&self.pool, actor, channel_id).await?;
        let label = match patch.label {
            Some(raw) => validate_label(&raw)?,
            None => existing.label,
        };
        let enabled = patch.enabled.unwrap_or(existing.enabled);
        let events = match patch.events {
            Some(list) => validate_events(list)?,
            None => existing.events,
        };
        let fields = ChannelUpdateFields {
            label,
            enabled,
            events,
        };
        save_channel_update(&self.pool, channel_id, fields).await
    }

    pub(crate) async fn delete(&self, actor: Uuid, channel_id: Uuid) -> Result<(), ChannelError> {
        let _ = load_authorized_channel(&self.pool, actor, channel_id).await?;
        let _ = sqlx::query("DELETE FROM notification_channels WHERE id = $1")
            .bind(channel_id)
            .execute(&self.pool)
            .await
            .map_err(ChannelError::storage("delete notification channel"))?;
        Ok(())
    }

    pub(crate) async fn test(
        &self,
        actor: Uuid,
        channel_id: Uuid,
        locale: Locale,
    ) -> Result<TestDeliveryResult, ChannelError> {
        let row = load_authorized_channel(&self.pool, actor, channel_id).await?;
        let kind = ChannelKind::parse(&row.kind).ok_or(ChannelError::ProviderNotConfigured)?;
        let sender = self
            .registry
            .get(kind)
            .filter(|provider| provider.is_configured())
            .ok_or(ChannelError::ProviderNotConfigured)?;
        let message = test_message(&row, self.public_base_url.clone(), locale);
        let config = serde_json::from_value::<ChannelConfig>(row.config)
            .map_err(ChannelError::storage("decode stored channel config"))?;
        let outcome = sender.send(&config, &message).await;
        record_test_outcome(&self.pool, channel_id, outcome).await
    }
}

impl Drop for NotificationChannels {
    fn drop(&mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
        }
    }
}

struct PendingToken<'req> {
    actor: Uuid,
    request: &'req CreateLinkRequest,
    token: &'req str,
    expires_at: OffsetDateTime,
}

struct ChannelUpdateFields {
    label: String,
    enabled: bool,
    events: Vec<String>,
}

struct WorkerSpawn<'cfg> {
    pool: &'cfg PgPool,
    registry: &'cfg ChannelRegistry,
    telegram: Arc<TelegramProvider>,
    public_base_url: Option<&'cfg str>,
    events: LiveHub,
    shutdown: Shutdown,
}

async fn save_channel_update(
    pool: &PgPool,
    channel_id: Uuid,
    fields: ChannelUpdateFields,
) -> Result<ChannelView, ChannelError> {
    sqlx::query_as::<_, ChannelRow>(UPDATE_CHANNEL_SQL)
        .bind(channel_id)
        .bind(fields.label)
        .bind(fields.enabled)
        .bind(fields.events)
        .fetch_one(pool)
        .await
        .map_err(ChannelError::storage("update notification channel"))?
        .into_view()
}

type RegistrySetup = Setup<(ChannelRegistry, Option<Arc<TelegramProvider>>)>;

fn setup_telegram_registry() -> RegistrySetup {
    let config = TelegramConfig::from_env();
    let enabled = config.is_some();
    let telegram = Arc::new(TelegramProvider::new(config)?);
    let mut registry = ChannelRegistry::new();
    registry.register(telegram.clone());
    Ok((registry, enabled.then_some(telegram)))
}

fn spawn_workers(ctx: WorkerSpawn<'_>) -> Vec<JoinHandle<()>> {
    vec![
        tokio::spawn(telegram::poller::run(
            ctx.pool.clone(),
            ctx.telegram,
            ctx.events,
            ctx.shutdown.clone(),
        )),
        tokio::spawn(worker::run(
            ctx.pool.clone(),
            ctx.registry.clone(),
            ctx.public_base_url.map(str::to_owned),
            ctx.shutdown,
        )),
    ]
}

async fn fetch_channels_for_scope(
    pool: &PgPool,
    actor: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
) -> Result<Vec<ChannelRow>, ChannelError> {
    match (space_id, project_id) {
        (Some(space), Some(project)) => sqlx::query_as::<_, ChannelRow>(LIST_PROJECT_CHANNELS)
            .bind(space)
            .bind(project)
            .fetch_all(pool)
            .await
            .map_err(ChannelError::storage("list project notification channels")),
        (Some(space), None) => sqlx::query_as::<_, ChannelRow>(LIST_SPACE_CHANNELS)
            .bind(space)
            .fetch_all(pool)
            .await
            .map_err(ChannelError::storage("list space notification channels")),
        (None, _) => sqlx::query_as::<_, ChannelRow>(LIST_PERSONAL_CHANNELS)
            .bind(actor)
            .fetch_all(pool)
            .await
            .map_err(ChannelError::storage("list personal notification channels")),
    }
}

fn link_expiry() -> Result<OffsetDateTime, ChannelError> {
    OffsetDateTime::now_utc()
        .checked_add(Duration::minutes(15))
        .ok_or_else(|| {
            ChannelError::storage("compute link expiry")(io::Error::other("link expiry overflow"))
        })
}

async fn insert_link_token(pool: &PgPool, link: &PendingToken<'_>) -> Result<Uuid, ChannelError> {
    let digest = Sha256::digest(link.token.as_bytes());
    let _ = sqlx::query("DELETE FROM channel_link_tokens WHERE expires_at < now()")
        .execute(pool)
        .await;
    sqlx::query_scalar(INSERT_LINK_TOKEN)
        .bind(link.request.kind.as_str())
        .bind(link.actor)
        .bind(link.request.space_id)
        .bind(link.request.project_id)
        .bind(link.request.target_kind.as_str())
        .bind(digest.as_slice())
        .bind(link.expires_at)
        .fetch_one(pool)
        .await
        .map_err(ChannelError::storage("create channel link token"))
}

fn build_issued_link(
    id: Uuid,
    link: &PendingToken<'_>,
    bot_username: Option<String>,
) -> IssuedLinkToken {
    let deep_link = build_provider_deep_link(
        link.request.kind,
        link.request.target_kind,
        bot_username.as_deref(),
        link.token,
    );
    let command = match link.request.target_kind {
        LinkTargetKind::Private => format!("/start {}", link.token),
        LinkTargetKind::Group | LinkTargetKind::Channel => format!("/link {}", link.token),
    };
    IssuedLinkToken {
        id,
        kind: link.request.kind,
        target_kind: link.request.target_kind,
        token: link.token.to_owned(),
        deep_link,
        command,
        bot_username,
        expires_at: link.expires_at,
    }
}

fn test_message(
    row: &ChannelRow,
    public_base_url: Option<String>,
    locale: Locale,
) -> ChannelMessage {
    let summary = match locale {
        Locale::Ru => "Связь проверена · Уведомления из Unidone приходят сюда.",
        Locale::En => "Connection verified · Notifications from Unidone will arrive here.",
    };
    ChannelMessage {
        summary: String::from(summary),
        details: json!({}),
        space_id: row.space_id,
        project_id: row.project_id,
        public_base_url,
        locale,
    }
}

async fn record_test_outcome(
    pool: &PgPool,
    channel_id: Uuid,
    outcome: DeliveryOutcome,
) -> Result<TestDeliveryResult, ChannelError> {
    match outcome {
        DeliveryOutcome::Sent => record_test_sent(pool, channel_id).await,
        DeliveryOutcome::Retry(reason) | DeliveryOutcome::PermanentFailure(reason) => {
            record_test_failed(pool, channel_id, &reason).await
        }
    }
}

async fn record_test_sent(
    pool: &PgPool,
    channel_id: Uuid,
) -> Result<TestDeliveryResult, ChannelError> {
    let _ = sqlx::query(MARK_DELIVERED_SQL)
        .bind(channel_id)
        .execute(pool)
        .await;
    Ok(TestDeliveryResult {
        ok: true,
        error: None,
    })
}

async fn record_test_failed(
    pool: &PgPool,
    channel_id: Uuid,
    reason: &str,
) -> Result<TestDeliveryResult, ChannelError> {
    let truncated: String = reason.chars().take(300).collect();
    let _ = sqlx::query(MARK_ERROR_SQL)
        .bind(channel_id)
        .bind(&truncated)
        .execute(pool)
        .await;
    Ok(TestDeliveryResult {
        ok: false,
        error: Some(truncated),
    })
}

async fn load_authorized_channel(
    pool: &PgPool,
    actor: Uuid,
    channel_id: Uuid,
) -> Result<ChannelRow, ChannelError> {
    let row = sqlx::query_as::<_, ChannelRow>(LOAD_CHANNEL_SQL)
        .bind(channel_id)
        .fetch_optional(pool)
        .await
        .map_err(ChannelError::storage("load notification channel"))?
        .ok_or(ChannelError::NotFound)?;
    if row.space_id.is_none() {
        if row.owner_user_id != actor {
            return Err(ChannelError::NotFound);
        }
    } else {
        verify_scope_permission(pool, actor, row.space_id, row.project_id).await?;
    }
    Ok(row)
}

async fn verify_scope_permission(
    pool: &PgPool,
    actor: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
) -> Result<(), ChannelError> {
    match (space_id, project_id) {
        (None, Some(_)) => Err(ChannelError::InvalidInput(
            "space_id",
            "space_id is required when project_id is provided.",
        )),
        (None, None) => verify_personal_actor(pool, actor).await,
        (Some(space), Some(project)) => verify_project_admin(pool, actor, space, project).await,
        (Some(space), None) => verify_space_manager(pool, actor, space).await,
    }
}

async fn verify_personal_actor(pool: &PgPool, actor: Uuid) -> Result<(), ChannelError> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM users WHERE id = $1 AND is_active AND NOT is_bot)",
    )
    .bind(actor)
    .fetch_one(pool)
    .await
    .map_err(ChannelError::storage("verify personal channel owner"))?;
    if allowed {
        Ok(())
    } else {
        Err(ChannelError::Forbidden)
    }
}

async fn verify_project_admin(
    pool: &PgPool,
    actor: Uuid,
    space: Uuid,
    project: Uuid,
) -> Result<(), ChannelError> {
    let allowed: bool = sqlx::query_scalar(VERIFY_PROJECT_ADMIN_SQL)
        .bind(space)
        .bind(project)
        .bind(actor)
        .fetch_one(pool)
        .await
        .map_err(ChannelError::storage("verify project channel permission"))?;
    if allowed {
        Ok(())
    } else {
        Err(ChannelError::Forbidden)
    }
}

async fn verify_space_manager(pool: &PgPool, actor: Uuid, space: Uuid) -> Result<(), ChannelError> {
    let allowed: bool = sqlx::query_scalar(VERIFY_SPACE_MANAGER_SQL)
        .bind(space)
        .bind(actor)
        .fetch_one(pool)
        .await
        .map_err(ChannelError::storage("verify space channel permission"))?;
    if allowed {
        Ok(())
    } else {
        Err(ChannelError::Forbidden)
    }
}

fn generate_link_token() -> Result<String, ChannelError> {
    let mut secret = [0_u8; 12];
    getrandom::fill(&mut secret).map_err(ChannelError::storage("generate channel link token"))?;
    Ok(format!("tg_{}", hex::encode(secret)))
}

fn build_provider_deep_link(
    kind: ChannelKind,
    target_kind: LinkTargetKind,
    bot_username: Option<&str>,
    token: &str,
) -> Option<String> {
    let username = bot_username?;
    match kind {
        ChannelKind::Telegram => match target_kind {
            LinkTargetKind::Private => Some(format!("https://t.me/{username}?start={token}")),
            LinkTargetKind::Group => Some(format!("https://t.me/{username}?startgroup={token}")),
            LinkTargetKind::Channel => None,
        },
    }
}

fn normalize_public_base(host: Option<&str>) -> Option<String> {
    let trimmed = host?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed.trim_end_matches('/').to_owned())
    } else {
        Some(format!("https://{}", trimmed.trim_end_matches('/')))
    }
}

const LOAD_CHANNEL_SQL: &str = "SELECT id, kind, owner_user_id, space_id, project_id, label,
        enabled, events, config, last_error, last_delivered_at, created_at
     FROM notification_channels WHERE id = $1";

const LIST_PROJECT_CHANNELS: &str = "SELECT id, kind, owner_user_id, space_id, project_id, label,
        enabled, events, config, last_error, last_delivered_at, created_at
     FROM notification_channels
     WHERE space_id = $1 AND project_id = $2
     ORDER BY created_at DESC, id";

const LIST_SPACE_CHANNELS: &str = "SELECT id, kind, owner_user_id, space_id, project_id, label,
        enabled, events, config, last_error, last_delivered_at, created_at
     FROM notification_channels
     WHERE space_id = $1 AND project_id IS NULL
     ORDER BY created_at DESC, id";

const LIST_PERSONAL_CHANNELS: &str = "SELECT id, kind, owner_user_id, space_id, project_id, label,
        enabled, events, config, last_error, last_delivered_at, created_at
     FROM notification_channels
     WHERE owner_user_id = $1 AND space_id IS NULL
     ORDER BY created_at DESC, id";

const INSERT_LINK_TOKEN: &str = "INSERT INTO channel_link_tokens
     (kind, owner_user_id, space_id, project_id, target_kind, token_hash, expires_at)
     VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id";

const UPDATE_CHANNEL_SQL: &str = "UPDATE notification_channels
     SET label = $2, enabled = $3, events = $4,
         last_error = CASE WHEN $3 THEN NULL ELSE last_error END,
         updated_at = now()
     WHERE id = $1
     RETURNING id, kind, owner_user_id, space_id, project_id, label, enabled, events,
               config, last_error, last_delivered_at, created_at";

const MARK_DELIVERED_SQL: &str = "UPDATE notification_channels
     SET last_delivered_at = now(), last_error = NULL, updated_at = now() WHERE id = $1";

const MARK_ERROR_SQL: &str = "UPDATE notification_channels
     SET last_error = $2, updated_at = now() WHERE id = $1";

const VERIFY_PROJECT_ADMIN_SQL: &str = "SELECT EXISTS(
        SELECT FROM project_members pm
        JOIN space_members sm USING (space_id, user_id)
        JOIN users u ON u.id = pm.user_id
        WHERE pm.space_id = $1 AND pm.project_id = $2 AND pm.user_id = $3
          AND pm.role = 'administrator' AND sm.role <> 'observer'
          AND u.is_active AND NOT u.is_bot
    )";

const VERIFY_SPACE_MANAGER_SQL: &str = "SELECT EXISTS(
        SELECT FROM space_members sm
        JOIN users u ON u.id = sm.user_id
        WHERE sm.space_id = $1 AND sm.user_id = $2
          AND sm.role IN ('owner', 'administrator')
          AND u.is_active AND NOT u.is_bot
    )";
