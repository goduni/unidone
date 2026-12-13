use super::client::{Client, database_url, json_response};
use axum::{
    Router,
    body::Body,
    http::{Request, header},
    response::Response,
};
use png::{ColorType, Encoder};
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool, raw_sql};
use std::fs;
use tower::ServiceExt as _;
use uuid::Uuid;

fn tiny_png() -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = Encoder::new(&mut png, 1, 1);
    encoder.set_color(ColorType::Rgb);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(&[42, 84, 126]).expect("one pixel");
    writer.finish().expect("finish PNG");
    png
}

async fn promote_admin(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("UPDATE users SET is_admin = true WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await
        .expect("promote admin");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn admin_user_lifecycle_invariants_and_password_reset() {
    let pool = PgPool::connect(&database_url()).await.expect("test DB");
    let admin = Client::signed_in().await;
    let member = Client::signed_in().await;
    promote_admin(&pool, admin.id()).await;
    assert_admin_access_and_query_problem(&member, &admin).await;
    assert_self_and_bot_guards(&admin).await;
    let promoted = patch_user(&admin, member.id(), json!({"is_admin": true}), 200).await;
    assert_eq!(promoted["is_admin"], true);
    let token = verify_reset_survives_session_revoke(&admin, &member).await;
    verify_reset_completion_and_single_use(&member, &token).await;
    verify_revoke_tokens_and_deactivation(&admin, &member).await;
}

async fn assert_admin_access_and_query_problem(outsider: &Client, admin: &Client) {
    let anon_status = Client::anonymous()
        .await
        .get("/api/admin/overview")
        .await
        .status();
    assert_eq!(anon_status, 401);
    assert_eq!(outsider.get("/api/admin/overview").await.status(), 403);
    assert_eq!(outsider.get("/api/admin/users").await.status(), 403);
    let bad = admin.get("/api/admin/users?filter=bogus").await;
    assert_eq!(json_response(bad, 400).await["code"], "invalid_query");
}

async fn patch_user(admin: &Client, target: Uuid, body: Value, expected: u16) -> Value {
    let path = format!("/api/admin/users/{target}");
    json_response(admin.request("PATCH", &path, body).await, expected).await
}

async fn assert_self_and_bot_guards(admin: &Client) {
    let self_off = patch_user(admin, admin.id(), json!({"is_active": false}), 409).await;
    assert_eq!(self_off["code"], "cannot_deactivate_self");
    let self_demote = patch_user(admin, admin.id(), json!({"is_admin": false}), 409).await;
    assert_eq!(self_demote["code"], "cannot_demote_self");
    let bot_login = format!("bot-{}", Uuid::new_v4().simple());
    let created = admin
        .request(
            "POST",
            "/api/auth/bots",
            json!({"name": "Bot", "login": bot_login}),
        )
        .await;
    let bot = json_response(created, 201).await;
    let bot_id: Uuid = serde_json::from_value(bot["id"].clone()).expect("bot id");
    let denied = patch_user(admin, bot_id, json!({"is_admin": true}), 422).await;
    assert_eq!(denied["code"], "bot_cannot_be_admin");
}

async fn verify_reset_survives_session_revoke(admin: &Client, member: &Client) -> String {
    let reset_path = format!("/api/admin/users/{}/password-reset", member.id());
    let issued = json_response(admin.request("POST", &reset_path, json!(null)).await, 200).await;
    let token = issued["token"].as_str().expect("reset token").to_owned();
    revoke_and_verify_session_closed(admin, member).await;
    let preview = preview_reset(&token).await;
    assert_eq!(json_response(preview, 200).await["login"], member.login());
    token
}

async fn revoke_and_verify_session_closed(admin: &Client, member: &Client) {
    let revoke_path = format!("/api/admin/users/{}/revoke-sessions", member.id());
    let revoked = json_response(admin.request("POST", &revoke_path, json!(null)).await, 200).await;
    assert!(
        revoked["revoked_sessions"].as_u64().expect("revoked") >= 1,
        "active session must be revoked"
    );
    assert_eq!(member.get("/api/auth/session").await.status(), 401);
}

async fn preview_reset(token: &str) -> Response {
    Client::anonymous()
        .await
        .request(
            "POST",
            "/api/auth/password-reset/preview",
            json!({"token": token}),
        )
        .await
}

async fn verify_reset_completion_and_single_use(member: &Client, token: &str) {
    let anon = Client::anonymous().await;
    let body = json!({"token": token, "new_password": "new-secure-password"});
    let complete = anon
        .request("POST", "/api/auth/password-reset/complete", body)
        .await;
    assert_eq!(complete.status(), 204);
    let reuse = preview_reset(token).await;
    assert_eq!(
        json_response(reuse, 422).await["code"],
        "invalid_reset_token"
    );
    assert_password_rotated(&anon, member.login()).await;
}

async fn assert_password_rotated(anon: &Client, login: &str) {
    let old_creds = json!({"login": login, "password": "password"});
    assert_eq!(
        anon.request("POST", "/api/auth/login", old_creds)
            .await
            .status(),
        401
    );
    let new_creds = json!({"login": login, "password": "new-secure-password"});
    assert_eq!(
        anon.request("POST", "/api/auth/login", new_creds)
            .await
            .status(),
        200
    );
}

async fn verify_revoke_tokens_and_deactivation(admin: &Client, member: &Client) {
    let fresh = sign_in_with_new_password(member.login()).await;
    assert_revoke_tokens_keeps_session(admin, &fresh, member.id()).await;
    let deactivated = patch_user(admin, member.id(), json!({"is_active": false}), 200).await;
    assert_eq!(deactivated["is_active"], false);
    assert_eq!(deactivated["is_admin"], false);
    assert_eq!(fresh.get("/api/auth/session").await.status(), 401);
    assert_reset_denied_and_reactivate(admin, member.id()).await;
}

async fn assert_revoke_tokens_keeps_session(admin: &Client, fresh: &Client, target: Uuid) {
    let tok_res = fresh
        .request("POST", "/api/auth/tokens", json!({"name": "CLI"}))
        .await;
    assert_eq!(tok_res.status(), 201);
    let revoke_path = format!("/api/admin/users/{target}/revoke-tokens");
    let revoked = json_response(admin.request("POST", &revoke_path, json!(null)).await, 200).await;
    assert_eq!(revoked["revoked_api_tokens"], 1);
    assert_eq!(fresh.get("/api/auth/session").await.status(), 200);
}

async fn sign_in_with_new_password(login: &str) -> Client {
    let anon = Client::anonymous().await;
    let creds = json!({"login": login, "password": "new-secure-password"});
    let response = anon.request("POST", "/api/auth/login", creds).await;
    assert_eq!(response.status(), 200);
    Client::from_login_response(anon, &response)
}

async fn assert_reset_denied_and_reactivate(admin: &Client, target: Uuid) {
    let reset_path = format!("/api/admin/users/{target}/password-reset");
    let reset = admin.request("POST", &reset_path, json!(null)).await;
    assert_eq!(json_response(reset, 409).await["code"], "reset_unavailable");
    let reactivated = patch_user(admin, target, json!({"is_active": true}), 200).await;
    assert_eq!(reactivated["is_active"], true);
    assert_eq!(reactivated["is_admin"], false);
}

struct IsolatedSession<'router> {
    api: &'router Router,
    cookie: String,
}

impl IsolatedSession<'_> {
    async fn send(&self, method: &str, path: &str, payload: Value) -> Response {
        let body = if payload.is_null() {
            Body::empty()
        } else {
            Body::from(payload.to_string())
        };
        self.send_raw(method, path, ("application/json", body))
            .await
    }

    async fn send_raw(&self, method: &str, path: &str, payload: (&str, Body)) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, payload.0)
            .body(payload.1)
            .expect("request");
        self.api.clone().oneshot(request).await.expect("router")
    }

    async fn put_png(&self, path: &str, expected: u16) -> Response {
        let response = self
            .send_raw("PUT", path, ("image/png", Body::from(tiny_png())))
            .await;
        assert_eq!(response.status(), expected);
        response
    }
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database and S3"]
async fn admin_overview_exact_s3_accounting_and_live_registration_mode() {
    let (base_pool, db_name, isolated_url) = create_isolated_database().await;
    let isolated_pool = PgPool::connect(&isolated_url).await.expect("isolated pool");
    let api = unidone::api(&isolated_url).await.expect("isolated API");
    let admin = register_and_login(&api, "rootadmin", Value::Bool(true)).await;
    let (outsider_id, outsider) = register_and_login_with_id(&api, "outsider").await;
    let task_path = assert_avatars_and_exact_s3_queues(&isolated_pool, &admin, &outsider).await;
    assert_quotas_and_live_upload_limit(&admin, &outsider, outsider_id, &task_path).await;
    assert_isolated_counts_consistent(&admin).await;
    assert_closed_override(&api, &admin).await;
    assert_manual_user_creation_and_banner(&admin, &outsider).await;
    assert_invite_and_reset_override(&api, &admin).await;
    assert_cleanup_trigger_and_audit(&isolated_pool, &admin).await;
    drop(api);
    isolated_pool.close().await;
    drop_isolated_database(&base_pool, &db_name).await;
}

