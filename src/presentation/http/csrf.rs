use super::{rate_limit::ProxyTrust, session::session_cookie};
use crate::presentation::problem::Problem;
use axum::{
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse as _, Response},
};
use url::Url;

pub(super) async fn verify_same_origin(
    State(trust_proxy): State<ProxyTrust>,
    request: Request,
    next: Next,
) -> Response {
    if is_unsafe_method(request.method())
        && session_cookie(request.headers()).is_some()
        && !allows_cookie_mutation(request.headers(), trust_proxy)
    {
        return Problem::new(
            StatusCode::FORBIDDEN,
            "csrf_rejected",
            "Cross-origin state-changing requests are not allowed.",
        )
        .into_response();
    }
    next.run(request).await
}

const fn is_unsafe_method(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn allows_cookie_mutation(headers: &HeaderMap, trust_proxy: ProxyTrust) -> bool {
    if !fetch_site_allowed(headers) {
        return false;
    }
    origin_matches_host(headers, trust_proxy)
}

fn fetch_site_allowed(headers: &HeaderMap) -> bool {
    let Some(raw) = headers
        .get("sec-fetch-site")
        .and_then(|raw_header| raw_header.to_str().ok())
    else {
        return true;
    };
    matches!(raw.trim(), "same-origin" | "none")
}

fn origin_matches_host(headers: &HeaderMap, trust_proxy: ProxyTrust) -> bool {
    let Some(raw_origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Ok(origin_str) = raw_origin.to_str() else {
        return false;
    };
    let Ok(parsed) = Url::parse(origin_str) else {
        return false;
    };
    let Some(expected_host) = request_host(headers, trust_proxy) else {
        return false;
    };
    origin_authority(&parsed).is_some_and(|authority| authority.eq_ignore_ascii_case(expected_host))
}

fn request_host(headers: &HeaderMap, trust_proxy: ProxyTrust) -> Option<&str> {
    if trust_proxy == ProxyTrust::Trusted
        && let Some(forwarded) = headers
            .get("x-forwarded-host")
            .and_then(|raw_header| raw_header.to_str().ok())
            .and_then(|list| {
                list.rsplit(',')
                    .map(str::trim)
                    .find(|host_part| !host_part.is_empty())
            })
    {
        return Some(forwarded);
    }
    headers
        .get(header::HOST)
        .and_then(|raw_header| raw_header.to_str().ok())
        .map(str::trim)
        .filter(|host| !host.is_empty())
}

fn origin_authority(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    Some(
        url.port()
            .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}")),
    )
}

#[cfg(test)]
mod tests {
    use super::allows_cookie_mutation;
    use crate::presentation::http::rate_limit::ProxyTrust;
    use axum::http::{HeaderMap, HeaderValue, header};

    #[test]
    fn allows_same_origin_and_non_browser_requests() {
        let empty = HeaderMap::new();
        assert!(
            allows_cookie_mutation(&empty, ProxyTrust::Direct),
            "non-browser client"
        );
        let mut same = HeaderMap::new();
        let _ = same.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        let _ = same.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://tasks.example"),
        );
        let _ = same.insert(header::HOST, HeaderValue::from_static("tasks.example"));
        assert!(
            allows_cookie_mutation(&same, ProxyTrust::Direct),
            "same origin"
        );
    }

    #[test]
    fn rejects_same_site_subdomain_and_cross_origin_requests() {
        let mut subdomain = HeaderMap::new();
        let _ = subdomain.insert("sec-fetch-site", HeaderValue::from_static("same-site"));
        let _ = subdomain.insert(header::HOST, HeaderValue::from_static("tasks.example"));
        assert!(
            !allows_cookie_mutation(&subdomain, ProxyTrust::Direct),
            "same-site sibling subdomain must be rejected"
        );
        let mut cross = HeaderMap::new();
        let _ = cross.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        let _ = cross.insert(header::HOST, HeaderValue::from_static("tasks.example"));
        assert!(
            !allows_cookie_mutation(&cross, ProxyTrust::Direct),
            "mismatched origin must be rejected"
        );
    }
}
