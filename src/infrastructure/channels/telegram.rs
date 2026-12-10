pub(super) mod poller;

use crate::{
    application::channels::{
        ChannelConfig, ChannelKind, ChannelMessage, ChannelProviderStatus, ChannelSender,
        DeliveryOutcome,
    },
    domain::locale::Locale,
    infrastructure::postgres::inbox_dispatch::summary,
};
use async_trait::async_trait;
use reqwest::{Client, StatusCode, header::CONTENT_TYPE};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, sync::Arc, time::Duration};
use tokio::sync::RwLock;
use url::Url;

const DEFAULT_API_BASE: &str = "https://api.telegram.org";

type CachedIdentity = Arc<RwLock<Option<BotIdentity>>>;

#[derive(Clone)]
pub(crate) struct TelegramConfig {
    pub token: String,
    pub api_base: String,
}

impl TelegramConfig {
    pub(crate) fn from_env() -> Option<Self> {
        let token = env::var("TELEGRAM_BOT_TOKEN").ok()?;
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return None;
        }
        let api_base = env::var("TELEGRAM_API_BASE_URL")
            .ok()
            .map(|raw| raw.trim().trim_end_matches('/').to_owned())
            .filter(|raw| !raw.is_empty())
            .unwrap_or_else(|| String::from(DEFAULT_API_BASE));
        if !is_allowed_api_base(&api_base) {
            tracing::warn!("ignoring TELEGRAM_BOT_TOKEN: TELEGRAM_API_BASE_URL must use https://");
            return None;
        }
        Some(Self {
            token: trimmed.to_owned(),
            api_base,
        })
    }
}

fn is_allowed_api_base(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.query().is_some() {
        return false;
    }
    match parsed.scheme() {
        "https" => parsed.host_str().is_some(),
        "http" => matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub(super) struct BotIdentity {
    pub username: String,
    pub name: String,
}

pub(crate) struct TelegramProvider {
    config: Option<TelegramConfig>,
    client: Client,
    poll_client: Client,
    identity: CachedIdentity,
}

#[derive(Deserialize)]
struct ApiResponse<T> {
    ok: bool,
    result: Option<T>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct BotUser {
    username: Option<String>,
    first_name: String,
}

impl TelegramProvider {
    pub(crate) fn new(config: Option<TelegramConfig>) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(15))
            .build()?;
        let poll_client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(35))
            .build()?;
        Ok(Self {
            config,
            client,
            poll_client,
            identity: Arc::new(RwLock::new(None)),
        })
    }

    pub(super) fn endpoint(&self, method: &str) -> Option<String> {
        let cfg = self.config.as_ref()?;
        Some(format!("{}/bot{}/{method}", cfg.api_base, cfg.token))
    }

    pub(super) const fn poll_client(&self) -> &Client {
        &self.poll_client
    }

    pub(super) async fn ensure_identity(&self) -> Option<BotIdentity> {
        let cached = self.identity.read().await.clone();
        if cached.is_some() {
            return cached;
        }
        let fetched = self.fetch_identity().await?;
        *self.identity.write().await = Some(fetched.clone());
        Some(fetched)
    }

    async fn fetch_identity(&self) -> Option<BotIdentity> {
        let url = self.endpoint("getMe")?;
        let response = self.client.get(&url).send().await.ok()?;
        let bytes = response.bytes().await.ok()?;
        let parsed: ApiResponse<BotUser> = serde_json::from_slice(&bytes).ok()?;
        let user = parsed.ok.then_some(parsed.result).flatten()?;
        Some(BotIdentity {
            username: user.username?,
            name: user.first_name,
        })
    }

    pub(super) async fn send_html(&self, message: &OutboundHtml<'_>) -> DeliveryOutcome {
        let Some(url) = self.endpoint("sendMessage") else {
            return DeliveryOutcome::PermanentFailure(String::from(
                "TELEGRAM_BOT_TOKEN is not configured.",
            ));
        };
        let Ok(body) = serialize_message(message.chat_id, message.message_thread_id, message.html)
        else {
            return DeliveryOutcome::PermanentFailure(String::from(
                "Failed to serialize Telegram message.",
            ));
        };
        self.post_message(url, body, message.locale).await
    }

    async fn post_message(&self, url: String, body: String, locale: Locale) -> DeliveryOutcome {
        match self
            .client
            .post(url)
            .header(CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
        {
            Ok(resp) => classify_response(resp).await,
            Err(error) => {
                let sanitized = error.without_url();
                tracing::warn!(error = %sanitized, "Telegram API request failed");
                DeliveryOutcome::Retry(String::from(network_retry_text(locale)))
            }
        }
    }
}

pub(super) struct OutboundHtml<'text> {
    pub chat_id: i64,
    pub message_thread_id: Option<i64>,
    pub html: &'text str,
    pub locale: Locale,
}

