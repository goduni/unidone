use super::Agent;
use crate::attachments::put;
use serde_json::{Value, json};

fn with(scope: &Value, mut fields: Value) -> Value {
    fields
        .as_object_mut()
        .expect("fields")
        .extend(scope.as_object().expect("scope").clone());
    fields
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn manage_tracker_through_mcp() {
    let owner = Agent::connect().await;
    let peer = Agent::connect().await;
    let space = prepare_space(&owner).await;
    let project = with(&space, json!({"project_key":"WEB"}));
    let create = json!({"operation":"create","name":"Project"});
    let created = invoke(&owner, "manage_project", &project, create).await;
    assert_eq!(created["project_key"], "WEB");
    check_members(&owner, &peer, &space, &project).await;
    check_board(&owner, &project).await;
    check_project(&owner, &space, &project).await;
}

async fn invoke(actor: &Agent, method: &str, scope: &Value, input: Value) -> Value {
    actor.success(method, with(scope, input)).await
}

async fn prepare_space(owner: &Agent) -> Value {
    let create = json!({"operation":"create","name":"Engineering"});
    let created = owner.success("manage_space", create).await;
    let space = json!({"space_id":created["space_id"]});
    let rename = json!({"operation":"update","changes":{"name":"Renamed"}});
    let _ = invoke(owner, "manage_space", &space, rename).await;
    let listed = owner.success("list_spaces", json!({})).await;
    assert_eq!(listed["spaces"][0]["name"], "Renamed");
    assert_eq!(
        listed["spaces"][0]["permissions"]["delete"]["allowed"],
        true
    );
    let projects = owner.success("list_projects", space.clone()).await;
    assert_eq!(projects["projects"], json!([]));
    assert_eq!(projects["permissions"]["create"]["allowed"], true);
    space
}

async fn check_members(owner: &Agent, peer: &Agent, space: &Value, project: &Value) {
    let team = with(space, json!({"scope":"space"}));
    let participants = with(project, json!({"scope":"project"}));
    add_members(owner, peer, &team, &participants).await;
    let observer = json!({"user_id":peer.client.id(),"role":"observer","operation":"set_role"});
    let _ = invoke(owner, "manage_members", &participants, observer.clone()).await;
    let _ = invoke(owner, "manage_members", &team, observer).await;
    check_observer(peer, project).await;
    let remove = json!({"user_id":peer.client.id(),"operation":"remove"});
    let _ = invoke(owner, "manage_members", &participants, remove.clone()).await;
    let _ = invoke(owner, "manage_members", &team, remove).await;
}
async fn check_board(owner: &Agent, project: &Value) {
    let create = json!({"operation":"create","name":"Board"});
    let created = invoke(owner, "manage_board", project, create).await;
    let board = with(project, json!({"board_id":created["board_id"]}));
    let rename = json!({"operation":"update","changes":{"name":"Workflow"}});
    let _ = invoke(owner, "manage_board", &board, rename).await;
    let column = completion_column(owner, &board).await;
    check_task(owner, project, &column["column_id"]).await;
    let delete = json!({"operation":"delete"});
    let _ = invoke(owner, "manage_board_column", &column, delete.clone()).await;
    let _ = invoke(owner, "manage_board", &board, delete).await;
}

async fn check_file(owner: &Agent, task: &Value) {
    let ticket = owner
        .success(
            "begin_attachment_upload",
            with(task, json!({"file_name":"note.txt","size_bytes":5})),
        )
        .await;
    assert_eq!(put(&ticket, "hello"), "200");
    let file = with(task, json!({"attachment_id":ticket["id"]}));
    let saved = owner
        .success("complete_attachment_upload", file.clone())
        .await;
    let listed = owner.success("get_task", task.clone()).await;
    assert_eq!(listed["attachments"], json!([saved]));
    check_download(owner, &file).await;
    let deletion = owner.call("delete_task", task.clone()).await;
    assert_eq!(deletion["isError"], true);
    let _ = owner.success("delete_attachment", file).await;
}

async fn check_project(owner: &Agent, space: &Value, project: &Value) {
    let settings = json!({"name":"Updated","description":"Settings"});
    update_project(owner, project, settings).await;
    update_project(owner, project, json!({"archived":true})).await;
    check_archived(owner, project).await;
    update_project(owner, project, json!({"archived":false})).await;
    update_project(owner, project, json!({"description":null})).await;
    let saved = owner.success("list_projects", project.clone()).await;
    assert_eq!(saved["projects"][0]["name"], "Updated");
    assert_eq!(saved["projects"][0]["description"], Value::Null);
    delete_project_and_space(owner, space, project).await;
}
async fn delete_project_and_space(owner: &Agent, space: &Value, project: &Value) {
    let delete = json!({"operation":"delete"});
    let refused = owner
        .call("manage_space", with(space, delete.clone()))
        .await;
    assert_eq!(refused["isError"], true);
    let _ = invoke(owner, "manage_project", project, delete.clone()).await;
    let _ = invoke(owner, "manage_space", space, delete).await;
}
async fn update_project(owner: &Agent, project: &Value, changes: Value) {
    let _ = invoke(
        owner,
        "manage_project",
        project,
        json!({"operation":"update","changes":changes}),
    )
    .await;
}
async fn add_members(owner: &Agent, peer: &Agent, team: &Value, participants: &Value) {
    let member = json!({"login":peer.client.login(),"role":"member","operation":"add"});
    let _ = invoke(owner, "manage_members", team, member.clone()).await;
    let _ = invoke(owner, "manage_members", participants, member).await;
    let query = json!({"query":peer.client.login()});
    let members = invoke(owner, "list_members", team, query).await;
    assert_eq!(members["members"][0]["user_id"], json!(peer.client.id()));
}

async fn check_observer(peer: &Agent, project: &Value) {
    let ctx = peer.success("list_boards", project.clone()).await;
    assert_eq!(
        ctx["permissions"]["create"]["required_role"],
        "administrator"
    );
    let denied = peer
        .call(
            "manage_board",
            with(project, json!({"operation":"create","name":"Denied"})),
        )
        .await;
    assert_eq!(denied["isError"], true);
}

async fn completion_column(owner: &Agent, board: &Value) -> Value {
    let create = json!({"operation":"create","name":"Backlog"});
    let first = invoke(owner, "manage_board_column", board, create).await;
    let column = with(board, json!({"column_id":first["column_id"]}));
    check_atomic_update(owner, board, &column).await;
    let changes = json!({"name":"Done","is_complete":true,"position":0});
    let _ = invoke(
        owner,
        "manage_board_column",
        &column,
        json!({"operation":"update","changes":changes}),
    )
    .await;
    column
}
async fn check_atomic_update(owner: &Agent, board: &Value, column: &Value) {
    let changes = json!({"name":"Must roll back","is_complete":true,"position":9});
    let rejected = owner
        .call(
            "manage_board_column",
            with(column, json!({"operation":"update","changes":changes})),
        )
        .await;
    assert_eq!(rejected["isError"], true);
    let listed = owner.success("list_board_columns", board.clone()).await;
    assert_eq!(listed["columns"][0]["name"], "Backlog");
    assert_eq!(listed["columns"][0]["is_complete"], false);
    assert_eq!(
        listed["columns"][0]["permissions"]["delete"]["allowed"],
        true
    );
}

async fn check_task(owner: &Agent, project: &Value, column_id: &Value) {
    let created = owner
        .success(
            "create_task",
            with(project, json!({"title":"Upload","column_id":column_id})),
        )
        .await;
    assert_eq!(created["is_complete"], true);
    let task = json!({"space_id":project["space_id"],"task_key":created["task_key"]});
    check_file(owner, &task).await;
    check_comment(owner, &task).await;
    let _ = owner.success("delete_task", task).await;
}

async fn check_download(owner: &Agent, file: &Value) {
    let link = owner.success("download_attachment", file.clone()).await;
    let response = reqwest::get(link["url"].as_str().expect("download URL"))
        .await
        .expect("download");
    assert_eq!(response.text().await.expect("file bytes"), "hello");
}

async fn check_archived(owner: &Agent, project: &Value) {
    let ctx = owner.success("list_projects", project.clone()).await["projects"][0].clone();
    assert_eq!(ctx["description"], "Settings");
    assert_eq!(
        ctx["permissions"]["update"]["only_changes"],
        json!({"archived":false})
    );
    let denied = owner
        .call(
            "manage_project",
            with(
                project,
                json!({"operation":"update","changes":{"name":"Denied","archived":false}}),
            ),
        )
        .await;
    assert_eq!(denied["isError"], true);
}

async fn check_comment(owner: &Agent, task: &Value) {
    let upload = json!({"purpose":"comment","file_name":"note.txt","size_bytes":5});
    let ticket = invoke(owner, "begin_attachment_upload", task, upload).await;
    assert_eq!(put(&ticket, "hello"), "200");
    let create = json!({"operation":"create","upload_ids":[ticket["id"]]});
    let created = invoke(owner, "manage_task_comment", task, create).await;
    let timeline = invoke(owner, "list_task_comments", task, json!({})).await;
    assert_eq!(timeline["comments"][0]["id"], created["comment_id"]);
    assert_eq!(
        timeline["comments"][0]["attachments"][0]["id"],
        ticket["id"]
    );
    let update = json!({"operation":"update","comment_id":created["comment_id"],"changes":{"body":"Edited"}});
    let _ = invoke(owner, "manage_task_comment", task, update).await;
    let card = owner.success("get_task", task.clone()).await;
    assert_eq!(card["comment_count"], 1);
    assert_eq!(card["attachments"], json!([]));
    let delete = json!({"operation":"delete","comment_id":created["comment_id"]});
    let _ = invoke(owner, "manage_task_comment", task, delete).await;
}
