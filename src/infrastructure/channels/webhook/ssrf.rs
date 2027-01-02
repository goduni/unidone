use crate::application::channels::ChannelError;
use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};
use tokio::{net::lookup_host, time::timeout};
use url::{Host, Url};

const MAX_URL_LENGTH: usize = 2048;
const MIN_DNS_TIMEOUT_SECS: u64 = 1;
const MAX_DNS_TIMEOUT_SECS: u64 = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HttpSchemePolicy {
    HttpsOnly,
    AllowHttp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NetworkPolicy {
    PublicOnly,
    #[cfg(test)]
    AllowPrivate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct WebhookPolicy {
    pub scheme: HttpSchemePolicy,
    pub network: NetworkPolicy,
}

impl WebhookPolicy {
    #[cfg(test)]
    pub(crate) const fn strict() -> Self {
        Self {
            scheme: HttpSchemePolicy::HttpsOnly,
            network: NetworkPolicy::PublicOnly,
        }
    }

    pub(crate) const fn allows_http(self) -> bool {
        matches!(self.scheme, HttpSchemePolicy::AllowHttp)
    }

    const fn blocks_private_networks(self) -> bool {
        match self.network {
            NetworkPolicy::PublicOnly => true,
            #[cfg(test)]
            NetworkPolicy::AllowPrivate => false,
        }
    }
}

pub(super) enum ResolvedDestination {
    IpLiteral,
    PinnedDomain {
        domain: String,
        addrs: Vec<SocketAddr>,
    },
}

pub(super) enum ResolveFailure {
    Blocked(&'static str),
    Transient(String),
}

pub(crate) fn validate_webhook_url(raw: &str, policy: WebhookPolicy) -> Result<Url, ChannelError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LENGTH {
        return Err(ChannelError::InvalidInput(
            "url",
            "Webhook URL must be between 1 and 2048 characters.",
        ));
    }
    let parsed = Url::parse(trimmed).map_err(|_err| {
        ChannelError::InvalidInput("url", "Webhook URL must be a valid HTTP(S) URL.")
    })?;
    validate_scheme(&parsed, policy)?;
    validate_authority(&parsed, policy)?;
    Ok(parsed)
}

fn validate_scheme(parsed: &Url, policy: WebhookPolicy) -> Result<(), ChannelError> {
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if policy.allows_http() => Ok(()),
        _ => Err(ChannelError::InvalidInput(
            "url",
            "Webhook URL must use https://.",
        )),
    }
}

fn validate_authority(parsed: &Url, policy: WebhookPolicy) -> Result<(), ChannelError> {
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ChannelError::InvalidInput(
            "url",
            "Webhook URL must not include embedded credentials.",
        ));
    }
    let Some(host) = parsed.host() else {
        return Err(ChannelError::InvalidInput(
            "url",
            "Webhook URL must include a host.",
        ));
    };
    if policy.blocks_private_networks() {
        validate_public_host(&host)?;
    }
    Ok(())
}

fn validate_public_host(host: &Host<&str>) -> Result<(), ChannelError> {
    match host {
        Host::Ipv4(addr) if is_blocked_v4(*addr) => Err(blocked_host_error()),
        Host::Ipv6(addr) if is_blocked_v6(*addr) => Err(blocked_host_error()),
        Host::Domain(domain) if is_blocked_hostname(domain) => Err(blocked_host_error()),
        Host::Ipv4(_) | Host::Ipv6(_) | Host::Domain(_) => Ok(()),
    }
}

const fn blocked_host_error() -> ChannelError {
    ChannelError::InvalidInput(
        "url",
        "Webhook URL must target a public host (private, loopback, and link-local addresses are blocked).",
    )
}

fn is_blocked_hostname(domain: &str) -> bool {
    let normalized = domain.trim_end_matches('.').to_ascii_lowercase();
    normalized.is_empty()
        || normalized
            .rsplit('.')
            .next()
            .is_some_and(|tld| matches!(tld, "localhost" | "local" | "internal"))
}

