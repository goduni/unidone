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
    assert_eq!(providers[0]["setup_mode"], "link");
    assert_eq!(providers[1]["kind"], "webhook");
    assert_eq!(providers[1]["setup_mode"], "direct");
    assert_eq!(providers[1]["configured"], true);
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

const BAD_WEBHOOK_URLS: [&str; 6] = [
    "http://hooks.example.com/unidone",
    "https://127.0.0.1/hook",
    "https://169.254.169.254/latest/meta-data",
    "https://10.0.0.1/hook",
    "https://[::1]/hook",
    "https://localhost/hook",
];

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn webhook_channels_crud_secret_rotation_ssrf_and_permissions() {
    let owner = Client::signed_in().await;
    let outsider = Client::signed_in().await;
    let space = owner.create().await;
    let space_id = extract_id(&space);
    let project_path = project(&owner, &space, "WHK").await;
    let project_id = extract_id(&project_path);

    assert_webhook_ssrf_rejected(&owner, space_id).await;
    assert_webhook_timeout_bounds(&owner, space_id).await;
    let (first_id, initial_secret) = create_two_webhooks(&owner, space_id, project_id).await;
    assert_webhook_secret_masked_in_list(&owner, space_id, project_id, &initial_secret).await;
    assert_webhook_permissions(&outsider, space_id, &first_id).await;
    assert_webhook_edit_and_rotate(&owner, &first_id, &initial_secret).await;
    let first_uuid = Uuid::parse_str(&first_id).expect("uuid");
    assert_channel_outbox(&owner, &project_path, first_uuid).await;
    assert_webhook_per_scope_cap(&owner, space_id).await;
    assert_eq!(
        owner.delete(&format!("/api/channels/{first_id}")).await,
        204
    );
}

fn webhook_timeout_body(space_id: Uuid, timeout_secs: u64) -> serde_json::Value {
    json!({
        "kind": "webhook", "label": "Timeout Hook",
        "url": "https://hooks.example.com/timeout",
        "timeout_secs": timeout_secs, "space_id": space_id,
    })
}

async fn assert_webhook_timeout_bounds(owner: &Client, space_id: Uuid) {
    for invalid in [0_u64, 16_u64, 30_u64] {
        let body = webhook_timeout_body(space_id, invalid);
        let status = owner.request("POST", "/api/channels", body).await.status();
        assert_eq!(status, 422, "expected 422 for timeout_secs={invalid}");
    }
    let valid = owner
        .request("POST", "/api/channels", webhook_timeout_body(space_id, 15))
        .await;
    let created = json_response(valid, 201).await;
    let created_id = created["id"].as_str().expect("created id");
    assert_eq!(created["metadata"]["timeout_secs"], 15);
    assert_eq!(
        owner.delete(&format!("/api/channels/{created_id}")).await,
        204
    );
}

async fn assert_webhook_per_scope_cap(owner: &Client, space_id: Uuid) {
    let mut created_ids = Vec::new();
    for idx in 0..10_usize {
        let label = format!("Cap Hook {idx}");
        let created = create_webhook(owner, &label, Some(space_id), None).await;
        created_ids.push(created["id"].as_str().expect("id").to_owned());
    }
    let overflow = json!({
        "kind": "webhook", "label": "Overflow Hook",
        "url": "https://hooks.example.com/overflow", "space_id": space_id,
    });
    let status = owner
        .request("POST", "/api/channels", overflow)
        .await
        .status();
    assert_eq!(status, 422, "11th webhook in same scope must be rejected");
    for id in created_ids {
        assert_eq!(owner.delete(&format!("/api/channels/{id}")).await, 204);
    }
}

async fn create_two_webhooks(owner: &Client, space_id: Uuid, project_id: Uuid) -> (String, String) {
    let first = create_webhook(owner, "Primary Hook", Some(space_id), Some(project_id)).await;
    let second = create_webhook(owner, "Secondary Hook", Some(space_id), Some(project_id)).await;
    let first_id = first["id"].as_str().expect("first id").to_owned();
    let secret = first["signing_secret"]
        .as_str()
        .expect("initial secret")
        .to_owned();
    assert!(secret.starts_with("whsec_"), "prefixed signing secret");
    assert_ne!(first_id, second["id"].as_str().expect("second id"));
    (first_id, secret)
}

async fn assert_webhook_ssrf_rejected(owner: &Client, space_id: Uuid) {
    for bad_url in BAD_WEBHOOK_URLS {
        let body = json!({
            "kind": "webhook", "label": "Bad Hook", "url": bad_url, "space_id": space_id,
        });
        let status = owner.request("POST", "/api/channels", body).await.status();
        assert_eq!(status, 422, "expected 422 for {bad_url}");
    }
    let link_body = json!({"kind": "webhook", "target_kind": "group", "space_id": space_id});
    let status = owner
        .request("POST", "/api/channels/link", link_body)
        .await
        .status();
    assert_eq!(status, 422);
}

async fn create_webhook(
    owner: &Client,
    label: &str,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
) -> serde_json::Value {
    let body = json!({
        "kind": "webhook",
        "label": label,
        "url": "https://hooks.unidone.invalid/unidone",
        "events": ["tasks", "comments"],
        "space_id": space_id,
        "project_id": project_id,
    });
    json_response(owner.request("POST", "/api/channels", body).await, 201).await
}

async fn assert_webhook_secret_masked_in_list(
    owner: &Client,
    space_id: Uuid,
    project_id: Uuid,
    raw_secret: &str,
) {
    let url = format!("/api/channels?space_id={space_id}&project_id={project_id}");
    let listed = owner.read(&url).await;
    assert!(
        !listed.to_string().contains(raw_secret),
        "raw secret must not appear in GET"
    );
    assert_eq!(listed.as_array().expect("channels").len(), 2);
    assert_eq!(listed[0]["metadata"]["provider"], "webhook");
    let hint = listed[0]["metadata"]["secret_hint"].as_str().expect("hint");
    assert!(hint.starts_with("whsec_…"), "masked secret hint");
}

async fn assert_webhook_permissions(outsider: &Client, space_id: Uuid, channel_id: &str) {
    let body = json!({
        "kind": "webhook", "label": "Unauthorized",
        "url": "https://hooks.example.com/unidone", "space_id": space_id,
    });
    let post_status = outsider
        .request("POST", "/api/channels", body)
        .await
        .status();
    assert_eq!(post_status, 403);
    let path = format!("/api/channels/{channel_id}");
    let patch_status = outsider
        .request("PATCH", &path, json!({"label": "Hijack"}))
        .await
        .status();
    assert_eq!(patch_status, 403);
    assert_eq!(outsider.delete(&path).await, 403);
}

async fn assert_webhook_edit_and_rotate(owner: &Client, channel_id: &str, initial_secret: &str) {
    let patch = json!({
        "label": "Updated Hook",
        "url": "https://hooks.unidone.invalid/v2",
        "rotate_secret": true,
    });
    let resp = owner
        .request("PATCH", &format!("/api/channels/{channel_id}"), patch)
        .await;
    let updated = json_response(resp, 200).await;
    assert_eq!(updated["label"], "Updated Hook");
    assert_eq!(
        updated["metadata"]["url"],
        "https://hooks.unidone.invalid/v2"
    );
    let rotated = updated["signing_secret"].as_str().expect("rotated secret");
    assert!(rotated.starts_with("whsec_"), "rotated secret prefix");
    assert_ne!(rotated, initial_secret);
}
