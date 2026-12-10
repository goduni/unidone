use super::{
    client::{Client, database_url, json_response},
    project_api::project,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

const LOCK_TIMEOUT: Duration = Duration::from_secs(3);

async fn initial(admin: &Client, project: &str) -> String {
    let collection = format!("{project}/boards");
    let boards = admin.read(&collection).await;
    assert_eq!(boards[0]["columns"], json!([]));
    assert_eq!(boards[0]["name"], "Основная");
    format!(
        "{collection}/{}",
        boards[0]["id"].as_str().expect("board ID")
    )
}

async fn add(admin: &Client, board: &str, name: &str) -> String {
    let response = admin
        .request("POST", &format!("{board}/columns"), json!({"name":name}))
        .await;
    let body = json_response(response, 201).await;
    format!(
        "{board}/columns/{}",
        body["id"].as_str().expect("column ID")
    )
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn boards_can_be_created_renamed_and_deleted_only_while_empty() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "WEB").await;
    let collection = format!("{project}/boards");
    let created = admin
        .request("POST", &collection, json!({"name":"Frontend"}))
        .await;
    let body = json_response(created, 201).await;
    let path = format!("{collection}/{}", body["id"].as_str().expect("board ID"));
    assert_eq!(body, admin.read(&path).await);
    assert_eq!(body["columns"], json!([]));
    assert_eq!(admin.rename(&path, "Web").await, 204);
    assert_eq!(admin.read(&path).await["name"], "Web");
    assert_eq!(admin.rename(&path, " ").await, 422);
    column_lifecycle(&admin, &path).await;
    assert_eq!(admin.delete(&path).await, 204);
    assert_eq!(admin.get(&path).await.status(), 404);
}

async fn column_lifecycle(admin: &Client, board: &str) {
    let ready = add(admin, board, "Ready").await;
    let review = add(admin, board, "In review").await;
    let columns = &admin.read(board).await["columns"];
    assert_eq!(columns[0]["is_complete"], false);
    reorder_and_edit(admin, &review).await;
    let reordered = &admin.read(board).await["columns"];
    assert_eq!(
        reordered[0],
        json!({"id":columns[1]["id"],"name":"Done","is_complete":true,"position":0})
    );
    assert_eq!(reordered[1]["id"], columns[0]["id"]);
    delete_columns(admin, board, &review, &ready).await;
}

async fn delete_columns(admin: &Client, board: &str, review: &str, ready: &str) {
    assert_eq!(admin.delete(board).await, 409);
    assert_eq!(admin.delete(review).await, 204);
    assert_eq!(admin.read(board).await["columns"][0]["position"], 0);
    assert_eq!(admin.delete(ready).await, 204);
}

