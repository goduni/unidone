use crate::{
    application::{
        channels::{
            ChannelConfig, ChannelKind, ChannelMessage, ChannelProviderStatus, ChannelSender,
            DeliveryOutcome, ProviderDetails, ProviderSetupMode,
        },
        mailer::{EmailMessage, MailError, Mailer, escape_html, wrap_email_html},
    },
    domain::locale::Locale,
    infrastructure::postgres::inbox_dispatch::summary,
};
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;

/// Notification channel provider that delivers localized event emails through the shared `Mailer`.
pub(crate) struct EmailProvider {
    mailer: Arc<Mailer>,
}

impl EmailProvider {
    pub(crate) const fn new(mailer: Arc<Mailer>) -> Self {
        Self { mailer }
    }
}

#[async_trait]
impl ChannelSender for EmailProvider {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Email
    }

    fn is_configured(&self) -> bool {
        self.mailer.is_configured()
    }

    async fn status(&self) -> ChannelProviderStatus {
        ChannelProviderStatus {
            kind: ChannelKind::Email,
            configured: self.mailer.is_configured(),
            setup_mode: ProviderSetupMode::Direct,
            details: ProviderDetails::Email {
                from_address: self.mailer.sender_address().map(str::to_owned),
            },
        }
    }

    async fn send(&self, config: &ChannelConfig, message: &ChannelMessage) -> DeliveryOutcome {
        let ChannelConfig::Email { email } = config else {
            return DeliveryOutcome::PermanentFailure(String::from(
                "Stored channel config does not match email provider.",
            ));
        };
        tracing::debug!(
            delivery_id = %message.delivery_id,
            event_kind = %message.event_kind,
            "delivering email notification"
        );
        let outbound = format_email(email, message);
        map_send_result(self.mailer.send(&outbound).await)
    }
}

fn map_send_result(outcome: Result<(), MailError>) -> DeliveryOutcome {
    match outcome {
        Ok(()) => DeliveryOutcome::Sent,
        Err(MailError::Transient(reason)) => DeliveryOutcome::Retry(reason),
        Err(
            failure @ (MailError::NotConfigured
            | MailError::InvalidRecipient(_)
            | MailError::InvalidMessage(_)
            | MailError::Permanent(_)),
        ) => DeliveryOutcome::PermanentFailure(failure.to_string()),
    }
}

pub(super) fn format_email(recipient: &str, message: &ChannelMessage) -> EmailMessage {
    let lead = message_lead(message);
    let detail = format_detail_plain(message, lead);
    let context = collect_context_lines(&message.details, message.locale);
    let actor = format_actor_line(&message.details);
    let link = build_deep_link(message);
    let parts = RenderedNotification {
        lead,
        detail: detail.as_deref(),
        context: &context,
        actor: actor.as_deref(),
        link: link.as_ref(),
        locale: message.locale,
    };
    EmailMessage {
        to: recipient.to_owned(),
        subject: build_subject(message, lead),
        text_body: render_plain(&parts),
        html_body: Some(render_html(&parts)),
    }
}

fn message_lead(message: &ChannelMessage) -> &str {
    message
        .summary
        .split(" · ")
        .next()
        .unwrap_or(&message.summary)
}

struct RenderedNotification<'parts> {
    lead: &'parts str,
    detail: Option<&'parts str>,
    context: &'parts [String],
    actor: Option<&'parts str>,
    link: Option<&'parts DeepLink>,
    locale: Locale,
}

fn build_subject(message: &ChannelMessage, lead: &str) -> String {
    let raw = detail_str(&message.details, "task_key").map_or_else(
        || format!("[Unidone] {lead}"),
        |key| format!("[Unidone] {lead}: {key}"),
    );
    raw.chars()
        .filter(|ch| !ch.is_control())
        .take(180)
        .collect()
}

fn render_plain(parts: &RenderedNotification<'_>) -> String {
    let mut lines = vec![parts.lead.to_owned()];
    if let Some(detail) = parts.detail {
        lines.push(detail.to_owned());
    }
    lines.extend(parts.context.iter().cloned());
    if let Some(actor) = parts.actor {
        lines.push(actor.to_owned());
    }
    if let Some((url, label)) = parts.link {
        lines.push(String::new());
        lines.push(format!("{label}: {url}"));
    }
    lines.join("\n")
}