pub(super) async fn resolve_safe_destination(
    parsed: &Url,
    policy: WebhookPolicy,
    timeout_secs: u64,
) -> Result<ResolvedDestination, ResolveFailure> {
    let port = parsed
        .port_or_known_default()
        .ok_or(ResolveFailure::Blocked("Webhook URL has no valid port."))?;
    let Some(host) = parsed.host() else {
        return Err(ResolveFailure::Blocked("Webhook URL has no host."));
    };
    match host {
        Host::Ipv4(addr) => verify_ip_literal(IpAddr::V4(addr), policy),
        Host::Ipv6(addr) => verify_ip_literal(IpAddr::V6(addr), policy),
        Host::Domain(domain) => resolve_and_pin_domain(domain, port, policy, timeout_secs).await,
    }
}

const fn verify_ip_literal(
    ip: IpAddr,
    policy: WebhookPolicy,
) -> Result<ResolvedDestination, ResolveFailure> {
    if policy.blocks_private_networks() && is_blocked_ip(ip) {
        return Err(ResolveFailure::Blocked(
            "Webhook destination IP address is blocked by SSRF policy.",
        ));
    }
    Ok(ResolvedDestination::IpLiteral)
}

async fn resolve_and_pin_domain(
    domain: &str,
    port: u16,
    policy: WebhookPolicy,
    timeout_secs: u64,
) -> Result<ResolvedDestination, ResolveFailure> {
    if policy.blocks_private_networks() && is_blocked_hostname(domain) {
        return Err(ResolveFailure::Blocked(
            "Webhook destination host is blocked by SSRF policy.",
        ));
    }
    let resolved =
        run_with_dns_timeout(dns_timeout(timeout_secs), lookup_host((domain, port))).await?;
    validate_resolved_addrs(domain, resolved, policy)
}

fn dns_timeout(timeout_secs: u64) -> Duration {
    Duration::from_secs(timeout_secs.clamp(MIN_DNS_TIMEOUT_SECS, MAX_DNS_TIMEOUT_SECS))
}

async fn run_with_dns_timeout<Fut, Addrs>(
    limit: Duration,
    lookup: Fut,
) -> Result<Vec<SocketAddr>, ResolveFailure>
where
    Fut: Future<Output = io::Result<Addrs>>,
    Addrs: Iterator<Item = SocketAddr>,
{
    let Ok(outcome) = timeout(limit, lookup).await else {
        return Err(ResolveFailure::Transient(String::from(
            "Webhook DNS lookup timed out.",
        )));
    };
    let addrs =
        outcome.map_err(|err| ResolveFailure::Transient(format!("DNS lookup failed: {err}")))?;
    Ok(addrs.collect())
}

fn validate_resolved_addrs(
    domain: &str,
    addrs: Vec<SocketAddr>,
    policy: WebhookPolicy,
) -> Result<ResolvedDestination, ResolveFailure> {
    if addrs.is_empty() {
        return Err(ResolveFailure::Transient(String::from(
            "DNS lookup returned no addresses.",
        )));
    }
    if policy.blocks_private_networks() && addrs.iter().any(|sock| is_blocked_ip(sock.ip())) {
        return Err(ResolveFailure::Blocked(
            "Webhook destination resolves to a blocked private or internal IP address.",
        ));
    }
    Ok(ResolvedDestination::PinnedDomain {
        domain: domain.to_owned(),
        addrs,
    })
}

pub(crate) const fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(addr) => is_blocked_v4(addr),
        IpAddr::V6(addr) => is_blocked_v6(addr),
    }
}

const fn is_blocked_v4(addr: Ipv4Addr) -> bool {
    addr.is_loopback()
        || addr.is_private()
        || addr.is_link_local()
        || addr.is_multicast()
        || addr.is_unspecified()
        || addr.is_broadcast()
        || addr.is_documentation()
        || is_special_v4_range(addr.octets())
}

