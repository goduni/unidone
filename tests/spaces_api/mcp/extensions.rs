use super::{Agent, with};
use crate::client::{json_response, rpc};
use serde_json::{Value, json};
use uuid::Uuid;

struct BulkTarget {
    column: Value,
    labels: [Value; 2],
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn mcp_whoami_context_templates_deadlines_and_space_search() {
    let agent = Agent::connect().await;
    verify_whoami(&agent).await;
    let space_id = create_space(&agent).await;
    verify_bot_whoami(&agent).await;
    let scope = json!({"space_id": space_id, "project_key": "OPS"});
    let context = setup_project_with_columns(&agent, &scope).await;
    verify_batch_and_templates(&agent, &scope, &context).await;
    verify_board_filter_search_and_deadlines(&agent, &scope, &context).await;
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn mcp_bulk_edit_activity_and_comment_reactions() {
    let agent = Agent::connect().await;
    let space_id = create_space(&agent).await;
    let scope = json!({"space_id": space_id, "project_key": "OPS"});
    let context = setup_project_with_columns(&agent, &scope).await;
    let second_board = create_board_with_columns(&agent, &scope).await;
    let target = BulkTarget {
        column: board_done_column(&agent, &scope, &second_board).await,
        labels: create_labels(&agent, &scope).await,
    };
    let keys = create_two_tasks(&agent, &scope, &context).await;
    verify_bulk_edit(&agent, &scope, &keys, &target).await;
    verify_bulk_fields_and_replace(&agent, &scope, &keys, &target.labels[0]).await;
    verify_bulk_validation(&agent, &scope, &keys, &target.labels).await;
    verify_activity_and_reactions(&agent, &space_id, &keys[0]).await;
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn mcp_task_dependencies_cycle_check_and_unblocking() {
    let agent = Agent::connect().await;
    let space_id = create_space(&agent).await;
    let scope = json!({"space_id": space_id, "project_key": "OPS"});
    let context = setup_project_with_columns(&agent, &scope).await;
    let keys = create_two_tasks(&agent, &scope, &context).await;
    let done_col = &context["boards"][0]["columns"][1]["column_id"];
    verify_mcp_dependency_flow(&agent, &scope, &keys, done_col).await;
    verify_mcp_dependency_errors(&agent, &scope, &keys).await;
}

async fn verify_mcp_dependency_flow(
    agent: &Agent,
    scope: &Value,
    keys: &[String; 2],
    done_col: &Value,
) {
    let task_two = json!({"space_id": scope["space_id"], "task_key": keys[1]});
    let link = json!({"changes": {"add_blocked_by": [&keys[0]]}});
    let linked = agent.invoke("update_task", &task_two, link).await;
    assert_eq!(linked["is_blocked"], true);
    assert_eq!(linked["blocked_by"][0]["reference"], keys[0]);
    let found = agent
        .invoke("search_tasks", scope, json!({"query": "Second"}))
        .await;
    assert_eq!(found["tasks"][0]["is_blocked"], true);
    verify_mcp_unblock_and_reverse(agent, scope, keys, done_col).await;
}

async fn verify_mcp_unblock_and_reverse(
    agent: &Agent,
    scope: &Value,
    keys: &[String; 2],
    done_col: &Value,
) {
    let task_one = json!({"space_id": scope["space_id"], "task_key": keys[0]});
    let task_two = json!({"space_id": scope["space_id"], "task_key": keys[1]});
    let complete = json!({"changes": {"column_id": done_col}});
    let _ = agent.invoke("update_task", &task_one, complete).await;
    let unblocked = agent.success("get_task", task_two.clone()).await;
    assert_eq!(unblocked["is_blocked"], false);
    assert_eq!(unblocked["blocked_by"][0]["is_complete"], true);
    let reverse = json!({"changes": {"remove_blocked_by": [&keys[0]], "add_blocks": [&keys[0]]}});
    let reversed = agent.invoke("update_task", &task_two, reverse).await;
    assert_eq!(reversed["blocked_by"], json!([]));
    assert_eq!(reversed["blocks"][0]["reference"], keys[0]);
}

async fn verify_mcp_dependency_errors(agent: &Agent, scope: &Value, keys: &[String; 2]) {
    let task_two = json!({"space_id": scope["space_id"], "task_key": keys[1]});
    for (dep_key, expected_code) in [
        (keys[0].as_str(), "dependency_cycle"),
        ("OTHER-1", "task_project_mismatch"),
    ] {
        let req = with(&task_two, json!({"changes": {"add_blocked_by": [dep_key]}}));
        let reply = agent.call("update_task", req).await;
        assert_eq!(reply["isError"], true);
        assert_eq!(reply["structuredContent"]["code"], expected_code);
    }
}

async fn create_space(agent: &Agent) -> Value {
    let req = json!({"operation": "create", "name": "Ops"});
    agent.success("manage_space", req).await["space_id"].clone()
}

async fn verify_whoami(agent: &Agent) {
    let profile = agent.success("whoami", json!({})).await;
    assert_eq!(profile["user_id"], json!(agent.client.id()));
    assert_eq!(profile["login"], json!(agent.client.login()));
    assert_eq!(profile["name"], "Space tester");
    assert_eq!(profile["is_bot"], false);
    assert_eq!(profile["is_admin"], agent.client.is_admin());
    assert!(profile["locale"].is_string());
}

async fn verify_bot_whoami(agent: &Agent) {
    let login = format!("mcp-bot-{}", Uuid::new_v4().simple());
    let create = json!({"operation": "create", "name": "Helper Bot", "login": login});
    let created = agent.success("manage_service_account", create).await;
    let bot_id = created["created"]["id"].clone();
    let token = created["created"]["token"]["token"]
        .as_str()
        .expect("bot token");
    assert_bot_mcp_surface(agent, token, &bot_id).await;
    assert_bot_lifecycle(agent, &bot_id).await;
}

async fn assert_bot_mcp_surface(agent: &Agent, token: &str, bot_id: &Value) {
    let list_res = rpc(&agent.client, token, "tools/list", json!({})).await;
    let listed = json_response(list_res, 200).await;
    let tools = listed["result"]["tools"].as_array().expect("bot tools");
    assert_eq!(tools.len(), 36);
    assert!(
        !tools
            .iter()
            .any(|tool| tool["name"] == "list_service_accounts")
    );
    let whoami = json!({"name": "whoami", "arguments": {}});
    let reply = json_response(rpc(&agent.client, token, "tools/call", whoami).await, 200).await;
    let profile = &reply["result"]["structuredContent"];
    assert_eq!(profile["user_id"], *bot_id);
    assert_eq!(profile["name"], "Helper Bot");
    assert_eq!(profile["is_bot"], true);
    assert_eq!(profile["is_admin"], false);
}

async fn assert_bot_lifecycle(agent: &Agent, bot_id: &Value) {
    let listed = agent.success("list_service_accounts", json!({})).await;
    let bots = listed["service_accounts"].as_array().expect("bots");
    assert!(bots.iter().any(|row| row["id"] == *bot_id));
    let rename = json!({"operation": "rename", "bot_id": bot_id, "name": "CI Bot"});
    let renamed = agent.success("manage_service_account", rename).await;
    assert_eq!(renamed["account"]["name"], "CI Bot");
    let rotate =
        json!({"operation": "issue_token", "bot_id": bot_id, "name": "ci", "mode": "rotate"});
    let rotated = agent.success("manage_service_account", rotate).await;
    assert!(rotated["token"]["token"].is_string());
    let revoke = json!({"operation": "revoke", "bot_id": bot_id});
    let revoked = agent.success("manage_service_account", revoke).await;
    assert_eq!(revoked["revoked_bot_id"], *bot_id);
}

async fn setup_project_with_columns(agent: &Agent, scope: &Value) -> Value {
    let create = json!({
        "operation": "create",
        "name": "Operations",
        "columns": [{"name": "To Do"}, {"name": "Done", "is_complete": true}]
    });
    let _ = agent.invoke("manage_project", scope, create).await;
    let context = agent.success("get_project_context", scope.clone()).await;
    assert_eq!(context["permissions"]["bulk_edit_tasks"]["allowed"], true);
    assert_eq!(context["boards"][0]["columns"][0]["name"], "To Do");
    assert_eq!(context["boards"][0]["columns"][1]["is_complete"], true);
    context
}

async fn verify_batch_and_templates(agent: &Agent, scope: &Value, context: &Value) {
    let req = json!({
        "board_id": context["boards"][0]["board_id"],
        "operation": "batch_create",
        "columns": [{"name": "To Do"}, {"name": "Review"}]
    });
    let batch = agent.invoke("manage_board_column", scope, req).await;
    assert_eq!(batch["added"], 1);
    assert_eq!(batch["skipped"], 1);
    verify_column_template_crud(agent, &scope["space_id"]).await;
}

async fn verify_column_template_crud(agent: &Agent, space_id: &Value) {
    let space = json!({"space_id": space_id});
    let create = json!({
        "operation": "create",
        "name": "Sprint Flow",
        "columns": [{"name": "Backlog"}, {"name": "Shipped", "is_complete": true}]
    });
    let created = agent.invoke("manage_column_template", &space, create).await;
    let listed = agent.success("list_column_templates", space.clone()).await;
    assert_eq!(listed["templates"][0]["id"], created["template_id"]);
    assert_ne!(listed["boards"], json!([]));
    let del = json!({"operation": "delete", "template_id": created["template_id"]});
    let deleted = agent.invoke("manage_column_template", &space, del).await;
    assert_eq!(deleted["template_id"], created["template_id"]);
}

async fn create_board_with_columns(agent: &Agent, scope: &Value) -> Value {
    let req = json!({
        "operation": "create",
        "name": "Release",
        "columns": [{"name": "Staging"}, {"name": "Live", "is_complete": true}]
    });
    agent.invoke("manage_board", scope, req).await["board_id"].clone()
}

async fn board_done_column(agent: &Agent, scope: &Value, board_id: &Value) -> Value {
    let cols = agent
        .invoke("list_board_columns", scope, json!({"board_id": board_id}))
        .await;
    cols["columns"][1]["column_id"].clone()
}

async fn verify_board_filter_search_and_deadlines(agent: &Agent, scope: &Value, context: &Value) {
    let board_two = create_board_with_columns(agent, scope).await;
    let first_col = &context["boards"][0]["columns"][0]["column_id"];
    let second_col = board_done_column(agent, scope, &board_two).await;
    let first = json!({
        "title": "Launch checklist",
        "column_id": first_col,
        "assignee_id": agent.client.id(),
        "due_at": "2099-06-01T10:00:00Z"
    });
    let first_task = agent.invoke("create_task", scope, first).await;
    let second = json!({"title": "Post launch", "column_id": second_col});
    let _ = agent.invoke("create_task", scope, second).await;
    assert_filtered_searches(agent, scope, &board_two, &first_task["task_key"]).await;
}

async fn assert_filtered_searches(
    agent: &Agent,
    scope: &Value,
    board_two: &Value,
    first_key: &Value,
) {
    let by_board = agent
        .invoke("search_tasks", scope, json!({"board_id": board_two}))
        .await;
    assert_eq!(by_board["tasks"].as_array().expect("tasks").len(), 1);
    let query = json!({"space_id": scope["space_id"], "query": first_key, "project_key": "OPS", "limit": 1, "offset": 0});
    let hits = agent.success("search_space_tasks", query).await;
    assert_eq!(hits["tasks"][0]["task_key"], *first_key);
    assert_eq!(hits["tasks"][0]["project_key"], "OPS");
    let mine = agent.success("list_deadlines", json!({})).await;
    assert_eq!(mine["tasks"][0]["task_key"], *first_key);
    assert_eq!(mine["tasks"][0]["project_key"], "OPS");
    let all = agent
        .success("list_deadlines", json!({"scope": "all"}))
        .await;
    assert_eq!(all["tasks"][0]["task_key"], *first_key);
}

async fn create_labels(agent: &Agent, scope: &Value) -> [Value; 2] {
    let one = json!({"operation": "create", "name": "backend", "color": "blue"});
    let two = json!({"operation": "create", "name": "urgent", "color": "red"});
    let first = agent.invoke("manage_project_label", scope, one).await;
    let second = agent.invoke("manage_project_label", scope, two).await;
    [first["label"]["id"].clone(), second["label"]["id"].clone()]
}

async fn create_two_tasks(agent: &Agent, scope: &Value, context: &Value) -> [String; 2] {
    let column_id = &context["boards"][0]["columns"][0]["column_id"];
    let first = json!({"title": "First", "column_id": column_id});
    let second = json!({"title": "Second", "column_id": column_id});
    let one = agent.invoke("create_task", scope, first).await;
    let two = agent.invoke("create_task", scope, second).await;
    [
        one["task_key"].as_str().expect("first key").to_owned(),
        two["task_key"].as_str().expect("second key").to_owned(),
    ]
}

async fn verify_bulk_edit(agent: &Agent, scope: &Value, keys: &[String; 2], target: &BulkTarget) {
    let first = json!({"task_keys": keys, "changes": {"column_id": target.column, "priority": "high", "add_label_ids": [&target.labels[0]]}});
    let second = json!({"task_keys": keys, "changes": {"add_label_ids": [&target.labels[1]], "remove_label_ids": [&target.labels[0]]}});
    for req in [first, second] {
        assert_eq!(
            agent.invoke("bulk_edit_tasks", scope, req).await["updated"],
            2
        );
    }
    let lookup = json!({"space_id": scope["space_id"], "task_key": keys[0]});
    let task = agent.success("get_task", lookup).await;
    assert_eq!(task["is_complete"], true);
    assert_eq!(task["priority"], "high");
    assert_eq!(task["label_ids"], json!([target.labels[1]]));
}

async fn verify_bulk_fields_and_replace(
    agent: &Agent,
    scope: &Value,
    keys: &[String; 2],
    label: &Value,
) {
    let set = json!({
        "task_keys": keys,
        "changes": {"assignee_id": agent.client.id(), "due_at": "2099-07-01T10:00:00Z", "label_ids": [label]}
    });
    assert_eq!(
        agent.invoke("bulk_edit_tasks", scope, set).await["updated"],
        2
    );
    let clear = json!({"task_keys": keys, "changes": {"assignee_id": null, "due_at": null}});
    assert_eq!(
        agent.invoke("bulk_edit_tasks", scope, clear).await["updated"],
        2
    );
    let lookup = json!({"space_id": scope["space_id"], "task_key": keys[0]});
    let task = agent.success("get_task", lookup).await;
    assert_eq!(task["assignee_id"], Value::Null);
    assert_eq!(task["due_at"], Value::Null);
    assert_eq!(task["label_ids"], json!([label]));
}

async fn verify_bulk_validation(
    agent: &Agent,
    scope: &Value,
    keys: &[String; 2],
    labels: &[Value; 2],
) {
    let wrong = json!({"task_keys": ["OTHER-1"], "changes": {"priority": "low"}});
    let mismatch = agent.call("bulk_edit_tasks", with(scope, wrong)).await;
    assert_eq!(
        mismatch["structuredContent"]["code"],
        "task_project_mismatch"
    );
    let conflict =
        json!({"task_keys": keys, "changes": {"label_ids": [], "add_label_ids": [&labels[0]]}});
    assert_eq!(
        agent.call("bulk_edit_tasks", with(scope, conflict)).await["isError"],
        true
    );
    let empty = json!({"task_keys": keys, "changes": {}});
    assert_eq!(
        agent.call("bulk_edit_tasks", with(scope, empty)).await["isError"],
        true
    );
}

async fn verify_activity_and_reactions(agent: &Agent, space_id: &Value, task_key: &str) {
    let task = json!({"space_id": space_id, "task_key": task_key});
    let first = agent
        .invoke("list_task_activity", &task, json!({"limit": 1}))
        .await;
    let cursor = first["next_cursor"].as_str().expect("activity cursor");
    let second = agent
        .invoke(
            "list_task_activity",
            &task,
            json!({"limit": 1, "cursor": cursor}),
        )
        .await;
    assert_ne!(first["activities"][0]["id"], second["activities"][0]["id"]);
    verify_comment_reactions(agent, &task).await;
}

async fn verify_comment_reactions(agent: &Agent, task: &Value) {
    let comment = json!({"operation": "create", "body": "Looks good"});
    let created = agent.invoke("manage_task_comment", task, comment).await;
    let react =
        json!({"operation": "toggle_reaction", "comment_id": created["comment_id"], "emoji": "👍"});
    let added = agent
        .invoke("manage_task_comment", task, react.clone())
        .await;
    assert_eq!(added["reactions"][0]["count"], 1);
    assert_eq!(added["reactions"][0]["reacted"], true);
    let removed = agent.invoke("manage_task_comment", task, react).await;
    assert_eq!(removed["reactions"], json!([]));
}
