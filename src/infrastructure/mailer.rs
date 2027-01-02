use crate::application::mailer::{EmailMessage, MailError, MailTransport, Mailer};
use async_trait::async_trait;
use lettre::{
    AsyncSmtpTransport, AsyncTransport as _, Message, Tokio1Executor,
    message::{Mailbox, MultiPart},
    transport::smtp::{
        Error as SmtpError,
        authentication::Credentials,
        client::{Tls, TlsParameters},
    },
};
use std::{env, io, sync::Arc, time::Duration};

const SMTP_TIMEOUT: Duration = Duration::from_secs(15);

/// Supported TLS negotiation modes for outbound SMTP connections.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SmtpTlsMode {
    StartTls,
    Tls,
    None,
}

impl SmtpTlsMode {
    pub(crate) const fn default_port(self) -> u16 {
        match self {
            Self::StartTls => 587,
            Self::Tls => 465,
            Self::None => 25,
        }
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "starttls" => Some(Self::StartTls),
            "tls" | "smtps" => Some(Self::Tls),
            "none" | "plain" => Some(Self::None),
            _ => None,
        }
    }
}

/// Environment-driven SMTP relay settings.
#[derive(Clone, Debug)]
pub(crate) struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub from: String,
    pub tls_mode: SmtpTlsMode,
}

impl SmtpConfig {
    /// Loads optional SMTP settings from environment variables.
    ///
    /// Returns `Ok(None)` when `SMTP_HOST` is unset or blank.
    pub(crate) fn from_env() -> io::Result<Option<Self>> {
        let Some(host) = non_empty_env("SMTP_HOST")? else {
            return Ok(None);
        };
        let tls_mode = parse_tls_mode()?;
        let port = parse_port(tls_mode)?;
        let (username, password) = parse_credentials()?;
        let from = parse_from_address()?;
        Ok(Some(Self {
            host,
            port,
            username,
            password,
            from,
            tls_mode,
        }))
    }
}

/// Builds a shared `Mailer` from environment variables (`Mailer::disabled()` when unconfigured).
pub(crate) fn configured_from_env() -> io::Result<Arc<Mailer>> {
    let Some(config) = SmtpConfig::from_env()? else {
        return Ok(Arc::new(Mailer::disabled()));
    };
    let from_display = config.from.clone();
    let transport = SmtpMailTransport::new(&config)?;
    Ok(Arc::new(Mailer::with_transport(
        from_display,
        Arc::new(transport),
    )))
}

struct SmtpMailTransport {
    from: Mailbox,
    relay: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpMailTransport {
    fn new(config: &SmtpConfig) -> io::Result<Self> {
        let from = config.from.parse::<Mailbox>().map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("SMTP_FROM is not a valid mailbox: {error}"),
            )
        })?;
        let tls = build_tls(config.tls_mode, &config.host)?;
        let mut builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host)
            .port(config.port)
            .tls(tls)
            .timeout(Some(SMTP_TIMEOUT));
        if let (Some(username), Some(password)) =
            (config.username.as_ref(), config.password.as_ref())
        {
            builder = builder.credentials(Credentials::new(username.clone(), password.clone()));
        }
        Ok(Self {
            from,
            relay: builder.build(),
        })
    }

    fn build_lettre_message(&self, outbound: &EmailMessage) -> Result<Message, MailError> {
        let to = outbound
            .to
            .parse::<Mailbox>()
            .map_err(|error| MailError::InvalidRecipient(format!("Invalid recipient: {error}")))?;
        let builder = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(&outbound.subject);
        let built = match outbound.html_body.as_ref() {
            Some(html) => builder.multipart(MultiPart::alternative_plain_html(
                outbound.text_body.clone(),
                html.clone(),
            )),
            None => builder.body(outbound.text_body.clone()),
        };
        built.map_err(|error| MailError::InvalidMessage(format!("Build email failed: {error}")))
    }
}

#[async_trait]
impl MailTransport for SmtpMailTransport {
    async fn send(&self, message: &EmailMessage) -> Result<(), MailError> {
        let built = self.build_lettre_message(message)?;
        self.relay
            .send(built)
            .await
            .map(|_response| ())
            .map_err(|error| classify_smtp_error(&error))
    }
}

fn build_tls(mode: SmtpTlsMode, host: &str) -> io::Result<Tls> {
    match mode {
        SmtpTlsMode::None => Ok(Tls::None),
        SmtpTlsMode::StartTls => {
            let tls_config = build_tls_parameters(host)?;
            Ok(Tls::Required(tls_config))
        }
        SmtpTlsMode::Tls => {
            let tls_config = build_tls_parameters(host)?;
            Ok(Tls::Wrapper(tls_config))
        }
    }
}

