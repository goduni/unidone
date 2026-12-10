use super::{
    client::{Client, database_url, json_response},
    project_api::project,
};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

fn extract_id(path: &str) -> Uuid {
    path.rsplit('/')
        .next()
        .and_then(|part| Uuid::parse_str(part).ok())
        .expect("uuid suffix in path")
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn space_member_candidates_and_batch_add_with_starter_projects() {
    let owner = Client::signed_in().await;
    let space = owner.create().await;
    let project_path = project(&owner, &space, "CORE").await;
    let project_id = extract_id(&project_path);
    let alice = Client::signed_in().await;
    let bob = Client::signed_in().await;
    assert_candidate_lookup(&owner, &space, &alice).await;
    assert_batch_add(&owner, (&space, &project_path, project_id), (&alice, &bob)).await;
    assert_candidates_cleared(&owner, &space, &alice).await;
}

async fn assert_candidate_lookup(owner: &Client, space: &str, alice: &Client) {
    let url = format!("{space}/member-candidates?q={}", alice.login());
    let found = owner.read(&url).await;
    let has_alice = found
        .as_array()
        .expect("candidates array")
        .iter()
        .filter_map(|row| row["login"].as_str())
        .any(|login| login == alice.login());
    assert!(has_alice, "alice appears as candidate");
    assert_eq!(alice.get(&url).await.status(), 404);
}

async fn assert_batch_add(owner: &Client, scope: (&str, &str, Uuid), users: (&Client, &Client)) {
    let (space, project_path, project_id) = scope;
    let (alice, bob) = users;
    let batch_url = format!("{space}/members/batch");
    let body = json!({
        "logins": [alice.login(), bob.login()],
        "role": "member",
        "projects": [{"project_id": project_id, "role": "member"}],
    });
    let created = json_response(owner.request("POST", &batch_url, body).await, 201).await;
    assert_eq!(created["added"].as_array().expect("added").len(), 2);
    assert_eq!(alice.get(project_path).await.status(), 200);
    assert_eq!(bob.get(project_path).await.status(), 200);
}

async fn assert_candidates_cleared(owner: &Client, space: &str, alice: &Client) {
    let after = owner
        .read(&format!("{space}/member-candidates?q={}", alice.login()))
        .await;
    assert!(
        after.as_array().expect("empty candidates").is_empty(),
        "already-added member is excluded from candidates"
    );
    assert_eq!(
        alice
            .get(&format!("{space}/member-candidates"))
            .await
            .status(),
        403
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn space_and_project_bound_invites_for_registration_and_existing_users() {
    let owner = Client::signed_in().await;
    let space = owner.create().await;
    let space_id = extract_id(&space);
    let project_path = project(&owner, &space, "APP").await;
    let project_id = extract_id(&project_path);
    let code = issue_bound_invite(&owner, space_id, project_id).await;
    assert_invite_preview_and_listing(&owner, space_id, &code).await;
    assert_register_with_bound_invite(&code, &space, &project_path).await;
    assert_accept_for_existing_user(&code, space_id, &project_path).await;
}

async fn issue_bound_invite(owner: &Client, space_id: Uuid, project_id: Uuid) -> String {
    let body = json!({
        "label": "Onboarding link",
        "max_uses": 3,
        "expires_in_hours": 24,
        "space_id": space_id,
        "space_role": "member",
        "projects": [{"project_id": project_id, "role": "member"}],
    });
    let issued = json_response(owner.request("POST", "/api/auth/invites", body).await, 201).await;
    assert_eq!(issued["space_id"], json!(space_id));
    assert_eq!(issued["projects"][0]["project_key"], "APP");
    issued["code"].as_str().expect("invite code").to_owned()
}

async fn assert_invite_preview_and_listing(owner: &Client, space_id: Uuid, code: &str) {
    let anon = Client::anonymous().await;
    let preview = json_response(
        anon.request("POST", "/api/auth/invites/preview", json!({"code": code}))
            .await,
        200,
    )
    .await;
    assert_eq!(preview["space"]["id"], json!(space_id));
    assert_eq!(preview["space"]["projects"][0]["project_key"], "APP");
    let listed = owner
        .read(&format!("/api/auth/invites?space_id={space_id}"))
        .await;
    assert_eq!(listed.as_array().expect("space invites").len(), 1);
}

async fn assert_register_with_bound_invite(code: &str, space: &str, project_path: &str) {
    let guest = Client::anonymous().await;
    let login = format!("inv-{}", Uuid::new_v4());
    let reg = json!({
        "name": "Invited Teammate",
        "login": login,
        "password": "password",
        "invite_code": code,
    });
    let created = guest.request("POST", "/api/auth/register", reg).await;
    assert_eq!(created.status(), 201);
    let signed = sign_in_existing(&login, "password").await;
    assert_eq!(signed.get(space).await.status(), 200);
    assert_eq!(signed.get(project_path).await.status(), 200);
}

async fn sign_in_existing(login: &str, password: &str) -> Client {
    let anon = Client::anonymous().await;
    let resp = anon
        .request(
            "POST",
            "/api/auth/login",
            json!({"login": login, "password": password}),
        )
        .await;
    assert_eq!(resp.status(), 200);
    Client::from_login_response(anon, &resp)
}

async fn assert_accept_for_existing_user(code: &str, space_id: Uuid, project_path: &str) {
    let existing = Client::signed_in().await;
    let first = post_accept(&existing, code).await;
    assert_eq!(first["space_id"], json!(space_id));
    assert_eq!(first["projects_added"], 1);
    assert_eq!(first["already_member"], false);
    assert_eq!(existing.get(project_path).await.status(), 200);
    let repeat = post_accept(&existing, code).await;
    assert_eq!(repeat["already_member"], true);
}

async fn post_accept(client: &Client, code: &str) -> serde_json::Value {
    let body = json!({"code": code});
    let resp = client
        .request("POST", "/api/auth/invites/accept", body)
        .await;
    json_response(resp, 200).await
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn notification_channels_crud_permissions_and_outbox_enqueue() {
    let owner = Client::signed_in().await;
    let space = owner.create().await;
    let space_id = extract_id(&space);
    let project_path = project(&owner, &space, "CHN").await;
    let project_id = extract_id(&project_path);
    assert_channel_access(&owner, space_id).await;
    let channel_id = insert_test_channel(owner.id(), space_id, project_id).await;
    assert_channel_update(&owner, channel_id).await;
    assert_channel_outbox(&owner, &project_path, channel_id).await;
    assert_eq!(
        owner.delete(&format!("/api/channels/{channel_id}")).await,
        204
    );
}

async fn assert_channel_access(owner: &Client, space_id: Uuid) {
    let outsider = Client::signed_in().await;
    let providers = owner.read("/api/channels/providers").await;
    assert_eq!(providers[0]["kind"], "telegram");
    let url = format!("/api/channels?space_id={space_id}");
    assert_eq!(outsider.get(&url).await.status(), 403);
}

const INSERT_CHANNEL_SQL: &str = "INSERT INTO notification_channels
     (kind, owner_user_id, space_id, project_id, label, enabled, config, external_key)
     VALUES ('telegram', $1, $2, $3, 'Core Dev · тема #7', true, $4, '-1001234567890:7')
     RETURNING id";

async fn insert_test_channel(owner_id: Uuid, space_id: Uuid, project_id: Uuid) -> Uuid {
    let pool = PgPool::connect(&database_url()).await.expect("db");
    let config = json!({
        "provider": "telegram",
        "chat_id": -1_001_234_567_890_i64,
        "chat_type": "supergroup",
        "chat_title": "Core Dev",
        "chat_username": null,
        "message_thread_id": 7
    });
    sqlx::query_scalar(INSERT_CHANNEL_SQL)
        .bind(owner_id)
        .bind(space_id)
        .bind(project_id)
        .bind(config)
        .fetch_one(&pool)
        .await
        .expect("insert channel")
}

async fn assert_channel_update(owner: &Client, channel_id: Uuid) {
    let patch_body = json!({"label": "Dev Alerts", "events": ["tasks", "comments"]});
    let updated = json_response(
        owner
            .request("PATCH", &format!("/api/channels/{channel_id}"), patch_body)
            .await,
        200,
    )
    .await;
    assert_eq!(updated["label"], "Dev Alerts");
    assert_eq!(updated["events"], json!(["tasks", "comments"]));
}

async fn assert_channel_outbox(owner: &Client, project_path: &str, channel_id: Uuid) {
    create_sample_task(owner, project_path).await;
    let pool = PgPool::connect(&database_url()).await.expect("db");
    let queued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM channel_deliveries WHERE channel_id = $1")
            .bind(channel_id)
            .fetch_one(&pool)
            .await
            .expect("count deliveries");
    assert!(queued >= 1, "task creation enqueues team channel delivery");
}

async fn create_sample_task(owner: &Client, project_path: &str) {
    let board = &owner.read(&format!("{project_path}/boards")).await[0];
    let board_id = board["id"].as_str().expect("board id");
    let col_url = format!("{project_path}/boards/{board_id}/columns");
    let col = json_response(
        owner
            .request("POST", &col_url, json!({"name": "Todo"}))
            .await,
        201,
    )
    .await;
    let col_id = col["id"].as_str().expect("col id");
    let payload = json!({"title": "Ship channels", "board_id": board_id, "column_id": col_id});
    let created = owner
        .request("POST", &format!("{project_path}/tasks"), payload)
        .await;
    assert_eq!(created.status(), 201);
}
