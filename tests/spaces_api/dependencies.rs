use super::{
    client::{Client, json_response},
    project_api::project,
};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
enum ColKind {
    Open,
    Done,
}

#[derive(Clone, Copy)]
enum BlockedState {
    Blocked,
    Clear,
}

impl BlockedState {
    const fn as_bool(self) -> bool {
        matches!(self, Self::Blocked)
    }
}

struct DepFixture {
    space: String,
    project: String,
    board_id: String,
    open_col: String,
    done_col: String,
}

impl DepFixture {
    async fn setup(client: &Client, key: &str) -> Self {
        let space = client.create().await;
        let project_path = project(client, &space, key).await;
        let board = &client.read(&format!("{project_path}/boards")).await[0];
        let board_id = board["id"].as_str().expect("board id").to_owned();
        let board_path = format!("{project_path}/boards/{board_id}");
        let open_col = add_column(client, &board_path, "Open", ColKind::Open).await;
        let done_col = add_column(client, &board_path, "Done", ColKind::Done).await;
        Self {
            space,
            project: project_path,
            board_id,
            open_col,
            done_col,
        }
    }

    async fn create_task(&self, client: &Client, title: &str) -> Value {
        let body = json!({
            "title": title,
            "board_id": self.board_id,
            "column_id": self.open_col,
        });
        let url = format!("{}/tasks", self.project);
        json_response(client.request("POST", &url, body).await, 201).await
    }

    fn task_url(&self, task: &Value) -> String {
        let id = task["id"].as_str().expect("task id");
        format!("{}/tasks/{id}", self.project)
    }

    fn deps_url(&self, task: &Value) -> String {
        format!("{}/dependencies", self.task_url(task))
    }
}

async fn add_column(client: &Client, board_path: &str, name: &str, kind: ColKind) -> String {
    let url = format!("{board_path}/columns");
    let body = json!({"name": name, "is_complete": matches!(kind, ColKind::Done)});
    let created = json_response(client.request("POST", &url, body).await, 201).await;
    created["id"].as_str().expect("column id").to_owned()
}

async fn link_ok(
    client: &Client,
    fixture: &DepFixture,
    blocker: &Value,
    dependent: &Value,
) -> Value {
    let body = json!({"blocker_id": blocker["id"]});
    let response = client
        .request("POST", &fixture.deps_url(dependent), body)
        .await;
    json_response(response, 200).await
}

async fn assert_cycle(client: &Client, fixture: &DepFixture, blocker: &Value, dependent: &Value) {
    let body = json!({"blocker_id": blocker["id"]});
    let response = client
        .request("POST", &fixture.deps_url(dependent), body)
        .await;
    let problem = json_response(response, 409).await;
    assert_eq!(problem["code"], "dependency_cycle");
}