const fn is_special_v4_range(octets: [u8; 4]) -> bool {
    let is_this_network = octets[0] == 0;
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    let is_ietf_protocol = octets[0] == 192 && octets[1] == 0 && octets[2] == 0;
    let is_6to4_relay = octets[0] == 192 && octets[1] == 88 && octets[2] == 99;
    let is_benchmarking = octets[0] == 198 && (octets[1] & 0b1111_1110) == 18;
    let is_reserved = octets[0] >= 240;
    is_this_network
        || is_cgnat
        || is_ietf_protocol
        || is_6to4_relay
        || is_benchmarking
        || is_reserved
}

const fn is_blocked_v6(addr: Ipv6Addr) -> bool {
    if let Some(mapped) = addr.to_ipv4_mapped() {
        return is_blocked_v4(mapped);
    }
    if is_deprecated_ipv4_compatible(addr) {
        return true;
    }
    if is_blocked_6to4(addr) {
        return true;
    }
    is_special_v6_range(addr)
}

const fn is_deprecated_ipv4_compatible(addr: Ipv6Addr) -> bool {
    let segs = addr.segments();
    let zero_prefix = segs[0] == 0
        && segs[1] == 0
        && segs[2] == 0
        && segs[3] == 0
        && segs[4] == 0
        && segs[5] == 0;
    zero_prefix && !(segs[6] == 0 && (segs[7] == 0 || segs[7] == 1))
}

const fn is_blocked_6to4(addr: Ipv6Addr) -> bool {
    let segs = addr.segments();
    if segs[0] != 0x2002 {
        return false;
    }
    let [b0, b1] = segs[1].to_be_bytes();
    let [b2, b3] = segs[2].to_be_bytes();
    is_blocked_v4(Ipv4Addr::new(b0, b1, b2, b3))
}

const fn is_special_v6_range(addr: Ipv6Addr) -> bool {
    addr.is_loopback()
        || addr.is_unspecified()
        || addr.is_multicast()
        || addr.is_unique_local()
        || addr.is_unicast_link_local()
        || is_reserved_v6_prefix(addr.segments())
}

const fn is_reserved_v6_prefix(segs: [u16; 8]) -> bool {
    let is_site_local = (segs[0] & 0xffc0) == 0xfec0;
    let is_documentation = segs[0] == 0x2001 && segs[1] == 0x0db8;
    let is_nat64_well_known = matches!(segs, [0x0064, 0xff9b, 0, 0, 0, 0, ..]);
    let is_nat64_local = matches!(segs, [0x0064, 0xff9b, 0x0001, ..]);
    let is_discard = matches!(segs, [0x0100, 0, 0, 0, ..]);
    let is_ietf_protocol = segs[0] == 0x2001 && (segs[1] & 0xfe00) == 0;
    let is_ipv4_translated = matches!(segs, [0, 0, 0, 0, 0xffff, 0, ..]);
    is_site_local
        || is_documentation
        || is_nat64_well_known
        || is_nat64_local
        || is_discard
        || is_ietf_protocol
        || is_ipv4_translated
}

#[cfg(test)]
mod tests {
    use super::{
        HttpSchemePolicy, NetworkPolicy, ResolveFailure, WebhookPolicy, dns_timeout, is_blocked_ip,
        run_with_dns_timeout, validate_resolved_addrs, validate_webhook_url,
    };
    use std::{
        future, io, iter,
        net::{IpAddr, SocketAddr},
        time::Duration,
    };

    fn assert_all_blocked(addresses: &[&str]) {
        for raw in addresses {
            let parsed: IpAddr = raw.parse().expect("valid ip literal");
            assert!(is_blocked_ip(parsed), "expected {raw} to be blocked");
        }
    }

    #[test]
    fn blocks_private_loopback_and_metadata_ipv4() {
        assert_all_blocked(&[
            "127.0.0.1",
            "127.255.255.254",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.1.1",
            "192.88.99.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
        ]);
    }

