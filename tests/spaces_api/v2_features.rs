use super::{
    client::{Client, database_url, json_response},
    project_api::project,
};
use axum::{
    Router,
    body::{Body, BodyDataStream},
    http::Request,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::timeout;
use tokio_stream::StreamExt as _;
use tower::ServiceExt as _;
use uuid::Uuid;

struct BoardFixture {
    space: String,
    project: String,
    board_id: String,
    board_path: String,
}

async fn setup_board(client: &Client, key: &str) -> BoardFixture {
    let space = client.create().await;
    let project_path = project(client, &space, key).await;
    let board = &client.read(&format!("{project_path}/boards")).await[0];
    let board_id = board["id"].as_str().expect("board id").to_owned();
    let board_path = format!("{project_path}/boards/{board_id}");
    BoardFixture {
        space,
        project: project_path,
        board_id,
        board_path,
    }
}

async fn add_column(client: &Client, board_path: &str, name: &str) -> String {
    let url = format!("{board_path}/columns");
    let body = json!({"name": name});
    let created = json_response(client.request("POST", &url, body).await, 201).await;
    created["id"].as_str().expect("column id").to_owned()
}

async fn create_task(
    client: &Client,
    fixture: &BoardFixture,
    column_id: &str,
    mut payload: Value,
) -> Value {
    payload["board_id"] = json!(fixture.board_id);
    payload["column_id"] = json!(column_id);
    let url = format!("{}/tasks", fixture.project);
    json_response(client.request("POST", &url, payload).await, 201).await
}

fn task_path(fixture: &BoardFixture, task: &Value) -> String {
    let id = task["id"].as_str().expect("task id");
    format!("{}/tasks/{id}", fixture.project)
}

async fn patch_ok(client: &Client, path: &str, payload: Value) {
    assert_eq!(client.request("PATCH", path, payload).await.status(), 204);
}

async fn column_titles(client: &Client, fixture: &BoardFixture, column_id: &str) -> Vec<String> {
    client
        .read(&format!("{}/tasks", fixture.board_path))
        .await
        .as_array()
        .expect("board tasks")
        .iter()
        .filter(|row| row["column_id"] == column_id)
        .map(|row| row["title"].as_str().expect("title").to_owned())
        .collect()
}

async fn create_label(client: &Client, project_path: &str, name: &str, color: &str) -> Value {
    let url = format!("{project_path}/labels");
    let body = json!({"name": name, "color": color});
    json_response(client.request("POST", &url, body).await, 201).await
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn manual_task_ordering_within_and_across_columns() {
    let owner = Client::signed_in().await;
    let fixture = setup_board(&owner, "ORD").await;
    let col_a = add_column(&owner, &fixture.board_path, "Todo").await;
    let col_b = add_column(&owner, &fixture.board_path, "Doing").await;
    let task_a = create_task(&owner, &fixture, &col_a, json!({"title": "A"})).await;
    let task_b = create_task(&owner, &fixture, &col_a, json!({"title": "B"})).await;
    let task_c = create_task(&owner, &fixture, &col_a, json!({"title": "C"})).await;
    assert_eq!(
        (
            &task_a["position"],
            &task_b["position"],
            &task_c["position"]
        ),
        (&json!(0), &json!(1), &json!(2))
    );
    let path_c = task_path(&fixture, &task_c);
    patch_ok(&owner, &path_c, json!({"position": 0})).await;
    let titles = column_titles(&owner, &fixture, &col_a).await;
    assert_eq!(titles, vec!["C", "A", "B"]);
    assert_move_across(&owner, &fixture, (&task_a, &task_b), &col_b).await;
}

async fn assert_move_across(
    owner: &Client,
    fixture: &BoardFixture,
    tasks: (&Value, &Value),
    col_b: &str,
) {
    let payload = json!({"column_id": col_b, "position": 0});
    patch_ok(owner, &task_path(fixture, tasks.0), payload.clone()).await;
    patch_ok(owner, &task_path(fixture, tasks.1), payload).await;
    assert_eq!(column_titles(owner, fixture, col_b).await, vec!["B", "A"]);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn task_priorities_labels_and_escape_safe_search() {
    let owner = Client::signed_in().await;
    let fixture = setup_board(&owner, "TAG").await;
    let col = add_column(&owner, &fixture.board_path, "Backlog").await;
    let bug_id = assert_label_crud(&owner, &fixture.project).await;
    let draft =
        json!({"title": "Fix 100%_edge\\case", "priority": "urgent", "label_ids": [bug_id]});
    let special = create_task(&owner, &fixture, &col, draft).await;
    let _plain = create_task(
        &owner,
        &fixture,
        &col,
        json!({"title": "Fix 1000XedgeXcase"}),
    )
    .await;
    assert_eq!(special["priority"], "urgent");
    assert_eq!(special["label_ids"], json!([bug_id]));
    assert_foreign_label_rejected(&owner, &fixture, &special).await;
    assert_escape_search_and_label_delete(&owner, &fixture, &special, &bug_id).await;
}

async fn assert_label_crud(owner: &Client, project_path: &str) -> String {
    let bug = create_label(owner, project_path, "Bug", "red").await;
    let bug_id = bug["id"].as_str().expect("bug id").to_owned();
    let url = format!("{project_path}/labels");
    let dup = owner
        .request("POST", &url, json!({"name": "bug", "color": "blue"}))
        .await;
    assert_eq!(dup.status(), 409);
    let patch_url = format!("{url}/{bug_id}");
    let body = json!({"name": "Critical Bug", "color": "orange"});
    let updated = json_response(owner.request("PATCH", &patch_url, body).await, 200).await;
    assert_eq!(updated["name"], "Critical Bug");
    assert_eq!(updated["color"], "orange");
    bug_id
}

async fn assert_foreign_label_rejected(owner: &Client, fixture: &BoardFixture, special: &Value) {
    let other_project = project(owner, &fixture.space, "OTH").await;
    let foreign = create_label(owner, &other_project, "Foreign", "gray").await;
    let path = task_path(fixture, special);
    let body = json!({"label_ids": [foreign["id"]]});
    assert_eq!(owner.request("PATCH", &path, body).await.status(), 404);
}

async fn assert_escape_search_and_label_delete(
    owner: &Client,
    fixture: &BoardFixture,
    special: &Value,
    bug_id: &str,
) {
    let query_url = format!("{}/task-search?q=100%25_edge%5Ccase", fixture.space);
    let hits = owner.read(&query_url).await;
    assert_eq!(hits.as_array().expect("hits").len(), 1);
    assert_eq!(hits[0]["id"], special["id"]);
    let label_url = format!("{}/labels/{bug_id}", fixture.project);
    assert_eq!(owner.delete(&label_url).await, 204);
    assert_eq!(
        owner.read(&task_path(fixture, special)).await["label_ids"],
        json!([])
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn registration_status_and_invite_management_permissions() {
    let owner = Client::signed_in().await;
    let space_path = owner.create().await;
    let space_id = space_path
        .strip_prefix("/api/spaces/")
        .expect("space path prefix");
    let member = Client::signed_in().await;
    let status = owner.read("/api/auth/registration").await;
    assert_eq!(status["mode"], "open");
    assert_eq!(status["bootstrap"], false);
    assert_eq!(member.get("/api/auth/invites").await.status(), 403);
    assert_unscoped_invite_forbidden(&owner).await;
    assert_invite_lifecycle(&owner, space_id).await;
}

async fn assert_unscoped_invite_forbidden(owner: &Client) {
    let unscoped = json!({"label": "Unscoped", "max_uses": 1, "expires_in_hours": 24});
    let status = owner
        .request("POST", "/api/auth/invites", unscoped)
        .await
        .status();
    assert_eq!(status, 403);
}

async fn assert_invite_lifecycle(owner: &Client, space_id: &str) {
    let payload = json!({
        "label": "New Teammate", "max_uses": 1, "expires_in_hours": 24,
        "space_id": space_id, "space_role": "member"
    });
    let response = owner.request("POST", "/api/auth/invites", payload).await;
    let issued = json_response(response, 201).await;
    assert!(issued["code"].as_str().expect("code").starts_with("inv_"));
    let invite_id = issued["id"].as_str().expect("invite id");
    let listed = owner.read("/api/auth/invites").await;
    let rows = listed.as_array().expect("invites");
    assert!(rows.iter().any(|row| row["id"] == invite_id));
    let url = format!("/api/auth/invites/{invite_id}");
    assert_eq!(owner.delete(&url).await, 204);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn sse_events_deliver_task_updates_only_to_members() {
    let app = unidone::api(&database_url()).await.expect("api");
    let owner = Client::signed_in().await;
    let outsider = Client::signed_in().await;
    let fixture = setup_board(&owner, "SSE").await;
    let col = add_column(&owner, &fixture.board_path, "Open").await;
    let mut owner_chunks = open_sse_stream(&app, &owner).await;
    let mut outsider_chunks = open_sse_stream(&app, &outsider).await;
    let body = json!({"title": "Live update", "board_id": fixture.board_id, "column_id": col});
    let req = owner.authorized_json("POST", &format!("{}/tasks", fixture.project), &body);
    assert_eq!(app.oneshot(req).await.expect("create task").status(), 201);
    let text = read_sse_text(&mut owner_chunks).await;
    assert!(text.contains("event: change") && text.contains("\"scope\":\"task\""));
    assert!(
        timeout(Duration::from_millis(250), outsider_chunks.next())
            .await
            .is_err()
    );
}

async fn read_sse_text(stream: &mut BodyDataStream) -> String {
    let chunk = timeout(Duration::from_secs(3), stream.next())
        .await
        .expect("owner receives SSE")
        .expect("stream open")
        .expect("valid bytes");
    String::from_utf8(chunk.to_vec()).expect("utf8")
}

async fn open_sse_stream(app: &Router, client: &Client) -> BodyDataStream {
    let response = app
        .clone()
        .oneshot(client.authorized_get("/api/events"))
        .await
        .expect("sse response");
    assert_eq!(response.status(), 200);
    response.into_body().into_data_stream()
}

struct SseContext {
    app: Router,
    owner: Client,
    member: Client,
    fixture: BoardFixture,
    col: String,
}

impl SseContext {
    async fn create_task(&self) {
        let body = json!({"title": "Live check", "board_id": self.fixture.board_id, "column_id": self.col});
        let req =
            self.owner
                .authorized_json("POST", &format!("{}/tasks", self.fixture.project), &body);
        let status = self.app.clone().oneshot(req).await.expect("task").status();
        assert_eq!(status, 201);
    }

    async fn add_member(&self, path: &str) {
        let req = self.owner.authorized_json(
            "POST",
            &format!("{path}/members"),
            &json!({"login": self.member.login(), "role": "member"}),
        );
        let status = self.app.clone().oneshot(req).await.expect("add").status();
        assert_eq!(status, 201);
    }

    async fn revoke_member(&self, path: &str) {
        let req = self.owner.authorized_delete(&self.member.member_path(path));
        let status = self
            .app
            .clone()
            .oneshot(req)
            .await
            .expect("revoke")
            .status();
        assert_eq!(status, 204);
    }
}

async fn assert_no_scoped_sse_event(stream: &mut BodyDataStream) {
    while let Ok(Some(Ok(chunk))) = timeout(Duration::from_millis(250), stream.next()).await {
        let text = String::from_utf8(chunk.to_vec()).expect("utf8");
        assert!(
            !text.contains("\"scope\":\"space\"")
                && !text.contains("\"scope\":\"project\"")
                && !text.contains("\"scope\":\"task\""),
            "unexpected scoped SSE event leaked: {text}"
        );
    }
}

async fn read_sse_matching(stream: &mut BodyDataStream, needle: &str) {
    for _ in 0..8 {
        if read_sse_text(stream).await.contains(needle) {
            return;
        }
    }
    panic!("did not receive SSE chunk containing {needle}");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn sse_membership_changes_apply_immediately_without_leaks() {
    let owner = Client::signed_in().await;
    let fixture = setup_board(&owner, "MEM").await;
    let col = add_column(&owner, &fixture.board_path, "Open").await;
    let ctx = SseContext {
        app: unidone::api(&database_url()).await.expect("api"),
        owner,
        member: Client::signed_in().await,
        fixture,
        col,
    };
    let mut member_stream = open_sse_stream(&ctx.app, &ctx.member).await;
    ctx.create_task().await;
    assert_no_scoped_sse_event(&mut member_stream).await;
    verify_project_grant_and_revoke(&ctx, &mut member_stream).await;
    verify_space_revoke(&ctx, &mut member_stream).await;
}

async fn verify_project_grant_and_revoke(ctx: &SseContext, stream: &mut BodyDataStream) {
    ctx.add_member(&ctx.fixture.space).await;
    read_sse_matching(stream, "\"scope\":\"space\"").await;
    ctx.add_member(&ctx.fixture.project).await;
    read_sse_matching(stream, "\"scope\":\"project\"").await;
    ctx.create_task().await;
    read_sse_matching(stream, "\"scope\":\"task\"").await;
    ctx.revoke_member(&ctx.fixture.project).await;
    ctx.create_task().await;
    assert_no_scoped_sse_event(stream).await;
}

async fn verify_space_revoke(ctx: &SseContext, stream: &mut BodyDataStream) {
    ctx.add_member(&ctx.fixture.project).await;
    read_sse_matching(stream, "\"scope\":\"project\"").await;
    ctx.revoke_member(&ctx.fixture.space).await;
    ctx.create_task().await;
    assert_no_scoped_sse_event(stream).await;
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn service_accounts_issue_tokens_block_password_login_and_revoke() {
    let owner = Client::signed_in().await;
    let fixture = setup_board(&owner, "BOT").await;
    let bot_login = format!("agent-{}", Uuid::new_v4().simple());
    assert_bot_login_check_guards(&owner, &bot_login).await;
    let payload = json!({"name": "Codex Agent", "login": bot_login, "token_name": "MCP"});
    let created = json_response(owner.request("POST", "/api/auth/bots", payload).await, 201).await;
    let after = owner
        .read(&format!("/api/auth/bots/check-login?login={bot_login}"))
        .await;
    assert_eq!(after["status"], "taken");
    let bot_id = created["id"].as_str().expect("bot id");
    let token = created["token"]["token"].as_str().expect("bot token");
    assert!(token.starts_with("ud_"));
    assert_bot_password_login_blocked(&bot_login).await;
    assert_bot_member_flag(&owner, &fixture, &bot_login).await;
    assert_bot_rotation_and_revocation(&owner, bot_id, token).await;
}

async fn assert_bot_login_check_guards(owner: &Client, bot_login: &str) {
    let path = format!("/api/auth/bots/check-login?login={bot_login}");
    assert_eq!(Client::anonymous().await.get(&path).await.status(), 401);
    assert_eq!(Client::signed_in().await.get(&path).await.status(), 403);
    let before = owner.read(&path).await;
    assert_eq!(before["status"], "available");
    let bad = owner.read("/api/auth/bots/check-login?login=bad!").await;
    assert_eq!(bad["status"], "invalid");
}

async fn assert_bot_password_login_blocked(bot_login: &str) {
    let anon = Client::anonymous().await;
    let res = anon
        .request(
            "POST",
            "/api/auth/login",
            json!({"login": bot_login, "password": "!bot-no-password-login"}),
        )
        .await;
    assert_eq!(res.status(), 401);
}

async fn assert_bot_member_flag(owner: &Client, fixture: &BoardFixture, bot_login: &str) {
    let space_members = format!("{}/members", fixture.space);
    let add = owner
        .request(
            "POST",
            &space_members,
            json!({"login": bot_login, "role": "member"}),
        )
        .await;
    assert_eq!(add.status(), 201);
    let members = owner.read(&space_members).await;
    let bot = members
        .as_array()
        .expect("members")
        .iter()
        .find(|row| row["login"] == bot_login)
        .expect("bot in space");
    assert_eq!(bot["is_bot"], true);
}

async fn assert_bot_rotation_and_revocation(owner: &Client, bot_id: &str, token: &str) {
    let rotate_url = format!("/api/auth/bots/{bot_id}/tokens");
    let res = owner
        .request(
            "POST",
            &rotate_url,
            json!({"name": "Worker", "revoke_existing": true}),
        )
        .await;
    let rotated = json_response(res, 201).await;
    let second = rotated["token"].as_str().expect("second token");
    assert!(second.starts_with("ud_"));
    assert_mcp_bearer_rejected(token).await;
    assert_eq!(owner.delete(&format!("/api/auth/bots/{bot_id}")).await, 204);
    assert_mcp_bearer_rejected(second).await;
}

async fn assert_mcp_bearer_rejected(token: &str) {
    let app = unidone::api(&database_url()).await.expect("api");
    let body = Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
    let req = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(body)
        .expect("mcp request");
    assert_eq!(app.oneshot(req).await.expect("mcp response").status(), 401);
}