async fn create_isolated_database() -> (PgPool, String, String) {
    let base_url = database_url();
    let base_pool = PgPool::connect(&base_url).await.expect("base DB");
    let db_name = format!("unidone_admin_{}", Uuid::new_v4().simple());
    let create_sql = format!("CREATE DATABASE \"{db_name}\"");
    let _ = raw_sql(AssertSqlSafe(create_sql))
        .execute(&base_pool)
        .await
        .expect("create isolated DB");
    let isolated_url = replace_database_name(&base_url, &db_name);
    run_all_migrations(&isolated_url).await;
    (base_pool, db_name, isolated_url)
}

fn replace_database_name(base_url: &str, db_name: &str) -> String {
    let (path_part, query_part) = base_url
        .split_once('?')
        .map_or((base_url, None), |(left, right)| (left, Some(right)));
    let (prefix, _rest) = path_part.rsplit_once('/').expect("database URL slash");
    query_part.map_or_else(
        || format!("{prefix}/{db_name}"),
        |query| format!("{prefix}/{db_name}?{query}"),
    )
}

async fn run_all_migrations(url: &str) {
    let pool = PgPool::connect(url).await.expect("isolated pool");
    let mut paths: Vec<_> = fs::read_dir("migrations")
        .expect("read migrations dir")
        .map(|dir_entry| dir_entry.expect("migration entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sql"))
        .collect();
    paths.sort();
    for path in paths {
        let sql = fs::read_to_string(&path).expect("read migration SQL");
        let _ = raw_sql(AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .expect("apply migration");
    }
    pool.close().await;
}

async fn drop_isolated_database(base_pool: &PgPool, db_name: &str) {
    let _ = sqlx::query(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = $1 AND pid <> pg_backend_pid()",
    )
    .bind(db_name)
    .execute(base_pool)
    .await;
    let drop_sql = format!("DROP DATABASE IF EXISTS \"{db_name}\"");
    let _ = raw_sql(AssertSqlSafe(drop_sql)).execute(base_pool).await;
}

async fn register_and_login<'router>(
    api: &'router Router,
    login: &str,
    expected_admin: Value,
) -> IsolatedSession<'router> {
    let anon = IsolatedSession {
        api,
        cookie: String::new(),
    };
    let body = json!({"name": login, "login": login, "password": "password"});
    let account = json_response(anon.send("POST", "/api/auth/register", body).await, 201).await;
    assert_eq!(account["is_admin"], expected_admin);
    let creds = json!({"login": login, "password": "password"});
    let logged = anon.send("POST", "/api/auth/login", creds).await;
    assert_eq!(logged.status(), 200);
    IsolatedSession {
        api,
        cookie: extract_cookie(&logged),
    }
}

