use crate::{
    application::{
        TrackerStores,
        admin::RuntimeConfig,
        auth::{Auth, AuthError, RegistrationMode, SessionTtl},
        avatars::SharedAvatars,
        calendar::{CalendarFeedService, CalendarFeedStore},
        events::LiveHub,
        mailer::Mailer,
        shutdown::Shutdown,
    },
    infrastructure::{
        channels::{ChannelsSetup, NotificationChannels, normalize_public_base},
        mailer,
        passwords::ArgonPasswords,
        postgres::{
            accounts::PgAccounts,
            admin::PgAdmin,
            attachments::{AttachmentConfig, PgAttachments},
            avatars::PgAvatars,
            calendar::PgCalendarFeed,
            notifications::PgInbox,
            oauth::PgOAuth,
            projects::PgProjects,
            spaces::PgSpaces,
            tasks::PgTasks,
        },
        push::WebPush,
        storage::Files,
    },
    presentation::{
        http::{self, events::EventsState, rate_limit::AuthRateLimiter},
        mcp,
        oauth::OAuth,
    },
};
use axum::Router;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{env, error::Error, io, sync::Arc, time::Duration};
use time::OffsetDateTime;
use tokio::sync::watch;

type ServerResult<T> = Result<T, Box<dyn Error + Send + Sync>>;
type ApiResult = ServerResult<Router>;

/// Builds the HTTP API for a migrated `PostgreSQL` database.
///
/// # Errors
///
/// Returns an error if the upload limit is invalid or database, S3, or authentication setup fails.
pub async fn api(database_url: &str) -> ApiResult {
    build_api(database_url, Shutdown::never()).await
}

/// Builds the HTTP API with a cooperative shutdown channel for background workers and streams.
///
/// # Errors
///
/// Returns an error if configuration, database, S3, or authentication setup fails.
pub async fn api_with_shutdown(database_url: &str, shutdown: watch::Receiver<bool>) -> ApiResult {
    build_api(database_url, Shutdown::from_receiver(shutdown)).await
}

struct UploadLimit {
    bytes: i64,
    mib: i64,
}

#[derive(Clone, Copy)]
struct AuthSettings {
    mode: RegistrationMode,
    session_ttl: SessionTtl,
}

struct ServerSettings {
    upload_limit: i64,
    upload_limit_mib: i64,
    auth: AuthSettings,
    limiter: AuthRateLimiter,
    mailer: Arc<Mailer>,
}

fn load_settings() -> io::Result<ServerSettings> {
    let limit = attachment_upload_limit()?;
    Ok(ServerSettings {
        upload_limit: limit.bytes,
        upload_limit_mib: limit.mib,
        auth: AuthSettings {
            mode: RegistrationMode::from_env()?,
            session_ttl: SessionTtl::from_env()?,
        },
        limiter: AuthRateLimiter::from_env()?,
        mailer: mailer::configured_from_env()?,
    })
}

async fn build_api(database_url: &str, shutdown: Shutdown) -> ApiResult {
    let settings = load_settings()?;
    let pool = connect_pool(database_url).await?;
    let files = Files::configured().await?;
    ApiRuntime::assemble(pool, files, settings, shutdown)
        .into_router()
        .await
}

async fn connect_pool(database_url: &str) -> ServerResult<PgPool> {
    let max_connections = pool_max_connections()?;
    Ok(PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(10))
        .idle_timeout(Duration::from_secs(300))
        .connect(database_url)
        .await?)
}

fn pool_max_connections() -> io::Result<u32> {
    const DEFAULT_MAX_CONNECTIONS: u32 = 30;
    let setting = match env::var("DATABASE_MAX_CONNECTIONS") {
        Ok(setting) => setting,
        Err(env::VarError::NotPresent) => return Ok(DEFAULT_MAX_CONNECTIONS),
        Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidInput, error)),
    };
    setting
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|limit| (1..=200).contains(limit))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "DATABASE_MAX_CONNECTIONS must be an integer between 1 and 200",
            )
        })
}

struct ApiRuntime {
    pool: PgPool,
    attachments: Arc<PgAttachments>,
    stores: TrackerStores,
    hub: LiveHub,
    avatars: SharedAvatars,
    settings: ServerSettings,
    started_at: OffsetDateTime,
    shutdown: Shutdown,
}