const fn network_retry_text(locale: Locale) -> &'static str {
    match locale {
        Locale::Ru => "Не удалось связаться с Telegram API.",
        Locale::En => "Could not reach the Telegram API.",
    }
}

fn serialize_message(
    chat_id: i64,
    message_thread_id: Option<i64>,
    html: &str,
) -> Result<String, serde_json::Error> {
    let mut payload = json!({
        "chat_id": chat_id,
        "text": html,
        "parse_mode": "HTML",
        "disable_web_page_preview": true,
    });
    if let Some(thread_id) = message_thread_id
        && let Some(fields) = payload.as_object_mut()
    {
        let _ = fields.insert(String::from("message_thread_id"), json!(thread_id));
    }
    serde_json::to_string(&payload)
}

async fn classify_response(response: reqwest::Response) -> DeliveryOutcome {
    let status = response.status();
    let body = response.bytes().await.unwrap_or_default();
    let parsed = serde_json::from_slice::<ApiResponse<Value>>(&body).ok();
    if status.is_success() && parsed.as_ref().is_none_or(|resp| resp.ok) {
        return DeliveryOutcome::Sent;
    }
    let description = parsed
        .and_then(|resp| resp.description)
        .unwrap_or_else(|| format!("Telegram HTTP {}", status.as_u16()));
    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        DeliveryOutcome::Retry(description)
    } else {
        DeliveryOutcome::PermanentFailure(description)
    }
}

#[async_trait]
impl ChannelSender for TelegramProvider {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Telegram
    }

    fn is_configured(&self) -> bool {
        self.config.is_some()
    }

    async fn status(&self) -> ChannelProviderStatus {
        let identity = if self.is_configured() {
            self.ensure_identity().await
        } else {
            None
        };
        ChannelProviderStatus {
            kind: ChannelKind::Telegram,
            configured: self.is_configured(),
            bot_username: identity.as_ref().map(|bot| bot.username.clone()),
            bot_name: identity.map(|bot| bot.name),
        }
    }

    async fn send(&self, config: &ChannelConfig, message: &ChannelMessage) -> DeliveryOutcome {
        match config {
            ChannelConfig::Telegram {
                chat_id,
                message_thread_id,
                ..
            } => {
                let html = format_html(message);
                let outbound = OutboundHtml {
                    chat_id: *chat_id,
                    message_thread_id: *message_thread_id,
                    html: &html,
                    locale: message.locale,
                };
                self.send_html(&outbound).await
            }
        }
    }
}

pub(super) fn format_html(message: &ChannelMessage) -> String {
    let lead = message
        .summary
        .split(" · ")
        .next()
        .unwrap_or(&message.summary);
    let mut lines = vec![format!("<b>{}</b>", escape_html(lead))];
    if let Some(detail) = format_detail_line(message, lead) {
        lines.push(detail);
    }
    push_context_lines(&mut lines, &message.details, message.locale);
    if let Some(actor) = format_actor_line(&message.details) {
        lines.push(actor);
    }
    if let Some((link, label)) = build_deep_link(message) {
        lines.push(format!("<a href=\"{}\">{label}</a>", escape_html(&link)));
    }
    lines.join("\n")
}

fn format_detail_line(message: &ChannelMessage, lead: &str) -> Option<String> {
    let task_key = detail_str(&message.details, "task_key");
    let title = detail_str(&message.details, "title");
    match (task_key, title) {
        (Some(key), Some(text)) => Some(format!(
            "<code>{}</code> {}",
            escape_html(key),
            escape_html(text)
        )),
        (Some(key), None) => Some(format!("<code>{}</code>", escape_html(key))),
        (None, Some(text)) => Some(escape_html(text)),
        (None, None) => fallback_detail_line(message, lead),
    }
}