fn extract_cookie(response: &Response) -> String {
    response
        .headers()
        .get(header::SET_COOKIE)
        .expect("session cookie")
        .to_str()
        .expect("ascii cookie")
        .split(';')
        .next()
        .expect("cookie pair")
        .to_owned()
}

async fn register_and_login_with_id<'router>(
    api: &'router Router,
    login: &str,
) -> (Uuid, IsolatedSession<'router>) {
    let anon = IsolatedSession {
        api,
        cookie: String::new(),
    };
    let body = json!({"name": login, "login": login, "password": "password"});
    let account = json_response(anon.send("POST", "/api/auth/register", body).await, 201).await;
    assert_eq!(account["is_admin"], false);
    let user_id: Uuid = serde_json::from_value(account["id"].clone()).expect("user id");
    let creds = json!({"login": login, "password": "password"});
    let logged = anon.send("POST", "/api/auth/login", creds).await;
    assert_eq!(logged.status(), 200);
    let session = IsolatedSession {
        api,
        cookie: extract_cookie(&logged),
    };
    (user_id, session)
}

async fn assert_avatars_and_exact_s3_queues(
    pool: &PgPool,
    admin: &IsolatedSession<'_>,
    outsider: &IsolatedSession<'_>,
) -> String {
    let (avatar_url, project_path) = create_three_avatars_via_http(outsider).await;
    let fetch = admin.send("GET", &avatar_url, json!(null)).await;
    assert_eq!(fetch.status(), 200);
    let task_path = create_task_via_http(outsider, &project_path).await;
    start_pending_upload_via_http(outsider, &task_path).await;
    seed_future_cleanup_rows(pool).await;
    assert_exact_s3_numbers(admin).await;
    task_path
}

