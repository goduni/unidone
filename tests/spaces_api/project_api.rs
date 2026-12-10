use super::client::{Client, database_url, json_response};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

pub(super) async fn project(client: &Client, space: &str, key: &str) -> String {
    let collection = format!("{space}/projects");
    let created = client
        .request("POST", &collection, json!({"key":key,"name":"Product"}))
        .await;
    let body = json_response(created, 201).await;
    assert_eq!(body["key"], key.trim().to_ascii_uppercase());
    assert_eq!(body["role"], "administrator");
    format!("{collection}/{}", body["id"].as_str().expect("project ID"))
}
async fn action(client: &Client, path: &str) -> u16 {
    client
        .request("POST", path, Value::Null)
        .await
        .status()
        .as_u16()
}

async fn replace(client: &Client, path: &str, details: Value) -> u16 {
    client.request("PUT", path, details).await.status().as_u16()
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn private_project_starts_with_one_empty_board_and_its_creator() {
    let owner = Client::signed_in().await;
    let admin = Client::signed_in().await;
    let space = owner.create().await;
    assert_eq!(owner.add(&space, &admin, "administrator").await, 201);
    let path = project(&admin, &space, " web ").await;
    assert_eq!(owner.get(&path).await.status(), 404);
    assert_eq!(owner.read(&format!("{space}/projects")).await, json!([]));
    let mine = admin.read(&format!("{space}/projects")).await;
    assert_eq!(mine[0], admin.read(&path).await);
    let members = admin.read(&format!("{path}/members")).await;
    assert_eq!(members.as_array().expect("members").len(), 1);
    assert_eq!(members[0]["user_id"], json!(admin.id()));
    check_board(&path).await;
    assert_eq!(admin.delete(&path).await, 204);
}

fn project_id(path: &str) -> Uuid {
    path.rsplit('/')
        .next()
        .expect("ID")
        .parse()
        .expect("project UUID")
}

async fn check_board(path: &str) {
    let pool = PgPool::connect(&database_url())
        .await
        .expect("test database");
    let boards = sqlx::query_as::<_, (String, i64)>("SELECT b.name,count(c.id) FROM boards b LEFT JOIN board_columns c ON c.board_id=b.id WHERE b.project_id=$1 GROUP BY b.id")
        .bind(project_id(path)).fetch_all(&pool).await.expect("project boards");
    assert_eq!(boards, [(String::from("Основная"), 0)]);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn editing_archiving_and_restoring_preserve_identity_and_key() {
    let admin = Client::signed_in().await;
    let space = admin.create().await;
    let path = project(&admin, &space, "WEB").await;
    let bad_avatar = json!({"name":"Platform","description":"Delivery","avatar_url":"/avatar.png"});
    assert_eq!(replace(&admin, &path, bad_avatar).await, 409);
    let settings = json!({"name":"Platform","description":"Delivery"});
    assert_eq!(replace(&admin, &path, settings).await, 204);
    let updated = admin.read(&path).await;
    assert_eq!(updated["description"], "Delivery");
    assert_eq!(updated["avatar_url"], Value::Null);
    assert_eq!(replace(&admin, &path, json!({"name":"  "})).await, 422);
    check_archive(&admin, &path, &space).await;
    assert_eq!(replace(&admin, &path, json!({"name":"Renamed"})).await, 204);
    let cleared = admin.read(&path).await;
    assert_eq!(cleared["archived_at"], Value::Null);
    assert_eq!(cleared["key"], "WEB");
    assert_eq!(cleared["description"], Value::Null);
    assert_eq!(cleared["avatar_url"], Value::Null);
}

async fn check_archive(admin: &Client, path: &str, space: &str) {
    let archive = format!("{path}/archive");
    assert_eq!(action(admin, &archive).await, 204);
    let archived = admin.read(path).await["archived_at"]
        .as_str()
        .expect("archive timestamp")
        .to_owned();
    assert_eq!(action(admin, &archive).await, 204);
    assert_eq!(admin.read(path).await["archived_at"], archived);
    check_archived_writes(admin, path, space).await;
    assert_eq!(action(admin, &format!("{path}/restore")).await, 204);
}

async fn check_archived_writes(admin: &Client, path: &str, space: &str) {
    assert_eq!(replace(admin, path, json!({"name":"Blocked"})).await, 409);
    assert_eq!(admin.add(path, admin, "member").await, 409);
    let duplicate = admin
        .request(
            "POST",
            &format!("{space}/projects"),
            json!({"key":"web","name":"Another"}),
        )
        .await;
    assert_eq!(duplicate.status(), 409);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn project_access_requires_membership_and_respects_space_observer_role() {
    let admin = Client::signed_in().await;
    let colleague = Client::signed_in().await;
    let space = admin.create().await;
    let path = project(&admin, &space, "OPS").await;
    assert_eq!(admin.add(&path, &colleague, "administrator").await, 404);
    assert_eq!(admin.add(&space, &colleague, "member").await, 201);
    assert_eq!(colleague.get(&path).await.status(), 404);
    let collection = format!("{space}/projects");
    assert_eq!(
        colleague
            .request("POST", &collection, json!({"key":"X","name":"X"}))
            .await
            .status(),
        403
    );
    assert_eq!(admin.add(&path, &colleague, "observer").await, 201);
    assert_eq!(admin.add(&path, &colleague, "member").await, 409);
    check_project_roles(&admin, &colleague, &space, &path).await;
}

async fn check_project_roles(admin: &Client, user: &Client, space: &str, path: &str) {
    let target = user.member_path(path);
    assert_eq!(user.read(path).await["role"], "observer");
    assert_eq!(user.delete(path).await, 403);
    assert_eq!(admin.role(&target, "member").await, 204);
    assert_eq!(user.add(path, admin, "member").await, 403);
    assert_eq!(admin.role(&target, "administrator").await, 204);
    check_space_demotion(admin, user, space, path).await;
}

async fn check_space_demotion(admin: &Client, user: &Client, space: &str, path: &str) {
    let target = user.member_path(path);
    assert_eq!(admin.role(&user.member_path(space), "observer").await, 204);
    assert_eq!(user.read(path).await["role"], "observer");
    assert_eq!(user.delete(path).await, 403);
    assert_eq!(admin.delete(&target).await, 204);
    assert_eq!(user.get(path).await.status(), 404);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn last_project_administrator_can_demote_or_remove_themselves() {
    let admin = Client::signed_in().await;
    let space = admin.create().await;
    let first = project(&admin, &space, "ONE").await;
    let second = project(&admin, &space, "TWO").await;
    assert_eq!(admin.role(&admin.member_path(&first), "member").await, 204);
    assert_eq!(admin.delete(&first).await, 403);
    assert_eq!(admin.delete(&admin.member_path(&second)).await, 204);
    assert_eq!(admin.get(&second).await.status(), 404);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn removing_project_contents_requires_confirmation_and_preserves_siblings() {
    let pool = PgPool::connect(&database_url())
        .await
        .expect("test database");
    let owner = Client::signed_in().await;
    let space = owner.create().await;
    let sibling = project(&owner, &space, "KEEP").await;
    for (key, statement) in [
        ("BOARD", ADD_BOARD),
        ("COLUMN", ADD_COLUMN),
        ("TASK", ADD_TASK),
    ] {
        let target = project(&owner, &space, key).await;
        seed_contents(&pool, &target, statement).await;
        assert_eq!(owner.delete(&target).await, 409);
        let confirmed = format!("{target}?delete_contents=true");
        assert_eq!(owner.delete(&confirmed).await, 204);
        assert_eq!(owner.get(&target).await.status(), 404);
    }
    assert_eq!(owner.get(&sibling).await.status(), 200);
}

const ADD_BOARD: &str = "INSERT INTO boards(project_id,name) VALUES($1,'Other')";
const ADD_COLUMN: &str = "INSERT INTO board_columns(board_id,name,position) SELECT id,'Open',0 FROM boards WHERE project_id=$1";
const ADD_TASK:&str = "WITH stage AS (
    INSERT INTO board_columns(board_id,name,position) SELECT id,'Open',0 FROM boards WHERE project_id=$1 RETURNING board_id,id
), task AS (
    INSERT INTO tasks(project_id,number,title,created_by,board_id,column_id)
    SELECT m.project_id,1,'Task',m.user_id,stage.board_id,stage.id FROM project_members m CROSS JOIN stage WHERE m.project_id=$1
    RETURNING id, created_by)
    INSERT INTO task_attachments(task_id,file_name,storage_key,content_type,size_bytes,uploaded_by)
    SELECT id,'file',id::text,'text/plain',1,created_by FROM task";

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn a_custom_board_requires_confirmation_even_when_it_is_the_only_board() {
    let pool = PgPool::connect(&database_url())
        .await
        .expect("test database");
    let admin = Client::signed_in().await;
    let space = admin.create().await;
    let target = project(&admin, &space, "ONLY").await;
    let id = project_id(&target);
    let _ = sqlx::query("DELETE FROM boards WHERE project_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .expect("remove default board");
    let _ = sqlx::query(ADD_BOARD)
        .bind(id)
        .execute(&pool)
        .await
        .expect("add custom board");
    assert_eq!(admin.delete(&target).await, 409);
}

async fn seed_contents(pool: &PgPool, path: &str, statement: &'static str) {
    let _ = sqlx::query(statement)
        .bind(project_id(path))
        .execute(pool)
        .await
        .expect("insert project contents");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn concurrent_creation_reserves_one_key_per_space() {
    let admin = Client::signed_in().await;
    let space = admin.create().await;
    let collection = format!("{space}/projects");
    let (first, second) = tokio::join!(
        admin.request("POST", &collection, json!({"name":"A","key":"APP"})),
        admin.request("POST", &collection, json!({"name":"B","key":"app"}))
    );
    let mut statuses = [first.status().as_u16(), second.status().as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    let other = admin.create().await;
    let sibling = project(&admin, &other, "APP").await;
    let wrong_space = format!("{collection}/{}", project_id(&sibling));
    assert_eq!(admin.get(&wrong_space).await.status(), 404);
    assert_eq!(admin.delete(&wrong_space).await, 404);
    assert_eq!(admin.get(&sibling).await.status(), 200);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn project_key_accepts_one_to_32_ascii_characters() {
    let admin = Client::signed_in().await;
    let space = admin.create().await;
    let longest = format!("a{}", "9".repeat(31));
    for key in ["a", longest.as_str()] {
        let _ = project(&admin, &space, key).await;
    }
    check_invalid_keys(&admin, &space, &longest).await;
}

async fn check_invalid_keys(admin: &Client, space: &str, longest: &str) {
    let collection = format!("{space}/projects");
    let too_long = format!("{longest}9");
    for key in [
        "weiß",
        "weiẞ",
        "Ф",
        "1a",
        "A-B",
        "A B",
        "",
        too_long.as_str(),
    ] {
        let response = admin
            .request("POST", &collection, json!({"key":key,"name":"Project"}))
            .await;
        assert_eq!(response.status(), 422, "{key:?}");
    }
}