impl ApiRuntime {
    fn assemble(pool: PgPool, files: Files, settings: ServerSettings, shutdown: Shutdown) -> Self {
        let hub = LiveHub::new();
        let avatars: SharedAvatars = Arc::new(PgAvatars::new(pool.clone(), files.clone()));
        let attachments = build_attachments(&pool, files, &settings, (&hub, &shutdown));
        let stores = tracker_stores(
            &pool,
            Arc::clone(&attachments),
            hub.clone(),
            shutdown.clone(),
        );
        Self {
            pool,
            attachments,
            stores,
            hub,
            avatars,
            settings,
            started_at: OffsetDateTime::now_utc(),
            shutdown,
        }
    }
    async fn web_push(&self, mcp_host: Option<&str>) -> ServerResult<Arc<WebPush>> {
        let host = push_public_host(mcp_host);
        WebPush::configured(self.pool.clone(), host.as_deref(), self.shutdown.clone()).await
    }
    fn notification_channels(
        &self,
        mcp_host: Option<&str>,
    ) -> ServerResult<Arc<NotificationChannels>> {
        let host = push_public_host(mcp_host);
        NotificationChannels::configured(ChannelsSetup {
            pool: self.pool.clone(),
            public_host: host.as_deref(),
            mailer: Arc::clone(&self.settings.mailer),
            events: self.hub.clone(),
            shutdown: self.shutdown.clone(),
        })
    }
    fn admin_service(&self) -> Arc<PgAdmin> {
        Arc::new(PgAdmin::new(
            self.pool.clone(),
            runtime_config(&self.settings, self.started_at),
            Arc::clone(&self.attachments),
            Arc::clone(&self.settings.mailer),
        ))
    }
    fn auth_service(&self, mcp_host: Option<&str>) -> Result<Auth, AuthError> {
        let public_base = normalize_public_base(push_public_host(mcp_host).as_deref());
        Ok(authentication(
            self.pool.clone(),
            self.hub.clone(),
            self.settings.auth,
            self.shutdown.clone(),
        )?
        .with_mailer(Arc::clone(&self.settings.mailer), public_base))
    }
    async fn into_router(self) -> ApiResult {
        let host = env::var("MCP_PUBLIC_HOST").ok();
        let admin = self.admin_service();
        let workspace = self
            .workspace_router(host.as_deref(), Arc::clone(&admin))
            .await?;
        let auth = self.auth_service(host.as_deref())?;
        let health = http::health_routes(self.pool.clone());
        let oauth = OAuth::new(auth.clone(), PgOAuth::new(self.pool), host.as_deref())?;
        let mcp = mcp::routes(oauth.clone(), self.stores, admin, host);
        let limiter = self.settings.limiter;
        Ok(http::router(auth, workspace, limiter.clone())
            .layer(axum::Extension(self.avatars))
            .merge(health)
            .merge(mcp)
            .merge(oauth.routes(limiter)))
    }
    async fn workspace_router(
        &self,
        host: Option<&str>,
        admin: Arc<PgAdmin>,
    ) -> ServerResult<Router<Auth>> {
        let push = self.web_push(host).await?;
        let channels = self.notification_channels(host)?;
        let calendar = self.calendar_feed(host);
        let events = EventsState {
            pool: self.pool.clone(),
            hub: self.hub.clone(),
            shutdown: self.shutdown.clone(),
        };
        Ok(
            workspace_routes(self.stores.clone(), push, channels, events)
                .merge(http::calendar_routes(calendar))
                .merge(http::admin_routes(admin)),
        )
    }
    fn calendar_feed(&self, mcp_host: Option<&str>) -> CalendarFeedService {
        let public_base = normalize_public_base(push_public_host(mcp_host).as_deref());
        let store: Arc<dyn CalendarFeedStore> = Arc::new(PgCalendarFeed::new(self.pool.clone()));
        CalendarFeedService::new(store, public_base)
    }
}

fn build_attachments(
    pool: &PgPool,
    files: Files,
    settings: &ServerSettings,
    runtime: (&LiveHub, &Shutdown),
) -> Arc<PgAttachments> {
    let config = AttachmentConfig {
        files,
        size_limit: settings.upload_limit,
        events: runtime.0.clone(),
        shutdown: runtime.1.clone(),
    };
    PgAttachments::new(pool.clone(), config)
}

