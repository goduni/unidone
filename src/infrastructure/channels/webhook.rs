pub(crate) mod signing;
pub(crate) mod ssrf;

use crate::application::channels::{
    ChannelConfig, ChannelKind, ChannelMessage, ChannelProviderStatus, ChannelSender,
    DeliveryOutcome, MAX_WEBHOOK_TIMEOUT_SECS, MIN_WEBHOOK_TIMEOUT_SECS, ProviderDetails,
    ProviderSetupMode,
};
use async_trait::async_trait;
use reqwest::{
    Client, RequestBuilder, Response, StatusCode,
    header::{CONTENT_TYPE, USER_AGENT},
    redirect,
};
use signing::{
    HEADER_DELIVERY, HEADER_EVENT, HEADER_SIGNATURE, HEADER_TIMESTAMP, serialize_payload,
    sign_payload,
};
use ssrf::{
    HttpSchemePolicy, NetworkPolicy, ResolveFailure, ResolvedDestination, WebhookPolicy,
    resolve_safe_destination, validate_webhook_url,
};
use std::{env, time::Duration};
use time::OffsetDateTime;
use url::Url;

const MAX_CONNECT_TIMEOUT_SECS: u64 = 5;
const MAX_RESPONSE_BODY_BYTES: usize = 4096;
const WEBHOOK_USER_AGENT: &str = "Unidone-Webhook/1";

#[derive(Clone, Copy, Debug)]
pub(crate) struct WebhookSettings {
    pub enabled: bool,
    pub policy: WebhookPolicy,
}

impl WebhookSettings {
    pub(crate) fn from_env() -> Self {
        let enabled = !is_env_false("WEBHOOKS_ENABLED");
        let scheme = if is_env_true("WEBHOOK_ALLOW_HTTP") {
            HttpSchemePolicy::AllowHttp
        } else {
            HttpSchemePolicy::HttpsOnly
        };
        Self {
            enabled,
            policy: WebhookPolicy {
                scheme,
                network: NetworkPolicy::PublicOnly,
            },
        }
    }
}

fn is_env_true(name: &str) -> bool {
    env::var(name).is_ok_and(|raw| {
        let lower = raw.trim().to_ascii_lowercase();
        matches!(lower.as_str(), "1" | "true" | "yes")
    })
}

fn is_env_false(name: &str) -> bool {
    env::var(name).is_ok_and(|raw| {
        let lower = raw.trim().to_ascii_lowercase();
        matches!(lower.as_str(), "0" | "false" | "no")
    })
}

struct WebhookTarget<'cfg> {
    url: &'cfg str,
    secret: &'cfg str,
    timeout_secs: u64,
}

fn extract_webhook_target(config: &ChannelConfig) -> Option<WebhookTarget<'_>> {
    match config {
        ChannelConfig::Webhook {
            url,
            secret,
            timeout_secs,
        } => Some(WebhookTarget {
            url,
            secret,
            timeout_secs: *timeout_secs,
        }),
        ChannelConfig::Telegram { .. } | ChannelConfig::Email { .. } => None,
    }
}

pub(crate) struct WebhookProvider {
    settings: WebhookSettings,
}

impl WebhookProvider {
    pub(crate) const fn new(settings: WebhookSettings) -> Self {
        Self { settings }
    }

    pub(crate) const fn policy(&self) -> WebhookPolicy {
        self.settings.policy
    }

    async fn deliver_config(
        &self,
        config: &ChannelConfig,
        message: &ChannelMessage,
    ) -> DeliveryOutcome {
        if !self.settings.enabled {
            return DeliveryOutcome::PermanentFailure(String::from(
                "Webhook provider is disabled on this server.",
            ));
        }
        match extract_webhook_target(config) {
            Some(target) => self.deliver(&target, message).await,
            None => DeliveryOutcome::PermanentFailure(String::from(
                "Channel config does not match Webhook provider.",
            )),
        }
    }

    async fn deliver(
        &self,
        target: &WebhookTarget<'_>,
        message: &ChannelMessage,
    ) -> DeliveryOutcome {
        let parsed = match validate_webhook_url(target.url, self.settings.policy) {
            Ok(valid) => valid,
            Err(err) => return DeliveryOutcome::PermanentFailure(err.to_string()),
        };
        let client = match self.prepare_client(&parsed, target.timeout_secs).await {
            Ok(built) => built,
            Err(failure) => return failure,
        };
        send_signed_request(&client, parsed.as_str(), target.secret, message).await
    }

