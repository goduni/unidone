mod email;
mod registry;
mod telegram;
mod webhook;
mod worker;

use crate::{
    application::{
        channels::{
            ChannelConfig, ChannelError, ChannelKind, ChannelMessage, ChannelProviderStatus,
            ChannelView, ChannelWithSecret, CreateChannel, DEFAULT_WEBHOOK_TIMEOUT_SECS,
            DeliveryOutcome, DirectChannelTarget, IssuedLinkToken, LinkTargetKind,
            MAX_WEBHOOKS_PER_SCOPE, ProviderDetails, ProviderSetupMode, TestDeliveryResult,
            UpdateChannel, validate_events, validate_label, validate_webhook_timeout,
        },
        events::LiveHub,
        mailer::{Mailer, normalize_email_address},
        shutdown::Shutdown,
    },
    domain::locale::Locale,
};
use email::EmailProvider;
use registry::ChannelRegistry;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use sqlx::{Error as SqlxError, FromRow, PgExecutor, PgPool, Postgres, Transaction};
use std::{error::Error, io, sync::Arc};
use telegram::{TelegramConfig, TelegramProvider};
use time::{Duration, OffsetDateTime};
use tokio::task::JoinHandle;
use uuid::Uuid;
use webhook::{
    WebhookProvider, WebhookSettings, signing::generate_signing_secret, ssrf::validate_webhook_url,
};

type Setup<T> = Result<T, Box<dyn Error + Send + Sync>>;
type ConfigPatchResult = Result<(Value, Option<String>), ChannelError>;
type UpdatePrep = Result<(ChannelUpdatePlan, Option<String>), ChannelError>;
type SecretRotation = Result<(String, Option<String>), ChannelError>;

pub(crate) struct ChannelsSetup<'cfg> {
    pub pool: PgPool,
    pub public_host: Option<&'cfg str>,
    pub mailer: Arc<Mailer>,
    pub events: LiveHub,
    pub shutdown: Shutdown,
}

pub(crate) struct CreateLinkRequest {
    pub kind: ChannelKind,
    pub target_kind: LinkTargetKind,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
}

