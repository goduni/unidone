use super::{
    client::{Client, database_url, json_response},
    project_api::project,
};
use axum::{body::to_bytes, http::header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

struct BoardContext {
    space: String,
    project: String,
    board_id: String,
    open_col: String,
    done_col: String,
}

fn future_rfc3339(days: i64) -> String {
    OffsetDateTime::now_utc()
        .checked_add(Duration::days(days))
        .expect("future date")
        .format(&Rfc3339)
        .expect("rfc3339")
}

async fn add_col(owner: &Client, cols_url: &str, payload: Value) -> String {
    let created = json_response(owner.request("POST", cols_url, payload).await, 201).await;
    created["id"].as_str().expect("column id").to_owned()
}

async fn setup_board(owner: &Client, key: &str) -> BoardContext {
    let space = owner.create().await;
    let project_path = project(owner, &space, key).await;
    let boards = owner.read(&format!("{project_path}/boards")).await;
    let board_id = boards[0]["id"].as_str().expect("board id").to_owned();
    let cols_url = format!("{project_path}/boards/{board_id}/columns");
    let open_col = add_col(owner, &cols_url, json!({"name": "Open"})).await;
    let done = json!({"name": "Done", "is_complete": true});
    let done_col = add_col(owner, &cols_url, done).await;
    BoardContext {
        space,
        project: project_path,
        board_id,
        open_col,
        done_col,
    }
}

async fn add_task(client: &Client, ctx: &BoardContext, column_id: &str, title: &str) {
    let payload = json!({
        "board_id": ctx.board_id,
        "column_id": column_id,
        "title": title,
        "due_at": future_rfc3339(3),
    });
    let url = format!("{}/tasks", ctx.project);
    let _ = json_response(client.request("POST", &url, payload).await, 201).await;
}

async fn add_assigned_task(owner: &Client, ctx: &BoardContext, assignee: &Client, title: &str) {
    let payload = json!({
        "board_id": ctx.board_id,
        "column_id": ctx.open_col,
        "title": title,
        "assignee_id": assignee.id(),
        "due_at": future_rfc3339(3),
    });
    let url = format!("{}/tasks", ctx.project);
    let _ = json_response(owner.request("POST", &url, payload).await, 201).await;
}

fn header_value(headers: &header::HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}

async fn fetch_ics(anon: &Client, feed_path: &str) -> String {
    let response = anon.get(feed_path).await;
    assert_eq!(response.status(), 200, "public feed must return 200");
    assert_eq!(
        header_value(response.headers(), header::CONTENT_TYPE),
        Some("text/calendar; charset=utf-8"),
        "content type"
    );
    assert_eq!(
        header_value(response.headers(), header::CACHE_CONTROL),
        Some("private, max-age=300"),
        "cache control"
    );
    let bytes = to_bytes(response.into_body(), 256 * 1024)
        .await
        .expect("body");
    String::from_utf8(bytes.to_vec()).expect("utf8")
}

async fn add_project_member(owner: &Client, teammate: &Client, ctx: &BoardContext) {
    assert_eq!(
        owner.add(&ctx.space, teammate, "member").await,
        201,
        "space member"
    );
    let url = format!("{}/members", ctx.project);
    let body = json!({"user_id": teammate.id(), "role": "member"});
    assert_eq!(
        owner.request("POST", &url, body).await.status(),
        201,
        "project member"
    );
}

async fn seed_tasks_and_reminder(owner: &Client, teammate: &Client, ctx: &BoardContext) {
    add_project_member(owner, teammate, ctx).await;
    add_assigned_task(owner, ctx, teammate, "Задача участника").await;
    add_assigned_task(owner, ctx, owner, "Чужая задача").await;
    add_task(owner, ctx, &ctx.done_col, "Завершённая").await;
    let body = json!({"operation": "create", "title": "Личное напоминание", "remind_at": future_rfc3339(2)});
    assert_eq!(
        teammate
            .request("POST", "/api/task-reminders", body)
            .await
            .status(),
        201,
        "reminder"
    );
}

async fn issue_feed(client: &Client, payload: Value) -> String {
    let body = json_response(
        client.request("POST", "/api/calendar/feed", payload).await,
        201,
    )
    .await;
    body["path"].as_str().expect("path").to_owned()
}

async fn verify_scope_filters(teammate: &Client, anon: &Client, feed_path: &str) {
    let ics_mine = fetch_ics(anon, feed_path).await;
    assert!(ics_mine.contains("CAL-1"), "assigned task included");
    assert!(!ics_mine.contains("CAL-2"), "other task excluded");
    assert!(!ics_mine.contains("CAL-3"), "completed task excluded");
    assert!(ics_mine.contains("Личное напоминание"), "reminder included");
    switch_to_all_and_verify(teammate, anon, feed_path).await;
}

async fn switch_to_all_and_verify(teammate: &Client, anon: &Client, feed_path: &str) {
    let update = json!({"scope": "all", "include_reminders": false});
    let resp = teammate
        .request("PATCH", "/api/calendar/feed", update)
        .await;
    let _ = json_response(resp, 200).await;
    let ics_all = fetch_ics(anon, feed_path).await;
    assert!(ics_all.contains("CAL-2"), "all scope includes project task");
    assert!(
        !ics_all.contains("Личное напоминание"),
        "reminders disabled"
    );
}

async fn verify_membership_drop(
    owner: &Client,
    teammate: &Client,
    anon: &Client,
    ctx: &BoardContext,
) -> String {
    let feed_path = issue_feed(
        teammate,
        json!({"scope": "mine", "include_reminders": true}),
    )
    .await;
    verify_scope_filters(teammate, anon, &feed_path).await;
    let member_url = format!("{}/members/{}", ctx.project, teammate.id());
    assert_eq!(owner.delete(&member_url).await, 204, "remove membership");
    let after_remove = fetch_ics(anon, &feed_path).await;
    assert!(
        !after_remove.contains("CAL-1") && !after_remove.contains("CAL-2"),
        "revoked project excluded"
    );
    feed_path
}

async fn verify_rotation_and_deactivation(teammate: &Client, anon: &Client, old_path: &str) {
    let rotated = issue_feed(teammate, json!({})).await;
    assert_eq!(
        anon.get(old_path).await.status(),
        404,
        "rotated token fails"
    );
    assert_eq!(anon.get(&rotated).await.status(), 200, "new token works");
    let pool = PgPool::connect(&database_url()).await.expect("db");
    let _ = sqlx::query("UPDATE users SET is_active = false WHERE id = $1")
        .bind(teammate.id())
        .execute(&pool)
        .await
        .expect("deactivate");
    assert_eq!(
        anon.get(&rotated).await.status(),
        404,
        "deactivated user returns 404"
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn calendar_feed_enforces_scope_membership_revocation_and_deactivation() {
    let owner = Client::signed_in().await;
    let teammate = Client::signed_in().await;
    let anon = Client::anonymous().await;
    let ctx = setup_board(&owner, "CAL").await;
    seed_tasks_and_reminder(&owner, &teammate, &ctx).await;
    let old_path = verify_membership_drop(&owner, &teammate, &anon, &ctx).await;
    verify_rotation_and_deactivation(&teammate, &anon, &old_path).await;
}