async fn assert_exact_s3_numbers(admin: &IsolatedSession<'_>) {
    let response = admin.send("GET", "/api/admin/overview", json!(null)).await;
    let overview = json_response(response, 200).await;
    assert_eq!(overview["storage"]["avatar_files"], 3);
    assert_eq!(overview["storage"]["pending_uploads"], 2);
    assert_eq!(overview["storage"]["pending_upload_bytes"], 4096);
    assert_eq!(overview["storage"]["pending_cleanup"], 1);
    assert_eq!(
        overview["activity"]["daily"]
            .as_array()
            .expect("daily")
            .len(),
        14
    );
    assert!(
        overview["health"]["database_bytes"].as_i64().expect("db") > 0,
        "database size must be positive"
    );
}

async fn assert_quotas_and_live_upload_limit(
    admin: &IsolatedSession<'_>,
    outsider: &IsolatedSession<'_>,
    outsider_id: Uuid,
    task_path: &str,
) {
    let huge = json!({"default_user_quota_bytes": 2_i64 * 1024 * 1024 * 1024 * 1024});
    let rejected = admin.send("PATCH", "/api/admin/settings", huge).await;
    assert_eq!(
        json_response(rejected, 422).await["code"],
        "invalid_admin_input"
    );
    let limits = json!({"upload_limit_mib": 1, "default_user_quota_bytes": 5000});
    let updated = admin.send("PATCH", "/api/admin/settings", limits).await;
    assert_eq!(json_response(updated, 200).await["upload_limit_mib"], 1);
    assert_upload_limits_rejected(outsider, task_path).await;
    assert_custom_and_unlimited_quota(admin, outsider, outsider_id, task_path).await;
}

async fn assert_custom_and_unlimited_quota(
    admin: &IsolatedSession<'_>,
    outsider: &IsolatedSession<'_>,
    outsider_id: Uuid,
    task_path: &str,
) {
    let user_path = format!("/api/admin/users/{outsider_id}");
    let custom = json!({"quota": {"mode": "custom", "bytes": 10_000}});
    let patched = json_response(admin.send("PATCH", &user_path, custom).await, 200).await;
    assert_eq!(patched["effective_quota_bytes"], 10_000);
    let exempt = json!({"quota": {"mode": "unlimited"}});
    assert_eq!(admin.send("PATCH", &user_path, exempt).await.status(), 200);
    let allowed = upload_attempt(outsider, task_path, 2048).await;
    assert_eq!(allowed.status(), 201);
}

