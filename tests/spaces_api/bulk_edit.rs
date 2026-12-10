use super::{
    client::{Client, json_response},
    project_api::project,
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Fixture {
    space: String,
    project: String,
    board_id: String,
    board_path: String,
}

struct ExpectedBulk<'expected> {
    column: &'expected str,
    assignee: Uuid,
}

struct ExpectedMove<'expected> {
    board: &'expected str,
    column: &'expected str,
    label: &'expected str,
}

async fn setup_fixture(client: &Client, key: &str) -> Fixture {
    let space = client.create().await;
    let project_path = project(client, &space, key).await;
    let board = &client.read(&format!("{project_path}/boards")).await[0];
    let board_id = board["id"].as_str().expect("board id").to_owned();
    let board_path = format!("{project_path}/boards/{board_id}");
    Fixture {
        space,
        project: project_path,
        board_id,
        board_path,
    }
}

async fn add_member(admin: &Client, fixture: &Fixture, user: &Client, role: &str) {
    assert_eq!(admin.add(&fixture.space, user, role).await, 201);
    assert_eq!(admin.add(&fixture.project, user, role).await, 201);
}

async fn add_column(client: &Client, board_path: &str, name: &str) -> String {
    let url = format!("{board_path}/columns");
    let body = json!({"name": name});
    let created = json_response(client.request("POST", &url, body).await, 201).await;
    created["id"].as_str().expect("column id").to_owned()
}

async fn add_board(client: &Client, project_path: &str, name: &str) -> (String, String) {
    let url = format!("{project_path}/boards");
    let body = json!({"name": name});
    let created = json_response(client.request("POST", &url, body).await, 201).await;
    let board_id = created["id"].as_str().expect("board id").to_owned();
    let col_id = add_column(client, &format!("{url}/{board_id}"), "Incoming").await;
    (board_id, col_id)
}

async fn add_label(client: &Client, project_path: &str, name: &str) -> String {
    let url = format!("{project_path}/labels");
    let body = json!({"name": name, "color": "blue"});
    let created = json_response(client.request("POST", &url, body).await, 201).await;
    created["id"].as_str().expect("label id").to_owned()
}

async fn create_task(client: &Client, fixture: &Fixture, col: &str, title: &str) -> Value {
    let body = json!({"title": title, "board_id": fixture.board_id, "column_id": col});
    let url = format!("{}/tasks", fixture.project);
    json_response(client.request("POST", &url, body).await, 201).await
}

async fn bulk_ok(client: &Client, project_path: &str, payload: Value) -> Value {
    let url = format!("{project_path}/tasks/bulk");
    json_response(client.request("POST", &url, payload).await, 200).await
}