pub(crate) struct NotificationChannels {
    pool: PgPool,
    registry: ChannelRegistry,
    webhook: Arc<WebhookProvider>,
    public_base_url: Option<String>,
    events: LiveHub,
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
        let config = serde_json::from_value::<ChannelConfig>(self.config)
            .map_err(ChannelError::storage("decode stored channel config"))?;
        Ok(ChannelView {
            id: self.id,
            kind,
            space_id: self.space_id,
            project_id: self.project_id,
            label: self.label,
            enabled: self.enabled,
            events: self.events,
            metadata: config.into_metadata(),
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

impl NotificationChannels {
    pub(crate) fn configured(setup: ChannelsSetup<'_>) -> Setup<Arc<Self>> {
        let providers = setup_providers(setup.mailer)?;
        let public_base_url = normalize_public_base(setup.public_host);
        let tasks = spawn_workers(WorkerSpawn {
            pool: &setup.pool,
            registry: &providers.registry,
            telegram: providers.active_telegram,
            public_base_url: public_base_url.as_deref(),
            events: setup.events.clone(),
            shutdown: setup.shutdown,
        });
        Ok(Arc::new(Self {
            pool: setup.pool,
            registry: providers.registry,
            webhook: providers.webhook,
            public_base_url,
            events: setup.events,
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

    pub(crate) async fn create(
        &self,
        actor: Uuid,
        request: CreateChannel,
    ) -> Result<ChannelWithSecret, ChannelError> {
        verify_scope_permission(&self.pool, actor, request.space_id, request.project_id).await?;
        let created = self.create_direct_target(actor, request).await?;
        broadcast_channel_change(
            &self.events,
            actor,
            created.channel.space_id,
            created.channel.project_id,
        );
        Ok(created)
    }

    async fn create_direct_target(
        &self,
        actor: Uuid,
        request: CreateChannel,
    ) -> Result<ChannelWithSecret, ChannelError> {
        let events = validate_events(request.events)?;
        let scope = ChannelScope::new(actor, request.space_id, request.project_id);
        match request.target {
            DirectChannelTarget::Webhook { url, timeout_secs } => {
                let spec = WebhookSpec { url, timeout_secs };
                let draft = WebhookDraft::build(scope, &request.label, events, spec)?;
                self.create_webhook(draft).await
            }
            DirectChannelTarget::Email { email } => {
                let draft = EmailDraft::new(scope, request.label, events, email);
                self.create_email(draft).await
            }
        }
    }

    async fn create_webhook(&self, draft: WebhookDraft) -> Result<ChannelWithSecret, ChannelError> {
        let _ = self.require_configured(ChannelKind::Webhook)?;
        let parsed = validate_webhook_url(&draft.url, self.webhook.policy())?;
        let timeout =
            validate_webhook_timeout(draft.timeout_secs.unwrap_or(DEFAULT_WEBHOOK_TIMEOUT_SECS))?;
        let secret = generate_signing_secret()?;
        let channel_id = Uuid::new_v4();
        let config = ChannelConfig::Webhook {
            url: parsed.to_string(),
            secret: secret.clone(),
            timeout_secs: timeout,
        };
        let view = persist_webhook_channel(&self.pool, channel_id, &draft, &config).await?;
        Ok(ChannelWithSecret {
            channel: view,
            signing_secret: Some(secret),
        })
    }

    async fn create_email(&self, draft: EmailDraft) -> Result<ChannelWithSecret, ChannelError> {
        let _ = self.require_configured(ChannelKind::Email)?;
        let prepared = prepare_email_channel(draft)?;
        let view = insert_email_channel(&self.pool, prepared).await?;
        Ok(ChannelWithSecret {
            channel: view,
            signing_secret: None,
        })
    }

    pub(crate) async fn create_link(
        &self,
        actor: Uuid,
        request: CreateLinkRequest,
    ) -> Result<IssuedLinkToken, ChannelError> {
        ensure_link_mode(request.kind)?;
        verify_scope_permission(&self.pool, actor, request.space_id, request.project_id).await?;
        let status = self.require_configured(request.kind)?.status().await;
        let token = generate_link_token()?;
        let link = PendingToken {
            actor,
            request: &request,
            token: &token,
            expires_at: link_expiry()?,
        };
        let id = insert_link_token(&self.pool, &link).await?;
        Ok(build_issued_link(id, &link, status_bot_username(status)))
    }

    pub(crate) async fn update(
        &self,
        actor: Uuid,
        channel_id: Uuid,
        patch: UpdateChannel,
    ) -> Result<ChannelWithSecret, ChannelError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(ChannelError::storage("begin channel update transaction"))?;
        let existing = load_authorized_channel_for_update(&mut tx, actor, channel_id).await?;
        let (plan, rotated_secret) = plan_channel_update(self.webhook.policy(), existing, patch)?;
        let view = save_channel_update(&mut *tx, channel_id, plan).await?;
        tx.commit()
            .await
            .map_err(ChannelError::storage("commit channel update transaction"))?;
        broadcast_channel_change(&self.events, actor, view.space_id, view.project_id);
        Ok(ChannelWithSecret {
            channel: view,
            signing_secret: rotated_secret,
        })
    }

    pub(crate) async fn delete(&self, actor: Uuid, channel_id: Uuid) -> Result<(), ChannelError> {
        let existing = load_authorized_channel(&self.pool, actor, channel_id).await?;
        let _ = sqlx::query("DELETE FROM notification_channels WHERE id = $1")
            .bind(channel_id)
            .execute(&self.pool)
            .await
            .map_err(ChannelError::storage("delete notification channel"))?;
        broadcast_channel_change(&self.events, actor, existing.space_id, existing.project_id);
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
        let sender = self.require_configured(kind)?;
        let message = test_message(&row, self.public_base_url.clone(), locale);
        let config = serde_json::from_value::<ChannelConfig>(row.config)
            .map_err(ChannelError::storage("decode stored channel config"))?;
        let outcome = sender.send(&config, &message).await;
        record_test_outcome(&self.pool, channel_id, outcome).await
    }

    fn require_configured(
        &self,
        kind: ChannelKind,
    ) -> Result<registry::SharedSender, ChannelError> {
        self.registry
            .get(kind)
            .filter(|provider| provider.is_configured())
            .ok_or(ChannelError::ProviderNotConfigured)
    }
}

impl Drop for NotificationChannels {
    fn drop(&mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
        }
    }
}

struct ProviderSetup {
    registry: ChannelRegistry,
    active_telegram: Option<Arc<TelegramProvider>>,
    webhook: Arc<WebhookProvider>,
}

#[derive(Clone, Copy)]
struct ChannelScope {
    actor: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
}

impl ChannelScope {
    const fn new(actor: Uuid, space_id: Option<Uuid>, project_id: Option<Uuid>) -> Self {
        Self {
            actor,
            space_id,
            project_id,
        }
    }
}

struct WebhookSpec {
    url: String,
    timeout_secs: Option<u64>,
}

struct WebhookDraft {
    scope: ChannelScope,
    label: String,
    events: Vec<String>,
    url: String,
    timeout_secs: Option<u64>,
}

impl WebhookDraft {
    fn build(
        scope: ChannelScope,
        raw_label: &str,
        events: Vec<String>,
        spec: WebhookSpec,
    ) -> Result<Self, ChannelError> {
        Ok(Self {
            scope,
            label: validate_label(raw_label)?,
            events,
            url: spec.url,
            timeout_secs: spec.timeout_secs,
        })
    }
}

struct EmailDraft {
    scope: ChannelScope,
    label: String,
    events: Vec<String>,
    email: String,
}

impl EmailDraft {
    const fn new(scope: ChannelScope, label: String, events: Vec<String>, email: String) -> Self {
        Self {
            scope,
            label,
            events,
            email,
        }
    }
}

struct PendingToken<'req> {
    actor: Uuid,
    request: &'req CreateLinkRequest,
    token: &'req str,
    expires_at: OffsetDateTime,
}

struct ChannelMetaUpdate {
    label: String,
    enabled: bool,
    events: Vec<String>,
}

struct PreparedEmailChannel {
    id: Uuid,
    actor: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
    label: String,
    events: Vec<String>,
    config: Value,
    external_key: String,
}

struct ChannelConfigUpdate {
    meta: ChannelMetaUpdate,
    config: Value,
    external_key: Option<String>,
}

enum ChannelUpdatePlan {
    MetaOnly(ChannelMetaUpdate),
    WithConfig(ChannelConfigUpdate),
}

#[derive(Clone, Copy)]
enum SecretRotationAction {
    Keep,
    Rotate,
}

struct WebhookConfigPatch {
    url: Option<String>,
    timeout_secs: Option<u64>,
    rotation: SecretRotationAction,
}

impl WebhookConfigPatch {
    const fn from_update(
        url: Option<String>,
        timeout_secs: Option<u64>,
        rotate_secret: Option<bool>,
    ) -> Self {
        let rotation = if matches!(rotate_secret, Some(true)) {
            SecretRotationAction::Rotate
        } else {
            SecretRotationAction::Keep
        };
        Self {
            url,
            timeout_secs,
            rotation,
        }
    }

    const fn has_changes(&self) -> bool {
        self.url.is_some()
            || self.timeout_secs.is_some()
            || matches!(self.rotation, SecretRotationAction::Rotate)
    }
}

struct StoredWebhook {
    url: String,
    secret: String,
    timeout_secs: u64,
}

fn plan_channel_update(
    policy: webhook::ssrf::WebhookPolicy,
    existing: ChannelRow,
    patch: UpdateChannel,
) -> UpdatePrep {
    let meta = build_meta_update(&existing, &patch)?;
    let webhook_patch =
        WebhookConfigPatch::from_update(patch.url, patch.timeout_secs, patch.rotate_secret);
    if webhook_patch.has_changes() && patch.email.is_some() {
        return Err(ChannelError::InvalidInput(
            "email",
            "Cannot combine webhook and email fields in one update.",
        ));
    }
    if let Some(raw_email) = patch.email.as_deref() {
        return plan_email_update(meta, &existing.kind, raw_email);
    }
    if !webhook_patch.has_changes() {
        return Ok((ChannelUpdatePlan::MetaOnly(meta), None));
    }
    plan_webhook_update(policy, meta, existing.config, &webhook_patch)
}

fn build_meta_update(
    existing: &ChannelRow,
    patch: &UpdateChannel,
) -> Result<ChannelMetaUpdate, ChannelError> {
    Ok(ChannelMetaUpdate {
        label: patch
            .label
            .as_deref()
            .map_or_else(|| Ok(existing.label.clone()), validate_label)?,
        enabled: patch.enabled.unwrap_or(existing.enabled),
        events: patch
            .events
            .clone()
            .map_or_else(|| Ok(existing.events.clone()), validate_events)?,
    })
}

fn plan_webhook_update(
    policy: webhook::ssrf::WebhookPolicy,
    meta: ChannelMetaUpdate,
    raw_config: Value,
    patch: &WebhookConfigPatch,
) -> UpdatePrep {
    let stored = decode_stored_webhook(raw_config)?;
    let (config, rotated) = patch_webhook_config(policy, stored, patch)?;
    Ok((
        ChannelUpdatePlan::WithConfig(ChannelConfigUpdate {
            meta,
            config,
            external_key: None,
        }),
        rotated,
    ))
}

fn plan_email_update(meta: ChannelMetaUpdate, raw_kind: &str, raw_email: &str) -> UpdatePrep {
    if decode_kind(raw_kind)? != ChannelKind::Email {
        return Err(ChannelError::InvalidInput(
            "email",
            "Only email channels have a destination email address.",
        ));
    }
    let email = normalize_email_address(raw_email)
        .map_err(|_invalid| ChannelError::InvalidInput("email", "Enter a valid email address."))?;
    let external_key = email.to_ascii_lowercase();
    let config = serialize_email_config(email)?;
    Ok((
        ChannelUpdatePlan::WithConfig(ChannelConfigUpdate {
            meta,
            config,
            external_key: Some(external_key),
        }),
        None,
    ))
}

fn patch_webhook_config(
    policy: webhook::ssrf::WebhookPolicy,
    stored: StoredWebhook,
    patch: &WebhookConfigPatch,
) -> ConfigPatchResult {
    let next_url = match patch.url.as_deref() {
        Some(raw) => validate_webhook_url(raw, policy)?.to_string(),
        None => stored.url,
    };
    let next_timeout = match patch.timeout_secs {
        Some(secs) => validate_webhook_timeout(secs)?,
        None => stored.timeout_secs,
    };
    let (next_secret, revealed) = resolve_rotated_secret(stored.secret, patch.rotation)?;
    let next_config = ChannelConfig::Webhook {
        url: next_url,
        secret: next_secret,
        timeout_secs: next_timeout,
    };
    let serialized = serde_json::to_value(next_config)
        .map_err(ChannelError::storage("serialize webhook channel config"))?;
    Ok((serialized, revealed))
}

fn decode_stored_webhook(raw_config: Value) -> Result<StoredWebhook, ChannelError> {
    let stored = serde_json::from_value::<ChannelConfig>(raw_config)
        .map_err(ChannelError::storage("decode stored channel config"))?;
    match stored {
        ChannelConfig::Webhook {
            url,
            secret,
            timeout_secs,
        } => Ok(StoredWebhook {
            url,
            secret,
            timeout_secs,
        }),
        ChannelConfig::Telegram { .. } | ChannelConfig::Email { .. } => {
            Err(ChannelError::InvalidInput(
                "url",
                "URL, timeout, and secret rotation apply only to webhook channels.",
            ))
        }
    }
}

struct WorkerSpawn<'cfg> {
    pool: &'cfg PgPool,
    registry: &'cfg ChannelRegistry,
    telegram: Option<Arc<TelegramProvider>>,
    public_base_url: Option<&'cfg str>,
    events: LiveHub,
    shutdown: Shutdown,
}

const fn ensure_link_mode(kind: ChannelKind) -> Result<(), ChannelError> {
    if matches!(kind.setup_mode(), ProviderSetupMode::Link) {
        Ok(())
    } else {
        Err(ChannelError::InvalidInput(
            "kind",
            "This notification provider uses direct setup rather than link tokens.",
        ))
    }
}

fn resolve_rotated_secret(current: String, action: SecretRotationAction) -> SecretRotation {
    match action {
        SecretRotationAction::Rotate => {
            let fresh = generate_signing_secret()?;
            Ok((fresh.clone(), Some(fresh)))
        }
        SecretRotationAction::Keep => Ok((current, None)),
    }
}

fn status_bot_username(status: ChannelProviderStatus) -> Option<String> {
    match status.details {
        ProviderDetails::Telegram { bot_username, .. } => bot_username,
        ProviderDetails::Webhook { .. } | ProviderDetails::Email { .. } => None,
    }
}

fn prepare_email_channel(draft: EmailDraft) -> Result<PreparedEmailChannel, ChannelError> {
    let email = normalize_email_address(&draft.email)
        .map_err(|_invalid| ChannelError::InvalidInput("email", "Enter a valid email address."))?;
    let label = validate_label(email_label(&draft.label, &email))?;
    let external_key = email.to_ascii_lowercase();
    let config = serialize_email_config(email)?;
    Ok(PreparedEmailChannel {
        id: Uuid::new_v4(),
        actor: draft.scope.actor,
        space_id: draft.scope.space_id,
        project_id: draft.scope.project_id,
        label,
        events: draft.events,
        config,
        external_key,
    })
}

fn email_label<'text>(draft_label: &'text str, email: &'text str) -> &'text str {
    if draft_label.trim().is_empty() {
        email
    } else {
        draft_label
    }
}

fn serialize_email_config(email: String) -> Result<Value, ChannelError> {
    serde_json::to_value(ChannelConfig::Email { email })
        .map_err(ChannelError::storage("serialize email channel config"))
}

async fn insert_email_channel(
    pool: &PgPool,
    prepared: PreparedEmailChannel,
) -> Result<ChannelView, ChannelError> {
    sqlx::query_as::<_, ChannelRow>(INSERT_DIRECT_CHANNEL_SQL)
        .bind(prepared.id)
        .bind(ChannelKind::Email.as_str())
        .bind(prepared.actor)
        .bind(prepared.space_id)
        .bind(prepared.project_id)
        .bind(prepared.label)
        .bind(prepared.events)
        .bind(prepared.config)
        .bind(prepared.external_key)
        .fetch_one(pool)
        .await
        .map_err(map_channel_write_error("create notification channel"))?
        .into_view()
}

async fn persist_webhook_channel(
    pool: &PgPool,
    channel_id: Uuid,
    draft: &WebhookDraft,
    config: &ChannelConfig,
) -> Result<ChannelView, ChannelError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(ChannelError::storage("begin webhook create transaction"))?;
    ensure_webhook_quota(count_scope_webhooks(&mut tx, draft).await?)?;
    let view = insert_webhook_channel(&mut *tx, channel_id, draft, config).await?;
    tx.commit()
        .await
        .map_err(ChannelError::storage("commit webhook create transaction"))?;
    Ok(view)
}

const fn ensure_webhook_quota(existing_count: i64) -> Result<(), ChannelError> {
    if existing_count >= MAX_WEBHOOKS_PER_SCOPE {
        return Err(ChannelError::InvalidInput(
            "kind",
            "Maximum of 10 webhooks per scope reached.",
        ));
    }
    Ok(())
}

async fn count_scope_webhooks(
    tx: &mut Transaction<'_, Postgres>,
    draft: &WebhookDraft,
) -> Result<i64, ChannelError> {
    match (draft.scope.space_id, draft.scope.project_id) {
        (Some(space), Some(project)) => sqlx::query_scalar(COUNT_PROJECT_WEBHOOKS_SQL)
            .bind(space)
            .bind(project)
            .fetch_one(&mut **tx)
            .await
            .map_err(ChannelError::storage("count project webhook channels")),
        (Some(space), None) => sqlx::query_scalar(COUNT_SPACE_WEBHOOKS_SQL)
            .bind(space)
            .fetch_one(&mut **tx)
            .await
            .map_err(ChannelError::storage("count space webhook channels")),
        (None, _) => sqlx::query_scalar(COUNT_PERSONAL_WEBHOOKS_SQL)
            .bind(draft.scope.actor)
            .fetch_one(&mut **tx)
            .await
            .map_err(ChannelError::storage("count personal webhook channels")),
    }
}

async fn insert_webhook_channel<'exec, E: PgExecutor<'exec>>(
    executor: E,
    channel_id: Uuid,
    draft: &WebhookDraft,
    config: &ChannelConfig,
) -> Result<ChannelView, ChannelError> {
    let serialized = serde_json::to_value(config)
        .map_err(ChannelError::storage("serialize webhook channel config"))?;
    let external_key = format!("wh:{channel_id}");
    sqlx::query_as::<_, ChannelRow>(INSERT_DIRECT_CHANNEL_SQL)
        .bind(channel_id)
        .bind(ChannelKind::Webhook.as_str())
        .bind(draft.scope.actor)
        .bind(draft.scope.space_id)
        .bind(draft.scope.project_id)
        .bind(&draft.label)
        .bind(&draft.events)
        .bind(serialized)
        .bind(external_key)
        .fetch_one(executor)
        .await
        .map_err(ChannelError::storage("create webhook notification channel"))?
        .into_view()
}

async fn save_channel_update<'exec, E: PgExecutor<'exec>>(
    executor: E,
    channel_id: Uuid,
    plan: ChannelUpdatePlan,
) -> Result<ChannelView, ChannelError> {
    match plan {
        ChannelUpdatePlan::MetaOnly(meta) => save_channel_meta(executor, channel_id, meta).await,
        ChannelUpdatePlan::WithConfig(update) => {
            save_channel_with_config(executor, channel_id, update).await
        }
    }
}

async fn save_channel_meta<'exec, E: PgExecutor<'exec>>(
    executor: E,
    channel_id: Uuid,
    meta: ChannelMetaUpdate,
) -> Result<ChannelView, ChannelError> {
    sqlx::query_as::<_, ChannelRow>(UPDATE_CHANNEL_META_SQL)
        .bind(channel_id)
        .bind(meta.label)
        .bind(meta.enabled)
        .bind(meta.events)
        .fetch_one(executor)
        .await
        .map_err(map_channel_write_error("update notification channel"))?
        .into_view()
}

async fn save_channel_with_config<'exec, E: PgExecutor<'exec>>(
    executor: E,
    channel_id: Uuid,
    update: ChannelConfigUpdate,
) -> Result<ChannelView, ChannelError> {
    sqlx::query_as::<_, ChannelRow>(UPDATE_CHANNEL_WITH_CONFIG_SQL)
        .bind(channel_id)
        .bind(update.meta.label)
        .bind(update.meta.enabled)
        .bind(update.meta.events)
        .bind(update.config)
        .bind(update.external_key)
        .fetch_one(executor)
        .await
        .map_err(map_channel_write_error("update notification channel"))?
        .into_view()
}

fn map_channel_write_error(operation: &'static str) -> impl FnOnce(SqlxError) -> ChannelError {
    move |error| {
        if let Some(db) = error.as_database_error()
            && db.code().as_deref() == Some("23505")
        {
            return ChannelError::Conflict;
        }
        ChannelError::storage(operation)(error)
    }
}

fn broadcast_channel_change(
    events: &LiveHub,
    actor: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
) {
    match (space_id, project_id) {
        (Some(space), Some(project)) => events.project_changed(space, project),
        (Some(space), None) => events.space_changed(space),
        (None, _) => events.inbox_changed(actor),
    }
}

fn setup_providers(mailer: Arc<Mailer>) -> Setup<ProviderSetup> {
    let telegram_cfg = TelegramConfig::from_env();
    let telegram_enabled = telegram_cfg.is_some();
    let telegram = Arc::new(TelegramProvider::new(telegram_cfg)?);
    let webhook = Arc::new(WebhookProvider::new(WebhookSettings::from_env()));
    let email = Arc::new(EmailProvider::new(mailer));
    let mut registry = ChannelRegistry::new();
    registry.register(telegram.clone());
    registry.register(webhook.clone());
    registry.register(email);
    Ok(ProviderSetup {
        registry,
        active_telegram: telegram_enabled.then_some(telegram),
        webhook,
    })
}

fn spawn_workers(ctx: WorkerSpawn<'_>) -> Vec<JoinHandle<()>> {
    let mut handles = Vec::new();
    if let Some(telegram) = ctx.telegram {
        handles.push(tokio::spawn(telegram::poller::run(
            ctx.pool.clone(),
            telegram,
            ctx.events,
            ctx.shutdown.clone(),
        )));
    }
    if ctx.registry.has_configured_provider() {
        handles.push(tokio::spawn(worker::run(
            ctx.pool.clone(),
            ctx.registry.clone(),
            ctx.public_base_url.map(str::to_owned),
            ctx.shutdown,
        )));
    }
    handles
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
        delivery_id: Uuid::new_v4(),
        event_kind: String::from("channel_test"),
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
    authorize_channel_row(pool, actor, &row).await?;
    Ok(row)
}

async fn load_authorized_channel_for_update(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    channel_id: Uuid,
) -> Result<ChannelRow, ChannelError> {
    let row = sqlx::query_as::<_, ChannelRow>(LOAD_CHANNEL_FOR_UPDATE_SQL)
        .bind(channel_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ChannelError::storage("lock notification channel"))?
        .ok_or(ChannelError::NotFound)?;
    authorize_channel_row(&mut **tx, actor, &row).await?;
    Ok(row)
}

async fn authorize_channel_row<'exec, E: PgExecutor<'exec>>(
    executor: E,
    actor: Uuid,
    row: &ChannelRow,
) -> Result<(), ChannelError> {
    if row.space_id.is_none() {
        if row.owner_user_id != actor {
            return Err(ChannelError::NotFound);
        }
        return Ok(());
    }
    verify_scope_permission(executor, actor, row.space_id, row.project_id).await
}

async fn verify_scope_permission<'exec, E: PgExecutor<'exec>>(
    executor: E,
    actor: Uuid,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
) -> Result<(), ChannelError> {
    match (space_id, project_id) {
        (None, Some(_)) => Err(ChannelError::InvalidInput(
            "space_id",
            "space_id is required when project_id is provided.",
        )),
        (None, None) => verify_personal_actor(executor, actor).await,
        (Some(space), Some(project)) => verify_project_admin(executor, actor, space, project).await,
        (Some(space), None) => verify_space_manager(executor, actor, space).await,
    }
}

async fn verify_personal_actor<'exec, E: PgExecutor<'exec>>(
    executor: E,
    actor: Uuid,
) -> Result<(), ChannelError> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM users WHERE id = $1 AND is_active AND NOT is_bot)",
    )
    .bind(actor)
    .fetch_one(executor)
    .await
    .map_err(ChannelError::storage("verify personal channel owner"))?;
    if allowed {
        Ok(())
    } else {
        Err(ChannelError::Forbidden)
    }
}