fn fallback_detail_line(message: &ChannelMessage, lead: &str) -> Option<String> {
    detail_str(&message.details, "note")
        .or_else(|| detail_str(&message.details, "name"))
        .or_else(|| {
            message
                .summary
                .strip_prefix(lead)
                .and_then(|tail| tail.strip_prefix(" · "))
                .filter(|rest| !rest.is_empty())
        })
        .map(escape_html)
}

fn push_context_lines(lines: &mut Vec<String>, details: &Value, locale: Locale) {
    let file_prefix = match locale {
        Locale::Ru => "Файл",
        Locale::En => "File",
    };
    let role_prefix = match locale {
        Locale::Ru => "Роль",
        Locale::En => "Role",
    };
    if let Some(file_name) = detail_str(details, "file_name") {
        lines.push(format!("{file_prefix}: {}", escape_html(file_name)));
    }
    if let Some(role) = detail_str(details, "role") {
        lines.push(format!(
            "{role_prefix}: {}",
            escape_html(summary::role_label(role, locale))
        ));
    }
    if let Some(due_line) = format_due_line(details, locale) {
        lines.push(due_line);
    }
}

const fn due_labels(locale: Locale) -> (&'static str, &'static str) {
    match locale {
        Locale::Ru => ("Срок", "без срока"),
        Locale::En => ("Due", "no due date"),
    }
}

fn format_due_line(details: &Value, locale: Locale) -> Option<String> {
    let (prefix, empty) = due_labels(locale);
    let current =
        detail_str(details, "due_at").map(|raw| summary::format_due_timestamp(raw, locale));
    if details.get("previous_due_at").is_some() {
        let before = detail_str(details, "previous_due_at").map_or_else(
            || String::from(empty),
            |raw| summary::format_due_timestamp(raw, locale),
        );
        let after = current.unwrap_or_else(|| String::from(empty));
        return Some(format!(
            "{prefix}: {} → {}",
            escape_html(&before),
            escape_html(&after)
        ));
    }
    current.map(|when| format!("{prefix}: {}", escape_html(&when)))
}

fn format_actor_line(details: &Value) -> Option<String> {
    let login = detail_str(details, "actor_login")?;
    let name = detail_str(details, "actor_name")
        .map(str::trim)
        .filter(|text| !text.is_empty() && !text.eq_ignore_ascii_case(login));
    let formatted = name.map_or_else(
        || format!("@{}", escape_html(login)),
        |display| format!("{} (@{})", escape_html(display), escape_html(login)),
    );
    Some(formatted)
}

fn detail_str<'json>(details: &'json Value, key: &str) -> Option<&'json str> {
    details
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

type DeepLink = (String, &'static str);

#[derive(Clone, Copy)]
enum DeepLinkKind {
    Comment,
    Task,
    Project,
    Space,
}

fn build_deep_link(message: &ChannelMessage) -> Option<DeepLink> {
    let base = message.public_base_url.as_deref()?.trim_end_matches('/');
    let space_id = message.space_id?;
    let locale = message.locale;
    if let Some(project_id) = message.project_id {
        let project_url = format!("{base}/spaces/{space_id}/projects/{project_id}");
        if let Some(task_id) = detail_str(&message.details, "task_id") {
            return Some(task_deep_link(
                &project_url,
                task_id,
                detail_str(&message.details, "comment_id"),
                locale,
            ));
        }
        return Some((project_url, link_label(DeepLinkKind::Project, locale)));
    }
    Some((
        format!("{base}/spaces/{space_id}"),
        link_label(DeepLinkKind::Space, locale),
    ))
}

fn task_deep_link(
    project_url: &str,
    task_id: &str,
    comment_id: Option<&str>,
    locale: Locale,
) -> DeepLink {
    let url = format!("{project_url}/tasks/{task_id}");
    comment_id.map_or_else(
        || (url.clone(), link_label(DeepLinkKind::Task, locale)),
        |comment| {
            (
                format!("{url}?comment={comment}"),
                link_label(DeepLinkKind::Comment, locale),
            )
        },
    )
}

const fn link_label(kind: DeepLinkKind, locale: Locale) -> &'static str {
    match (locale, kind) {
        (Locale::Ru, DeepLinkKind::Comment) => "Открыть комментарий",
        (Locale::En, DeepLinkKind::Comment) => "Open comment",
        (Locale::Ru, DeepLinkKind::Task) => "Открыть задачу",
        (Locale::En, DeepLinkKind::Task) => "Open task",
        (Locale::Ru, DeepLinkKind::Project) => "Открыть проект",
        (Locale::En, DeepLinkKind::Project) => "Open project",
        (Locale::Ru, DeepLinkKind::Space) => "Открыть пространство",
        (Locale::En, DeepLinkKind::Space) => "Open space",
    }
}