fn build_tls_parameters(host: &str) -> io::Result<TlsParameters> {
    TlsParameters::new(host.to_owned()).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid SMTP TLS configuration: {error}"),
        )
    })
}

fn classify_smtp_error(error: &SmtpError) -> MailError {
    let summary = format!("SMTP error: {error}");
    if error.is_permanent() {
        MailError::Permanent(summary)
    } else {
        MailError::Transient(summary)
    }
}

fn non_empty_env(name: &str) -> io::Result<Option<String>> {
    match env::var(name) {
        Ok(raw) => {
            let trimmed = raw.trim();
            Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
        }
        Err(env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{name}: {error}"),
        )),
    }
}

fn parse_tls_mode() -> io::Result<SmtpTlsMode> {
    let Some(raw) = non_empty_env("SMTP_TLS_MODE")? else {
        return Ok(SmtpTlsMode::StartTls);
    };
    SmtpTlsMode::parse(&raw).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "SMTP_TLS_MODE must be one of: starttls, tls, none",
        )
    })
}

fn parse_port(tls_mode: SmtpTlsMode) -> io::Result<u16> {
    let Some(raw) = non_empty_env("SMTP_PORT")? else {
        return Ok(tls_mode.default_port());
    };
    raw.parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "SMTP_PORT must be an integer between 1 and 65535",
            )
        })
}

type SmtpCredentials = (Option<String>, Option<String>);

fn parse_credentials() -> io::Result<SmtpCredentials> {
    let username = non_empty_env("SMTP_USERNAME")?;
    let password = non_empty_env("SMTP_PASSWORD")?;
    match (username, password) {
        (Some(user), Some(pass)) => Ok((Some(user), Some(pass))),
        (None, None) => Ok((None, None)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "SMTP_USERNAME and SMTP_PASSWORD must either both be set or both be omitted",
        )),
    }
}

fn parse_from_address() -> io::Result<String> {
    let from = non_empty_env("SMTP_FROM")?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "SMTP_FROM must be set when SMTP_HOST is configured",
        )
    })?;
    let _parsed = from.parse::<Mailbox>().map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("SMTP_FROM is not a valid mailbox: {error}"),
        )
    })?;
    Ok(from)
}

#[cfg(test)]
mod tests {
    use super::{SmtpConfig, SmtpMailTransport, SmtpTlsMode};
    use crate::application::mailer::EmailMessage;

    #[test]
    fn parses_tls_modes_and_default_ports() {
        assert_eq!(SmtpTlsMode::parse("starttls"), Some(SmtpTlsMode::StartTls));
        assert_eq!(SmtpTlsMode::parse("TLS"), Some(SmtpTlsMode::Tls));
        assert_eq!(SmtpTlsMode::parse("smtps"), Some(SmtpTlsMode::Tls));
        assert_eq!(SmtpTlsMode::parse("none"), Some(SmtpTlsMode::None));
        assert_eq!(SmtpTlsMode::parse("invalid"), None);
        assert_eq!(SmtpTlsMode::StartTls.default_port(), 587);
        assert_eq!(SmtpTlsMode::Tls.default_port(), 465);
        assert_eq!(SmtpTlsMode::None.default_port(), 25);
    }

    fn sample_config() -> SmtpConfig {
        SmtpConfig {
            host: String::from("smtp.example.org"),
            port: 587,
            username: Some(String::from("mailer")),
            password: Some(String::from("secret")),
            from: String::from("Unidone <no-reply@example.org>"),
            tls_mode: SmtpTlsMode::StartTls,
        }
    }

    #[tokio::test]
    async fn builds_smtp_transport_and_multipart_message() {
        let transport = SmtpMailTransport::new(&sample_config()).expect("valid smtp transport");
        let built = transport
            .build_lettre_message(&EmailMessage {
                to: String::from("alice@example.org"),
                subject: String::from("Test"),
                text_body: String::from("Plain body"),
                html_body: Some(String::from("<p>HTML body</p>")),
            })
            .expect("valid lettre message");
        let raw = String::from_utf8(built.formatted()).expect("utf8 mime");
        assert!(raw.contains("From: Unidone <no-reply@example.org>"));
        assert!(raw.contains("To: alice@example.org"));
        assert!(raw.contains("Plain body") && raw.contains("<p>HTML body</p>"));
    }
}
