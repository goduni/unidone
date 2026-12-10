use aws_lc_rs::{
    error::Unspecified,
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::{Client, StatusCode, redirect::Policy};
use serde_json::json;
use sqlx::PgPool;
use std::{
    collections::HashMap,
    env,
    error::Error,
    fmt, fs, io,
    sync::{Mutex, PoisonError},
    time::Duration,
};
use time::OffsetDateTime;
use url::Url;

#[derive(Debug)]
struct CryptoError(Unspecified);

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Error for CryptoError {}

#[derive(Debug)]
struct VapidError {
    operation: &'static str,
    source: Box<dyn Error + Send + Sync>,
}

impl VapidError {
    fn new<E: Error + Send + Sync + 'static>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |source| Self {
            operation,
            source: Box::new(source),
        }
    }
}

impl fmt::Display for VapidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.operation, self.source)
    }
}

impl Error for VapidError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.source.as_ref())
    }
}

type TokenCache = Mutex<HashMap<String, Token>>;

pub(super) struct Sender {
    client: Client,
    key: EcdsaKeyPair,
    subject: String,
    tokens: TokenCache,
}
struct Token {
    expires: i64,
    header: String,
}
type Sent<T> = Result<T, Box<dyn Error + Send + Sync>>;
impl Sender {
    pub(super) async fn configured(pool: &PgPool, public_host: Option<&str>) -> Sent<Option<Self>> {
        let key_file = env::var_os("WEB_PUSH_PRIVATE_KEY_FILE").filter(|path| !path.is_empty());
        let configured_subject =
            non_empty_env("WEB_PUSH_SUBJECT")?.or_else(|| default_subject(public_host));
        if let Some(path) = key_file {
            let subject = configured_subject.ok_or(
                "Set WEB_PUSH_SUBJECT, MCP_PUBLIC_HOST, or UNIDONE_HOST with WEB_PUSH_PRIVATE_KEY_FILE.",
            )?;
            return Ok(Some(Self::with_key(&fs::read(path)?, subject)?));
        }
        let Some(subject) = configured_subject else {
            return Ok(None);
        };
        let bytes = load_or_create_vapid_key(pool).await?;
        Ok(Some(Self::with_key(&bytes, subject)?))
    }
    fn with_key(bytes: &[u8], subject: String) -> Sent<Self> {
        let contact = Url::parse(&subject)?;
        if !valid_contact(&contact) {
            return Err("WEB_PUSH_SUBJECT must be a mailto: or HTTPS contact URL.".into());
        }
        let key = signing_key(bytes)?;
        let client = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(8))
            .build()?;
        Ok(Self {
            client,
            key,
            subject,
            tokens: Mutex::new(HashMap::new()),
        })
    }
    pub(super) fn public_key(&self) -> String {
        B64.encode(self.key.public_key().as_ref())
    }
    fn authorization(&self, origin: &str) -> Sent<String> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let mut cache = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(token) = cache.get(origin)
            && token.expires > now.saturating_add(3600)
        {
            return Ok(token.header.clone());
        }
        let exp = now.saturating_add(12 * 3600);
        let token = self.sign(origin, exp)?;
        cache.retain(|_, cached| cached.expires > now);
        let _ = cache.insert(
            origin.into(),
            Token {
                expires: exp,
                header: token.clone(),
            },
        );
        drop(cache);
        Ok(token)
    }
    fn sign(&self, origin: &str, exp: i64) -> Sent<String> {
        let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = B64.encode(serde_json::to_vec(
            &json!({"aud":origin,"exp":exp,"sub":self.subject}),
        )?);
        let input = format!("{header}.{claims}");
        let signature = self
            .key
            .sign(&SystemRandom::new(), input.as_bytes())
            .map_err(|err| io::Error::other(format!("sign VAPID request: {err}")))?;
        Ok(format!(
            "vapid t={input}.{}, k={}",
            B64.encode(signature.as_ref()),
            self.public_key()
        ))
    }
    pub(super) async fn send(&self, endpoint: &str) -> Sent<StatusCode> {
        let url = super::endpoint_url(endpoint).ok_or("unsupported stored push endpoint")?;
        let auth = self.authorization(&url.origin().ascii_serialization())?;
        // A payloadless wake-up keeps private task and reminder text off the lock screen.
        Ok(self
            .client
            .post(url)
            .header("Authorization", auth)
            .header("TTL", "86400")
            .header("Urgency", "high")
            .header("Topic", "unidone-inbox")
            .header("Content-Length", "0")
            .send()
            .await
            .map_err(reqwest::Error::without_url)?
            .status())
    }
}