pub(super) fn escape_html(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::{format_html, is_allowed_api_base};
    use crate::{application::channels::ChannelMessage, domain::locale::Locale};
    use serde_json::json;
    use uuid::Uuid;

    fn sample_comment_message(locale: Locale) -> ChannelMessage {
        let summary = match locale {
            Locale::Ru => "Новый комментарий · DOS-4 Релиз",
            Locale::En => "New comment · DOS-4 Release",
        };
        ChannelMessage {
            summary: String::from(summary),
            details: json!({
                "task_id": "11111111-1111-4111-8111-111111111111", "task_key": "DOS-4",
                "title": "Релиз", "comment_id": "22222222-2222-4222-8222-222222222222",
                "actor_name": "Анна", "actor_login": "anna",
            }),
            space_id: Some(Uuid::nil()),
            project_id: Some(Uuid::nil()),
            public_base_url: Some(String::from("https://unidone.example")),
            locale,
        }
    }

    #[test]
    fn formats_task_comment_notification_with_deep_link() {
        let html = format_html(&sample_comment_message(Locale::Ru));
        assert!(html.contains("<b>Новый комментарий</b>"), "lead");
        assert!(html.contains("<code>DOS-4</code> Релиз"), "task");
        assert!(html.contains("Анна (@anna)"), "actor");
        assert!(
            html.contains(
                "?comment=22222222-2222-4222-8222-222222222222\">Открыть комментарий</a>"
            ),
            "link"
        );
        let en = format_html(&sample_comment_message(Locale::En));
        assert!(en.contains("<b>New comment</b>"), "en lead");
        assert!(en.contains(">Open comment</a>"), "en link");
    }

    fn sample_deadline_details() -> serde_json::Value {
        json!({
            "task_key": "DOS-1",
            "title": "Релиз",
            "previous_due_at": null,
            "due_at": "2026-12-07T15:00:00Z",
            "role": "administrator",
            "actor_name": "anna",
            "actor_login": "anna",
        })
    }

    #[test]
    fn formats_deadline_change_and_russian_role() {
        let html = format_html(&ChannelMessage {
            summary: String::from("Изменили срок · DOS-1 Релиз"),
            details: sample_deadline_details(),
            space_id: None,
            project_id: None,
            public_base_url: None,
            locale: Locale::Ru,
        });
        assert!(html.contains("Срок: без срока → 7 дек, 15:00 UTC"), "due");
        assert!(html.contains("Роль: администратор"), "role");
        assert!(html.contains("\n@anna"), "actor");
    }

    #[test]
    fn formats_deadline_change_and_english_role() {
        let html = format_html(&ChannelMessage {
            summary: String::from("Deadline changed · DOS-1 Release"),
            details: sample_deadline_details(),
            space_id: None,
            project_id: None,
            public_base_url: None,
            locale: Locale::En,
        });
        assert!(
            html.contains("Due: no due date → Dec 7, 15:00 UTC"),
            "en due"
        );
        assert!(html.contains("Role: administrator"), "en role");
    }

    #[test]
    fn validates_telegram_api_base_scheme() {
        assert!(is_allowed_api_base("https://api.telegram.org"), "https");
        assert!(is_allowed_api_base("http://127.0.0.1:8081"), "loopback");
        assert!(
            !is_allowed_api_base("http://api.telegram.org"),
            "plain http"
        );
        assert!(!is_allowed_api_base("ftp://api.telegram.org"), "non-http");
    }
}
