use super::{Agent, Client, json_response, project};
use serde_json::{Value, json};
use uuid::Uuid;

struct ProjectColumns {
    path: String,
    project_id: String,
    board_id: String,
    open_col: String,
    done_col: String,
}

async fn setup_project(client: &Client, space: &str, key: &str) -> ProjectColumns {
    let path = project(client, space, key).await;
    let project_id = path.rsplit('/').next().expect("project id").to_owned();
    let boards = client.read(&format!("{path}/boards")).await;
    let board_id = boards[0]["id"].as_str().expect("board id").to_owned();
    let open_col = add_column(client, &path, &board_id, json!({"name": "Open"})).await;
    let done = json!({"name": "Done", "is_complete": true});
    let done_col = add_column(client, &path, &board_id, done).await;
    ProjectColumns {
        path,
        project_id,
        board_id,
        open_col,
        done_col,
    }
}

async fn add_column(client: &Client, project_path: &str, board_id: &str, payload: Value) -> String {
    let url = format!("{project_path}/boards/{board_id}/columns");
    let created = json_response(client.request("POST", &url, payload).await, 201).await;
    created["id"].as_str().expect("column id").to_owned()
}

async fn add_task(client: &Client, target: &ProjectColumns, mut payload: Value) -> Value {
    let tasks_url = format!("{}/tasks", target.path);
    payload["board_id"] = json!(target.board_id);
    json_response(client.request("POST", &tasks_url, payload).await, 201).await
}

fn task_ids(rows: &Value) -> Vec<&str> {
    rows.as_array()
        .expect("task array")
        .iter()
        .map(|row| row["id"].as_str().expect("task id"))
        .collect()
}

fn task_keys(rows: &Value) -> Vec<&str> {
    rows.as_array()
        .expect("task array")
        .iter()
        .map(|row| row["task_key"].as_str().expect("task key"))
        .collect()
}

fn id_of(task: &Value) -> &str {
    task["id"].as_str().expect("task id")
}

struct MyTasksProjects {
    alp: ProjectColumns,
    arc: ProjectColumns,
    sec: ProjectColumns,
    bet: ProjectColumns,
}

struct MyTasksFixture {
    peer: Client,
    space_one_id: String,
    alp: ProjectColumns,
    sec: ProjectColumns,
    urgent_undated: Value,
    low_soon: Value,
    high_later: Value,
    done_task: Value,
}

async fn add_member_ok(owner: &Client, target: &str, peer: &Client) {
    assert_eq!(owner.add(target, peer, "member").await, 201);
}

async fn setup_my_tasks_projects(
    owner: &Client,
    peer: &Client,
    space_one: &str,
    space_two: &str,
) -> MyTasksProjects {
    let alp = setup_project(owner, space_one, "ALP").await;
    let arc = setup_project(owner, space_one, "ARC").await;
    let sec = setup_project(owner, space_one, "SEC").await;
    let bet = setup_project(owner, space_two, "BET").await;
    for path in [&alp.path, &arc.path, &bet.path] {
        add_member_ok(owner, path, peer).await;
    }
    MyTasksProjects { alp, arc, sec, bet }
}

async fn build_my_tasks_fixture() -> MyTasksFixture {
    let owner = Client::signed_in().await;
    let peer = Client::signed_in().await;
    let space_one = owner.create().await;
    let space_two = owner.create().await;
    add_member_ok(&owner, &space_one, &peer).await;
    add_member_ok(&owner, &space_two, &peer).await;
    let projects = setup_my_tasks_projects(&owner, &peer, &space_one, &space_two).await;
    seed_my_tasks(&owner, peer, &space_one, projects).await
}

