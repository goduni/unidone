use super::client::{Client, form, json_response, rpc};
use axum::{http::header, response::Response};
use serde_json::{Value, json};
use std::collections::HashMap;
use url::{Url, form_urlencoded::Serializer};

const ORIGIN: &str = "http://localhost:3000";
const RESOURCE: &str = "http://localhost:3000/mcp";
const REDIRECT: &str = "https://agent.example/callback";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

struct App {
    user: Client,
    id: String,
}
impl App {
    async fn register() -> Self {
        let user = Client::signed_in().await;
        let metadata = json!({"client_name":"OAuth test", "redirect_uris":[REDIRECT],"token_endpoint_auth_method":"none"});
        let client =
            json_response(user.request("POST", "/oauth/register", metadata).await, 201).await;
        Self {
            user,
            id: client["client_id"].as_str().expect("client ID").into(),
        }
    }
    fn authorize(&self, redirect: &str) -> String {
        let query = Serializer::new(String::new())
            .extend_pairs([
                ("client_id", self.id.as_str()),
                ("response_type", "code"),
                ("redirect_uri", redirect),
                ("resource", RESOURCE),
                ("code_challenge_method", "S256"),
                ("code_challenge", CHALLENGE),
                ("state", "saved state"),
            ])
            .finish();
        format!("/oauth/authorize?{query}")
    }
    async fn decision(&self, action: &str, origin: &str) -> Response {
        form(
            &self.user,
            &self.authorize(REDIRECT),
            origin,
            &[
                ("action", action),
                ("account_id", &self.user.id().to_string()),
            ],
        )
        .await
    }
    async fn exchange(&self, code: &str, verifier: &str, resource: &str) -> Response {
        form(
            &self.user,
            "/oauth/token",
            ORIGIN,
            &[
                ("grant_type", "authorization_code"),
                ("client_id", &self.id),
                ("resource", resource),
                ("redirect_uri", REDIRECT),
                ("code_verifier", verifier),
                ("code", code),
            ],
        )
        .await
    }
    async fn refresh(&self, secret: &str) -> Response {
        form(
            &self.user,
            "/oauth/token",
            ORIGIN,
            &[
                ("grant_type", "refresh_token"),
                ("client_id", &self.id),
                ("resource", RESOURCE),
                ("refresh_token", secret),
            ],
        )
        .await
    }
    async fn tokens(&self) -> Value {
        let code = field(&self.decision("allow", ORIGIN).await, "code");
        json_response(self.exchange(&code, VERIFIER, RESOURCE).await, 200).await
    }
}