    async fn prepare_client(
        &self,
        parsed: &Url,
        timeout_secs: u64,
    ) -> Result<Client, DeliveryOutcome> {
        let destination = match resolve_safe_destination(parsed, self.settings.policy, timeout_secs)
            .await
        {
            Ok(dest) => dest,
            Err(ResolveFailure::Blocked(reason)) => {
                return Err(DeliveryOutcome::PermanentFailure(String::from(reason)));
            }
            Err(ResolveFailure::Transient(reason)) => return Err(DeliveryOutcome::Retry(reason)),
        };
        build_pinned_client(destination, timeout_secs)
            .map_err(|err| DeliveryOutcome::Retry(format!("HTTP client error: {err}")))
    }
}

fn build_pinned_client(
    destination: ResolvedDestination,
    timeout_secs: u64,
) -> Result<Client, reqwest::Error> {
    let clamped = timeout_secs.clamp(MIN_WEBHOOK_TIMEOUT_SECS, MAX_WEBHOOK_TIMEOUT_SECS);
    let connect = clamped.min(MAX_CONNECT_TIMEOUT_SECS);
    let builder = Client::builder()
        .redirect(redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(connect))
        .timeout(Duration::from_secs(clamped));
    let configured = match destination {
        ResolvedDestination::IpLiteral => builder,
        ResolvedDestination::PinnedDomain { domain, addrs } => {
            builder.resolve_to_addrs(&domain, &addrs)
        }
    };
    configured.build()
}

fn build_signed_request(
    client: &Client,
    endpoint: &str,
    secret: &str,
    message: &ChannelMessage,
) -> Result<RequestBuilder, String> {
    let now = OffsetDateTime::now_utc();
    let body = serialize_payload(message, now)?;
    let timestamp = now.unix_timestamp();
    let signature = sign_payload(secret, timestamp, body.as_bytes());
    Ok(client
        .post(endpoint)
        .header(CONTENT_TYPE, "application/json")
        .header(USER_AGENT, WEBHOOK_USER_AGENT)
        .header(HEADER_EVENT, &message.event_kind)
        .header(HEADER_DELIVERY, message.delivery_id.to_string())
        .header(HEADER_TIMESTAMP, timestamp.to_string())
        .header(HEADER_SIGNATURE, signature)
        .body(body))
}

async fn send_signed_request(
    client: &Client,
    endpoint: &str,
    secret: &str,
    message: &ChannelMessage,
) -> DeliveryOutcome {
    let request = match build_signed_request(client, endpoint, secret, message) {
        Ok(built) => built,
        Err(reason) => return DeliveryOutcome::PermanentFailure(reason),
    };
    match request.send().await {
        Ok(resp) => classify_response(resp).await,
        Err(err) => {
            let sanitized = err.without_url();
            tracing::warn!(error = %sanitized, "Webhook delivery request failed");
            DeliveryOutcome::Retry(format!("Webhook request failed: {sanitized}"))
        }
    }
}

async fn classify_response(mut response: Response) -> DeliveryOutcome {
    let status = response.status();
    let snippet = read_bounded_snippet(&mut response).await;
    if status.is_success() {
        return DeliveryOutcome::Sent;
    }
    if status.is_redirection() {
        return DeliveryOutcome::PermanentFailure(String::from(
            "Webhook redirects are not allowed.",
        ));
    }
    let summary = format_status_error(status, &snippet);
    if is_retryable_status(status) {
        DeliveryOutcome::Retry(summary)
    } else {
        DeliveryOutcome::PermanentFailure(summary)
    }
}

fn is_retryable_status(status: StatusCode) -> bool {
    status == StatusCode::REQUEST_TIMEOUT
        || status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
}

fn format_status_error(status: StatusCode, snippet: &str) -> String {
    let trimmed = snippet.trim();
    if trimmed.is_empty() {
        format!("Webhook HTTP {}", status.as_u16())
    } else {
        let short: String = trimmed.chars().take(180).collect();
        format!("Webhook HTTP {}: {short}", status.as_u16())
    }
}

async fn read_bounded_snippet(response: &mut Response) -> String {
    let mut collected = Vec::new();
    while collected.len() < MAX_RESPONSE_BODY_BYTES {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                let remaining = MAX_RESPONSE_BODY_BYTES.saturating_sub(collected.len());
                let take = chunk.len().min(remaining);
                collected.extend_from_slice(chunk.get(..take).unwrap_or_default());
                if take < chunk.len() {
                    break;
                }
            }
            Ok(None) | Err(_) => break,
        }
    }
    String::from_utf8_lossy(&collected)
        .chars()
        .filter(|character| !character.is_control() || *character == ' ')
        .collect()
}

#[async_trait]
impl ChannelSender for WebhookProvider {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Webhook
    }

    fn is_configured(&self) -> bool {
        self.settings.enabled
    }

    async fn status(&self) -> ChannelProviderStatus {
        ChannelProviderStatus {
            kind: ChannelKind::Webhook,
            configured: self.settings.enabled,
            setup_mode: ProviderSetupMode::Direct,
            details: ProviderDetails::Webhook {
                allow_http: self.settings.policy.allows_http(),
            },
        }
    }

    async fn send(&self, config: &ChannelConfig, message: &ChannelMessage) -> DeliveryOutcome {
        self.deliver_config(config, message).await
    }
}