async fn assert_upload_limits_rejected(outsider: &IsolatedSession<'_>, task_path: &str) {
    let too_big = upload_attempt(outsider, task_path, 2 * 1024 * 1024).await;
    assert_eq!(
        json_response(too_big, 413).await["code"],
        "upload_too_large"
    );
    let over_quota = upload_attempt(outsider, task_path, 2048).await;
    let payload = json_response(over_quota, 413).await;
    assert_eq!(payload["code"], "storage_quota_exceeded");
}

async fn upload_attempt(client: &IsolatedSession<'_>, task_path: &str, size: i64) -> Response {
    let body = json!({
        "file_name": "extra.bin",
        "content_type": "application/octet-stream",
        "size_bytes": size
    });
    client
        .send("POST", &format!("{task_path}/attachments/uploads"), body)
        .await
}

async fn assert_manual_user_creation_and_banner(
    admin: &IsolatedSession<'_>,
    outsider: &IsolatedSession<'_>,
) {
    let draft = json!({"name": "Manual User", "login": "manualuser", "is_admin": false});
    let created = json_response(
        admin.send("POST", "/api/admin/users", draft.clone()).await,
        201,
    )
    .await;
    assert_eq!(created["user"]["login"], "manualuser");
    let dup = admin.send("POST", "/api/admin/users", draft).await;
    assert_eq!(json_response(dup, 409).await["code"], "account_conflict");
    let token = created["reset"]["token"].as_str().expect("reset token");
    assert_manual_user_login_and_preview(admin.api, token).await;
    assert_banner_lifecycle(admin, outsider).await;
}

async fn assert_manual_user_login_and_preview(api: &Router, token: &str) {
    let anon = IsolatedSession {
        api,
        cookie: String::new(),
    };
    let login = json!({"login": "manualuser", "password": "wrong-password"});
    assert_eq!(
        anon.send("POST", "/api/auth/login", login).await.status(),
        401
    );
    let preview = anon
        .send(
            "POST",
            "/api/auth/password-reset/preview",
            json!({"token": token}),
        )
        .await;
    assert_eq!(json_response(preview, 200).await["login"], "manualuser");
}

async fn assert_banner_lifecycle(admin: &IsolatedSession<'_>, outsider: &IsolatedSession<'_>) {
    let bad = json!({"banner": {"message": "Hi", "tone": "info", "link_label": "No URL"}});
    let bad_res = admin.send("PATCH", "/api/admin/settings", bad).await;
    assert_eq!(
        json_response(bad_res, 422).await["code"],
        "invalid_admin_input"
    );
    let set_res = admin
        .send("PATCH", "/api/admin/settings", sample_banner_payload())
        .await;
    let banner = json_response(set_res, 200).await;
    assert_eq!(banner["banner"]["version"], 1);
    assert_eq!(banner["banner"]["link_url"], "https://example.org");
    assert_banner_visibility(admin, outsider).await;
    assert_banner_cleared(admin, outsider).await;
}

fn sample_banner_payload() -> Value {
    json!({
        "banner": {
            "message": "Beta live",
            "tone": "warning",
            "link_url": "HTTPS://example.org",
            "link_label": "Notes"
        }
    })
}

async fn assert_banner_visibility(admin: &IsolatedSession<'_>, outsider: &IsolatedSession<'_>) {
    let anon = IsolatedSession {
        api: admin.api,
        cookie: String::new(),
    };
    let anon_status = anon
        .send("GET", "/api/announcement", json!(null))
        .await
        .status();
    assert_eq!(anon_status, 401);
    let live = outsider.send("GET", "/api/announcement", json!(null)).await;
    assert_eq!(json_response(live, 200).await["message"], "Beta live");
}

