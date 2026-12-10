use crate::infrastructure::postgres::oauth::RegisteredClient;
use reqwest::header::{self, HeaderMap};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Cache {
    clients: HashMap<String, Cached>,
}
struct Cached {
    expires: Instant,
    client: RegisteredClient,
}
impl Cache {
    pub(super) fn get(&self, id: &str) -> Option<RegisteredClient> {
        self.clients
            .get(id)
            .filter(|cached| cached.expires > Instant::now())
            .map(|cached| cached.client.clone())
    }
    pub(super) fn remember(&mut self, id: &str, client: &RegisteredClient, lifetime: Duration) {
        if lifetime.is_zero() {
            return;
        }
        let now = Instant::now();
        self.clients.retain(|_, cached| cached.expires > now);
        if self.clients.len() < 128
            && let Some(expires) = now.checked_add(lifetime)
        {
            let _ = self.clients.insert(
                id.into(),
                Cached {
                    expires,
                    client: client.clone(),
                },
            );
        }
    }
}

// Cache only explicit freshness, with a five-minute ceiling on changes to redirect URIs.
pub(super) fn lifetime(headers: &HeaderMap) -> Duration {
    let mut seconds = 0;
    for policy in headers.get_all(header::CACHE_CONTROL) {
        for raw in policy.to_str().unwrap_or_default().split(',') {
            let directive = raw.trim().to_ascii_lowercase();
            let (name, setting) = directive.split_once('=').unwrap_or((&directive, ""));
            match name {
                "private" | "no-cache" | "no-store" => return Duration::ZERO,
                "max-age" => seconds = setting.trim_matches('"').parse::<u64>().unwrap_or_default(),
                _ => {}
            }
        }
    }
    let age = headers
        .get(header::AGE)
        .and_then(|age| age.to_str().ok()?.parse().ok())
        .unwrap_or_default();
    Duration::from_secs(seconds.saturating_sub(age).min(300))
}
