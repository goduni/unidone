mod cache;
use super::{error::Error, registration::Metadata};
use crate::infrastructure::postgres::oauth::RegisteredClient;
use cache::Cache;
use reqwest::{Client, Response, header, redirect::Policy};
use serde::Deserialize;
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};
use tokio::{
    net::lookup_host,
    sync::{Mutex, Semaphore},
    time::timeout,
};
use url::Url;

#[derive(Deserialize)]
struct Document {
    client_id: String,
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
    #[serde(flatten)]
    metadata: Metadata,
}

fn public_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => public_ipv4(ip),
        IpAddr::V6(ip) => {
            let [prefix, subnet, ..] = ip.segments();
            (0x2000..0x4000).contains(&prefix)
                && prefix != 0x2002
                && prefix != 0x3fff
                && !(prefix == 0x2001 && (subnet < 0x0200 || subnet == 0x0db8))
        }
    }
}

const INVALID: Error = Error::Protocol("invalid_client_metadata");

pub(super) struct Documents {
    cache: Mutex<Cache>,
    slots: Semaphore,
}
impl Documents {
    pub(super) fn new() -> Self {
        Self {
            cache: Mutex::default(),
            slots: Semaphore::new(16),
        }
    }
    pub(super) async fn fetch(&self, id: &str) -> Result<RegisteredClient, Error> {
        let existing = self.cache.lock().await.get(id);
        if let Some(cached) = existing {
            return Ok(cached);
        }
        let _permit = self.slots.try_acquire().map_err(|_busy| Error::Busy)?;
        let (client, lifetime) = timeout(Duration::from_secs(6), load(id))
            .await
            .map_err(|_timeout| INVALID)??;
        self.cache.lock().await.remember(id, &client, lifetime);
        Ok(client)
    }
}

async fn load(id: &str) -> Result<(RegisteredClient, Duration), Error> {
    let url = document_url(id)?;
    let host = url.domain().ok_or(INVALID)?;
    let addresses = resolve_public(host).await?;
    // Pin exactly the validated DNS answers for this fetch, including TLS hostname verification.
    let client = Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(Policy::none())
        .resolve_to_addrs(host, &addresses)
        .build()
        .map_err(|_invalid| INVALID)?;
    let reply = client.get(url).send().await.map_err(|_fetch| INVALID)?;
    let lifetime = cache::lifetime(reply.headers());
    let body = download(reply).await?;
    let doc: Document = serde_json::from_slice(&body).map_err(|_invalid| INVALID)?;
    Ok((doc.validate(id)?, lifetime))
}

async fn resolve_public(host: &str) -> Result<Vec<SocketAddr>, Error> {
    let addresses: Vec<SocketAddr> = lookup_host((host, 443))
        .await
        .map_err(|_invalid| INVALID)?
        .collect();
    if addresses.is_empty() || !addresses.iter().all(|address| public_address(address.ip())) {
        return Err(INVALID);
    }
    Ok(addresses)
}

async fn download(mut reply: Response) -> Result<Vec<u8>, Error> {
    let media = reply
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|field| field.to_str().ok())
        .and_then(|field| field.split(';').next());
    if !reply.status().is_success()
        || !media.is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
    {
        return Err(INVALID);
    }
    let mut body = Vec::new();
    while let Some(chunk) = reply.chunk().await.map_err(|_invalid| INVALID)? {
        if body.len().saturating_add(chunk.len()) > 32 * 1024 {
            return Err(INVALID);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

impl Document {
    fn supports_public_client(&self) -> bool {
        self.token_endpoint_auth_methods_supported
            .as_ref()
            .map_or_else(
                || {
                    self.metadata
                        .token_endpoint_auth_method
                        .as_deref()
                        .unwrap_or("none")
                        == "none"
                },
                |methods| methods.iter().any(|method| method == "none"),
            )
    }
    fn validate(self, id: &str) -> Result<RegisteredClient, Error> {
        self.metadata.validate()?;
        if self.client_id != id || !self.supports_public_client() {
            return Err(INVALID);
        }
        Ok(RegisteredClient {
            name: self.metadata.client_name.ok_or(INVALID)?,
            redirect_uris: self.metadata.redirect_uris,
            auth_method: String::from("none"),
            secret_hash: None,
        })
    }
}

fn document_url(id: &str) -> Result<Url, Error> {
    let url = Url::parse(id).map_err(|_invalid| INVALID)?;

    if id.len() > 2048
        || url.scheme() != "https"
        || url.path() == "/"
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(INVALID);
    }
    Ok(url)
}

fn public_ipv4(ip: Ipv4Addr) -> bool {
    let [first, second, third, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || first == 0
        || first >= 224
        || (first == 100 && (64..128).contains(&second))
        || (first == 198 && matches!(second, 18 | 19))
        || (first == 192 && ((second == 0 && third == 0) || (second == 88 && third == 99))))
}