async fn assert_banner_cleared(admin: &IsolatedSession<'_>, outsider: &IsolatedSession<'_>) {
    let clear = admin
        .send("PATCH", "/api/admin/settings", json!({"banner": null}))
        .await;
    assert_eq!(json_response(clear, 200).await["banner"], Value::Null);
    let gone = outsider.send("GET", "/api/announcement", json!(null)).await;
    assert_eq!(json_response(gone, 200).await, Value::Null);
}

async fn assert_cleanup_trigger_and_audit(pool: &PgPool, admin: &IsolatedSession<'_>) {
    let report = run_due_cleanup_sweep(pool, admin).await;
    assert!(report["processed"].as_u64().expect("processed") >= 1);
    assert_eq!(report["remaining"], 1);
    let audit_res = admin
        .send("GET", "/api/admin/audit?limit=50", json!(null))
        .await;
    assert_audit_actions(&json_response(audit_res, 200).await);
}

async fn run_due_cleanup_sweep(pool: &PgPool, admin: &IsolatedSession<'_>) -> Value {
    for key in ["due-cleanup-1", "due-cleanup-2"] {
        let _ = sqlx::query(
            "INSERT INTO attachment_cleanup (storage_key, due_at, avatar_pending)
             VALUES ($1, now() - interval '1 minute', false)",
        )
        .bind(key)
        .execute(pool)
        .await
        .expect("due cleanup row");
        let sweep = admin
            .send("POST", "/api/admin/storage/cleanup", json!(null))
            .await;
        let report = json_response(sweep, 200).await;
        if report["processed"].as_u64().unwrap_or(0) >= 1 {
            return report;
        }
    }
    json!({"processed": 0, "remaining": -1})
}

fn assert_audit_actions(audit: &Value) {
    let actions: Vec<&str> = audit["entries"]
        .as_array()
        .expect("audit entries")
        .iter()
        .filter_map(|row| row["action"].as_str())
        .collect();
    for expected in [
        "settings.storage_limits",
        "user.quota_updated",
        "user.created",
        "settings.banner_updated",
        "storage.cleanup_triggered",
    ] {
        assert!(
            actions.contains(&expected),
            "missing audit action {expected}"
        );
    }
}

async fn create_three_avatars_via_http(outsider: &IsolatedSession<'_>) -> (String, String) {
    let user_res = outsider.put_png("/api/auth/avatar", 200).await;
    let account = json_response(user_res, 200).await;
    let avatar_url = account["avatar_url"]
        .as_str()
        .expect("user avatar")
        .to_owned();
    let space_path = create_space_with_avatar(outsider).await;
    let proj_path = create_project_with_avatar(outsider, &space_path).await;
    (avatar_url, proj_path)
}

async fn create_space_with_avatar(outsider: &IsolatedSession<'_>) -> String {
    let created = outsider
        .send("POST", "/api/spaces", json!({"name": "Iso"}))
        .await;
    let space_id = json_response(created, 201).await["id"]
        .as_str()
        .expect("space id")
        .to_owned();
    let space_path = format!("/api/spaces/{space_id}");
    let _ = outsider.put_png(&format!("{space_path}/avatar"), 204).await;
    space_path
}

async fn create_project_with_avatar(outsider: &IsolatedSession<'_>, space_path: &str) -> String {
    let body = json!({"key": "ISO", "name": "Iso"});
    let created = outsider
        .send("POST", &format!("{space_path}/projects"), body)
        .await;
    let proj_id = json_response(created, 201).await["id"]
        .as_str()
        .expect("project id")
        .to_owned();
    let proj_path = format!("{space_path}/projects/{proj_id}");
    let _ = outsider.put_png(&format!("{proj_path}/avatar"), 204).await;
    proj_path
}

