use super::{
    client::{Client, database_url, json_response},
    project_api::project,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

async fn collection(client: &Client) -> String {
    let path = project(client, &client.create().await, "WEB").await;
    format!("{path}/tasks")
}

pub(super) async fn draft(client: &Client, path: &str, mut input: Value) -> Value {
    let project = path.strip_suffix("/tasks").expect("task collection");
    let boards = format!("{project}/boards");
    let board = &client.read(&boards).await[0];
    let id = board["id"].as_str().expect("initial board");
    let existing = board["columns"].as_array().expect("columns").first();
    input["board_id"] = json!(id);
    input["column_id"] = match existing {
        Some(stage) => stage["id"].clone(),
        None => column(client, &format!("{boards}/{id}"), "Open").await,
    };
    input
}

async fn create(client: &Client, path: &str, mut input: Value) -> Value {
    if input.get("column_id").is_none() {
        input = draft(client, path, input).await;
    }

    json_response(client.request("POST", path, input).await, 201).await
}

fn individual(collection: &str, task: &Value) -> String {
    format!("{collection}/{}", task["id"].as_str().expect("task ID"))
}

async fn patch(client: &Client, path: &str, input: Value) -> u16 {
    client.request("PATCH", path, input).await.status().as_u16()
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn concurrent_creates_allocate_project_numbers_and_failed_requests_leave_no_gap() {
    let admin = Client::signed_in().await;
    let tasks = collection(&admin).await;
    let blank = draft(&admin, &tasks, json!({"title":"  "})).await;
    let rejected = admin.request("POST", &tasks, blank).await;
    assert_eq!(rejected.status(), 422);
    let (first, second) = tokio::join!(
        create(&admin, &tasks, json!({"title":"First"})),
        create(&admin, &tasks, json!({"title":"Second"}))
    );
    assert_ne!(first["number"], second["number"]);
    let listed = admin.read(&tasks).await;
    assert_eq!(listed[0]["reference"], "WEB-1");
    assert_eq!(listed[1]["reference"], "WEB-2");
    assert_eq!(listed[0]["created_by"], json!(admin.id()));
    assert_eq!(admin.read(&individual(&tasks, &first)).await, first);
    assert_eq!(admin.delete(&individual(&tasks, &listed[1])).await, 204);
    assert_eq!(
        create(&admin, &tasks, json!({"title":"Third"})).await["number"],
        3
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn patches_preserve_unspecified_fields_and_clear_nullable_fields() {
    let admin = Client::signed_in().await;
    let tasks = collection(&admin).await;
    let task = create(
        &admin,
        &tasks,
        json!({"title":"First","description":"scope","assignee_id":admin.id()}),
    )
    .await;
    let path = individual(&tasks, &task);
    assert_eq!(patch(&admin, &path, json!({"title":"Next"})).await, 204);
    let edited = admin.read(&path).await;
    assert_eq!(edited["description"], "scope");
    assert_eq!(edited["assignee_id"], json!(admin.id()));
    assert_eq!(edited["is_complete"], false);
    assert_eq!(patch(&admin, &path, json!({"is_complete":true})).await, 422);
    assert_eq!(admin.read(&path).await, edited);
    clear_assignment(&admin, &path).await;
}

async fn clear_assignment(admin: &Client, path: &str) {
    let clear = json!({"description":null,"assignee_id":null});
    assert_eq!(patch(admin, path, clear).await, 204);
    let task = admin.read(path).await;
    assert_eq!(task["description"], Value::Null);
    assert_eq!(task["assignee_id"], Value::Null);
    assert!(
        task.get("manually_completed_at").is_none(),
        "manual completion field removed"
    );
    assert_invalid_edits(admin, path, &task).await;
}

async fn assert_invalid_edits(admin: &Client, path: &str, task: &Value) {
    assert_eq!(patch(admin, path, json!({"title":null})).await, 422);
    assert_eq!(
        patch(admin, path, json!({"assignee_id":Uuid::new_v4()})).await,
        422
    );
    assert_eq!(admin.read(path).await, *task);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn guarded_deletion_cascades_only_through_the_selected_subtree() {
    let admin = Client::signed_in().await;
    let tasks = collection(&admin).await;
    let root = create(&admin, &tasks, json!({"title":"Parent"})).await;
    let child = subtask(&admin, &tasks, &root).await;
    let leaf = subtask(&admin, &tasks, &child).await;
    attach(&leaf, admin.id()).await;
    let sibling = create(&admin, &tasks, json!({"title":"Keep"})).await;
    let path = individual(&tasks, &root);
    assert_eq!(admin.delete(&individual(&tasks, &leaf)).await, 409);
    assert_eq!(admin.delete(&path).await, 409);
    assert_eq!(
        admin.delete(&format!("{path}?delete_contents=true")).await,
        204
    );
    assert_eq!(admin.read(&tasks).await, json!([sibling]));
}

async fn subtask(admin: &Client, tasks: &str, parent: &Value) -> Value {
    create(
        admin,
        tasks,
        json!({"title":"Child","parent_id":parent["id"]}),
    )
    .await
}

async fn attach(task: &Value, actor: Uuid) {
    let pool = PgPool::connect(&database_url()).await.expect("database");
    let id: Uuid = serde_json::from_value(task["id"].clone()).expect("task ID");
    let _=sqlx::query("INSERT INTO task_attachments(task_id,uploaded_by,file_name,storage_key,content_type,size_bytes)
        VALUES($1,$2,'file','key','text/plain',1)").bind(id).bind(actor).execute(&pool).await.expect("attachment");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn project_members_can_delete_colleagues_tasks_but_observers_and_archived_projects_are_read_only()
 {
    let admin = Client::signed_in().await;
    let user = Client::signed_in().await;
    let space = admin.create().await;
    let project = project(&admin, &space, "ONE").await;
    let tasks = format!("{project}/tasks");
    let task = create(&admin, &tasks, json!({"title":"First"})).await;
    let path = individual(&tasks, &task);
    assert_eq!(admin.add(&space, &user, "member").await, 201);
    assert_eq!(user.get(&tasks).await.status(), 404);
    assert_eq!(admin.add(&project, &user, "observer").await, 201);
    assert_eq!(user.read(&path).await, task);
    assert_eq!(user.delete(&path).await, 403);
    assert_eq!(admin.role(&user.member_path(&project), "member").await, 204);
    assert_eq!(user.delete(&path).await, 204);
    archive_guards(&admin, &project, &tasks).await;
}

async fn archive_guards(admin: &Client, project: &str, tasks: &str) {
    let task = create(admin, tasks, json!({"title":"Keep"})).await;
    let path = individual(tasks, &task);
    let new_task = draft(admin, tasks, json!({"title":"New"})).await;
    let archive = format!("{project}/archive");
    let archived = admin.request("POST", &archive, Value::Null).await;
    assert_eq!(archived.status(), 204);
    assert_eq!(admin.get(&path).await.status(), 200);
    reject_archived_edits(admin, tasks, &path, new_task).await;
}

async fn reject_archived_edits(admin: &Client, tasks: &str, path: &str, new_task: Value) {
    assert_eq!(patch(admin, path, json!({"title":"Change"})).await, 409);
    assert_eq!(
        admin.delete(&format!("{path}?delete_contents=true")).await,
        409
    );
    assert_eq!(admin.request("POST", tasks, new_task).await.status(), 409);
}

async fn column(client: &Client, board: &str, name: &str) -> Value {
    let path = format!("{board}/columns");
    json_response(
        client.request("POST", &path, json!({"name":name})).await,
        201,
    )
    .await["id"]
        .clone()
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn board_tasks_follow_the_current_column_and_stay_on_their_board() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "WEB").await;
    let tasks = format!("{project}/tasks");
    let boards = format!("{project}/boards");
    let id = admin.read(&boards).await[0]["id"].clone();
    let board = format!("{boards}/{}", id.as_str().expect("board ID"));
    let ready = column(&admin, &board, "Ready").await;
    let done = column(&admin, &board, "Done").await;
    let parent = create(&admin, &tasks, json!({"title":"Parent"})).await;
    let draft = json!({"title":"Child","board_id":id,"column_id":ready,"parent_id":parent["id"]});
    let task = create(&admin, &tasks, draft).await;
    let path = individual(&tasks, &task);
    assert_eq!(task["parent_id"], parent["id"]);
    assert_eq!(patch(&admin, &path, json!({"column_id":done})).await, 204);
    check_column_completion(&admin, &board, &done, &path).await;
    reject_other_board(&admin, &boards, &path).await;
}

async fn check_column_completion(admin: &Client, board: &str, column: &Value, task: &str) {
    let path = format!("{board}/columns/{}", column.as_str().expect("column ID"));
    let settings = json!({"name":"Done","is_complete":true});
    assert_eq!(admin.request("PUT", &path, settings).await.status(), 204);
    let finished = admin.read(task).await;
    assert_eq!(finished["column_id"], *column);
    assert_eq!(finished["is_complete"], true);
    assert_eq!(
        patch(admin, task, json!({"title":"Lost","is_complete":false})).await,
        422
    );
    assert_eq!(admin.read(task).await, finished);
}

async fn reject_other_board(admin: &Client, boards: &str, task: &str) {
    let other = json_response(
        admin
            .request("POST", boards, json!({"name":"Another"}))
            .await,
        201,
    )
    .await;
    let path = format!("{boards}/{}", other["id"].as_str().expect("board ID"));
    let foreign = column(admin, &path, "Ready").await;
    assert_eq!(patch(admin, task, json!({"column_id":foreign})).await, 422);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn task_ids_and_parent_links_are_scoped_to_the_project() {
    let admin = Client::signed_in().await;
    let first = collection(&admin).await;
    let second = collection(&admin).await;
    let task = create(&admin, &first, json!({"title":"Keep"})).await;
    let wrong = individual(&second, &task);
    assert_eq!(admin.get(&wrong).await.status(), 404);
    assert_eq!(patch(&admin, &wrong, json!({"title":"Change"})).await, 404);
    assert_eq!(
        admin.delete(&format!("{wrong}?delete_contents=true")).await,
        404
    );
    let draft = draft(
        &admin,
        &second,
        json!({"title":"Child","parent_id":task["id"]}),
    )
    .await;
    assert_eq!(admin.request("POST", &second, draft).await.status(), 404);
    assert_eq!(admin.read(&individual(&first, &task)).await, task);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn editing_preserves_a_former_members_assignment() {
    let admin = Client::signed_in().await;
    let member = Client::signed_in().await;
    let space = admin.create().await;
    let project = project(&admin, &space, "WEB").await;
    assert_eq!(admin.add(&space, &member, "member").await, 201);
    assert_eq!(admin.add(&project, &member, "member").await, 201);
    let tasks = format!("{project}/tasks");
    let task = create(
        &admin,
        &tasks,
        json!({"title":"First","assignee_id":member.id()}),
    )
    .await;
    let path = individual(&tasks, &task);
    assert_eq!(admin.delete(&member.member_path(&project)).await, 204);
    check_former_assignee(&admin, &path, member.id()).await;
}

async fn check_former_assignee(admin: &Client, path: &str, assignee: Uuid) {
    let edit = json!({"title":"Edited","assignee_id":assignee});
    assert_eq!(patch(admin, path, edit).await, 204);
    let edited = admin.read(path).await;
    assert_eq!(edited["assignee_id"], json!(assignee));
    assert_eq!(edited["title"], "Edited");
    assert_eq!(patch(admin, path, json!({"assignee_id":null})).await, 204);
    assert_eq!(
        patch(admin, path, json!({"assignee_id":assignee})).await,
        422
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn deleting_a_leaf_can_finish_during_a_project_read() {
    let admin = Client::signed_in().await;
    let tasks = collection(&admin).await;
    let task = create(&admin, &tasks, json!({"title":"Leaf"})).await;
    let pool = PgPool::connect(&database_url()).await.expect("database");
    let mut reader = pool.begin().await.expect("reader");
    let project: Uuid = serde_json::from_value(task["project_id"].clone()).expect("project");
    let _ = sqlx::query("SELECT id FROM projects WHERE id=$1 FOR SHARE")
        .bind(project)
        .fetch_one(&mut *reader)
        .await
        .expect("hold project read lock");
    let path = individual(&tasks, &task);
    let deletion = timeout(Duration::from_secs(5), admin.delete(&path)).await;
    reader.rollback().await.expect("release read lock");
    assert_eq!(deletion.expect("independent delete"), 204);
    assert_eq!(admin.get(&path).await.status(), 404);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn invalid_board_locations_do_not_reserve_task_numbers() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "WEB").await;
    let tasks = format!("{project}/tasks");
    let boards = format!("{project}/boards");
    let board = admin.read(&boards).await[0]["id"]
        .as_str()
        .expect("board ID")
        .to_owned();
    let ready = column(&admin, &format!("{boards}/{board}"), "Ready").await;
    for draft in [
        json!({"title":"No column"}),
        json!({"title":"Missing column","board_id":board}),
        json!({"title":"Missing board","column_id":ready}),
        json!({"title":"Wrong board","board_id":Uuid::new_v4(),"column_id":ready}),
    ] {
        assert_eq!(admin.request("POST", &tasks, draft).await.status(), 422);
    }
    let valid = json!({"title":"First","board_id":board,"column_id":ready});
    assert_eq!(create(&admin, &tasks, valid).await["number"], 1);
}

async fn assert_board_child_counts(
    admin: &Client,
    board_tasks_path: &str,
    parent_id: &Value,
    expected: (u64, u64),
) {
    let rows = admin.read(board_tasks_path).await;
    let parent = rows
        .as_array()
        .expect("board task list")
        .iter()
        .find(|row| row["id"] == *parent_id)
        .expect("parent task on board");
    assert_eq!(parent["child_count"], json!(expected.0));
    assert_eq!(parent["completed_child_count"], json!(expected.1));
}

struct ChildCountFixtures {
    tasks_path: String,
    board_tasks_path: String,
    parent: Value,
    open_column: Value,
    done_column: Value,
}

async fn mark_column_complete(admin: &Client, board: &str, col: &Value) {
    let path = format!("{board}/columns/{}", col.as_str().expect("column ID"));
    let cfg = json!({"name": "Done", "is_complete": true});
    assert_eq!(admin.request("PUT", &path, cfg).await.status(), 204);
}

async fn create_child_count_fixtures(admin: &Client) -> ChildCountFixtures {
    let project = project(admin, &admin.create().await, "WEB").await;
    let tasks_path = format!("{project}/tasks");
    let boards = format!("{project}/boards");
    let board_id = admin.read(&boards).await[0]["id"].clone();
    let board = format!("{boards}/{}", board_id.as_str().expect("board ID"));
    let open_column = column(admin, &board, "Open").await;
    let done_column = column(admin, &board, "Done").await;
    mark_column_complete(admin, &board, &done_column).await;
    let body = json!({"title":"Parent","board_id":board_id,"column_id":open_column});
    let parent = create(admin, &tasks_path, body).await;
    ChildCountFixtures {
        tasks_path,
        board_tasks_path: format!("{board}/tasks"),
        parent,
        open_column,
        done_column,
    }
}

async fn create_subtask(admin: &Client, fixture: &ChildCountFixtures, title: &str) -> Value {
    let body = json!({
        "title": title,
        "board_id": fixture.parent["board_id"],
        "column_id": fixture.open_column,
        "parent_id": fixture.parent["id"],
    });
    create(admin, &fixture.tasks_path, body).await
}

async fn move_child(
    admin: &Client,
    fixture: &ChildCountFixtures,
    child: &Value,
    target_column: &Value,
) {
    let path = individual(&fixture.tasks_path, child);
    assert_eq!(
        patch(admin, &path, json!({"column_id": target_column})).await,
        204
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn board_tasks_report_child_and_completed_child_counts() {
    let admin = Client::signed_in().await;
    let fixture = create_child_count_fixtures(&admin).await;
    let parent_id = &fixture.parent["id"];
    let path = &fixture.board_tasks_path;
    assert_board_child_counts(&admin, path, parent_id, (0, 0)).await;
    let first = create_subtask(&admin, &fixture, "First child").await;
    let second = create_subtask(&admin, &fixture, "Second child").await;
    assert_board_child_counts(&admin, path, parent_id, (2, 0)).await;
    move_child(&admin, &fixture, &first, &fixture.done_column).await;
    assert_board_child_counts(&admin, path, parent_id, (2, 1)).await;
    move_child(&admin, &fixture, &second, &fixture.done_column).await;
    assert_board_child_counts(&admin, path, parent_id, (2, 2)).await;
    move_child(&admin, &fixture, &first, &fixture.open_column).await;
    assert_board_child_counts(&admin, path, parent_id, (2, 1)).await;
}
