use crate::presentation::problem::Problem;
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse as _, Response},
};
use std::{
    collections::{HashMap, VecDeque},
    env, io,
    net::SocketAddr,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_mins(1);
const DEFAULT_LIMIT: usize = 20;
const MAX_BUCKETS: usize = 10_000;

type BucketMap = HashMap<String, VecDeque<Instant>>;
pub(crate) type ActionLimit = (&'static str, usize);

#[derive(Clone)]
pub(crate) struct ClientIp(pub Option<String>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ProxyTrust {
    Direct,
    Trusted,
}

#[derive(Clone)]
pub(crate) struct AuthRateLimiter {
    limit_per_minute: usize,
    trust_proxy: ProxyTrust,
    buckets: Arc<Mutex<BucketMap>>,
}

impl AuthRateLimiter {
    pub(crate) fn new(limit_per_minute: usize, trust_proxy: ProxyTrust) -> Self {
        Self {
            limit_per_minute,
            trust_proxy,
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub(crate) fn from_env() -> io::Result<Self> {
        let limit = parse_limit()?;
        let trust = parse_proxy_trust();
        Ok(Self::new(limit, trust))
    }

    pub(crate) const fn proxy_trust(&self) -> ProxyTrust {
        self.trust_proxy
    }

    pub(crate) fn check(&self, key: &str) -> Result<(), u64> {
        self.check_with_limit(key, self.limit_per_minute)
    }

    pub(crate) fn check_with_limit(&self, key: &str, limit: usize) -> Result<(), u64> {
        if self.limit_per_minute == 0 || limit == 0 {
            return Ok(());
        }
        let now = Instant::now();
        let mut map = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        let outcome = check_in_map(&mut map, key, limit, now);
        drop(map);
        outcome
    }

    pub(crate) fn check_login(&self, client: Option<&str>, login: &str) -> Option<Response> {
        let normalized = login.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return None;
        }
        let scope = client.unwrap_or("local");
        self.check(&format!("login:{scope}:{normalized}"))
            .err()
            .map(rate_limited_response)
    }

    pub(crate) fn check_password_reset(
        &self,
        client: Option<&str>,
        email: &str,
    ) -> Option<Response> {
        let scope = client.unwrap_or("local");
        if let Err(retry) = self.check_with_limit(&format!("pwreset_ip:{scope}"), 10) {
            return Some(rate_limited_response(retry));
        }
        let normalized = email.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return None;
        }
        self.check_with_limit(&format!("pwreset:{scope}:{normalized}"), 5)
            .err()
            .map(rate_limited_response)
    }

    fn client_ip(&self, request: &Request) -> Option<String> {
        if self.trust_proxy == ProxyTrust::Trusted
            && let Some(forwarded) = forwarded_ip(request.headers())
        {
            return Some(forwarded);
        }
        request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|connect| connect.0.ip().to_string())
    }
}

pub(crate) async fn middleware(
    State(limiter): State<AuthRateLimiter>,
    mut request: Request,
    next: Next,
) -> Response {
    let client = limiter.client_ip(&request);
    if let Some(ip) = client.as_deref()
        && let Err(retry_after) = limiter.check(&format!("ip:{ip}"))
    {
        return rate_limited_response(retry_after);
    }
    let _ = request.extensions_mut().insert(ClientIp(client));
    next.run(request).await
}

pub(crate) async fn route_middleware(
    State((action, limit)): State<ActionLimit>,
    request: Request,
    next: Next,
) -> Response {
    if let Some(limiter) = request.extensions().get::<AuthRateLimiter>()
        && let Some(client) = limiter.client_ip(&request)
        && let Err(retry_after) = limiter.check_with_limit(&format!("act:{action}:{client}"), limit)
    {
        return rate_limited_response(retry_after);
    }
    next.run(request).await
}

fn rate_limited_response(retry_after: u64) -> Response {
    let mut response = Problem::new(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        "Too many authentication attempts. Wait a moment before retrying.",
    )
    .into_response();
    if let Ok(seconds) = HeaderValue::from_str(&retry_after.to_string()) {
        let _ = response.headers_mut().insert(header::RETRY_AFTER, seconds);
    }
    response
}

fn parse_limit() -> io::Result<usize> {
    let setting = match env::var("AUTH_RATE_LIMIT_PER_MINUTE") {
        Ok(setting) => setting,
        Err(env::VarError::NotPresent) => return Ok(DEFAULT_LIMIT),
        Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidInput, error)),
    };
    setting.trim().parse::<usize>().map_err(|_parse| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "AUTH_RATE_LIMIT_PER_MINUTE must be a non-negative integer",
        )
    })
}

