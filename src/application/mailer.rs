use crate::domain::locale::Locale;
use async_trait::async_trait;
use std::sync::Arc;
use thiserror::Error;

/// Outbound email message ready for transport delivery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub text_body: String,
    pub html_body: Option<String>,
}

/// Delivery failure classified for retry vs permanent handling.
#[derive(Debug, Error)]
pub(crate) enum MailError {
    #[error("SMTP email delivery is not configured on this server.")]
    NotConfigured,
    #[error("{0}")]
    InvalidRecipient(String),
    #[error("{0}")]
    InvalidMessage(String),
    #[error("{0}")]
    Transient(String),
    #[error("{0}")]
    Permanent(String),
}

/// Low-level email transport port allowing SMTP or in-memory mock implementations.
#[async_trait]
pub(crate) trait MailTransport: Send + Sync {
    async fn send(&self, message: &EmailMessage) -> Result<(), MailError>;
}

#[derive(Clone)]
struct ConfiguredTransport {
    transport: Arc<dyn MailTransport>,
    from_address: String,
}

/// Optional shared outbound email service used by authentication and email notification channels.
#[derive(Clone, Default)]
pub(crate) struct Mailer {
    configured: Option<ConfiguredTransport>,
}

impl Mailer {
    pub(crate) const fn disabled() -> Self {
        Self { configured: None }
    }

    pub(crate) fn with_transport(from_address: String, transport: Arc<dyn MailTransport>) -> Self {
        Self {
            configured: Some(ConfiguredTransport {
                transport,
                from_address,
            }),
        }
    }

    pub(crate) const fn is_configured(&self) -> bool {
        self.configured.is_some()
    }

    pub(crate) fn sender_address(&self) -> Option<&str> {
        self.configured
            .as_ref()
            .map(|active| active.from_address.as_str())
    }

    pub(crate) async fn send(&self, message: &EmailMessage) -> Result<(), MailError> {
        let Some(active) = self.configured.as_ref() else {
            return Err(MailError::NotConfigured);
        };
        let normalized_to = normalize_email_address(&message.to)?;
        validate_subject(&message.subject)?;
        let sanitized = EmailMessage {
            to: normalized_to,
            subject: message.subject.trim().to_owned(),
            text_body: message.text_body.clone(),
            html_body: message.html_body.clone(),
        };
        active.transport.send(&sanitized).await
    }
}

type EmailParts<'text> = (&'text str, &'text str);

/// Validates and trims a single destination email address, rejecting header injection characters.
pub(crate) fn normalize_email_address(raw: &str) -> Result<String, MailError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 254 || has_forbidden_email_char(trimmed) {
        return Err(invalid_recipient());
    }
    let Some((local, domain)) = split_email_parts(trimmed) else {
        return Err(invalid_recipient());
    };
    if !is_valid_local(local) || !is_valid_domain(domain) {
        return Err(invalid_recipient());
    }
    Ok(trimmed.to_owned())
}

fn invalid_recipient() -> MailError {
    MailError::InvalidRecipient(String::from("Enter a valid email address."))
}

fn has_forbidden_email_char(trimmed: &str) -> bool {
    trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || matches!(ch, '<' | '>' | ',' | ';'))
}

fn split_email_parts(trimmed: &str) -> Option<EmailParts<'_>> {
    let mut parts = trimmed.split('@');
    let local = parts.next()?;
    let domain = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some((local, domain))
}

fn is_valid_local(local: &str) -> bool {
    !local.is_empty()
        && local.len() <= 64
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
}

fn is_valid_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..")
        && domain
            .split('.')
            .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'))
}

fn validate_subject(subject: &str) -> Result<(), MailError> {
    let trimmed = subject.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(MailError::InvalidMessage(String::from(
            "Email subject must contain printable text without line breaks.",
        )));
    }
    Ok(())
}