async fn seed_alp_tasks(owner: &Client, alp: &ProjectColumns, peer_id: Uuid) -> [Value; 3] {
    let urgent = json!({"title": "Urgent undated", "column_id": alp.open_col, "priority": "urgent", "assignee_id": peer_id});
    let low = json!({"title": "Low soon", "column_id": alp.open_col, "priority": "low", "assignee_id": peer_id, "due_at": "2099-01-01T10:00:00Z"});
    let done = json!({"title": "Finished task", "column_id": alp.done_col, "priority": "high", "assignee_id": peer_id});
    let other = json!({"title": "Owner task", "column_id": alp.open_col, "priority": "urgent", "assignee_id": owner.id()});
    let unassigned =
        json!({"title": "Unassigned task", "column_id": alp.open_col, "priority": "high"});
    let seeded = [
        add_task(owner, alp, urgent).await,
        add_task(owner, alp, low).await,
        add_task(owner, alp, done).await,
    ];
    let _ = add_task(owner, alp, other).await;
    let _ = add_task(owner, alp, unassigned).await;
    seeded
}

async fn seed_archived_and_secret(owner: &Client, projects: &MyTasksProjects, peer_id: Uuid) {
    let archived = json!({"title": "Archived task", "column_id": projects.arc.open_col, "priority": "urgent", "assignee_id": peer_id});
    let _ = add_task(owner, &projects.arc, archived).await;
    let archive_url = format!("{}/archive", projects.arc.path);
    assert_eq!(
        owner
            .request("POST", &archive_url, Value::Null)
            .await
            .status(),
        204
    );
    let secret = json!({"title": "Secret task", "column_id": projects.sec.open_col, "priority": "urgent", "assignee_id": owner.id()});
    let _ = add_task(owner, &projects.sec, secret).await;
}

