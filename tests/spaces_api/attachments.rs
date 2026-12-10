use super::{
    client::{Client, database_url, json_response},
    project_api::project,
};
use aws_config::BehaviorVersion;
use aws_sdk_s3::{Client as S3, config::Builder, operation::head_object::HeadObjectError};
use axum::response::Response;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::env;
use std::process::Command;
use std::time::Duration;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

async fn begin(client: &Client, path: &str, size: usize) -> Response {
    client
        .request(
            "POST",
            &format!("{path}/uploads"),
            json!({"file_name":"design.txt","content_type":"text/plain","size_bytes":size}),
        )
        .await
}

async fn upload(client: &Client, path: &str, content: &str) -> Response {
    let response = begin(client, path, content.len()).await;
    if response.status() != 201 {
        return response;
    }
    let ticket = json_response(response, 201).await;
    assert_eq!(put(&ticket, content), "200");
    let id = ticket["id"].as_str().expect("upload ID");
    client
        .request(
            "POST",
            &format!("{path}/uploads/{id}/complete"),
            Value::Null,
        )
        .await
}

pub(super) fn put(ticket: &Value, body: &str) -> String {
    let url = ticket["url"].as_str().expect("signed URL");
    assert!(url.contains("X-Amz-Expires=3600"));
    let headers = ticket["headers"].as_object().expect("signed headers");
    let mut curl = Command::new("curl");
    let _ = curl.args(["-sS", "--max-time", "20", "--request", "PUT"]);
    let _ = curl.args(["--output", "/dev/null", "--write-out", "%{http_code}"]);
    let _ = curl.args(["-H", "Content-Type: application/octet-stream"]);
    for (name, setting) in headers {
        let _ = curl
            .arg("--header")
            .arg(format!("{name}: {}", setting.as_str().expect("header")));
    }
    let output = curl
        .args(["--data-binary", body, url])
        .output()
        .expect("send signed PUT");
    assert!(output.status.success(), "curl failed during S3 upload");
    String::from_utf8(output.stdout).expect("HTTP status")
}

pub(super) async fn task(admin: &Client, project: &str) -> String {
    let tasks = format!("{project}/tasks");
    let input = super::tasks::draft(admin, &tasks, json!({"title":"Design"})).await;
    let row = json_response(admin.request("POST", &tasks, input).await, 201).await;
    format!("{tasks}/{}", row["id"].as_str().expect("task ID"))
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn attachments_round_trip_and_follow_task_access() {
    let admin = Client::signed_in().await;
    let observer = Client::signed_in().await;
    let space = admin.create().await;
    let project = project(&admin, &space, "API").await;
    let path = format!("{}/attachments", task(&admin, &project).await);
    let content = "x".repeat(32 * 1024);
    let file = json_response(upload(&admin, &path, &content).await, 200).await;
    let item = format!("{path}/{}", file["id"].as_str().expect("file ID"));
    assert!(file.get("storage_key").is_none());
    assert_eq!(file["size_bytes"], content.len());
    assert_eq!(observer.get(&item).await.status(), 404);
    assert_eq!(admin.add(&space, &observer, "member").await, 201);
    assert_eq!(admin.add(&project, &observer, "observer").await, 201);
    assert_eq!(observer.read(&path).await, json!([file]));
    check_download(&observer, &item, &content).await;
    assert_eq!(upload(&observer, &path, "denied").await.status(), 403);
    assert_eq!(observer.delete(&item).await, 403);
    assert_eq!(admin.delete(&item).await, 204);
    assert_eq!(admin.get(&item).await.status(), 404);
}

async fn check_download(reader: &Client, path: &str, content: &str) {
    let response = reader.get(path).await;
    assert_eq!(response.status(), 307);
    let url = response.headers()["location"]
        .to_str()
        .expect("signed S3 location");
    assert!(url.contains("X-Amz-Expires=300"));
    assert!(url.contains("response-content-disposition=attachment"));
    let downloaded = Command::new("curl")
        .args(["--fail", "--silent", "--max-time", "20", url])
        .output()
        .expect("GET from S3");
    assert!(downloaded.status.success());
    assert_eq!(downloaded.stdout, content.as_bytes());
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn deleting_a_task_eventually_removes_its_s3_object() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "S3").await;
    let task = task(&admin, &project).await;
    let file = json_response(
        upload(&admin, &format!("{task}/attachments"), "hello").await,
        200,
    )
    .await;
    let (store, path) = stored_object(&file).await;
    assert_eq!(admin.delete(&task).await, 409);
    assert_eq!(
        admin.delete(&format!("{task}?delete_contents=true")).await,
        204
    );
    advance_cleanup(&path).await;
    wait_for_cleanup(&store, &path).await;
}

