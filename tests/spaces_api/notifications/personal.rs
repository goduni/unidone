use super::{
    Client, Duration, INBOX, REMINDERS, Team, at, count, draft, json_response, post, project,
    sleep, timeout, wait_notice,
};
use serde_json::{Value, json};

const DEADLINES: &str = "/api/task-deadlines";

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn standalone_reminder_belongs_to_its_owner_without_a_space() {
    let owner = Client::signed_in().await;
    let other = Client::signed_in().await;
    let create = json!({"operation":"create","title":"  Позвонить  ","note":"После обеда","remind_at":at(600)});
    let id = post(&owner, REMINDERS, create).await["reminder_id"].clone();
    check_personal_row(&owner, &id).await;
    check_delivery(&owner, &other, id).await;
}
async fn check_personal_row(owner: &Client, id: &Value) {
    let list = owner.read(REMINDERS).await;
    let row = &list["reminders"][0];
    assert_eq!(&row["id"], id);
    assert_eq!(row["title"], "Позвонить");
    for field in ["task_key", "space_id", "task_id"] {
        assert_eq!(row.get(field), Some(&Value::Null));
    }
}
async fn check_delivery(owner: &Client, other: &Client, id: Value) {
    assert_eq!(other.read(REMINDERS).await["reminders"], json!([]));
    let cancel = json!({"operation":"cancel","reminder_id":id});
    let move_time = json!({"operation":"reschedule","reminder_id":id,"remind_at":at(2)});
    for command in [cancel, move_time.clone()] {
        assert_eq!(
            other.request("POST", REMINDERS, command).await.status(),
            404
        );
    }
    let _ = post(owner, REMINDERS, move_time).await;
    delivered_once(owner, other).await;
}
async fn delivered_once(owner: &Client, other: &Client) {
    let notice = wait_notice(owner, "personal_reminder").await;
    assert_eq!(notice["details"]["title"], "Позвонить");
    assert_eq!(notice["details"]["note"], "После обеда");
    assert!(notice["details"].get("task_id").is_none());
    assert!(notice["space_id"].is_null() && notice["project_id"].is_null());
    assert_eq!(count(&owner.read(INBOX).await, "personal_reminder"), 1);
    assert_eq!(other.read(INBOX).await["notifications"], json!([]));
    assert_eq!(owner.read(REMINDERS).await["reminders"], json!([]));
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn personal_reminders_require_subject_or_complete_task_and_keep_scopes_separate() {
    let team = Team::new().await;
    invalid_schedules(&team).await;
    separate_scopes(&team).await;
}
async fn invalid_schedules(team: &Team) {
    for fields in [
        json!({}),
        json!({"title":"  "}),
        json!({"title":"X","task_key":"NTF-1"}),
        json!({"title":"X","space_id":team.space.rsplit('/').next()}),
    ] {
        let mut cmd = fields;
        cmd["operation"] = json!("create");
        cmd["remind_at"] = json!(at(600));
        assert_eq!(
            team.peer.request("POST", REMINDERS, cmd).await.status(),
            422
        );
    }
}
async fn separate_scopes(team: &Team) {
    let personal = post(
        &team.peer,
        REMINDERS,
        json!({"operation":"create","title":"Личное","remind_at":at(600)}),
    )
    .await;
    let linked = team.remind(600, None).await;
    let space = team.space.rsplit('/').next().expect("space");
    let filtered = team
        .peer
        .read(&format!("{REMINDERS}?space_id={space}&task_key=NTF-1"))
        .await;
    assert_eq!(filtered["reminders"].as_array().expect("list").len(), 1);
    assert_eq!(filtered["reminders"][0]["id"], linked);
    revoke_linked(team, personal).await;
}
async fn revoke_linked(team: &Team, personal: Value) {
    assert_eq!(
        team.owner
            .delete(&team.peer.member_path(&team.project))
            .await,
        204
    );
    let pending = team.peer.read(REMINDERS).await;
    assert_eq!(pending["reminders"].as_array().expect("list").len(), 1);
    assert_eq!(pending["reminders"][0]["id"], personal["reminder_id"]);
    let _ = post(
        &team.peer,
        REMINDERS,
        json!({"operation":"cancel","reminder_id":personal["reminder_id"]}),
    )
    .await;
    assert_eq!(team.peer.read(REMINDERS).await["reminders"], json!([]));
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn task_deadlines_respect_scope_completion_and_solo_projects() {
    let team = Team::new().await;
    let solo_project = project(&team.owner, &team.space, "SOLO").await;
    add_bot_to_project(&team.owner, &team.space, &solo_project).await;
    archive_project_with_due_task(&team.owner, &team.space).await;
    let solo_task = create_due_task(&team.owner, &solo_project, "Solo due", at(3600)).await;
    let team_unassigned =
        create_due_task(&team.owner, &team.project, "Team unassigned", at(7200)).await;
    team.patch(json!({"due_at": at(-3600)})).await;
    check_deadline_scopes(&team, &solo_task, &team_unassigned).await;
    check_deadline_errors(&team.owner).await;
    check_deadline_clearing(&team, &solo_project, &solo_task).await;
}

async fn add_bot_to_project(owner: &Client, space: &str, project_path: &str) {
    let login = format!("bot-{}", uuid::Uuid::new_v4().simple());
    let payload = json!({"login": login, "name": "Helper Bot"});
    let created = owner.request("POST", "/api/auth/bots", payload).await;
    let body = json!({"login": json_response(created, 201).await["login"], "role": "member"});
    for path in [
        format!("{space}/members"),
        format!("{project_path}/members"),
    ] {
        let added = owner.request("POST", &path, body.clone()).await;
        assert_eq!(added.status(), 201);
    }
}

async fn archive_project_with_due_task(owner: &Client, space: &str) {
    let archived = project(owner, space, "ARCH").await;
    let _ = create_due_task(owner, &archived, "Archived due", at(1800)).await;
    let res = owner
        .request("POST", &format!("{archived}/archive"), json!({}))
        .await;
    assert_eq!(res.status(), 204);
}

async fn create_due_task(
    actor: &Client,
    project_path: &str,
    title: &str,
    due_at: String,
) -> String {
    let collection = format!("{project_path}/tasks");
    let body = draft(
        actor,
        &collection,
        json!({"title": title, "due_at": due_at}),
    )
    .await;
    json_response(actor.request("POST", &collection, body).await, 201).await["id"]
        .as_str()
        .expect("task ID")
        .to_owned()
}

async fn check_deadline_scopes(team: &Team, solo_task: &str, team_unassigned: &str) {
    let team_id = team.task.rsplit('/').next().expect("team task ID");
    let all_url = format!("{DEADLINES}?scope=all");
    let mine = team.owner.read(DEADLINES).await;
    assert_eq!(mine["truncated"], false);
    assert_eq!(mine["tasks"][0]["id"], solo_task);
    assert_eq!(mine["tasks"][0]["reference"], "SOLO-1");
    assert!(mine["tasks"][0]["due_at"].is_string() && mine["tasks"][0]["status_name"].is_string());
    assert_eq!(
        deadline_ids(&team.owner, &all_url).await,
        [team_id, solo_task, team_unassigned]
    );
    assert_eq!(deadline_ids(&team.peer, DEADLINES).await, [team_id]);
    assert_eq!(
        deadline_ids(&team.peer, &all_url).await,
        [team_id, team_unassigned]
    );
}

async fn check_deadline_errors(owner: &Client) {
    assert_eq!(Client::anonymous().await.get(DEADLINES).await.status(), 401);
    let bogus = format!("{DEADLINES}?scope=bogus");
    assert_eq!(owner.get(&bogus).await.status(), 400);
}

async fn check_deadline_clearing(team: &Team, solo_project: &str, solo_task: &str) {
    let path = format!("{solo_project}/tasks/{solo_task}");
    let cleared = team
        .owner
        .request("PATCH", &path, json!({"due_at": null}))
        .await;
    assert_eq!(cleared.status(), 204);
    assert_eq!(team.owner.read(DEADLINES).await["tasks"], json!([]));
    team.set_column_complete().await;
    assert_eq!(team.peer.read(DEADLINES).await["tasks"], json!([]));
}

async fn deadline_ids(actor: &Client, path: &str) -> Vec<String> {
    actor.read(path).await["tasks"]
        .as_array()
        .expect("deadline tasks")
        .iter()
        .map(|row| row["id"].as_str().expect("id").to_owned())
        .collect()
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn rescheduling_and_completing_auto_dismiss_stale_deadline_notices() {
    let team = Team::new().await;
    team.patch(json!({"due_at": at(2)})).await;
    wait_unread_notice(&team.peer, "deadline_approaching").await;
    wait_unread_notice(&team.peer, "task_overdue").await;
    assert_eq!(unread_timer_count(&team.peer).await, 1);
    team.patch(json!({"due_at": at(-60)})).await;
    wait_unread_notice(&team.peer, "task_overdue").await;
    assert_eq!(unread_timer_count(&team.peer).await, 1);
    let task = team.owner.read(&team.task).await;
    let board = task["board_id"].as_str().expect("board");
    let done = team.done_column(board, "Готово").await;
    team.patch(json!({"column_id": done})).await;
    assert_eq!(unread_timer_count(&team.peer).await, 0);
}

async fn wait_unread_notice(actor: &Client, kind: &str) {
    let url = format!("{INBOX}?unread_only=true");
    timeout(Duration::from_secs(20), async {
        while count(&actor.read(&url).await, kind) == 0 {
            sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .expect("unread timer notification");
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn column_can_be_created_as_complete_directly() {
    let team = Team::new().await;
    let task = team.owner.read(&team.task).await;
    let board = task["board_id"].as_str().expect("board");
    let path = format!("{}/boards/{board}/columns", team.project);
    let created = team
        .owner
        .request(
            "POST",
            &path,
            json!({"name": "Готово", "is_complete": true}),
        )
        .await;
    let col_id = json_response(created, 201).await["id"].clone();
    team.patch(json!({"column_id": col_id})).await;
    assert_eq!(team.owner.read(&team.task).await["is_complete"], true);
}

async fn unread_timer_count(actor: &Client) -> usize {
    let page = actor.read(&format!("{INBOX}?unread_only=true")).await;
    count(&page, "deadline_approaching").saturating_add(count(&page, "task_overdue"))
}