fn runtime_config(settings: &ServerSettings, started_at: OffsetDateTime) -> RuntimeConfig {
    RuntimeConfig {
        env_registration_mode: settings.auth.mode,
        env_upload_limit_mib: settings.upload_limit_mib,
        telegram_configured: env::var("TELEGRAM_BOT_TOKEN")
            .is_ok_and(|token| !token.trim().is_empty()),
        smtp_configured: settings.mailer.is_configured(),
        vapid_file_configured: env::var("WEB_PUSH_PRIVATE_KEY_FILE")
            .is_ok_and(|path| !path.trim().is_empty()),
        started_at,
    }
}

fn push_public_host(mcp_host: Option<&str>) -> Option<String> {
    mcp_host
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            env::var("UNIDONE_HOST")
                .ok()
                .map(|host| host.trim().to_owned())
                .filter(|host| !host.is_empty())
        })
}

fn workspace_routes(
    stores: TrackerStores,
    push: Arc<WebPush>,
    channels: Arc<NotificationChannels>,
    events: EventsState,
) -> Router<Auth> {
    let spaces = stores.spaces.clone();
    http::space_routes(stores.spaces)
        .merge(http::project_routes(stores.projects, stores.boards).layer(axum::Extension(spaces)))
        .merge(http::task_routes(stores.tasks))
        .merge(http::attachment_routes(stores.attachments))
        .merge(http::comment_routes(stores.comments))
        .merge(http::notification_routes(stores.inbox))
        .merge(http::push_routes(push))
        .merge(http::channel_routes(channels))
        .merge(http::event_routes(events))
        .merge(http::avatar_routes())
}

fn tracker_stores(
    pool: &PgPool,
    attachments: Arc<PgAttachments>,
    events: LiveHub,
    shutdown: Shutdown,
) -> TrackerStores {
    let projects = Arc::new(PgProjects::new(pool.clone(), events.clone()));
    TrackerStores {
        inbox: PgInbox::new(pool.clone(), events.clone(), shutdown),
        spaces: Arc::new(PgSpaces::new(pool.clone(), events.clone())),
        attachments: attachments.clone(),
        comments: attachments,
        projects: projects.clone(),
        boards: projects,
        tasks: Arc::new(PgTasks::new(pool.clone(), events)),
    }
}

/// Builds the authentication routes for a migrated `PostgreSQL` database.
///
/// # Errors
///
/// Returns an error if connecting to the database or initializing password hashing fails.
pub async fn auth_api(database_url: &str) -> Result<Router, Box<dyn Error + Send + Sync>> {
    let auth_settings = AuthSettings {
        mode: RegistrationMode::from_env()?,
        session_ttl: SessionTtl::from_env()?,
    };
    let limiter = AuthRateLimiter::from_env()?;
    let configured_mailer = mailer::configured_from_env()?;
    let host = env::var("MCP_PUBLIC_HOST").ok();
    let public_base = normalize_public_base(push_public_host(host.as_deref()).as_deref());
    let pool = connect_pool(database_url).await?;
    let health = http::health_routes(pool.clone());
    let auth = authentication(pool, LiveHub::new(), auth_settings, Shutdown::never())?
        .with_mailer(configured_mailer, public_base);
    Ok(http::router(auth, Router::new(), limiter).merge(health))
}

fn authentication(
    pool: PgPool,
    events: LiveHub,
    settings: AuthSettings,
    shutdown: Shutdown,
) -> Result<Auth, AuthError> {
    Ok(Auth::new(
        PgAccounts::new(pool, events, shutdown),
        ArgonPasswords::new()?,
        settings.mode,
        settings.session_ttl,
    ))
}

const MIB: i64 = 1024 * 1024;
const DEFAULT_UPLOAD_LIMIT: UploadLimit = UploadLimit {
    bytes: 50 * MIB,
    mib: 50,
};

fn attachment_upload_limit() -> io::Result<UploadLimit> {
    let setting = match env::var("ATTACHMENT_UPLOAD_LIMIT_MIB") {
        Ok(setting) => setting,
        Err(env::VarError::NotPresent) => return Ok(DEFAULT_UPLOAD_LIMIT),
        Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidInput, error)),
    };
    setting
        .parse::<i64>()
        .ok()
        .filter(|limit| *limit > 0)
        .and_then(|mib| mib.checked_mul(MIB).map(|bytes| UploadLimit { bytes, mib }))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "ATTACHMENT_UPLOAD_LIMIT_MIB must be a positive integer that fits in bytes",
            )
        })
}