async fn create_task_via_http(outsider: &IsolatedSession<'_>, project_path: &str) -> String {
    let (board_id, col_id) = create_initial_column(outsider, project_path).await;
    let body = json!({"title": "Pending upload", "board_id": board_id, "column_id": col_id});
    let created = outsider
        .send("POST", &format!("{project_path}/tasks"), body)
        .await;
    let task_id = json_response(created, 201).await["id"]
        .as_str()
        .expect("task id")
        .to_owned();
    format!("{project_path}/tasks/{task_id}")
}

async fn create_initial_column(
    outsider: &IsolatedSession<'_>,
    project_path: &str,
) -> (String, String) {
    let boards_res = outsider
        .send("GET", &format!("{project_path}/boards"), json!(null))
        .await;
    let board_id = json_response(boards_res, 200).await[0]["id"]
        .as_str()
        .expect("board id")
        .to_owned();
    let col_path = format!("{project_path}/boards/{board_id}/columns");
    let col_res = outsider
        .send("POST", &col_path, json!({"name": "Open"}))
        .await;
    let col_id = json_response(col_res, 201).await["id"]
        .as_str()
        .expect("column id")
        .to_owned();
    (board_id, col_id)
}

async fn start_pending_upload_via_http(outsider: &IsolatedSession<'_>, task_path: &str) {
    let body = json!({
        "file_name": "draft.bin",
        "content_type": "application/octet-stream",
        "size_bytes": 4096
    });
    let response = outsider
        .send("POST", &format!("{task_path}/attachments/uploads"), body)
        .await;
    assert_eq!(response.status(), 201);
}

async fn seed_future_cleanup_rows(pool: &PgPool) {
    let _ = sqlx::query(
        "INSERT INTO attachment_cleanup (storage_key, due_at, avatar_pending)
         VALUES ('orphan-cleanup-1', now() + interval '1 hour', false),
                ('pending-avatar-1', now() + interval '1 hour', true)",
    )
    .execute(pool)
    .await
    .expect("future cleanup rows");
}

async fn assert_isolated_counts_consistent(admin: &IsolatedSession<'_>) {
    let overview_res = admin.send("GET", "/api/admin/overview", json!(null)).await;
    let overview = json_response(overview_res, 200).await;
    let users_res = admin
        .send("GET", "/api/admin/users?filter=all", json!(null))
        .await;
    let page = json_response(users_res, 200).await;
    assert_eq!(page["truncated"], false);
    for field in ["active", "deactivated", "admins", "bots"] {
        assert_eq!(overview["users"][field], page["counts"][field]);
    }
}

async fn register_attempt(api: &Router, login: &str) -> u16 {
    let anon = IsolatedSession {
        api,
        cookie: String::new(),
    };
    let body = json!({"name": login, "login": login, "password": "password"});
    anon.send("POST", "/api/auth/register", body)
        .await
        .status()
        .as_u16()
}

async fn assert_closed_override(api: &Router, admin: &IsolatedSession<'_>) {
    let body = json!({"registration_mode": "closed"});
    let closed = admin.send("PATCH", "/api/admin/settings", body).await;
    let status = json_response(closed, 200).await;
    assert_eq!(status["effective_registration_mode"], "closed");
    assert_eq!(status["registration_mode_overridden"], true);
    assert_eq!(register_attempt(api, "blockeduser").await, 403);
}

async fn assert_invite_and_reset_override(api: &Router, admin: &IsolatedSession<'_>) {
    let invite_body = json!({"registration_mode": "invite"});
    let invite = admin
        .send("PATCH", "/api/admin/settings", invite_body)
        .await;
    assert_eq!(
        json_response(invite, 200).await["effective_registration_mode"],
        "invite"
    );
    assert_eq!(register_attempt(api, "noinviteuser").await, 422);
    let reset_body = json!({"registration_mode": null});
    let reset = admin.send("PATCH", "/api/admin/settings", reset_body).await;
    let cleared = json_response(reset, 200).await;
    assert_eq!(cleared["effective_registration_mode"], "open");
    assert_eq!(cleared["registration_mode_overridden"], false);
    assert_eq!(register_attempt(api, "alloweduser").await, 201);
}
