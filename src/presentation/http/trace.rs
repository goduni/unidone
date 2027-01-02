use axum::{
    extract::Request,
    http::{HeaderName, HeaderValue, Method},
    middleware::Next,
    response::Response,
};
use std::{borrow::Cow, time::Instant};
use uuid::Uuid;

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");
const CALENDAR_PATH_PREFIX: &str = "/api/calendar/";
const REDACTED_CALENDAR_PATH: &str = "/api/calendar/[redacted].ics";

struct RequestRecord<'path> {
    request_id: Uuid,
    method: Method,
    path: &'path str,
    status: u16,
    elapsed_ms: u128,
}

pub(crate) async fn request_id_and_log(request: Request, next: Next) -> Response {
    let request_id = Uuid::new_v4();
    let method = request.method().clone();
    let path = sanitize_logged_path(request.uri().path()).into_owned();
    let started = Instant::now();
    let mut response = next.run(request).await;
    if let Ok(header_id) = HeaderValue::from_str(&request_id.to_string()) {
        let _ = response.headers_mut().insert(REQUEST_ID_HEADER, header_id);
    }
    log_request(&RequestRecord {
        request_id,
        method,
        path: &path,
        status: response.status().as_u16(),
        elapsed_ms: started.elapsed().as_millis(),
    });
    response
}

fn sanitize_logged_path(path: &str) -> Cow<'_, str> {
    let Some(rest) = path.strip_prefix(CALENDAR_PATH_PREFIX) else {
        return Cow::Borrowed(path);
    };
    if rest.is_empty() || rest == "feed" {
        return Cow::Borrowed(path);
    }
    Cow::Borrowed(REDACTED_CALENDAR_PATH)
}

fn log_request(record: &RequestRecord<'_>) {
    if matches!(record.path, "/health" | "/ready") {
        log_health(record);
    } else {
        log_http(record);
    }
}

fn log_health(record: &RequestRecord<'_>) {
    tracing::debug!(
        request_id = %record.request_id,
        method = %record.method,
        path = record.path,
        status = record.status,
        elapsed_ms = record.elapsed_ms,
        "health check request"
    );
}

fn log_http(record: &RequestRecord<'_>) {
    tracing::info!(
        request_id = %record.request_id,
        method = %record.method,
        path = record.path,
        status = record.status,
        elapsed_ms = record.elapsed_ms,
        "http request"
    );
}

#[cfg(test)]
mod tests {
    use super::{REDACTED_CALENDAR_PATH, sanitize_logged_path};

    #[test]
    fn redacts_secret_calendar_feed_paths_before_logging() {
        assert_eq!(
            sanitize_logged_path("/api/calendar/ics_deadbeef.ics"),
            REDACTED_CALENDAR_PATH,
            "secret calendar token must be redacted"
        );
        assert_eq!(
            sanitize_logged_path("/api/calendar/ics_deadbeef"),
            REDACTED_CALENDAR_PATH,
            "malformed calendar token path must still be redacted"
        );
        assert_eq!(
            sanitize_logged_path("/api/calendar/feed"),
            "/api/calendar/feed",
            "management route remains visible"
        );
        assert_eq!(
            sanitize_logged_path("/api/spaces"),
            "/api/spaces",
            "unrelated routes remain unchanged"
        );
    }
}