/// Escapes special HTML characters in text inserted into HTML email templates.
pub(crate) fn escape_html(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Builds a localized self-service password reset email with plain text and HTML bodies.
pub(crate) fn build_password_reset_email(
    recipient_email: &str,
    recipient_name: &str,
    reset_url: &str,
    locale: Locale,
) -> EmailMessage {
    let (subject, text_body, html_body) = match locale {
        Locale::Ru => ru_password_reset_parts(recipient_name, reset_url),
        Locale::En => en_password_reset_parts(recipient_name, reset_url),
    };
    EmailMessage {
        to: recipient_email.to_owned(),
        subject: String::from(subject),
        text_body,
        html_body: Some(html_body),
    }
}

fn ru_password_reset_parts(
    recipient_name: &str,
    reset_url: &str,
) -> (&'static str, String, String) {
    let text_body = format!(
        "Здравствуйте, {recipient_name}!\n\n\
         Вы запросили сброс пароля в Unidone.\n\
         Перейдите по одноразовой ссылке, чтобы задать новый пароль (действует 1 час):\n\
         {reset_url}\n\n\
         Если вы не запрашивали сброс пароля, просто проигнорируйте это письмо."
    );
    let safe_name = escape_html(recipient_name);
    let safe_url = escape_html(reset_url);
    let html_body = wrap_email_html(
        "Сброс пароля в Unidone",
        &format!(
            "<p>Здравствуйте, {safe_name}!</p>\
             <p>Вы запросили сброс пароля в Unidone. Одноразовая ссылка действует 1 час:</p>\
             <p style=\"margin:20px 0;\"><a href=\"{safe_url}\" style=\"display:inline-block;padding:10px 18px;background:#111827;color:#ffffff;text-decoration:none;border-radius:6px;font-weight:600;\">Сбросить пароль</a></p>\
             <p style=\"font-size:13px;color:#4b5563;word-break:break-all;\">{safe_url}</p>\
             <p style=\"font-size:13px;color:#6b7280;\">Если вы не запрашивали сброс пароля, просто проигнорируйте это письмо.</p>"
        ),
    );
    ("Сброс пароля в Unidone", text_body, html_body)
}

fn en_password_reset_parts(
    recipient_name: &str,
    reset_url: &str,
) -> (&'static str, String, String) {
    let text_body = format!(
        "Hello, {recipient_name}!\n\n\
         A password reset was requested for your Unidone account.\n\
         Open this one-time link to set a new password (valid for 1 hour):\n\
         {reset_url}\n\n\
         If you did not request a password reset, you can safely ignore this email."
    );
    let safe_name = escape_html(recipient_name);
    let safe_url = escape_html(reset_url);
    let html_body = wrap_email_html(
        "Reset your Unidone password",
        &format!(
            "<p>Hello, {safe_name}!</p>\
             <p>A password reset was requested for your Unidone account. This one-time link is valid for 1 hour:</p>\
             <p style=\"margin:20px 0;\"><a href=\"{safe_url}\" style=\"display:inline-block;padding:10px 18px;background:#111827;color:#ffffff;text-decoration:none;border-radius:6px;font-weight:600;\">Reset password</a></p>\
             <p style=\"font-size:13px;color:#4b5563;word-break:break-all;\">{safe_url}</p>\
             <p style=\"font-size:13px;color:#6b7280;\">If you did not request a password reset, you can safely ignore this email.</p>"
        ),
    );
    ("Reset your Unidone password", text_body, html_body)
}

/// Builds a localized SMTP test email sent from the server administration panel.
pub(crate) fn build_admin_test_email(recipient_email: &str, locale: Locale) -> EmailMessage {
    let (subject, heading, body_line) = match locale {
        Locale::Ru => (
            "Тестовое письмо Unidone SMTP",
            "Проверка SMTP прошла успешно",
            "Это тестовое письмо из панели администратора Unidone. Почтовый транспорт настроен корректно.",
        ),
        Locale::En => (
            "Unidone SMTP test email",
            "SMTP check succeeded",
            "This is a test email from the Unidone admin panel. Outbound SMTP delivery is configured correctly.",
        ),
    };
    let html_body = wrap_email_html(heading, &format!("<p>{}</p>", escape_html(body_line)));
    EmailMessage {
        to: recipient_email.to_owned(),
        subject: String::from(subject),
        text_body: format!("{heading}\n\n{body_line}"),
        html_body: Some(html_body),
    }
}

/// Wraps inner email HTML in a minimal responsive container.
pub(crate) fn wrap_email_html(title: &str, inner_html: &str) -> String {
    let safe_title = escape_html(title);
    format!(
        "<!doctype html><html><body style=\"font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;color:#111827;background:#f9fafb;margin:0;padding:24px;\">\
         <div style=\"max-width:560px;margin:0 auto;background:#ffffff;border:1px solid #e5e7eb;border-radius:10px;padding:24px;\">\
         <h2 style=\"margin:0 0 14px;font-size:18px;line-height:1.3;\">{safe_title}</h2>\
         {inner_html}\
         </div></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::{
        EmailMessage, MailError, MailTransport, Mailer, build_admin_test_email,
        build_password_reset_email, escape_html, normalize_email_address,
    };
    use crate::domain::locale::Locale;
    use async_trait::async_trait;
    use std::sync::{Arc, Mutex, PoisonError};

    #[derive(Default)]
    struct RecordingTransport {
        sent: Mutex<Vec<EmailMessage>>,
    }

    #[async_trait]
    impl MailTransport for RecordingTransport {
        async fn send(&self, message: &EmailMessage) -> Result<(), MailError> {
            self.sent
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(message.clone());
            Ok(())
        }
    }

    #[test]
    fn validates_email_addresses_and_rejects_header_injection() {
        assert_eq!(
            normalize_email_address("  alice@example.org ").expect("valid email"),
            "alice@example.org"
        );
        for invalid in [
            "",
            "no-at-sign",
            "a@b",
            "a@b..c",
            "alice@example.org\r\nBcc: evil@example.org",
            "Alice <alice@example.org>",
            "a@b.c,d@e.f",
        ] {
            assert!(
                normalize_email_address(invalid).is_err(),
                "expected invalid email: {invalid:?}"
            );
        }
    }

    #[tokio::test]
    async fn disabled_mailer_reports_unconfigured() {
        let mailer = Mailer::disabled();
        assert!(!mailer.is_configured());
        assert!(mailer.sender_address().is_none());
        let outcome = mailer
            .send(&build_admin_test_email("alice@example.org", Locale::En))
            .await;
        assert!(matches!(outcome, Err(MailError::NotConfigured)));
    }

    #[tokio::test]
    async fn configured_mailer_sanitizes_and_delivers_via_transport() {
        let transport = Arc::new(RecordingTransport::default());
        let from = String::from("Unidone <no-reply@example.org>");
        let mailer = Mailer::with_transport(from, transport.clone());
        let url = "https://tasks.example.org/reset-password?token=abc";
        let message =
            build_password_reset_email("  alice@example.org  ", "Alice <Admin>", url, Locale::En);
        mailer.send(&message).await.expect("send succeeds");
        let delivered = transport
            .sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert_eq!(delivered.len(), 1);
        assert_eq!(delivered[0].to, "alice@example.org");
        let html = delivered[0].html_body.as_deref().expect("html body");
        assert!(html.contains("Alice &lt;Admin&gt;") && !html.contains("<Admin>"));
    }

    #[tokio::test]
    async fn rejects_subject_with_newline_injection() {
        let transport = Arc::new(RecordingTransport::default());
        let mailer = Mailer::with_transport(String::from("no-reply@example.org"), transport);
        let outcome = mailer
            .send(&EmailMessage {
                to: String::from("alice@example.org"),
                subject: String::from("Hello\r\nBcc: eve@example.org"),
                text_body: String::from("Hi"),
                html_body: None,
            })
            .await;
        assert!(matches!(outcome, Err(MailError::InvalidMessage(_))));
    }

    #[test]
    fn builds_russian_and_english_reset_and_test_templates() {
        let ru_reset = build_password_reset_email(
            "anna@example.org",
            "Анна",
            "https://app.example/reset-password?token=t1",
            Locale::Ru,
        );
        assert!(ru_reset.subject.contains("Сброс пароля"));
        assert!(ru_reset.text_body.contains("Анна"));

        let ru_test = build_admin_test_email("admin@example.org", Locale::Ru);
        assert!(ru_test.subject.contains("SMTP"));
        assert!(ru_test.text_body.contains("Проверка SMTP"));
        assert_eq!(escape_html("a&b<c>\"'"), "a&amp;b&lt;c&gt;&quot;&#39;");
    }
}