pub(super) async fn stored_object(file: &Value) -> (S3, String) {
    let pool = PgPool::connect(&database_url()).await.expect("database");
    let id: Uuid = serde_json::from_value(file["id"].clone()).expect("attachment ID");
    let key: String = sqlx::query_scalar("SELECT storage_key FROM task_attachments WHERE id=$1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .expect("stored key");
    let config = aws_config::load_defaults(BehaviorVersion::latest()).await;
    let store = S3::from_conf(Builder::from(&config).force_path_style(true).build());
    let _ = store
        .head_object()
        .bucket(test_bucket())
        .key(&key)
        .send()
        .await
        .expect("uploaded object");
    (store, key)
}

pub(super) async fn wait_for_cleanup(store: &S3, path: &str) {
    timeout(Duration::from_secs(30), async {
        while !object_gone(store, path).await {
            sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .expect("cleanup worker removed the object");
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn archived_attachments_are_read_only_and_scoped_to_their_task() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "QA").await;
    let path = format!("{}/attachments", task(&admin, &project).await);
    let other = format!("{}/attachments", task(&admin, &project).await);
    let file = json_response(upload(&admin, &path, "report").await, 200).await;
    let id = file["id"].as_str().expect("file ID");
    assert_eq!(admin.get(&format!("{other}/{id}")).await.status(), 404);
    assert_eq!(admin.delete(&format!("{other}/{id}")).await, 404);
    let archived = admin
        .request("POST", &format!("{project}/archive"), Value::Null)
        .await;
    assert_eq!(archived.status(), 204);
    let item = format!("{path}/{id}");
    check_download(&admin, &item, "report").await;
    assert_eq!(upload(&admin, &path, "later").await.status(), 409);
    assert_eq!(admin.delete(&item).await, 409);
}

fn test_bucket() -> String {
    env::var("AWS_BUCKET").expect("dedicated S3 bucket")
}

async fn object_gone(store: &S3, path: &str) -> bool {
    match store
        .head_object()
        .bucket(test_bucket())
        .key(path)
        .send()
        .await
    {
        Ok(_) => false,
        Err(failure)
            if failure
                .as_service_error()
                .is_some_and(HeadObjectError::is_not_found) =>
        {
            true
        }
        Err(failure) => panic!("read S3 object: {failure}"),
    }
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn inaccessible_task_cannot_issue_a_signed_url() {
    let admin = Client::signed_in().await;
    let outsider = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "ACL").await;
    let path = format!("{}/attachments", task(&admin, &project).await);
    assert_eq!(begin(&outsider, &path, 1).await.status(), 404);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn direct_upload_checks_size_ownership_and_permission_at_confirmation() {
    let admin = Client::signed_in().await;
    let member = Client::signed_in().await;
    let space = admin.create().await;
    let project = project(&admin, &space, "DIRECT").await;
    let path = format!("{}/attachments", task(&admin, &project).await);
    assert_eq!(admin.add(&space, &member, "member").await, 201);
    assert_eq!(admin.add(&project, &member, "member").await, 201);
    assert_file_size_limit(&member, &path).await;
    let ticket = json_response(begin(&member, &path, 5).await, 201).await;
    let id = ticket["id"].as_str().expect("upload ID");
    let confirm = format!("{path}/uploads/{id}/complete");
    assert_eq!(confirm_status(&member, &confirm).await, 409);
    assert_eq!(put(&ticket, "hello"), "200");
    assert_eq!(put(&ticket, "again"), "412");
    assert_eq!(admin.read(&path).await, json!([]));
    assert_eq!(confirm_status(&admin, &confirm).await, 404);
    assert_eq!(admin.delete(&member.member_path(&project)).await, 204);
    assert_eq!(confirm_status(&member, &confirm).await, 404);
}

async fn assert_file_size_limit(member: &Client, path: &str) {
    let large = json_response(begin(member, path, usize::MAX).await, 413).await;
    assert_eq!(large["code"], "upload_too_large");
    let limit = large["limit_bytes"]
        .as_u64()
        .expect("configured file limit");
    assert!(limit > 0);
}

pub(super) async fn advance_cleanup(key: &str) {
    let pool = PgPool::connect(&database_url()).await.expect("database");
    let updated = sqlx::query(
        "UPDATE attachment_cleanup SET due_at=now() WHERE storage_key=$1 AND due_at>now()",
    )
    .bind(key)
    .execute(&pool)
    .await
    .expect("advance cleanup past URL expiry");
    assert_eq!(updated.rows_affected(), 1);
}

async fn confirm_status(client: &Client, path: &str) -> u16 {
    client
        .request("POST", path, Value::Null)
        .await
        .status()
        .as_u16()
}