    #[test]
    fn blocks_private_loopback_and_mapped_ipv6() {
        assert_all_blocked(&[
            "::1",
            "::",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "::ffff:10.0.0.5",
            "::ffff:0:127.0.0.1",
            "2002:7f00:0001::1",
            "64:ff9b::169.254.169.254",
            "64:ff9b:1::1",
            "100::1",
            "2001:0002::1",
            "2001:01ff::1",
        ]);
    }

    #[test]
    fn allows_public_ipv4_and_ipv6_addresses() {
        let allowed = [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "2606:2800:220:1:248:1893:25c8:1946",
            "2001:4860:4860::8888",
        ];
        for raw in allowed {
            let parsed: IpAddr = raw.parse().expect("valid ip literal");
            assert!(!is_blocked_ip(parsed), "expected {raw} to be allowed");
        }
    }

    const REJECTED_STRICT_URLS: [&str; 10] = [
        "http://hooks.example.com/unidone",
        "ftp://hooks.example.com/file",
        "https://user:pass@hooks.example.com/unidone",
        "https://127.0.0.1/hook",
        "https://169.254.169.254/latest/meta-data",
        "https://10.0.0.2/hook",
        "https://[::1]/hook",
        "https://localhost/hook",
        "https://api.localhost/hook",
        "https://service.internal/hook",
    ];

    #[test]
    fn strict_policy_enforces_https_and_rejects_local_or_private_urls() {
        let strict = WebhookPolicy::strict();
        assert!(
            validate_webhook_url("https://hooks.example.com/unidone", strict).is_ok(),
            "public https allowed"
        );
        for candidate in REJECTED_STRICT_URLS {
            assert!(
                validate_webhook_url(candidate, strict).is_err(),
                "expected {candidate} to be rejected"
            );
        }
    }

    #[test]
    fn allow_http_policy_permits_http_for_public_hosts_only() {
        let dev_http = WebhookPolicy {
            scheme: HttpSchemePolicy::AllowHttp,
            network: NetworkPolicy::PublicOnly,
        };
        assert!(
            validate_webhook_url("http://hooks.example.com/unidone", dev_http).is_ok(),
            "http allowed when explicitly enabled"
        );
        assert!(
            validate_webhook_url("http://127.0.0.1:8080/hook", dev_http).is_err(),
            "loopback still blocked when PublicOnly"
        );
    }

    #[test]
    fn rejects_mixed_dns_answers_containing_any_private_ip() {
        let mixed: Vec<SocketAddr> = vec![
            "93.184.216.34:443".parse().expect("public"),
            "169.254.169.254:443".parse().expect("metadata"),
        ];
        assert!(
            matches!(
                validate_resolved_addrs("hooks.example.com", mixed, WebhookPolicy::strict()),
                Err(ResolveFailure::Blocked(_))
            ),
            "mixed public + metadata DNS response must be blocked"
        );
        let public_only: Vec<SocketAddr> = vec!["93.184.216.34:443".parse().expect("public")];
        assert!(
            validate_resolved_addrs("hooks.example.com", public_only, WebhookPolicy::strict())
                .is_ok(),
            "pure public DNS response must succeed"
        );
    }

    #[tokio::test]
    async fn dns_timeout_clamps_and_maps_stalled_lookup_to_transient() {
        assert_eq!(dns_timeout(0), Duration::from_secs(1));
        assert_eq!(dns_timeout(3), Duration::from_secs(3));
        assert_eq!(dns_timeout(15), Duration::from_secs(5));
        let stalled = future::pending::<io::Result<iter::Empty<SocketAddr>>>();
        let outcome = run_with_dns_timeout(Duration::from_millis(10), stalled).await;
        match outcome {
            Err(ResolveFailure::Transient(reason)) => {
                assert_eq!(reason, "Webhook DNS lookup timed out.");
            }
            Ok(_) | Err(ResolveFailure::Blocked(_)) => {
                panic!("expected transient timeout failure");
            }
        }
    }
}
