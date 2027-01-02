#[path = "mcp/admin.rs"]
mod admin;
#[path = "mcp/extensions.rs"]
mod extensions;
#[path = "mcp/management.rs"]
mod management;
#[path = "mcp/my_tasks.rs"]
mod my_tasks;
use super::{
    client::{Client, json_response, rpc},
    project_api::project,
    tasks::draft,
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Agent {
    client: Client,
    token: String,
    token_id: Uuid,
}
impl Agent {
    async fn connect() -> Self {
        let client = Client::signed_in().await;
        let issued = json_response(
            client
                .request("POST", "/api/auth/tokens", json!({"name":"MCP tests"}))
                .await,
            201,
        )
        .await;
        Self {
            client,
            token: issued["token"].as_str().expect("secret").into(),
            token_id: serde_json::from_value(issued["id"].clone()).expect("token id"),
        }
    }
    async fn call(&self, name: &str, arguments: Value) -> Value {
        let request = json!({"name":name,"arguments":arguments});
        let response = rpc(&self.client, &self.token, "tools/call", request).await;
        let body = json_response(response, 200).await;
        assert!(body.get("error").is_none(), "unexpected MCP error: {body}");
        body["result"].clone()
    }
    async fn success(&self, name: &str, arguments: Value) -> Value {
        let reply = self.call(name, arguments).await;
        assert_ne!(reply["isError"], true, "tool failed: {reply}");
        reply["structuredContent"].clone()
    }
    async fn invoke(&self, method: &str, scope: &Value, fields: Value) -> Value {
        self.success(method, with(scope, fields)).await
    }
}

fn with(scope: &Value, mut fields: Value) -> Value {
    fields
        .as_object_mut()
        .expect("fields")
        .extend(scope.as_object().expect("scope").clone());
    fields
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn remote_mcp_discovers_tools_and_authenticates_each_request() {
    let agent = Agent::connect().await;
    verify_initialize(&agent).await;
    verify_tools(&agent).await;
    let revoke = format!("/api/auth/tokens/{}", agent.token_id);
    assert_eq!(agent.client.delete(&revoke).await, 204);
    assert_eq!(
        rpc(&agent.client, &agent.token, "tools/list", json!({}))
            .await
            .status(),
        401
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn mcp_creates_assigns_and_moves_a_task_using_discovered_ids() {
    let agent = Agent::connect().await;
    let space = agent.client.create().await;
    let project = project(&agent.client, &space, "WEB").await;
    let stages = prepare_columns(&agent.client, &project).await;
    let spaces = agent.success("list_spaces", json!({})).await;
    let scope = json!({"space_id":spaces["spaces"][0]["space_id"],"project_key":"WEB"});
    let projects = agent
        .success("list_projects", json!({"space_id":scope["space_id"]}))
        .await;
    assert_eq!(projects["projects"][0]["project_key"], "WEB");
    let task = create_assigned(&agent, &scope).await;
    let mut lookup = json!({"space_id":scope["space_id"],"task_key":task["task_key"]});
    lookup["changes"] = json!({"column_id":stages,"assignee_id":null});
    let edited = agent.success("update_task", lookup).await;
    assert_eq!(edited["is_complete"], true);
    assert_eq!(edited["assignee_id"], Value::Null);
    verify_search(&agent, &scope, &edited).await;
    verify_private(&scope).await;
}

async fn verify_private(scope: &Value) {
    let outsider = Agent::connect().await;
    let denied = outsider
        .call(
            "get_task",
            json!({"space_id":scope["space_id"],"task_key":"WEB-1"}),
        )
        .await;
    assert_eq!(denied["isError"], true);
}

async fn prepare_columns(client: &Client, project: &str) -> Value {
    let initial = draft(client, &format!("{project}/tasks"), json!({})).await;
    let columns = format!(
        "{project}/boards/{}/columns",
        initial["board_id"].as_str().expect("board")
    );
    let done = json_response(
        client
            .request("POST", &columns, json!({"name":"Done"}))
            .await,
        201,
    )
    .await;
    mark_done(client, &columns, &done).await;
    done["id"].clone()
}

async fn create_assigned(agent: &Agent, scope: &Value) -> Value {
    let column = first_column(agent, scope).await;
    let mut find = scope.clone();
    find["scope"] = json!("project");
    find["query"] = json!("missing name");
    assert_eq!(
        agent.success("list_members", find.clone()).await["members"],
        json!([])
    );
    find["query"] = json!("TESTER");
    let members = agent.success("list_members", find).await;
    let mut input = scope.clone();
    input["column_id"] = column;
    input["assignee_id"] = members["members"][0]["user_id"].clone();
    input["title"] = json!("Ship preview");
    let task = agent.success("create_task", input).await;
    assert_eq!(task["task_key"], "WEB-1");
    assert_eq!(task["assignee_id"], json!(agent.client.id()));
    task
}

async fn verify_search(agent: &Agent, scope: &Value, edited: &Value) {
    let mut filter = scope.clone();
    filter["is_complete"] = json!(true);
    filter["query"] = json!("PREVIEW");
    let page = agent.success("search_tasks", filter).await;
    assert_eq!(page["tasks"][0]["task_key"], edited["task_key"]);
    assert!(page["next_cursor"].is_null(), "last page");
    let lookup = json!({"space_id":scope["space_id"],"task_key":edited["task_key"]});
    let card = agent.success("get_task", lookup).await;
    assert_eq!(card["task_key"], edited["task_key"]);
    assert_eq!(card["attachments"], json!([]));
}

async fn verify_initialize(agent: &Agent) {
    let hello = json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}});
    let body = json_response(
        rpc(&agent.client, &agent.token, "initialize", hello).await,
        200,
    )
    .await;
    assert!(
        body["result"]["capabilities"]["tools"].is_object(),
        "tools available"
    );
}

const EXPECTED_TOOLS: &[&str] = &[
    "whoami",
    "list_deadlines",
    "search_space_tasks",
    "get_project_context",
    "update_task",
    "bulk_edit_tasks",
    "list_task_activity",
    "list_members",
    "list_project_labels",
    "manage_project_label",
    "list_column_templates",
    "manage_column_template",
    "list_service_accounts",
    "manage_service_account",
];

async fn verify_tools(agent: &Agent) {
    let listed = json_response(
        rpc(&agent.client, &agent.token, "tools/list", json!({})).await,
        200,
    )
    .await;
    let tools = listed["result"]["tools"].as_array().expect("tools");
    let expected_len = if agent.client.is_admin() { 43 } else { 38 };
    assert_eq!(tools.len(), expected_len);
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name"))
        .collect();
    for expected in EXPECTED_TOOLS {
        assert!(names.contains(expected), "missing tool {expected}");
    }
}

async fn mark_done(client: &Client, columns: &str, done: &Value) {
    let path = format!("{columns}/{}", done["id"].as_str().expect("column"));
    assert_eq!(
        client
            .request("PUT", &path, json!({"name":"Done","is_complete":true}))
            .await
            .status(),
        204
    );
}

struct Writes {
    scope: Value,
    create: Value,
    update: Value,
}

impl Writes {
    async fn setup(admin: &Agent, space: &str, path: &str) -> Self {
        let stage = draft(&admin.client, &format!("{path}/tasks"), json!({})).await;
        let space_id = space.rsplit('/').next().expect("space ID");
        let scope = json!({"space_id":space_id,"project_key":"WEB"});
        let create = json!({"space_id":space_id,"project_key":"WEB","title":"Draft","column_id":stage["column_id"]});
        let first = admin.success("create_task", create.clone()).await;
        let update =
            json!({"space_id":space_id,"task_key":first["task_key"],"changes":{"title":"Updated"}});
        Self {
            scope,
            create,
            update,
        }
    }

    async fn check(&self, agent: &Agent, role: &str, permission: &Value) {
        let listed = agent.success("list_projects", self.scope.clone()).await;
        let context = &listed["projects"][0];
        assert_eq!(context["project_key"], "WEB");
        assert_eq!(context["role"], role);
        assert_eq!(
            context["archived"],
            permission["reason"] == "project_archived"
        );
        check_task_permissions(context, permission);
        for (method, input) in [("create_task", &self.create), ("update_task", &self.update)] {
            check_write(agent, method, input, permission["reason"].as_str()).await;
        }
    }
}

async fn check_write(agent: &Agent, method: &str, input: &Value, reason: Option<&str>) {
    if let Some(reason_code) = reason {
        let reply = agent.call(method, input.clone()).await;
        assert_eq!(reply["isError"], true);
        assert_eq!(reply["structuredContent"]["code"], reason_code);
        assert!(
            reply["content"][0]["text"]
                .as_str()
                .expect("denial text")
                .contains(reason_code),
            "expected {reason_code}: {reply}"
        );
    } else {
        let task = agent.success(method, input.clone()).await;
        assert!(task["task_key"].is_string(), "write returned a task");
    }
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn mcp_context_and_writes_follow_effective_role_changes() {
    let admin = Agent::connect().await;
    let peer = Agent::connect().await;
    let space = admin.client.create().await;
    let path = project(&admin.client, &space, "WEB").await;
    let writes = Writes::setup(&admin, &space, &path).await;
    assert_eq!(admin.client.add(&space, &peer.client, "member").await, 201);
    verify_hidden_context(&peer, &writes.scope).await;
    assert_eq!(admin.client.add(&path, &peer.client, "member").await, 201);
    writes
        .check(&peer, "member", &json!({"allowed":true}))
        .await;
    let membership = peer.client.member_path(&space);
    assert_eq!(admin.client.role(&membership, "observer").await, 204);
    let denied =
        json!({"allowed":false,"reason":"insufficient_project_role","required_role":"member"});
    writes.check(&peer, "observer", &denied).await;
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn mcp_context_and_writes_follow_project_archive() {
    let admin = Agent::connect().await;
    let space = admin.client.create().await;
    let path = project(&admin.client, &space, "WEB").await;
    let writes = Writes::setup(&admin, &space, &path).await;
    writes
        .check(&admin, "administrator", &json!({"allowed":true}))
        .await;
    assert_eq!(
        admin
            .client
            .request("POST", &format!("{path}/archive"), Value::Null)
            .await
            .status(),
        204
    );
    let denied = json!({"allowed":false,"reason":"project_archived"});
    writes.check(&admin, "administrator", &denied).await;
}

async fn verify_hidden_context(peer: &Agent, scope: &Value) {
    let hidden = peer.call("list_projects", scope.clone()).await;
    assert_eq!(hidden["isError"], true);
    assert!(
        hidden["content"][0]["text"]
            .as_str()
            .expect("hidden project")
            .contains("not_found"),
        "project remains private"
    );
}

fn check_task_permissions(context: &Value, permission: &Value) {
    for method in [
        "create_task",
        "update_task",
        "delete_task",
        "bulk_edit_tasks",
        "begin_attachment_upload",
        "complete_attachment_upload",
        "delete_attachment",
    ] {
        assert_eq!(context["permissions"][method], *permission, "{method}");
    }
}

async fn first_column(agent: &Agent, scope: &Value) -> Value {
    let boards = agent.success("list_boards", scope.clone()).await;
    let mut board = scope.clone();
    board["board_id"] = boards["boards"][0]["board_id"].clone();
    agent.success("list_board_columns", board).await["columns"][0]["column_id"].clone()
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn tool_validation_errors_have_machine_readable_fields() {
    let agent = Agent::connect().await;
    for key in ["bad", "-1", "not-a-prefix-1"] {
        let lookup = json!({"space_id":Uuid::new_v4(),"task_key":key});
        let reply = agent.call("get_task", lookup).await;
        assert_eq!(reply["isError"], true);
        assert_eq!(reply["structuredContent"]["code"], "invalid_task_key");
        assert_eq!(reply["structuredContent"]["field"], "task_key");
    }
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn personal_tools_use_the_authenticated_users_inbox_and_reminders() {
    let agent = Agent::connect().await;
    let space = agent.client.create().await;
    let project = project(&agent.client, &space, "WEB").await;
    let scope = json!({"space_id":space.rsplit('/').next(),"project_key":"WEB"});
    let _ = prepare_columns(&agent.client, &project).await;
    let _ = create_assigned(&agent, &scope).await;
    let target = json!({"space_id":scope["space_id"],"task_key":"web-01"});
    check_reminder_tools(&agent, target).await;
    let page = agent.success("list_notifications", json!({})).await;
    let marked = agent
        .success(
            "mark_notifications_read",
            json!({"through":page["read_through"]}),
        )
        .await;
    assert_eq!(marked["marked"], page["unread_count"]);
}

async fn standalone_tool(agent: &Agent) {
    let personal =
        json!({"operation":"create","title":"Call back","remind_at":"2099-03-01T12:00:00Z"});
    let personal_id = agent.success("manage_task_reminder", personal).await["reminder_id"].clone();
    let all = agent.success("list_task_reminders", json!({})).await;
    assert_eq!(all["reminders"][0]["id"], personal_id);
    assert!(all["reminders"][0]["task_key"].is_null());
}
async fn check_reminder_tools(agent: &Agent, target: Value) {
    standalone_tool(agent).await;
    let mut create = target.clone();
    create["operation"] = json!("create");
    create["remind_at"] = json!("2099-03-01T15:00:00+03:00");
    let id = agent.success("manage_task_reminder", create).await["reminder_id"].clone();
    let listed = agent.success("list_task_reminders", target.clone()).await;
    assert_eq!(listed["reminders"].as_array().expect("list").len(), 1);
    assert_eq!(listed["reminders"][0]["id"], id);
    let cancel = json!({"operation":"cancel","reminder_id":id});
    assert_eq!(
        agent.success("manage_task_reminder", cancel).await["reminder_id"],
        id
    );
    check_task_subscription(agent, target).await;
}
async fn check_task_subscription(agent: &Agent, mut change: Value) {
    change["operation"] = json!("set_task");
    change["categories"] = json!(["comments"]);
    let preference = agent
        .success("manage_notification_subscription", change)
        .await;
    assert_eq!(preference["categories"], json!(["comments"]));
}
