use axum::{
    extract::Request,
    http::{HeaderName, HeaderValue, Method},
    middleware::Next,
    response::Response,
};
use std::time::Instant;
use uuid::Uuid;

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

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
    let path = request.uri().path().to_owned();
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
