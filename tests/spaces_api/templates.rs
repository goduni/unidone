use super::client::{Client, json_response};
use serde_json::{Value, json};
use std::collections::HashSet;

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn column_templates_and_batch_columns_lifecycle() {
    let owner = Client::signed_in().await;
    let observer = Client::signed_in().await;
    let member = Client::signed_in().await;
    let space = owner.create().await;
    assert_eq!(owner.add(&space, &observer, "observer").await, 201);
    assert_eq!(owner.add(&space, &member, "member").await, 201);
    let project_path = assert_project_created_with_columns(&owner, &space, "CNT").await;
    let duplicate_name = assert_project_created_with_columns(&owner, &space, "CN2").await;
    assert_board_created_and_batch_columns(&owner, &project_path).await;
    assert_same_name_boards_not_interleaved(&owner, &observer, &space, &duplicate_name).await;
    assert_space_templates_crud(&owner, &observer, &space).await;
    assert_project_admin_template_permissions(&owner, &member, &space, &project_path).await;
}

fn sample_columns() -> Value {
    json!([
        {"name": "Ideas", "is_complete": false},
        {"name": "Published", "is_complete": true}
    ])
}

async fn assert_project_created_with_columns(owner: &Client, space: &str, key: &str) -> String {
    let body = json!({"key": key, "name": "Content", "columns": sample_columns()});
    let created = owner
        .request("POST", &format!("{space}/projects"), body)
        .await;
    let project_id = json_response(created, 201).await["id"]
        .as_str()
        .expect("project id")
        .to_owned();
    let project_path = format!("{space}/projects/{project_id}");
    let boards = owner.read(&format!("{project_path}/boards")).await;
    assert_eq!(boards[0]["columns"][0]["name"], "Ideas");
    assert_eq!(boards[0]["columns"][1]["name"], "Published");
    assert_eq!(boards[0]["columns"][1]["is_complete"], true);
    project_path
}

async fn assert_board_created_and_batch_columns(owner: &Client, project_path: &str) {
    let board_body = json!({
        "name": "Sprint",
        "columns": [{"name": "Backlog", "is_complete": false}]
    });
    let res = owner
        .request("POST", &format!("{project_path}/boards"), board_body)
        .await;
    let board = json_response(res, 201).await;
    let board_id = board["id"].as_str().expect("board id");
    assert_eq!(board["columns"].as_array().expect("cols").len(), 1);
    let batch_path = format!("{project_path}/boards/{board_id}/columns/batch");
    assert_batch_skips_duplicates_and_rejects_empty(owner, &batch_path).await;
}

async fn assert_batch_skips_duplicates_and_rejects_empty(owner: &Client, batch_path: &str) {
    let empty = owner
        .request("POST", batch_path, json!({"columns": []}))
        .await;
    assert_eq!(
        json_response(empty, 422).await["code"],
        "invalid_column_batch"
    );
    let batch = json!({
        "columns": [
            {"name": "backlog", "is_complete": false},
            {"name": "In progress", "is_complete": false},
            {"name": "Done", "is_complete": true},
            {"name": "done", "is_complete": true}
        ]
    });
    let applied = json_response(owner.request("POST", batch_path, batch).await, 200).await;
    assert_eq!(applied["added"], 2);
    assert_eq!(applied["skipped"], 2);
}

async fn assert_same_name_boards_not_interleaved(
    owner: &Client,
    observer: &Client,
    space: &str,
    archived_project: &str,
) {
    let url = format!("{space}/column-templates");
    let before = owner.read(&url).await;
    let boards = before["boards"].as_array().expect("boards");
    assert_eq!(boards.len(), 3);
    let unique_ids: HashSet<_> = boards
        .iter()
        .filter_map(|board| board["board_id"].as_str())
        .collect();
    assert_eq!(unique_ids.len(), 3);
    let hidden = observer.read(&url).await;
    assert_eq!(hidden["boards"], json!([]));
    assert_archive_excludes_board(owner, &url, archived_project).await;
}