fn signing_key(bytes: &[u8]) -> io::Result<EcdsaKeyPair> {
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, bytes).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("read P-256 VAPID key: {err}"),
        )
    })
}

fn valid_contact(contact: &Url) -> bool {
    match contact.scheme() {
        "mailto" => !contact.path().is_empty(),
        "https" => contact.host_str().is_some() && !contact.path().is_empty(),
        _ => false,
    }
}

fn non_empty_env(name: &str) -> Sent<Option<String>> {
    match env::var(name) {
        Ok(raw) => {
            let trimmed = raw.trim();
            Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
        }
        Err(env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn default_subject(public_host: Option<&str>) -> Option<String> {
    let host = public_host?.trim();
    (!host.is_empty()).then(|| format!("https://{host}/"))
}

async fn load_or_create_vapid_key(pool: &PgPool) -> Sent<Vec<u8>> {
    if let Some(existing) = fetch_vapid_key(pool)
        .await
        .map_err(VapidError::new("load persisted VAPID key"))?
    {
        return Ok(existing);
    }
    let generated = generate_pkcs8_key()?;
    let _ = sqlx::query(
        "INSERT INTO web_push_vapid_keys (private_key_pkcs8) VALUES ($1) ON CONFLICT (singleton) DO NOTHING",
    )
    .bind(&generated)
    .execute(pool)
    .await
    .map_err(VapidError::new("persist generated VAPID key"))?;
    fetch_vapid_key(pool)
        .await
        .map_err(VapidError::new("reload persisted VAPID key"))?
        .ok_or_else(|| io::Error::other("persisted VAPID key missing after insert").into())
}

async fn fetch_vapid_key(pool: &PgPool) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar("SELECT private_key_pkcs8 FROM web_push_vapid_keys WHERE singleton")
        .fetch_optional(pool)
        .await
}

type VapidResult<T> = Result<T, VapidError>;

fn generate_pkcs8_key() -> VapidResult<Vec<u8>> {
    EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
        .map(|doc| doc.as_ref().to_vec())
        .map_err(|err| VapidError::new("generate P-256 VAPID key")(CryptoError(err)))
}

#[cfg(test)]
mod tests {
    use super::{Sender, default_subject, generate_pkcs8_key};

    #[test]
    fn generated_vapid_key_signs_requests() {
        let pkcs8 = generate_pkcs8_key().expect("generate key");
        assert!((64..=512).contains(&pkcs8.len()));
        let sender =
            Sender::with_key(&pkcs8, "https://tasks.example.org/".into()).expect("build sender");
        let public_key = sender.public_key();
        assert_eq!(public_key.len(), 87);
        let auth = sender
            .sign("https://fcm.googleapis.com", 2_000_000_000)
            .expect("sign vapid");
        assert!(auth.starts_with("vapid t="));
        assert!(auth.ends_with(&format!(", k={public_key}")));
    }

    #[test]
    fn default_subject_uses_public_host() {
        assert_eq!(
            default_subject(Some("tasks.example.org")).as_deref(),
            Some("https://tasks.example.org/")
        );
        assert_eq!(
            default_subject(Some(" localhost:5173 ")).as_deref(),
            Some("https://localhost:5173/")
        );
        assert_eq!(default_subject(Some("   ")), None);
        assert_eq!(default_subject(None), None);
    }

    #[test]
    fn rejects_non_https_or_empty_subject() {
        let pkcs8 = generate_pkcs8_key().expect("generate key");
        assert!(Sender::with_key(&pkcs8, "http://tasks.example.org/".into()).is_err());
        assert!(Sender::with_key(&pkcs8, "mailto:".into()).is_err());
        assert!(Sender::with_key(&pkcs8, "mailto:ops@example.org".into()).is_ok());
    }
}
