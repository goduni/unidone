use super::error::Error;
use crate::{application::oauth::digest, infrastructure::postgres::oauth::RegisteredClient};
use serde::Deserialize;
use url::Url;

#[derive(Deserialize)]
pub(super) struct Metadata {
    pub client_name: Option<String>,
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: Option<String>,
    pub grant_types: Option<Vec<String>>,
    pub response_types: Option<Vec<String>>,
}

fn loopback(url: &Url) -> bool {
    matches!(url.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback())
        || matches!(url.host(),Some(url::Host::Ipv6(ip)) if ip.is_loopback())
        || url.host_str() == Some("localhost")
}

fn callback(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    let scheme = url.scheme();
    if raw.len() > 2048
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    (scheme == "https"
        || (scheme == "http" && loopback(&url))
        || (scheme.contains('.') && url.host().is_none()))
    .then_some(url)
}

pub(super) fn accepts(uris: &[String], target: &str) -> bool {
    let Some(mut incoming) = callback(target) else {
        return false;
    };
    uris.iter().any(|raw| {
        if raw == target {
            return true;
        }
        if incoming.scheme() != "http" || !loopback(&incoming) {
            return false;
        }
        let Some(registered) = callback(raw) else {
            return false;
        };
        incoming.set_port(registered.port()).is_ok() && incoming == registered
    })
}

impl Metadata {
    pub(super) fn registration(&self, method: &str, credential: Option<&str>) -> RegisteredClient {
        RegisteredClient {
            name: self
                .client_name
                .clone()
                .unwrap_or_else(|| String::from("MCP client")),
            redirect_uris: self.redirect_uris.clone(),
            auth_method: method.into(),
            secret_hash: credential.map(digest),
        }
    }
    fn invalid_metadata(&self) -> bool {
        self.client_name
            .as_ref()
            .is_some_and(|name| name.trim().is_empty() || name.len() > 200)
            || self
                .grant_types
                .as_ref()
                .is_some_and(|types| !types.iter().any(|grant| grant == "authorization_code"))
            || self
                .response_types
                .as_ref()
                .is_some_and(|types| !types.iter().any(|response| response == "code"))
    }
    pub(super) fn validate(&self) -> Result<(), Error> {
        if self.redirect_uris.is_empty()
            || self.redirect_uris.len() > 16
            || self.redirect_uris.iter().any(|raw| callback(raw).is_none())
        {
            return Err(Error::Protocol("invalid_redirect_uri"));
        }
        if self.invalid_metadata() {
            return Err(Error::Protocol("invalid_client_metadata"));
        }
        Ok(())
    }
}