async fn move_task(client: &Client, fixture: &DepFixture, task: &Value, column_id: &str) {
    let body = json!({"column_id": column_id});
    let status = client
        .request("PATCH", &fixture.task_url(task), body)
        .await
        .status();
    assert_eq!(status, 204);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn rest_dependencies_prevent_cycles_and_track_is_blocked_and_activity() {
    let owner = Client::signed_in().await;
    let fixture = DepFixture::setup(&owner, "DEP").await;
    let first = fixture.create_task(&owner, "Task A").await;
    let second = fixture.create_task(&owner, "Task B").await;
    let third = fixture.create_task(&owner, "Task C").await;
    assert_eq!(first["blocked_by"], json!([]));
    assert_eq!(first["blocks"], json!([]));
    assert_eq!(first["is_blocked"], false);
    verify_cycles(&owner, &fixture, (&first, &second, &third)).await;
    verify_completion_unblocks(&owner, &fixture, &first, &second).await;
    verify_activity_and_delete(&owner, &fixture, &first, &second).await;
}

async fn verify_cycles(owner: &Client, fixture: &DepFixture, tasks: (&Value, &Value, &Value)) {
    let (first, second, third) = tasks;
    assert_cycle(owner, fixture, first, first).await;
    let linked = link_ok(owner, fixture, first, second).await;
    assert_eq!(
        linked["blocked_by"].as_array().expect("blocked_by").len(),
        1
    );
    assert_eq!(linked["blocked_by"][0]["id"], first["id"]);
    let repeated = link_ok(owner, fixture, first, second).await;
    assert_eq!(repeated["blocked_by"].as_array().expect("idem").len(), 1);
    assert_cycle(owner, fixture, second, first).await;
    let _ = link_ok(owner, fixture, second, third).await;
    assert_cycle(owner, fixture, third, first).await;
    assert_diamond_allowed(owner, fixture, first, third).await;
    assert_blocked_flags(owner, fixture, first, second).await;
}

async fn assert_diamond_allowed(
    owner: &Client,
    fixture: &DepFixture,
    first: &Value,
    third: &Value,
) {
    let diamond = link_ok(owner, fixture, first, third).await;
    assert_eq!(diamond["blocked_by"].as_array().expect("diamond").len(), 2);
}

async fn assert_blocked_flags(owner: &Client, fixture: &DepFixture, first: &Value, second: &Value) {
    let detail_first = owner.read(&fixture.task_url(first)).await;
    let detail_second = owner.read(&fixture.task_url(second)).await;
    assert_eq!(detail_first["is_blocked"], false);
    assert_eq!(detail_first["blocks"][0]["id"], second["id"]);
    assert_eq!(detail_second["is_blocked"], true);
    assert_eq!(detail_second["blocked_by"][0]["id"], first["id"]);
    assert_board_and_search_blocked(owner, fixture, second, BlockedState::Blocked).await;
}

async fn assert_board_and_search_blocked(
    owner: &Client,
    fixture: &DepFixture,
    task: &Value,
    expected: BlockedState,
) {
    let board_url = format!("{}/boards/{}/tasks", fixture.project, fixture.board_id);
    let board_rows = owner.read(&board_url).await;
    let row = board_rows
        .as_array()
        .expect("board rows")
        .iter()
        .find(|candidate| candidate["id"] == task["id"])
        .expect("task in board");
    assert_eq!(row["is_blocked"], expected.as_bool());
    let search_url = format!("{}/task-search?q=Task%20B", fixture.space);
    let hits = owner.read(&search_url).await;
    assert_eq!(hits[0]["is_blocked"], expected.as_bool());
}

async fn verify_completion_unblocks(
    owner: &Client,
    fixture: &DepFixture,
    first: &Value,
    second: &Value,
) {
    move_task(owner, fixture, first, &fixture.done_col).await;
    let detail_second = owner.read(&fixture.task_url(second)).await;
    assert_eq!(detail_second["is_blocked"], false);
    assert_eq!(detail_second["blocked_by"][0]["is_complete"], true);
    assert_board_and_search_blocked(owner, fixture, second, BlockedState::Clear).await;
    move_task(owner, fixture, first, &fixture.open_col).await;
    assert_eq!(
        owner.read(&fixture.task_url(second)).await["is_blocked"],
        true
    );
}

async fn verify_activity_and_delete(
    owner: &Client,
    fixture: &DepFixture,
    first: &Value,
    second: &Value,
) {
    let first_id = first["id"].as_str().expect("first id");
    let remove_url = format!("{}/{first_id}", fixture.deps_url(second));
    assert_eq!(owner.delete(&remove_url).await, 204);
    let after = owner.read(&fixture.task_url(second)).await;
    assert_eq!(after["is_blocked"], false);
    assert_eq!(after["blocked_by"], json!([]));
    assert_dependency_activities(owner, fixture, second).await;
}

async fn assert_dependency_activities(owner: &Client, fixture: &DepFixture, task: &Value) {
    let history = owner
        .read(&format!("{}/activity", fixture.task_url(task)))
        .await;
    let kinds: Vec<_> = history["activities"]
        .as_array()
        .expect("activities")
        .iter()
        .map(|row| row["kind"].as_str().expect("kind"))
        .collect();
    assert!(kinds.contains(&"dependency_added"), "kinds: {kinds:?}");
    assert!(kinds.contains(&"dependency_removed"), "kinds: {kinds:?}");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn dependencies_enforce_project_isolation_roles_archive_and_cascade() {
    let owner = Client::signed_in().await;
    let observer = Client::signed_in().await;
    let fixture = DepFixture::setup(&owner, "SEC").await;
    let other_project = project(&owner, &fixture.space, "OTH").await;
    let first = fixture.create_task(&owner, "Primary").await;
    let second = fixture.create_task(&owner, "Secondary").await;
    assert_cross_project_isolated(&owner, &fixture, &other_project, &first).await;
    assert_observer_read_only((&owner, &observer), &fixture, (&first, &second)).await;
    assert_cascade_and_archive(&owner, &fixture, &first, &second).await;
}

async fn assert_cross_project_isolated(
    owner: &Client,
    fixture: &DepFixture,
    other_project: &str,
    first: &Value,
) {
    let foreign = create_foreign_task(owner, other_project).await;
    let body = json!({"blocker_id": foreign["id"]});
    let bad = owner.request("POST", &fixture.deps_url(first), body).await;
    assert_eq!(bad.status(), 404);
}

async fn create_foreign_task(owner: &Client, other_project: &str) -> Value {
    let board = &owner.read(&format!("{other_project}/boards")).await[0];
    let board_id = board["id"].as_str().expect("other board");
    let board_path = format!("{other_project}/boards/{board_id}");
    let col = add_column(owner, &board_path, "Open", ColKind::Open).await;
    let payload = json!({"title": "Foreign", "board_id": board_id, "column_id": col});
    let res = owner
        .request("POST", &format!("{other_project}/tasks"), payload)
        .await;
    json_response(res, 201).await
}

async fn assert_observer_read_only(
    actors: (&Client, &Client),
    fixture: &DepFixture,
    pair: (&Value, &Value),
) {
    let (owner, observer) = actors;
    let (first, second) = pair;
    assert_eq!(owner.add(&fixture.space, observer, "member").await, 201);
    assert_eq!(owner.add(&fixture.project, observer, "observer").await, 201);
    let _ = link_ok(owner, fixture, first, second).await;
    assert_eq!(
        observer.read(&fixture.task_url(second)).await["is_blocked"],
        true
    );
    let body = json!({"blocker_id": second["id"]});
    let denied_add = observer
        .request("POST", &fixture.deps_url(first), body)
        .await;
    assert_eq!(denied_add.status(), 403);
    let first_id = first["id"].as_str().expect("first id");
    let del_url = format!("{}/{first_id}", fixture.deps_url(second));
    assert_eq!(observer.delete(&del_url).await, 403);
}

async fn assert_cascade_and_archive(
    owner: &Client,
    fixture: &DepFixture,
    first: &Value,
    second: &Value,
) {
    assert_eq!(owner.delete(&fixture.task_url(first)).await, 204);
    let unblocked = owner.read(&fixture.task_url(second)).await;
    assert_eq!(unblocked["is_blocked"], false);
    assert_eq!(unblocked["blocked_by"], json!([]));
    let third = fixture.create_task(owner, "Third").await;
    let archive_url = format!("{}/archive", fixture.project);
    let archived = owner.request("POST", &archive_url, Value::Null).await;
    assert_eq!(archived.status(), 204);
    let body = json!({"blocker_id": third["id"]});
    let rejected = owner.request("POST", &fixture.deps_url(second), body).await;
    assert_eq!(rejected.status(), 409);
}