const DETAIL_STYLE: &str = "margin:0 0 12px;font-size:15px;font-weight:600;";
const CONTEXT_STYLE: &str = "margin:0 0 8px;font-size:14px;color:#374151;";
const ACTOR_STYLE: &str = "margin:0 0 12px;font-size:13px;color:#6b7280;";

fn render_html(parts: &RenderedNotification<'_>) -> String {
    let mut blocks = Vec::new();
    push_optional_paragraph(&mut blocks, DETAIL_STYLE, parts.detail);
    for line in parts.context {
        blocks.push(html_paragraph(CONTEXT_STYLE, line));
    }
    push_optional_paragraph(&mut blocks, ACTOR_STYLE, parts.actor);
    if let Some((url, label)) = parts.link {
        blocks.push(cta_button_html(url, label));
    }
    blocks.push(footer_html(parts.locale));
    wrap_email_html(parts.lead, &blocks.join(""))
}

fn push_optional_paragraph(blocks: &mut Vec<String>, style: &str, text: Option<&str>) {
    if let Some(line) = text {
        blocks.push(html_paragraph(style, line));
    }
}

fn html_paragraph(style: &str, text: &str) -> String {
    format!("<p style=\"{style}\">{}</p>", escape_html(text))
}

fn cta_button_html(url: &str, label: &str) -> String {
    format!(
        "<p style=\"margin:18px 0 8px;\"><a href=\"{}\" style=\"display:inline-block;padding:10px 16px;background:#111827;color:#ffffff;text-decoration:none;border-radius:6px;font-weight:600;\">{}</a></p>",
        escape_html(url),
        escape_html(label)
    )
}

fn footer_html(locale: Locale) -> String {
    let note = match locale {
        Locale::Ru => "Отправлено через email-канал уведомлений Unidone.",
        Locale::En => "Sent via your Unidone email notification channel.",
    };
    format!("<p style=\"margin:20px 0 0;font-size:12px;color:#9ca3af;\">{note}</p>")
}

fn format_detail_plain(message: &ChannelMessage, lead: &str) -> Option<String> {
    let task_key = detail_str(&message.details, "task_key");
    let title = detail_str(&message.details, "title");
    match (task_key, title) {
        (Some(key), Some(text)) => Some(format!("{key} {text}")),
        (Some(key), None) => Some(key.to_owned()),
        (None, Some(text)) => Some(text.to_owned()),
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
        .map(str::to_owned)
}

fn collect_context_lines(details: &Value, locale: Locale) -> Vec<String> {
    let (file_prefix, role_prefix) = match locale {
        Locale::Ru => ("Файл", "Роль"),
        Locale::En => ("File", "Role"),
    };
    let mut lines = Vec::new();
    if let Some(file_name) = detail_str(details, "file_name") {
        lines.push(format!("{file_prefix}: {file_name}"));
    }
    if let Some(role) = detail_str(details, "role") {
        lines.push(format!(
            "{role_prefix}: {}",
            summary::role_label(role, locale)
        ));
    }
    if let Some(due_line) = format_due_line(details, locale) {
        lines.push(due_line);
    }
    lines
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
        return Some(format!("{prefix}: {before} → {after}"));
    }
    current.map(|when| format!("{prefix}: {when}"))
}