fn parse_proxy_trust() -> ProxyTrust {
    match env::var("TRUST_PROXY_HEADERS") {
        Ok(raw)
            if matches!(
                raw.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes"
            ) =>
        {
            ProxyTrust::Trusted
        }
        _ => ProxyTrust::Direct,
    }
}

fn forwarded_ip(headers: &HeaderMap) -> Option<String> {
    let from_xff = headers
        .get("x-forwarded-for")
        .and_then(|header_val| header_val.to_str().ok())
        .and_then(|list| list.rsplit(',').map(str::trim).find(|ip| !ip.is_empty()))
        .map(str::to_owned);
    from_xff.or_else(|| {
        headers
            .get("x-real-ip")
            .and_then(|header_val| header_val.to_str().ok())
            .map(str::trim)
            .filter(|ip| !ip.is_empty())
            .map(str::to_owned)
    })
}

fn check_in_map(map: &mut BucketMap, key: &str, limit: usize, now: Instant) -> Result<(), u64> {
    if map.len() >= MAX_BUCKETS {
        evict_expired(map, now);
    }
    if !map.contains_key(key) && map.len() >= MAX_BUCKETS {
        return Err(WINDOW.as_secs());
    }
    check_bucket(map.entry(key.to_owned()).or_default(), limit, now)
}

fn check_bucket(bucket: &mut VecDeque<Instant>, limit: usize, now: Instant) -> Result<(), u64> {
    prune_window(bucket, now);
    if let Some(oldest) = bucket.front()
        && bucket.len() >= limit
    {
        let elapsed = now.saturating_duration_since(*oldest).as_secs();
        return Err(WINDOW.as_secs().saturating_sub(elapsed).max(1));
    }
    bucket.push_back(now);
    Ok(())
}

fn prune_window(bucket: &mut VecDeque<Instant>, now: Instant) {
    while let Some(oldest) = bucket.front() {
        if now.saturating_duration_since(*oldest) >= WINDOW {
            let _ = bucket.pop_front();
        } else {
            break;
        }
    }
}

fn evict_expired(map: &mut BucketMap, now: Instant) {
    map.retain(|_key, bucket| {
        prune_window(bucket, now);
        !bucket.is_empty()
    });
}

#[cfg(test)]
mod tests {
    use super::{AuthRateLimiter, MAX_BUCKETS, ProxyTrust, forwarded_ip};
    use axum::http::{HeaderMap, HeaderValue};

    #[test]
    fn enforces_limit_per_key_and_reports_retry_after() {
        let limiter = AuthRateLimiter::new(2, ProxyTrust::Direct);
        assert!(limiter.check("ip:127.0.0.1").is_ok(), "first request");
        assert!(limiter.check("ip:127.0.0.1").is_ok(), "second request");
        let retry = limiter
            .check("ip:127.0.0.1")
            .expect_err("third request must block");
        assert!((1..=60).contains(&retry), "retry window");
        assert!(limiter.check("ip:127.0.0.2").is_ok(), "other ip");
    }

    #[test]
    fn zero_limit_disables_throttling() {
        let limiter = AuthRateLimiter::new(0, ProxyTrust::Direct);
        for _ in 0..50 {
            assert!(limiter.check("ip:127.0.0.1").is_ok(), "disabled limiter");
        }
    }

    #[test]
    fn parses_rightmost_forwarded_address() {
        let mut headers = HeaderMap::new();
        let _ = headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("198.51.100.99, 203.0.113.10"),
        );
        assert_eq!(
            forwarded_ip(&headers).as_deref(),
            Some("203.0.113.10"),
            "rightmost proxy-appended address"
        );
    }

    #[test]
    fn login_throttle_is_scoped_by_client_ip() {
        let limiter = AuthRateLimiter::new(1, ProxyTrust::Direct);
        assert!(
            limiter.check_login(Some("203.0.113.1"), "alice").is_none(),
            "first attacker attempt"
        );
        assert!(
            limiter.check_login(Some("203.0.113.1"), "alice").is_some(),
            "second attacker attempt throttled"
        );
        assert!(
            limiter.check_login(Some("203.0.113.2"), "alice").is_none(),
            "victim ip remains unaffected"
        );
    }

    #[test]
    fn caps_total_buckets_against_memory_exhaustion() {
        let limiter = AuthRateLimiter::new(5, ProxyTrust::Direct);
        for index in 0..MAX_BUCKETS {
            assert!(
                limiter.check(&format!("k:{index}")).is_ok(),
                "within capacity"
            );
        }
        assert!(
            limiter.check("overflow").is_err(),
            "must reject new keys once MAX_BUCKETS is reached"
        );
    }
}