#[cfg(test)]
mod tests {
    use super::{WebhookProvider, WebhookSettings};
    use crate::{
        application::channels::{
            ChannelConfig, ChannelMessage, ChannelSender as _, DeliveryOutcome,
        },
        domain::locale::Locale,
        infrastructure::channels::webhook::{
            signing::verify_signature,
            ssrf::{HttpSchemePolicy, NetworkPolicy, WebhookPolicy},
        },
    };
    use axum::{
        Router,
        body::Bytes,
        http::{HeaderMap, StatusCode},
        response::Redirect,
        routing::post,
    };
    use serde_json::{Value, json};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };
    use tokio::{net::TcpListener, sync::Mutex, task::JoinHandle, time::sleep};
    use uuid::Uuid;

    struct CapturedRequest {
        headers: HeaderMap,
        body: Bytes,
    }

    type CapturedSlot = Arc<Mutex<Option<CapturedRequest>>>;

    fn test_provider() -> WebhookProvider {
        WebhookProvider::new(WebhookSettings {
            enabled: true,
            policy: WebhookPolicy {
                scheme: HttpSchemePolicy::AllowHttp,
                network: NetworkPolicy::AllowPrivate,
            },
        })
    }

    fn webhook_cfg(url: String, secret: &str, timeout_secs: u64) -> ChannelConfig {
        ChannelConfig::Webhook {
            url,
            secret: String::from(secret),
            timeout_secs,
        }
    }

    fn sample_message() -> ChannelMessage {
        ChannelMessage {
            delivery_id: Uuid::new_v4(),
            event_kind: String::from("task_created"),
            summary: String::from("Task created · WEB-7"),
            details: json!({
                "task_id": "11111111-1111-4111-8111-111111111111",
                "task_key": "WEB-7",
                "title": "Ship webhooks",
            }),
            space_id: Some(Uuid::new_v4()),
            project_id: Some(Uuid::new_v4()),
            public_base_url: Some(String::from("https://unidone.example")),
            locale: Locale::En,
        }
    }

    async fn spawn_server(app: Router) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (format!("http://{addr}"), task)
    }

    async fn record_request(sink: CapturedSlot, headers: HeaderMap, body: Bytes) -> StatusCode {
        *sink.lock().await = Some(CapturedRequest { headers, body });
        StatusCode::NO_CONTENT
    }

    fn header_str<'hdr>(headers: &'hdr HeaderMap, name: &str) -> &'hdr str {
        headers
            .get(name)
            .and_then(|hdr| hdr.to_str().ok())
            .expect("header str")
    }

    fn assert_signed_request(req: &CapturedRequest, secret: &str, message: &ChannelMessage) {
        assert_eq!(header_str(&req.headers, "x-unidone-event"), "task_created");
        assert_eq!(
            header_str(&req.headers, "x-unidone-delivery"),
            message.delivery_id.to_string()
        );
        let ts: i64 = header_str(&req.headers, "x-unidone-timestamp")
            .parse()
            .expect("unix timestamp");
        let sig = header_str(&req.headers, "x-unidone-signature-256");
        assert!(verify_signature(secret, ts, &req.body, sig), "valid hmac");
        let parsed: Value = serde_json::from_slice(&req.body).expect("json body");
        assert_eq!(parsed["event"], "task_created");
        assert_eq!(parsed["delivery_id"], message.delivery_id.to_string());
        assert_eq!(parsed["summary"], "Task created · WEB-7");
        assert!(
            parsed["url"]
                .as_str()
                .is_some_and(|link| link.contains("/tasks/11111111-1111-4111-8111-111111111111")),
            "deep link included"
        );
    }

    #[tokio::test]
    async fn delivers_signed_json_payload_with_expected_headers() {
        let captured: CapturedSlot = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&captured);
        let app = Router::new().route(
            "/hook",
            post(move |headers: HeaderMap, body: Bytes| {
                record_request(Arc::clone(&sink), headers, body)
            }),
        );
        let (base, server) = spawn_server(app).await;
        let key = "whsec_test_aaaa1111";
        let message = sample_message();
        let config = webhook_cfg(format!("{base}/hook"), key, 5);
        let outcome = test_provider().send(&config, &message).await;
        server.abort();
        assert!(matches!(outcome, DeliveryOutcome::Sent), "expected Sent");
        let req = captured.lock().await.take().expect("received request");
        assert_signed_request(&req, key, &message);
    }

    #[tokio::test]
    async fn blocks_redirects_and_never_follows_redirect_target() {
        let target_hits = Arc::new(AtomicUsize::new(0));
        let hits = Arc::clone(&target_hits);
        let app = Router::new()
            .route("/start", post(async || Redirect::temporary("/secret")))
            .route(
                "/secret",
                post(async move || {
                    let _ = hits.fetch_add(1, Ordering::SeqCst);
                    StatusCode::OK
                }),
            );
        let (base, server) = spawn_server(app).await;
        let config = webhook_cfg(format!("{base}/start"), "whsec_redirect_test", 5);
        let outcome = test_provider().send(&config, &sample_message()).await;
        server.abort();
        assert!(
            matches!(outcome, DeliveryOutcome::PermanentFailure(_)),
            "redirect fails permanently"
        );
        assert_eq!(target_hits.load(Ordering::SeqCst), 0, "no redirect follow");
    }

    fn status_router() -> Router {
        Router::new()
            .route("/s408", post(async || StatusCode::REQUEST_TIMEOUT))
            .route("/s429", post(async || StatusCode::TOO_MANY_REQUESTS))
            .route("/s503", post(async || StatusCode::SERVICE_UNAVAILABLE))
            .route("/s400", post(async || StatusCode::BAD_REQUEST))
            .route("/s404", post(async || StatusCode::NOT_FOUND))
            .route("/s410", post(async || StatusCode::GONE))
    }

    #[tokio::test]
    async fn classifies_retryable_http_statuses() {
        let (base, server) = spawn_server(status_router()).await;
        let provider = test_provider();
        let message = sample_message();
        for path in ["/s408", "/s429", "/s503"] {
            let cfg = webhook_cfg(format!("{base}{path}"), "whsec_retry", 5);
            assert!(
                matches!(
                    provider.send(&cfg, &message).await,
                    DeliveryOutcome::Retry(_)
                ),
                "expected Retry for {path}"
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn classifies_permanent_failure_http_statuses() {
        let (base, server) = spawn_server(status_router()).await;
        let provider = test_provider();
        let message = sample_message();
        for path in ["/s400", "/s404", "/s410"] {
            let cfg = webhook_cfg(format!("{base}{path}"), "whsec_perm", 5);
            assert!(
                matches!(
                    provider.send(&cfg, &message).await,
                    DeliveryOutcome::PermanentFailure(_)
                ),
                "expected PermanentFailure for {path}"
            );
        }
        server.abort();
    }

    fn strict_http_provider() -> WebhookProvider {
        WebhookProvider::new(WebhookSettings {
            enabled: true,
            policy: WebhookPolicy {
                scheme: HttpSchemePolicy::AllowHttp,
                network: NetworkPolicy::PublicOnly,
            },
        })
    }

    #[tokio::test]
    async fn strict_provider_blocks_loopback_listener_without_connecting() {
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        let app = Router::new().route(
            "/hook",
            post(async move || {
                let _ = counter.fetch_add(1, Ordering::SeqCst);
                StatusCode::OK
            }),
        );
        let (base, server) = spawn_server(app).await;
        let cfg = webhook_cfg(format!("{base}/hook"), "whsec_ssrf", 5);
        let outcome = strict_http_provider().send(&cfg, &sample_message()).await;
        server.abort();
        assert!(
            matches!(outcome, DeliveryOutcome::PermanentFailure(_)),
            "blocked"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 0, "no packet sent");
    }

    async fn large_error_body() -> (StatusCode, String) {
        (StatusCode::INTERNAL_SERVER_ERROR, "x".repeat(64 * 1024))
    }

    async fn slow_ok() -> StatusCode {
        sleep(Duration::from_secs(3)).await;
        StatusCode::OK
    }

    #[tokio::test]
    async fn bounds_large_response_bodies() {
        let app = Router::new().route("/large", post(large_error_body));
        let (base, server) = spawn_server(app).await;
        let cfg = webhook_cfg(format!("{base}/large"), "whsec_large", 5);
        match test_provider().send(&cfg, &sample_message()).await {
            DeliveryOutcome::Retry(err) => {
                assert!(err.len() <= 220, "error snippet bounded: {err}");
            }
            DeliveryOutcome::Sent | DeliveryOutcome::PermanentFailure(_) => {
                panic!("expected Retry for 500");
            }
        }
        server.abort();
    }

    #[tokio::test]
    async fn enforces_request_timeout() {
        let app = Router::new().route("/slow", post(slow_ok));
        let (base, server) = spawn_server(app).await;
        let cfg = webhook_cfg(format!("{base}/slow"), "whsec_slow", 1);
        assert!(
            matches!(
                test_provider().send(&cfg, &sample_message()).await,
                DeliveryOutcome::Retry(_)
            ),
            "slow endpoint must time out as Retry"
        );
        server.abort();
    }
}