async fn bulk_status(client: &Client, project_path: &str, payload: Value) -> u16 {
    let url = format!("{project_path}/tasks/bulk");
    client
        .request("POST", &url, payload)
        .await
        .status()
        .as_u16()
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn bulk_edit_updates_status_priority_assignee_and_records_activity() {
    let (admin, member) = (Client::signed_in().await, Client::signed_in().await);
    let fixture = setup_fixture(&admin, "BLK").await;
    add_member(&admin, &fixture, &member, "member").await;
    let todo = add_column(&admin, &fixture.board_path, "Todo").await;
    let doing = add_column(&admin, &fixture.board_path, "Doing").await;
    let first = create_task(&admin, &fixture, &todo, "Alpha").await;
    let second = create_task(&admin, &fixture, &todo, "Beta").await;
    let payload = json!({
        "task_ids": [first["id"], second["id"]], "column_id": doing,
        "priority": "urgent", "assignee_id": member.id(),
    });
    let outcome = bulk_ok(&admin, &fixture.project, payload).await;
    assert_eq!(outcome["updated"], 2);
    let expected = ExpectedBulk {
        column: &doing,
        assignee: member.id(),
    };
    for task_id in [&first["id"], &second["id"]] {
        assert_bulk_fields(&admin, &fixture.project, task_id, &expected).await;
    }
}

async fn assert_bulk_fields(
    client: &Client,
    project_path: &str,
    task_id: &Value,
    expected: &ExpectedBulk<'_>,
) {
    let id_str = task_id.as_str().expect("task id");
    let task = client.read(&format!("{project_path}/tasks/{id_str}")).await;
    assert_eq!(task["column_id"], expected.column);
    assert_eq!(task["priority"], "urgent");
    assert_eq!(task["assignee_id"], json!(expected.assignee));
    assert_activity_kinds(client, &format!("{project_path}/tasks/{id_str}/activity")).await;
}

async fn assert_activity_kinds(client: &Client, url: &str) {
    let activity = client.read(url).await;
    let kinds: Vec<&str> = activity["activities"]
        .as_array()
        .expect("activity list")
        .iter()
        .filter_map(|row| row["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"status_changed"), "missing status activity");
    assert!(
        kinds.contains(&"priority_changed"),
        "missing priority activity"
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn bulk_edit_modifies_labels_and_moves_tasks_across_boards() {
    let admin = Client::signed_in().await;
    let fixture = setup_fixture(&admin, "XBD").await;
    let col_a = add_column(&admin, &fixture.board_path, "Open").await;
    let (board_b, col_b) = add_board(&admin, &fixture.project, "Release").await;
    let bug = add_label(&admin, &fixture.project, "Bug").await;
    let ops = add_label(&admin, &fixture.project, "Ops").await;
    let first = create_task(&admin, &fixture, &col_a, "One").await;
    let second = create_task(&admin, &fixture, &col_a, "Two").await;
    let ids = json!([first["id"], second["id"]]);
    apply_label_and_board_moves(&admin, &fixture.project, &ids, &[&bug, &ops, &col_b]).await;
    let expected = ExpectedMove {
        board: &board_b,
        column: &col_b,
        label: &ops,
    };
    assert_moved_task(&admin, &fixture.project, &first["id"], &expected).await;
    assert_moved_task(&admin, &fixture.project, &second["id"], &expected).await;
}

async fn apply_label_and_board_moves(
    admin: &Client,
    project_path: &str,
    ids: &Value,
    targets: &[&str; 3],
) {
    let [bug, ops, col_b] = *targets;
    let add_body = json!({"task_ids": ids, "add_label_ids": [bug, ops]});
    assert_eq!(bulk_ok(admin, project_path, add_body).await["updated"], 2);
    let drop_body = json!({"task_ids": ids, "remove_label_ids": [bug]});
    assert_eq!(bulk_ok(admin, project_path, drop_body).await["updated"], 2);
    let move_body = json!({"task_ids": ids, "column_id": col_b});
    assert_eq!(bulk_ok(admin, project_path, move_body).await["updated"], 2);
}

async fn assert_moved_task(
    client: &Client,
    project_path: &str,
    task_id: &Value,
    expected: &ExpectedMove<'_>,
) {
    let id_str = task_id.as_str().expect("task id");
    let task = client.read(&format!("{project_path}/tasks/{id_str}")).await;
    assert_eq!(task["board_id"], expected.board);
    assert_eq!(task["column_id"], expected.column);
    assert_eq!(task["label_ids"], json!([expected.label]));
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn bulk_edit_validates_inputs_permissions_and_rolls_back_atomically() {
    let (admin, observer) = (Client::signed_in().await, Client::signed_in().await);
    let fixture = setup_fixture(&admin, "VAL").await;
    add_member(&admin, &fixture, &observer, "observer").await;
    let col = add_column(&admin, &fixture.board_path, "Backlog").await;
    let task = create_task(&admin, &fixture, &col, "Guarded").await;
    assert_validation_rejections(&admin, &observer, &fixture.project, &task["id"]).await;
    let id_str = task["id"].as_str().expect("task id");
    let unchanged = admin
        .read(&format!("{}/tasks/{id_str}", fixture.project))
        .await;
    assert_eq!(unchanged["priority"], "none");
}

async fn assert_validation_rejections(
    admin: &Client,
    observer: &Client,
    project_path: &str,
    task_id: &Value,
) {
    let obs_body = json!({"task_ids": [task_id], "priority": "high"});
    assert_eq!(bulk_status(observer, project_path, obs_body).await, 403);
    let empty_body = json!({"task_ids": [], "priority": "high"});
    assert_eq!(bulk_status(admin, project_path, empty_body).await, 422);
    let noop_body = json!({"task_ids": [task_id]});
    assert_eq!(bulk_status(admin, project_path, noop_body).await, 422);
    let missing_body = json!({"task_ids": [task_id, Uuid::new_v4()], "priority": "high"});
    assert_eq!(bulk_status(admin, project_path, missing_body).await, 404);
}