async fn reorder_and_edit(admin: &Client, review: &str) {
    let moved = format!("{review}/position");
    assert_eq!(
        admin
            .request("PUT", &moved, json!({"position":0}))
            .await
            .status(),
        204
    );
    assert_eq!(
        admin
            .request("PUT", &moved, json!({"position":2}))
            .await
            .status(),
        422
    );
    let settings = json!({"name":"Done","is_complete":true});
    assert_eq!(admin.request("PUT", review, settings).await.status(), 204);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn board_access_follows_project_role_and_archive_state() {
    let admin = Client::signed_in().await;
    let user = Client::signed_in().await;
    let space = admin.create().await;
    let path = project(&admin, &space, "OPS").await;
    let board = initial(&admin, &path).await;
    assert_eq!(admin.add(&space, &user, "member").await, 201);
    assert_eq!(user.get(&board).await.status(), 404);
    assert_eq!(admin.add(&path, &user, "observer").await, 201);
    assert_eq!(user.get(&board).await.status(), 200);
    assert_eq!(user.rename(&board, "X").await, 403);
    assert_eq!(admin.role(&user.member_path(&path), "member").await, 204);
    assert_eq!(user.delete(&board).await, 403);
    let archive = format!("{path}/archive");
    assert_eq!(
        admin.request("POST", &archive, Value::Null).await.status(),
        204
    );
    assert_eq!(admin.get(&board).await.status(), 200);
    assert_eq!(admin.rename(&board, "X").await, 409);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn concurrent_columns_remain_distinct_and_tasks_protect_their_column() {
    let admin = Client::signed_in().await;
    let space = admin.create().await;
    let project = project(&admin, &space, "APP").await;
    let board = initial(&admin, &project).await;
    let (first, second) = tokio::join!(add(&admin, &board, "A"), add(&admin, &board, "B"));
    assert_ne!(first, second);
    let columns = admin.read(&board).await["columns"].clone();
    assert_eq!(columns.as_array().expect("columns").len(), 2);
    assert_ne!(columns[0]["id"], columns[1]["id"]);
    assert_eq!(columns[0]["position"], 0);
    assert_eq!(columns[1]["position"], 1);
    let id: Uuid = serde_json::from_value(columns[0]["id"].clone()).expect("column ID");
    insert_task(id, admin.id()).await;
    assert_eq!(admin.delete(&format!("{board}/columns/{id}")).await, 409);
    assert_eq!(admin.read(&board).await["columns"], columns);
}

async fn insert_task(column: Uuid, actor: Uuid) {
    let pool = PgPool::connect(&database_url())
        .await
        .expect("test database");
    let _ = sqlx::query("INSERT INTO tasks(project_id,board_id,column_id,number,title,created_by)
        SELECT b.project_id,b.id,c.id,1,'Work',$2 FROM board_columns c JOIN boards b ON b.id=c.board_id WHERE c.id=$1")
        .bind(column).bind(actor).execute(&pool).await.expect("task on board");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn nested_board_and_column_ids_are_scoped_to_their_parent() {
    let admin = Client::signed_in().await;
    let space = admin.create().await;
    let first = project(&admin, &space, "ONE").await;
    let second = project(&admin, &space, "TWO").await;
    let board = initial(&admin, &first).await;
    let sibling = initial(&admin, &second).await;
    let column = add(&admin, &board, "Ready").await;
    let foreign_board = board.replace(&first, &second);
    let foreign_column = column.replace(&board, &sibling);
    assert_eq!(admin.get(&foreign_board).await.status(), 404);
    assert_eq!(admin.rename(&foreign_board, "Wrong").await, 404);
    assert_eq!(admin.delete(&foreign_column).await, 404);
    assert_eq!(admin.read(&board).await["columns"][0]["name"], "Ready");
}

fn path_id(path: &str) -> Uuid {
    path.rsplit('/')
        .next()
        .expect("resource ID")
        .parse()
        .expect("UUID")
}

async fn hold_lock(
    id: Uuid,
    statement: &'static str,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let pool = PgPool::connect(&database_url()).await.expect("database");
    let mut tx = pool.begin().await.expect("transaction");
    let _ = sqlx::query(statement)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .expect("locked row");
    tx
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn nonmember_reads_do_not_wait_for_project_writes() {
    let admin = Client::signed_in().await;
    let user = Client::signed_in().await;
    let space = admin.create().await;
    assert_eq!(admin.add(&space, &user, "member").await, 201);
    let project = project(&admin, &space, "ONE").await;
    let tx = hold_lock(
        path_id(&project),
        "SELECT id FROM projects WHERE id=$1 FOR UPDATE",
    )
    .await;
    let boards = format!("{project}/boards");
    let response = timeout(LOCK_TIMEOUT, user.get(&boards)).await;
    tx.rollback().await.expect("release project");
    assert_eq!(
        response.expect("independent membership check").status(),
        404
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn editing_one_column_is_independent_of_a_locked_sibling() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "ONE").await;
    let board = initial(&admin, &project).await;
    let target = add(&admin, &board, "A").await;
    let sibling = add(&admin, &board, "B").await;
    let tx = hold_lock(
        path_id(&sibling),
        "SELECT id FROM board_columns WHERE id=$1 FOR UPDATE",
    )
    .await;
    let settings = json!({"name":"Done","is_complete":true});
    let response = timeout(
        LOCK_TIMEOUT,
        admin.request("PUT", &target, settings.clone()),
    )
    .await;
    tx.rollback().await.expect("release column");
    assert_eq!(response.expect("independent column edit").status(), 204);
    check_idempotent_edit(&admin, &board, &target, settings).await;
}

async fn check_idempotent_edit(admin: &Client, board: &str, target: &str, settings: Value) {
    let edited = admin.read(board).await;
    assert_eq!(edited["columns"][0]["name"], "Done");
    assert_eq!(edited["columns"][0]["is_complete"], true);
    assert_eq!(admin.request("PUT", target, settings).await.status(), 204);
    assert_eq!(admin.read(board).await, edited);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn moving_last_column_to_front_preserves_neighbour_order() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "ONE").await;
    let board = initial(&admin, &project).await;
    for name in ["A", "B", "C"] {
        let _ = add(&admin, &board, name).await;
    }
    let last = add(&admin, &board, "D").await;
    let position = format!("{last}/position");
    assert_eq!(
        admin
            .request("PUT", &position, json!({"position":0}))
            .await
            .status(),
        204
    );
    assert_moved_order(&admin.read(&board).await);
}

fn assert_moved_order(stored: &Value) {
    let columns = stored["columns"].as_array().expect("columns");
    let ordered: Vec<_> = columns
        .iter()
        .map(|column| (&column["name"], &column["position"]))
        .collect();
    assert_eq!(
        json!(ordered),
        json!([["D", 0], ["A", 1], ["B", 2], ["C", 3]])
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn concurrent_partial_column_changes_preserve_both_fields() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "COL").await;
    let board = initial(&admin, &project).await;
    let column = add(&admin, &board, "Original").await;
    let (rename, finish) = tokio::join!(
        admin.request("PATCH", &column, json!({"name":"Ready"})),
        admin.request("PATCH", &column, json!({"is_complete":true}))
    );
    assert_eq!(rename.status(), 204);
    assert_eq!(finish.status(), 204);
    let stored_board = admin.read(&board).await;
    assert_eq!(stored_board["columns"][0]["name"], "Ready");
    assert_eq!(stored_board["columns"][0]["is_complete"], true);
}
