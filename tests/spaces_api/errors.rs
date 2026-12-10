use super::client::{Client, json_response};
use axum::{body::Body, http::header};
use serde_json::{Value, json};

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn malformed_requests_identify_the_problem_without_echoing_credentials() {
    let client = Client::anonymous().await;
    let path = "/api/auth/login";
    let payload = json!({"login":"someone","password":{"secret":"private-value"}});
    let invalid = json_response(client.request("POST", path, payload).await, 422).await;
    assert_eq!(invalid["code"], "invalid_request_body");
    assert_eq!(invalid["field"], "password");
    assert_eq!(invalid["error"], invalid["message"]);
    assert!(!invalid.to_string().contains("private-value"));
    let malformed = client
        .send("POST", path, ("application/json", Body::from("{")))
        .await;
    assert_eq!(json_response(malformed, 400).await["code"], "invalid_json");
    let plain = client
        .send("POST", path, ("text/plain", Body::from("{}")))
        .await;
    assert_eq!(
        json_response(plain, 415).await["code"],
        "json_content_type_required"
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn missing_required_json_field_is_named() {
    let client = Client::anonymous().await;
    let reply = client
        .request("POST", "/api/auth/login", json!({"login":"test"}))
        .await;
    let missing = json_response(reply, 422).await;
    assert_eq!(missing["field"], "password");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn routing_authentication_and_body_limits_provide_recovery_details() {
    let client = Client::anonymous().await;
    let session = json_response(client.get("/api/auth/session").await, 401).await;
    assert_eq!(session["code"], "session_required");
    let path = "/api/auth/login";
    let method = client.request("PUT", path, Value::Null).await;
    assert_eq!(method.headers()[header::ALLOW], "POST");
    assert_eq!(
        json_response(method, 405).await["code"],
        "method_not_allowed"
    );
    let body = json!({"password":"x".repeat(256 * 1024 + 1000)});
    let large = json_response(client.request("POST", path, body).await, 413).await;
    assert_eq!(large["code"], "request_too_large");
    assert_eq!(large["limit_bytes"], 256 * 1024);
    let signed = Client::signed_in().await;
    let bad_id = json_response(signed.get("/api/spaces/wrong-id").await, 400).await;
    assert_eq!(bad_id["code"], "invalid_path_parameter");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn avatar_upload_reports_its_own_body_limit() {
    let client = Client::signed_in().await;
    let limit = 1152 * 1024;
    let body = Body::from(vec![0; limit + 1]);
    let response = client
        .send("PUT", "/api/auth/avatar", ("image/png", body))
        .await;
    let rejected = json_response(response, 413).await;
    assert_eq!(rejected["code"], "request_too_large");
    assert_eq!(rejected["limit_bytes"], limit);
}