async fn assert_archive_excludes_board(owner: &Client, url: &str, archived_project: &str) {
    let archive_path = format!("{archived_project}/archive");
    assert_eq!(
        owner
            .request("POST", &archive_path, json!(null))
            .await
            .status(),
        204
    );
    let after = owner.read(url).await;
    assert_eq!(after["boards"].as_array().expect("boards").len(), 2);
}

async fn assert_space_templates_crud(owner: &Client, observer: &Client, space: &str) {
    let url = format!("{space}/column-templates");
    assert_invalid_template_rejected(owner, &url).await;
    let draft = json!({"name": "Content Flow", "columns": sample_columns()});
    assert_eq!(
        observer.request("POST", &url, draft.clone()).await.status(),
        403
    );
    let created = json_response(owner.request("POST", &url, draft.clone()).await, 201).await;
    let template_id = created["id"].as_str().expect("template id").to_owned();
    let conflict = owner.request("POST", &url, draft).await;
    assert_eq!(
        json_response(conflict, 409).await["code"],
        "column_template_name_taken"
    );
    assert_templates_listing_and_delete(owner, observer, &url, &template_id).await;
}

async fn assert_invalid_template_rejected(owner: &Client, url: &str) {
    let blank_name = owner
        .request(
            "POST",
            url,
            json!({"name": "  ", "columns": sample_columns()}),
        )
        .await;
    assert_eq!(
        json_response(blank_name, 422).await["code"],
        "invalid_column_template_name"
    );
    let no_cols = owner
        .request("POST", url, json!({"name": "Empty", "columns": []}))
        .await;
    assert_eq!(
        json_response(no_cols, 422).await["code"],
        "invalid_column_batch"
    );
}

async fn assert_templates_listing_and_delete(
    owner: &Client,
    observer: &Client,
    url: &str,
    template_id: &str,
) {
    let listed: Value = owner.read(url).await;
    assert_eq!(listed["templates"][0]["name"], "Content Flow");
    assert_ne!(listed["boards"].as_array().expect("boards").len(), 0);
    let target = format!("{url}/{template_id}");
    assert_eq!(observer.delete(&target).await, 403);
    assert_eq!(owner.delete(&target).await, 204);
    assert_eq!(owner.delete(&target).await, 404);
}

async fn create_template_id(actor: &Client, url: &str, name: &str) -> String {
    let body = json!({"name": name, "columns": sample_columns()});
    json_response(actor.request("POST", url, body).await, 201).await["id"]
        .as_str()
        .expect("template id")
        .to_owned()
}

async fn assert_project_admin_template_permissions(
    owner: &Client,
    member: &Client,
    space: &str,
    project_path: &str,
) {
    let url = format!("{space}/column-templates");
    let owner_id = create_template_id(owner, &url, "Owner Preset").await;
    let draft = json!({"name": "Project Preset", "columns": sample_columns()});
    assert_eq!(member.request("POST", &url, draft).await.status(), 403);
    assert_eq!(owner.add(project_path, member, "administrator").await, 201);
    let own_id = create_template_id(member, &url, "Project Preset").await;
    assert_eq!(member.delete(&format!("{url}/{owner_id}")).await, 403);
    assert_demoted_observer_blocked(owner, member, space, &own_id).await;
    assert_eq!(owner.delete(&format!("{url}/{own_id}")).await, 204);
}

async fn assert_demoted_observer_blocked(
    owner: &Client,
    member: &Client,
    space: &str,
    own_id: &str,
) {
    assert_eq!(
        owner.role(&member.member_path(space), "observer").await,
        204
    );
    let url = format!("{space}/column-templates");
    let draft = json!({"name": "Demoted Attempt", "columns": sample_columns()});
    assert_eq!(member.request("POST", &url, draft).await.status(), 403);
    let listed = member.read(&url).await;
    let own = listed["templates"]
        .as_array()
        .expect("templates")
        .iter()
        .find(|row| row["id"] == own_id)
        .expect("own template visible");
    assert_eq!(own["can_delete"], false);
    assert_eq!(member.delete(&format!("{url}/{own_id}")).await, 403);
}