fn field(response: &Response, key: &str) -> String {
    assert_eq!(response.status(), 303);
    let location = Url::parse(
        response.headers()[header::LOCATION]
            .to_str()
            .expect("callback"),
    )
    .expect("URL");
    assert!(
        location.as_str().starts_with(REDIRECT),
        "registered redirect"
    );
    let query = location.query_pairs().collect::<HashMap<_, _>>();
    assert_eq!(query["iss"], ORIGIN);
    assert_eq!(query["state"], "saved state");
    query[key].clone().into_owned()
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn authorization_validates_callback_and_browser_origin() {
    let app = App::register().await;

    assert_eq!(app.user.get(&app.authorize(REDIRECT)).await.status(), 200);
    let rejected = app.user.get(&app.authorize("https://other.example")).await;
    assert_eq!(rejected.status(), 400);
    assert!(
        rejected.headers().get(header::LOCATION).is_none(),
        "unknown redirect rejected locally"
    );
    assert_eq!(
        app.decision("allow", "https://other.example")
            .await
            .status(),
        400
    );
    assert_eq!(
        field(&app.decision("deny", ORIGIN).await, "error"),
        "access_denied"
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn code_is_bound_to_client_resource_and_verifier() {
    let other = App::register().await;
    let app = App::register().await;
    let code = field(&app.decision("allow", ORIGIN).await, "code");
    let other_client = other.exchange(&code, VERIFIER, RESOURCE).await;
    assert_eq!(other_client.status(), 400);
    let wrong_verifier = app.exchange(&code, &"x".repeat(43), RESOURCE).await;
    assert_eq!(wrong_verifier.status(), 400);
    assert_eq!(app.exchange(&code, VERIFIER, ORIGIN).await.status(), 400);
    assert_eq!(app.exchange(&code, VERIFIER, RESOURCE).await.status(), 200);
    let replay = json_response(app.exchange(&code, VERIFIER, RESOURCE).await, 400).await;
    assert_eq!(replay["error"], "invalid_grant");
    let description = replay["error_description"]
        .as_str()
        .expect("OAuth description");
    assert!(description.contains("authorization"));
    assert!(!replay.to_string().contains(&code));
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn refresh_replay_revokes_the_rotated_token_family() {
    let app = App::register().await;
    let issued = app.tokens().await;
    let refresh = issued["refresh_token"].as_str().expect("refresh token");
    let rotated = json_response(app.refresh(refresh).await, 200).await;
    assert_ne!(issued["refresh_token"], rotated["refresh_token"]);
    let bearer = rotated["access_token"].as_str().expect("access token");
    let reply = json_response(rpc(&app.user, bearer, "tools/list", json!({})).await, 200).await;
    for tool in reply["result"]["tools"].as_array().expect("tools") {
        assert_eq!(
            tool["_meta"]["securitySchemes"][0]["scopes"],
            json!(["mcp"])
        );
    }
    assert_eq!(app.refresh(refresh).await.status(), 400);
    assert_eq!(
        rpc(&app.user, bearer, "tools/list", json!({}))
            .await
            .status(),
        401
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn user_can_disconnect_only_their_own_client() {
    let app = App::register().await;
    let issued = app.tokens().await;
    let path = connection_path(&app.user).await;
    assert_eq!(Client::signed_in().await.delete(&path).await, 204);
    let bearer = issued["access_token"].as_str().expect("access token");
    assert_eq!(
        rpc(&app.user, bearer, "tools/list", json!({}))
            .await
            .status(),
        200
    );
    assert_eq!(app.user.delete(&path).await, 204);
    assert_eq!(
        rpc(&app.user, bearer, "tools/list", json!({}))
            .await
            .status(),
        401
    );
}

async fn connection_path(user: &Client) -> String {
    let links = user.read("/api/auth/connections").await;
    format!(
        "/api/auth/connections/{}",
        links[0]["id"].as_str().expect("grant ID")
    )
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn management_requires_explicit_oauth_consent() {
    let app = App::register().await;
    let original = app.tokens().await;
    let base = original["access_token"].as_str().expect("access token");
    let input = json!({"name":"manage_space","arguments":{"operation":"create","name":"Extended"}});
    let denied = json_response(rpc(&app.user, base, "tools/call", input.clone()).await, 200).await;
    assert!(
        denied["error"].is_object(),
        "base scope cannot call hidden tools"
    );
    let tokens = management_grant(&app).await;
    assert_eq!(tokens["scope"], "mcp mcp.manage");
    let token = tokens["access_token"].as_str().expect("extended grant");
    let created = json_response(rpc(&app.user, token, "tools/call", input).await, 200).await;
    assert!(
        created["result"]["structuredContent"]["space_id"].is_string(),
        "space created"
    );
}

async fn management_grant(app: &App) -> Value {
    let path = format!("{}&scope=mcp+mcp.manage", app.authorize(REDIRECT));
    let response = form(
        &app.user,
        &path,
        ORIGIN,
        &[
            ("action", "allow"),
            ("account_id", &app.user.id().to_string()),
        ],
    )
    .await;
    let code = field(&response, "code");
    json_response(app.exchange(&code, VERIFIER, RESOURCE).await, 200).await
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn inbox_uses_the_existing_management_grant() {
    let app = App::register().await;
    let base = app.tokens().await;
    let managed = management_grant(&app).await;
    let input = json!({"name":"list_notifications","arguments":{}});
    let limited = base["access_token"].as_str().expect("base token");
    let full = managed["access_token"].as_str().expect("management token");
    let denied = json_response(
        rpc(&app.user, limited, "tools/call", input.clone()).await,
        200,
    )
    .await;
    assert!(denied["error"].is_object());
    let page = json_response(rpc(&app.user, full, "tools/call", input).await, 200).await;
    assert_eq!(page["result"]["structuredContent"]["unread_count"], 0);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn oauth_can_authorize_and_disconnect_a_managed_service_account() {
    let app = App::register().await;
    let (space_id, bot_id) = create_bot_as_space_administrator(&app.user).await;
    let issued = authorize_bot_oauth(&app, &bot_id).await;
    let refreshed = refresh_bot_oauth(&app, &issued).await;
    assert_bot_sees_space(&app.user, &refreshed, &space_id).await;
    assert_outsider_cannot_manage_bot_oauth(&app, &bot_id, &refreshed).await;
    assert_bot_connection_disconnects(&app.user, &bot_id, &refreshed).await;
}

async fn create_bot_as_space_administrator(admin: &Client) -> (String, String) {
    let owner = Client::signed_in().await;
    let space = owner.create().await;
    assert_eq!(owner.add(&space, admin, "administrator").await, 201);
    let space_id = space
        .strip_prefix("/api/spaces/")
        .expect("space id")
        .to_owned();
    let bot_id = create_space_bot(admin, &space_id).await;
    (space_id, bot_id)
}

async fn create_space_bot(manager: &Client, space_id: &str) -> String {
    let login = format!("oauth-bot-{}", uuid::Uuid::new_v4().simple());
    let draft = json!({"name": "OAuth Bot", "login": login});
    let bot = json_response(manager.request("POST", "/api/auth/bots", draft).await, 201).await;
    let member = json!({"login": login, "role": "member"});
    let path = format!("/api/spaces/{space_id}/members");
    assert_eq!(manager.request("POST", &path, member).await.status(), 201);
    bot["id"].as_str().expect("bot id").to_owned()
}

async fn authorize_bot_oauth(app: &App, bot_id: &str) -> Value {
    let approved = form(
        &app.user,
        &app.authorize(REDIRECT),
        ORIGIN,
        &[
            ("action", "allow"),
            ("account_id", &app.user.id().to_string()),
            ("grant_account_id", bot_id),
        ],
    )
    .await;
    let code = field(&approved, "code");
    json_response(app.exchange(&code, VERIFIER, RESOURCE).await, 200).await
}

async fn refresh_bot_oauth(app: &App, issued: &Value) -> String {
    let refresh = issued["refresh_token"].as_str().expect("bot refresh token");
    let rotated = json_response(app.refresh(refresh).await, 200).await;
    rotated["access_token"]
        .as_str()
        .expect("refreshed bot token")
        .to_owned()
}

async fn assert_outsider_cannot_manage_bot_oauth(app: &App, bot_id: &str, bearer: &str) {
    let outsider = Client::signed_in().await;
    assert_outsider_cannot_authorize_bot(&outsider, app, bot_id).await;
    let conn_id = bot_connection_id(&app.user, bot_id).await;
    let path = format!("/api/auth/connections/{conn_id}");
    assert_eq!(outsider.delete(&path).await, 204);
    assert_eq!(
        rpc(&app.user, bearer, "tools/list", json!({}))
            .await
            .status(),
        200
    );
}

async fn assert_outsider_cannot_authorize_bot(outsider: &Client, app: &App, bot_id: &str) {
    let denied = form(
        outsider,
        &app.authorize(REDIRECT),
        ORIGIN,
        &[
            ("action", "allow"),
            ("account_id", &outsider.id().to_string()),
            ("grant_account_id", bot_id),
        ],
    )
    .await;
    assert_eq!(denied.status(), 403);
}

async fn assert_bot_sees_space(owner: &Client, bearer: &str, space_id: &str) {
    let input = json!({"name": "list_spaces", "arguments": {}});
    let spaces = json_response(rpc(owner, bearer, "tools/call", input).await, 200).await;
    assert!(
        spaces["result"]["structuredContent"]["spaces"]
            .as_array()
            .expect("spaces")
            .iter()
            .any(|row| row["space_id"] == space_id)
    );
}

async fn bot_connection_id(owner: &Client, bot_id: &str) -> String {
    let links = owner.read("/api/auth/connections").await;
    links
        .as_array()
        .expect("connections")
        .iter()
        .find(|row| row["account_id"] == bot_id && row["account_is_bot"] == true)
        .expect("bot oauth connection listed")["id"]
        .as_str()
        .expect("connection id")
        .to_owned()
}

async fn assert_bot_connection_disconnects(owner: &Client, bot_id: &str, bearer: &str) {
    let conn_id = bot_connection_id(owner, bot_id).await;
    assert_eq!(
        owner
            .delete(&format!("/api/auth/connections/{conn_id}"))
            .await,
        204
    );
    assert_eq!(
        rpc(owner, bearer, "tools/list", json!({})).await.status(),
        401
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn base_oauth_scope_allows_new_task_tools_and_blocks_management_tools() {
    let app = App::register().await;
    let space = app.user.create().await;
    let space_id = space.rsplit('/').next().expect("space id");
    let _ = super::project_api::project(&app.user, &space, "WEB").await;
    let issued = app.tokens().await;
    let bearer = issued["access_token"].as_str().expect("base token");
    assert_base_oauth_reads(&app.user, bearer, space_id).await;
    assert_base_oauth_blocks_management(&app.user, bearer, space_id).await;
}

async fn assert_base_oauth_reads(user: &Client, bearer: &str, space_id: &str) {
    let whoami = call_oauth_ok(user, bearer, "whoami", json!({})).await;
    assert_eq!(whoami["user_id"], json!(user.id()));
    let deadlines = call_oauth_ok(user, bearer, "list_deadlines", json!({})).await;
    assert_eq!(deadlines["tasks"], json!([]));
    let search_args = json!({"space_id": space_id});
    let search = call_oauth_ok(user, bearer, "search_space_tasks", search_args).await;
    assert_eq!(search["tasks"], json!([]));
    let ctx_args = json!({"space_id": space_id, "project_key": "WEB"});
    let ctx = call_oauth_ok(user, bearer, "get_project_context", ctx_args).await;
    assert_eq!(ctx["permissions"]["create_task"]["allowed"], true);
    assert!(ctx["permissions"].get("bulk_edit_tasks").is_none());
}

async fn assert_base_oauth_blocks_management(user: &Client, bearer: &str, space_id: &str) {
    let bulk = json!({"space_id": space_id, "project_key": "WEB", "task_keys": ["WEB-1"], "changes": {"priority": "low"}});
    let activity = json!({"space_id": space_id, "task_key": "WEB-1"});
    let list_tpl = json!({"space_id": space_id});
    let create_tpl = json!({"space_id": space_id, "operation": "create", "name": "T", "columns": [{"name": "A"}]});
    for (name, args) in [
        ("bulk_edit_tasks", bulk),
        ("list_task_activity", activity),
        ("list_column_templates", list_tpl),
        ("manage_column_template", create_tpl),
        ("list_service_accounts", json!({})),
        ("admin_get_status", json!({})),
        ("admin_update_settings", json!({})),
        ("admin_cleanup_storage", json!({})),
    ] {
        let denied = call_oauth(user, bearer, name, args).await;
        assert!(denied["error"].is_object(), "{name} requires mcp.manage");
    }
}

async fn call_oauth_ok(user: &Client, bearer: &str, name: &str, arguments: Value) -> Value {
    let reply = call_oauth(user, bearer, name, arguments).await;
    assert_ne!(reply["result"]["isError"], true, "{name} failed: {reply}");
    reply["result"]["structuredContent"].clone()
}

async fn call_oauth(user: &Client, bearer: &str, name: &str, arguments: Value) -> Value {
    let req = json!({"name": name, "arguments": arguments});
    json_response(rpc(user, bearer, "tools/call", req).await, 200).await
}