async fn seed_my_tasks(
    owner: &Client,
    peer: Client,
    space_one: &str,
    projects: MyTasksProjects,
) -> MyTasksFixture {
    let [urgent_undated, low_soon, done_task] =
        seed_alp_tasks(owner, &projects.alp, peer.id()).await;
    let high = json!({"title": "High later", "column_id": projects.bet.open_col, "priority": "high", "assignee_id": peer.id(), "due_at": "2099-06-01T10:00:00Z"});
    let high_later = add_task(owner, &projects.bet, high).await;
    seed_archived_and_secret(owner, &projects, peer.id()).await;
    MyTasksFixture {
        peer,
        space_one_id: space_one.rsplit('/').next().expect("space id").to_owned(),
        alp: projects.alp,
        sec: projects.sec,
        urgent_undated,
        low_soon,
        high_later,
        done_task,
    }
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn my_tasks_spans_spaces_excludes_archived_and_respects_project_isolation() {
    let fixture = build_my_tasks_fixture().await;
    assert_my_tasks_default(&fixture).await;
    assert_my_tasks_filters(&fixture).await;
    assert_my_tasks_pagination_and_isolation(&fixture).await;
}

async fn assert_my_tasks_default(fixture: &MyTasksFixture) {
    let page = fixture.peer.read("/api/my-tasks").await;
    let expected = vec![
        id_of(&fixture.urgent_undated),
        id_of(&fixture.high_later),
        id_of(&fixture.low_soon),
    ];
    assert_eq!(page["has_more"], false);
    assert_eq!(task_ids(&page["tasks"]), expected);
    assert_my_task_shape(&page["tasks"][0], fixture);
}

fn assert_my_task_shape(first: &Value, fixture: &MyTasksFixture) {
    let expected = json!({
        "id": fixture.urgent_undated["id"],
        "reference": "ALP-1",
        "title": "Urgent undated",
        "space_id": fixture.space_one_id,
        "project_id": fixture.alp.project_id,
        "project_name": "Product",
        "board_id": fixture.alp.board_id,
        "status_name": "Open",
        "is_complete": false,
        "priority": "urgent",
        "due_at": Value::Null,
        "assignee_id": fixture.peer.id(),
    });
    assert_eq!(*first, expected);
}

async fn assert_my_tasks_filters(fixture: &MyTasksFixture) {
    let by_due = fixture.peer.read("/api/my-tasks?sort=due_at").await;
    let due_expected = vec![
        id_of(&fixture.low_soon),
        id_of(&fixture.high_later),
        id_of(&fixture.urgent_undated),
    ];
    assert_eq!(task_ids(&by_due["tasks"]), due_expected);
    let by_priority = fixture.peer.read("/api/my-tasks?priority=high").await;
    assert_eq!(
        task_ids(&by_priority["tasks"]),
        vec![id_of(&fixture.high_later)]
    );
    assert_my_tasks_project_and_complete(fixture).await;
}

async fn assert_my_tasks_project_and_complete(fixture: &MyTasksFixture) {
    let project_url = format!("/api/my-tasks?project={}", fixture.alp.project_id);
    let by_project = fixture.peer.read(&project_url).await;
    assert_eq!(by_project["tasks"].as_array().expect("tasks").len(), 2);
    let completed = fixture.peer.read("/api/my-tasks?is_complete=true").await;
    assert_eq!(
        task_ids(&completed["tasks"]),
        vec![id_of(&fixture.done_task)]
    );
}

async fn assert_my_tasks_pagination_and_isolation(fixture: &MyTasksFixture) {
    let page_one = fixture.peer.read("/api/my-tasks?limit=2&offset=0").await;
    assert_eq!(page_one["tasks"].as_array().expect("page 1").len(), 2);
    assert_eq!(page_one["has_more"], true);
    let page_two = fixture.peer.read("/api/my-tasks?limit=2&offset=2").await;
    assert_eq!(page_two["tasks"].as_array().expect("page 2").len(), 1);
    assert_eq!(page_two["has_more"], false);
    let hidden_url = format!("/api/my-tasks?project={}", fixture.sec.project_id);
    assert_eq!(fixture.peer.read(&hidden_url).await["tasks"], json!([]));
}

struct SpaceSearchFixture {
    owner: Agent,
    peer: Agent,
    space_id: String,
    space_path: String,
    pub_board_id: String,
    peer_open: Value,
    peer_done: Value,
    owner_pub: Value,
}

async fn seed_space_search_tasks(
    owner: &Agent,
    peer: &Agent,
    pub_proj: &ProjectColumns,
    hid_proj: &ProjectColumns,
) -> [Value; 3] {
    let p_open = json!({"title": "Peer open", "column_id": pub_proj.open_col, "priority": "high", "assignee_id": peer.client.id(), "due_at": "2099-03-01T10:00:00Z"});
    let p_done = json!({"title": "Peer done", "column_id": pub_proj.done_col, "priority": "low", "assignee_id": peer.client.id()});
    let o_pub = json!({"title": "Owner urgent", "column_id": pub_proj.open_col, "priority": "urgent", "assignee_id": owner.client.id()});
    let o_hid = json!({"title": "Hidden urgent", "column_id": hid_proj.open_col, "priority": "urgent", "assignee_id": owner.client.id()});
    let _ = add_task(&owner.client, hid_proj, o_hid).await;
    [
        add_task(&owner.client, pub_proj, p_open).await,
        add_task(&owner.client, pub_proj, p_done).await,
        add_task(&owner.client, pub_proj, o_pub).await,
    ]
}

async fn build_space_search_fixture() -> SpaceSearchFixture {
    let (owner, peer) = (Agent::connect().await, Agent::connect().await);
    let space_path = owner.client.create().await;
    add_member_ok(&owner.client, &space_path, &peer.client).await;
    let pub_proj = setup_project(&owner.client, &space_path, "PUB").await;
    let hid_proj = setup_project(&owner.client, &space_path, "HID").await;
    add_member_ok(&owner.client, &pub_proj.path, &peer.client).await;
    let [peer_open, peer_done, owner_pub] =
        seed_space_search_tasks(&owner, &peer, &pub_proj, &hid_proj).await;
    SpaceSearchFixture {
        owner,
        peer,
        space_id: space_path.rsplit('/').next().expect("space id").to_owned(),
        space_path,
        pub_board_id: pub_proj.board_id,
        peer_open,
        peer_done,
        owner_pub,
    }
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn space_search_http_and_mcp_filters_enforce_visibility() {
    let fixture = build_space_search_fixture().await;
    assert_http_space_search(&fixture).await;
    assert_mcp_space_search(&fixture).await;
    assert_mcp_visibility_isolation(&fixture).await;
}

async fn assert_http_space_search(fixture: &SpaceSearchFixture) {
    let open_url = format!(
        "{}/task-search?mine=true&is_complete=false",
        fixture.space_path
    );
    let mine_open = fixture.peer.client.read(&open_url).await;
    assert_eq!(task_ids(&mine_open), vec![id_of(&fixture.peer_open)]);
    assert_eq!(mine_open[0]["board_id"], fixture.pub_board_id);
    assert_eq!(mine_open[0]["status_name"], "Open");
    assert_eq!(mine_open[0]["priority"], "high");
    assert_http_done_and_urgent(fixture).await;
}

async fn assert_http_done_and_urgent(fixture: &SpaceSearchFixture) {
    let done_url = format!(
        "{}/task-search?assignee_id={}&is_complete=true",
        fixture.space_path,
        fixture.peer.client.id()
    );
    let mine_done = fixture.peer.client.read(&done_url).await;
    assert_eq!(task_ids(&mine_done), vec![id_of(&fixture.peer_done)]);
    let urgent_url = format!("{}/task-search?priority=urgent", fixture.space_path);
    let peer_urgent = fixture.peer.client.read(&urgent_url).await;
    assert_eq!(task_ids(&peer_urgent), vec![id_of(&fixture.owner_pub)]);
}

async fn assert_mcp_space_search(fixture: &SpaceSearchFixture) {
    let legacy = fixture
        .peer
        .success("search_space_tasks", json!({"space_id": fixture.space_id}))
        .await;
    assert_eq!(legacy["tasks"].as_array().expect("legacy tasks").len(), 3);
    let filter_args = json!({
        "space_id": fixture.space_id, "assignee_id": fixture.peer.client.id(),
        "is_complete": false, "sort": "priority"
    });
    let peer_open = fixture
        .peer
        .success("search_space_tasks", filter_args)
        .await;
    assert_eq!(task_keys(&peer_open["tasks"]), vec!["PUB-1"]);
    assert_eq!(peer_open["tasks"][0]["board_id"], fixture.pub_board_id);
    assert_eq!(peer_open["tasks"][0]["status_name"], "Open");
    assert_eq!(peer_open["tasks"][0]["is_complete"], false);
    assert_eq!(peer_open["tasks"][0]["priority"], "high");
}

async fn assert_mcp_visibility_isolation(fixture: &SpaceSearchFixture) {
    let done_args = json!({
        "space_id": fixture.space_id, "assignee_id": fixture.peer.client.id(), "is_complete": true
    });
    let peer_done = fixture.peer.success("search_space_tasks", done_args).await;
    assert_eq!(task_keys(&peer_done["tasks"]), vec!["PUB-2"]);
    let urgent = json!({"space_id": fixture.space_id, "priority": "urgent"});
    let peer_urgent = fixture.peer.success("search_space_tasks", urgent).await;
    assert_eq!(task_keys(&peer_urgent["tasks"]), vec!["PUB-3"]);
    assert_mcp_owner_sees_hidden(fixture).await;
}

async fn assert_mcp_owner_sees_hidden(fixture: &SpaceSearchFixture) {
    let owner_args =
        json!({"space_id": fixture.space_id, "priority": "urgent", "sort": "priority"});
    let owner_urgent = fixture
        .owner
        .success("search_space_tasks", owner_args)
        .await;
    let count = owner_urgent["tasks"].as_array().expect("owner").len();
    assert_eq!(count, 2);
}
