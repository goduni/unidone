use super::{OAuth, error::Error};
use crate::application::oauth::{Exchange, Redemption, Tokens, challenge, digest};
use axum::extract::rejection::FormRejection;
use axum::{
    Form, Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use subtle::ConstantTimeEq as _;
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct Request {
    grant_type: String,
    #[serde(flatten)]
    client: Credentials,
    resource: Option<String>,
    redirect_uri: Option<String>,
    code: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct Credentials {
    #[serde(rename = "client_id")]
    id: Option<String>,
    #[serde(rename = "client_secret")]
    secret: Option<String>,
}

struct Presented {
    id: String,
    password: Option<String>,
    method: &'static str,
}
impl Credentials {
    fn extract(&self, headers: &HeaderMap) -> Result<Presented, Error> {
        if let Some(auth) = headers.get(header::AUTHORIZATION) {
            let parsed = parse_basic(auth.to_str().map_err(|_header| INVALID_CLIENT)?)?;
            if self.secret.is_some() || self.id.as_ref().is_some_and(|id| id != &parsed.id) {
                return Err(Error::Request(
                    StatusCode::BAD_REQUEST,
                    "Use one client authentication method. When using Basic authentication, omit client_secret from the form and use the same client_id.",
                ));
            }
            return Ok(parsed);
        }
        Ok(Presented {
            id: self.id.clone().ok_or(INVALID_CLIENT)?,
            password: self.secret.clone(),
            method: if self.secret.is_some() {
                "client_secret_post"
            } else {
                "none"
            },
        })
    }
}

const INVALID_CLIENT: Error = Error::Protocol("invalid_client");
const INVALID_GRANT: Error = Error::Protocol("invalid_grant");

fn parse_basic(auth: &str) -> Result<Presented, Error> {
    let (scheme, encoded) = auth.split_once(' ').ok_or(INVALID_CLIENT)?;
    if !scheme.eq_ignore_ascii_case("Basic") {
        return Err(INVALID_CLIENT);
    }
    let decoded = STANDARD
        .decode(encoded)
        .ok()
        .and_then(|raw| String::from_utf8(raw).ok())
        .ok_or(INVALID_CLIENT)?;
    let (id, password) = decoded.split_once(':').ok_or(INVALID_CLIENT)?;
    Ok(Presented {
        id: id.into(),
        password: Some(password.into()),
        method: "client_secret_basic",
    })
}

async fn authenticate(
    oauth: &OAuth,
    credentials: &Credentials,
    headers: &HeaderMap,
) -> Result<String, Error> {
    let client = credentials.extract(headers)?;
    if client.id.starts_with("https://") && client.method == "none" {
        // Only a grant issued to this exact, previously validated CIMD can be exchanged.
        return Ok(client.id);
    }
    let uuid = Uuid::parse_str(&client.id).map_err(|_id| INVALID_CLIENT)?;
    let registered = oauth.store.registered(uuid).await?.ok_or(INVALID_CLIENT)?;
    if registered.auth_method != client.method {
        return Err(INVALID_CLIENT);
    }
    if let Some(hash) = registered.secret_hash
        && !bool::from(hash.ct_eq(&digest(&client.password.ok_or(INVALID_CLIENT)?)))
    {
        return Err(INVALID_CLIENT);
    }
    Ok(client.id)
}

type GrantCredential<'request> = (Option<&'request str>, Exchange<'request>);

impl Request {
    fn redemption<'request>(
        &'request self,
        client: &'request str,
        resource: &'request str,
    ) -> Result<Redemption<'request>, Error> {
        if self.resource.as_deref() != Some(resource) {
            return Err(Error::Protocol("invalid_target"));
        }
        let (credential, exchange) = self.grant()?;
        Ok(Redemption {
            client,
            resource,
            credential: credential.ok_or(INVALID_GRANT)?,
            exchange,
            scope: self.scope.as_deref(),
        })
    }
    fn grant(&self) -> Result<GrantCredential<'_>, Error> {
        Ok(match self.grant_type.as_str() {
            "authorization_code" => (
                self.code
                    .as_deref()
                    .filter(|code| code.starts_with("code_")),
                self.code_exchange()?,
            ),
            "refresh_token" => (
                self.refresh_token
                    .as_deref()
                    .filter(|token| token.starts_with("rt_")),
                Exchange::Refresh,
            ),
            _ => return Err(Error::Protocol("unsupported_grant_type")),
        })
    }
    fn code_exchange(&self) -> Result<Exchange<'_>, Error> {
        Ok(Exchange::Code {
            redirect: self.redirect_uri.as_deref().ok_or(Error::Request(
                StatusCode::BAD_REQUEST,
                "Supply the same redirect_uri that was used to obtain the authorization code.",
            ))?,
            challenge: self
                .code_verifier
                .as_deref()
                .and_then(challenge)
                .ok_or(INVALID_GRANT)?,
        })
    }
}

pub(super) async fn exchange(
    State(oauth): State<OAuth>,
    headers: HeaderMap,
    form: TokenForm,
) -> Result<Json<Tokens>, Error> {
    let Form(input) = form?;
    let client = authenticate(&oauth, &input.client, &headers).await?;
    let redemption = input.redemption(&client, &oauth.resource)?;
    oauth
        .store
        .exchange(redemption)
        .await?
        .map(Json)
        .ok_or(INVALID_GRANT)
}

#[derive(Deserialize)]
pub(super) struct Revocation {
    #[serde(flatten)]
    client: Credentials,
    token: String,
}
pub(super) async fn revoke(
    State(oauth): State<OAuth>,
    headers: HeaderMap,
    form: RevocationForm,
) -> Result<StatusCode, Error> {
    let Form(input) = form?;
    let client = authenticate(&oauth, &input.client, &headers).await?;
    oauth.store.revoke(&client, &input.token).await?;
    Ok(StatusCode::OK)
}

type TokenForm = Result<Form<Request>, FormRejection>;

type RevocationForm = Result<Form<Revocation>, FormRejection>;