fn format_actor_line(details: &Value) -> Option<String> {
    let login = detail_str(details, "actor_login")?;
    let name = detail_str(details, "actor_name")
        .map(str::trim)
        .filter(|text| !text.is_empty() && !text.eq_ignore_ascii_case(login));
    Some(name.map_or_else(
        || format!("@{login}"),
        |display| format!("{display} (@{login})"),
    ))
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

#[cfg(test)]
mod tests {
    use super::{EmailProvider, format_email};
    use crate::{
        application::{
            channels::{ChannelConfig, ChannelMessage, ChannelSender as _, DeliveryOutcome},
            mailer::{EmailMessage, MailError, MailTransport, Mailer},
        },
        domain::locale::Locale,
    };
    use async_trait::async_trait;
    use serde_json::json;
    use std::sync::{Arc, Mutex, PoisonError};
    use uuid::Uuid;

    enum TransportBehavior {
        Ok,
        Transient,
        Permanent,
    }

    struct StubTransport {
        behavior: TransportBehavior,
        sent: Mutex<Vec<EmailMessage>>,
    }

    impl StubTransport {
        fn new(behavior: TransportBehavior) -> Self {
            Self {
                behavior,
                sent: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl MailTransport for StubTransport {
        async fn send(&self, message: &EmailMessage) -> Result<(), MailError> {
            match self.behavior {
                TransportBehavior::Ok => {
                    self.sent
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(message.clone());
                    Ok(())
                }
                TransportBehavior::Transient => Err(MailError::Transient(String::from("421 busy"))),
                TransportBehavior::Permanent => {
                    Err(MailError::Permanent(String::from("550 no such user")))
                }
            }
        }
    }

    fn sample_details() -> serde_json::Value {
        json!({
            "task_id": "11111111-1111-4111-8111-111111111111",
            "task_key": "DOS-4",
            "title": "<Релиз>",
            "comment_id": "22222222-2222-4222-8222-222222222222",
            "actor_name": "Анна",
            "actor_login": "anna",
        })
    }

    fn sample_message(locale: Locale) -> ChannelMessage {
        let summary = match locale {
            Locale::Ru => "Новый комментарий · DOS-4 <Релиз>",
            Locale::En => "New comment · DOS-4 <Release>",
        };
        ChannelMessage {
            delivery_id: Uuid::nil(),
            event_kind: String::from("comment_created"),
            summary: String::from(summary),
            details: sample_details(),
            space_id: Some(Uuid::nil()),
            project_id: Some(Uuid::nil()),
            public_base_url: Some(String::from("https://unidone.example")),
            locale,
        }
    }

    type StubProvider = (EmailProvider, Arc<StubTransport>);

    fn email_provider_with(behavior: TransportBehavior) -> StubProvider {
        let transport = Arc::new(StubTransport::new(behavior));
        let mailer =
            Mailer::with_transport(String::from("no-reply@example.org"), transport.clone());
        (EmailProvider::new(Arc::new(mailer)), transport)
    }

    #[test]
    fn formats_localized_ru_and_en_notification_emails() {
        let ru = format_email("team@example.org", &sample_message(Locale::Ru));
        assert_eq!(ru.subject, "[Unidone] Новый комментарий: DOS-4");
        assert!(ru.text_body.contains("DOS-4 <Релиз>"));
        assert!(
            ru.text_body
                .contains("Открыть комментарий: https://unidone.example/")
        );
        assert!(
            ru.html_body
                .as_deref()
                .expect("html")
                .contains("DOS-4 &lt;Релиз&gt;")
        );

        let en = format_email("team@example.org", &sample_message(Locale::En));
        assert_eq!(en.subject, "[Unidone] New comment: DOS-4");
        assert!(
            en.text_body
                .contains("Open comment: https://unidone.example/")
        );
    }

    #[tokio::test]
    async fn delivers_notification_email_successfully() {
        let config = ChannelConfig::Email {
            email: String::from("alerts@example.org"),
        };
        let (provider, transport) = email_provider_with(TransportBehavior::Ok);
        let outcome = provider.send(&config, &sample_message(Locale::En)).await;
        assert!(matches!(outcome, DeliveryOutcome::Sent));
        assert_eq!(
            transport
                .sent
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn maps_transient_and_permanent_mail_errors() {
        let config = ChannelConfig::Email {
            email: String::from("alerts@example.org"),
        };
        let message = sample_message(Locale::En);
        let (retry, _) = email_provider_with(TransportBehavior::Transient);
        assert!(matches!(
            retry.send(&config, &message).await,
            DeliveryOutcome::Retry(_)
        ));
        let (perm, _) = email_provider_with(TransportBehavior::Permanent);
        assert!(matches!(
            perm.send(&config, &message).await,
            DeliveryOutcome::PermanentFailure(_)
        ));
    }
}