async fn verify_project_admin<'exec, E: PgExecutor<'exec>>(
    executor: E,
    actor: Uuid,
    space: Uuid,
    project: Uuid,
) -> Result<(), ChannelError> {
    let allowed: bool = sqlx::query_scalar(VERIFY_PROJECT_ADMIN_SQL)
        .bind(space)
        .bind(project)
        .bind(actor)
        .fetch_one(executor)
        .await
        .map_err(ChannelError::storage("verify project channel permission"))?;
    if allowed {
        Ok(())
    } else {
        Err(ChannelError::Forbidden)
    }
}

async fn verify_space_manager<'exec, E: PgExecutor<'exec>>(
    executor: E,
    actor: Uuid,
    space: Uuid,
) -> Result<(), ChannelError> {
    let allowed: bool = sqlx::query_scalar(VERIFY_SPACE_MANAGER_SQL)
        .bind(space)
        .bind(actor)
        .fetch_one(executor)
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
        ChannelKind::Webhook | ChannelKind::Email => None,
    }
}

pub(crate) fn normalize_public_base(host: Option<&str>) -> Option<String> {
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

const LOAD_CHANNEL_FOR_UPDATE_SQL: &str = "SELECT id, kind, owner_user_id, space_id, project_id,
        label, enabled, events, config, last_error, last_delivered_at, created_at
     FROM notification_channels WHERE id = $1 FOR UPDATE";

const COUNT_PROJECT_WEBHOOKS_SQL: &str = "SELECT count(*) FROM notification_channels
     WHERE kind = 'webhook' AND space_id = $1 AND project_id = $2";

const COUNT_SPACE_WEBHOOKS_SQL: &str = "SELECT count(*) FROM notification_channels
     WHERE kind = 'webhook' AND space_id = $1 AND project_id IS NULL";

const COUNT_PERSONAL_WEBHOOKS_SQL: &str = "SELECT count(*) FROM notification_channels
     WHERE kind = 'webhook' AND owner_user_id = $1 AND space_id IS NULL";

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

const INSERT_DIRECT_CHANNEL_SQL: &str = "INSERT INTO notification_channels
     (id, kind, owner_user_id, space_id, project_id, label, enabled, events, config, external_key)
     VALUES ($1, $2, $3, $4, $5, $6, true, $7, $8, $9)
     RETURNING id, kind, owner_user_id, space_id, project_id, label, enabled, events,
               config, last_error, last_delivered_at, created_at";

const INSERT_LINK_TOKEN: &str = "INSERT INTO channel_link_tokens
     (kind, owner_user_id, space_id, project_id, target_kind, token_hash, expires_at)
     VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id";

const UPDATE_CHANNEL_META_SQL: &str = "UPDATE notification_channels
     SET label = $2, enabled = $3, events = $4,
         last_error = CASE WHEN $3 THEN NULL ELSE last_error END,
         updated_at = now()
     WHERE id = $1
     RETURNING id, kind, owner_user_id, space_id, project_id, label, enabled, events,
               config, last_error, last_delivered_at, created_at";

const UPDATE_CHANNEL_WITH_CONFIG_SQL: &str = "UPDATE notification_channels
     SET label = $2, enabled = $3, events = $4, config = $5,
         external_key = COALESCE($6, external_key),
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

#[cfg(test)]
mod tests {
    use super::{
        ChannelConfig, ChannelError, ChannelKind, ChannelRegistry, ChannelRow, ChannelScope,
        ChannelUpdatePlan, EmailDraft, TelegramProvider, UpdateChannel, WebhookProvider,
        WebhookSettings, ensure_webhook_quota, plan_channel_update, prepare_email_channel,
        setup_providers,
    };
    use crate::{
        application::{
            channels::{
                ChannelMetadata, MAX_WEBHOOKS_PER_SCOPE, ProviderDetails, ProviderSetupMode,
            },
            mailer::{EmailMessage, MailError, MailTransport, Mailer},
        },
        infrastructure::channels::webhook::ssrf::WebhookPolicy,
    };
    use async_trait::async_trait;
    use serde_json::json;
    use std::sync::Arc;
    use time::OffsetDateTime;
    use uuid::Uuid;

    struct NoopTransport;

    #[async_trait]
    impl MailTransport for NoopTransport {
        async fn send(&self, _message: &EmailMessage) -> Result<(), MailError> {
            Ok(())
        }
    }

    fn sample_channel_row(kind: &str, config: serde_json::Value) -> ChannelRow {
        ChannelRow {
            id: Uuid::new_v4(),
            kind: String::from(kind),
            owner_user_id: Uuid::new_v4(),
            space_id: None,
            project_id: None,
            label: String::from("Alerts"),
            enabled: true,
            events: vec![String::from("tasks")],
            config,
            last_error: None,
            last_delivered_at: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    fn empty_update() -> UpdateChannel {
        UpdateChannel {
            label: None,
            enabled: None,
            events: None,
            url: None,
            timeout_secs: None,
            rotate_secret: None,
            email: None,
        }
    }

    #[test]
    fn meta_only_patch_never_touches_channel_config() {
        let row = sample_channel_row("telegram", json!({"corrupt_or_concurrent": true}));
        let patch = UpdateChannel {
            label: Some(String::from("Renamed")),
            enabled: Some(false),
            ..empty_update()
        };
        let (plan, secret) =
            plan_channel_update(WebhookPolicy::strict(), row, patch).expect("meta plan");
        assert!(secret.is_none(), "no secret rotated");
        assert!(
            matches!(plan, ChannelUpdatePlan::MetaOnly(_)),
            "must select MetaOnly SQL so config column is untouched"
        );
    }

    #[test]
    fn webhook_config_patch_selects_config_update_and_rotates_secret() {
        let cfg = json!({
            "provider": "webhook", "url": "https://hooks.example.com/v1",
            "secret": "whsec_old", "timeout_secs": 10
        });
        let patch = UpdateChannel {
            timeout_secs: Some(15),
            rotate_secret: Some(true),
            ..empty_update()
        };
        let (plan, secret) = plan_channel_update(
            WebhookPolicy::strict(),
            sample_channel_row("webhook", cfg),
            patch,
        )
        .expect("config plan");
        assert!(secret.is_some(), "secret rotated");
        assert!(
            matches!(plan, ChannelUpdatePlan::WithConfig(_)),
            "must write config when timeout or secret changes"
        );
    }

    #[test]
    fn email_config_patch_updates_address_and_external_key() {
        let cfg = json!({"provider": "email", "email": "old@example.org"});
        let patch = UpdateChannel {
            email: Some(String::from(" Team@Example.ORG ")),
            ..empty_update()
        };
        let (plan, secret) = plan_channel_update(
            WebhookPolicy::strict(),
            sample_channel_row("email", cfg),
            patch,
        )
        .expect("email plan");
        assert!(secret.is_none(), "email never rotates signing secret");
        match plan {
            ChannelUpdatePlan::WithConfig(update) => {
                assert_eq!(update.external_key.as_deref(), Some("team@example.org"));
            }
            ChannelUpdatePlan::MetaOnly(_) => panic!("expected WithConfig plan"),
        }
    }

    #[test]
    fn webhook_quota_enforces_per_scope_cap() {
        assert!(
            ensure_webhook_quota(MAX_WEBHOOKS_PER_SCOPE - 1).is_ok(),
            "below cap allowed"
        );
        match ensure_webhook_quota(MAX_WEBHOOKS_PER_SCOPE) {
            Err(ChannelError::InvalidInput("kind", msg)) => {
                assert_eq!(msg, "Maximum of 10 webhooks per scope reached.");
            }
            other => panic!("expected quota error, got {other:?}"),
        }
    }

    #[test]
    fn registry_detects_configured_provider_without_telegram() {
        let telegram = Arc::new(TelegramProvider::new(None).expect("unconfigured telegram"));
        let webhook = Arc::new(WebhookProvider::new(WebhookSettings {
            enabled: true,
            policy: WebhookPolicy::strict(),
        }));
        let mut registry = ChannelRegistry::new();
        registry.register(telegram);
        assert!(
            !registry.has_configured_provider(),
            "no configured provider yet"
        );
        registry.register(webhook);
        assert!(
            registry.has_configured_provider(),
            "webhook enables outbox worker without Telegram"
        );
        assert!(
            registry.get(ChannelKind::Webhook).is_some(),
            "webhook registered"
        );
    }

    #[test]
    fn registry_lists_only_configured_provider_kinds() {
        let telegram = Arc::new(TelegramProvider::new(None).expect("unconfigured telegram"));
        let webhook = Arc::new(WebhookProvider::new(WebhookSettings {
            enabled: true,
            policy: WebhookPolicy::strict(),
        }));
        let mut registry = ChannelRegistry::new();
        registry.register(telegram);
        assert!(registry.configured_kinds().is_empty(), "none configured");
        registry.register(webhook);
        assert_eq!(registry.configured_kinds(), vec!["webhook"]);
    }

    #[tokio::test]
    async fn setup_providers_registers_email_with_typed_details() {
        let mailer = Arc::new(Mailer::with_transport(
            String::from("Unidone <no-reply@example.org>"),
            Arc::new(NoopTransport),
        ));
        let providers = setup_providers(mailer).expect("provider setup");
        let statuses = providers.registry.statuses().await;
        let email_status = statuses
            .iter()
            .find(|status| status.kind == ChannelKind::Email)
            .expect("email provider status");
        assert!(email_status.configured);
        assert_eq!(email_status.setup_mode, ProviderSetupMode::Direct);
        assert_eq!(
            email_status.details,
            ProviderDetails::Email {
                from_address: Some(String::from("Unidone <no-reply@example.org>")),
            }
        );
    }

    #[test]
    fn prepares_email_channel_and_decodes_metadata() {
        let draft = EmailDraft {
            scope: ChannelScope {
                actor: Uuid::new_v4(),
                space_id: None,
                project_id: None,
            },
            label: String::new(),
            events: vec![String::from("tasks")],
            email: String::from(" Alerts@Example.ORG "),
        };
        let prepared = prepare_email_channel(draft).expect("valid email channel");
        assert_eq!(prepared.label, "Alerts@Example.ORG");
        assert_eq!(prepared.external_key, "alerts@example.org");
        let view = sample_channel_row("email", prepared.config)
            .into_view()
            .expect("email view");
        let expected = ChannelMetadata::Email {
            email: String::from("Alerts@Example.ORG"),
        };
        assert_eq!(view.metadata, expected);
    }

    #[test]
    fn webhook_metadata_never_exposes_signing_secret() {
        let key = String::from("whsec_aaaabbbbccccdddd");
        let config = ChannelConfig::Webhook {
            url: String::from("https://hooks.example.com/unidone"),
            secret: key.clone(),
            timeout_secs: 10,
        };
        let metadata = config.into_metadata();
        let serialized = serde_json::to_string(&metadata).expect("serialize metadata");
        assert!(!serialized.contains(&key), "raw secret must never leak");
        assert_eq!(
            metadata,
            ChannelMetadata::Webhook {
                url: String::from("https://hooks.example.com/unidone"),
                secret_hint: String::from("whsec_…dddd"),
                timeout_secs: 10,
            }
        );
    }
}
