#[path = "notifications/personal.rs"]
mod personal;
#[path = "notifications/regressions.rs"]
mod regressions;
use super::{
    client::{Client, json_response},
    project_api::project,
    tasks::draft,
};
use serde_json::{Value, json};
use std::time::Duration;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::time::{sleep, timeout};

const INBOX: &str = "/api/notifications";
const READ: &str = "/api/notifications/read";
const REMINDERS: &str = "/api/task-reminders";
const SUBSCRIPTIONS: &str = "/api/notification-subscriptions";

struct Team {
    owner: Client,
    peer: Client,
    space: String,
    project: String,
    task: String,
}
impl Team {
    async fn new() -> Self {
        let owner = Client::signed_in().await;
        let peer = Client::signed_in().await;
        let space = owner.create().await;
        let project = project(&owner, &space, "NTF").await;
        assert_eq!(owner.add(&space, &peer, "member").await, 201);
        assert_eq!(owner.add(&project, &peer, "member").await, 201);
        let task = create_assigned(&owner, &peer, &project).await;
        Self {
            owner,
            peer,
            space,
            project,
            task,
        }
    }
    fn command(&self, operation: &str) -> Value {
        json!({"operation":operation,"space_id":self.space.rsplit('/').next(),"task_key":"NTF-1"})
    }
    async fn subscribe(&self, categories: Value) -> Value {
        let mut command = self.command("set_task");
        command["categories"] = categories;
        post(&self.peer, SUBSCRIPTIONS, command).await["categories"].clone()
    }
    async fn remind(&self, seconds: i64, note: Option<&str>) -> Value {
        let mut command = self.command("create");
        command["remind_at"] = json!(at(seconds));
        command["note"] = json!(note);
        post(&self.peer, REMINDERS, command).await["reminder_id"].clone()
    }
    async fn set_column_complete(&self) {
        let task = self.owner.read(&self.task).await;
        let board = task["board_id"].as_str().expect("board");
        let column = task["column_id"].as_str().expect("column");
        let path = format!("{}/boards/{board}/columns/{column}", self.project);
        let changed = self
            .owner
            .request("PUT", &path, json!({"name":"Done","is_complete":true}))
            .await;
        assert_eq!(changed.status(), 204);
    }
    async fn done_column(&self, board: &str, name: &str) -> Value {
        let path = format!("{}/boards/{board}/columns", self.project);
        let created = self
            .owner
            .request("POST", &path, json!({"name":name}))
            .await;
        let id = json_response(created, 201).await["id"].clone();
        let individual = format!("{path}/{}", id.as_str().expect("column ID"));
        let edited = self
            .owner
            .request("PUT", &individual, json!({"name":name,"is_complete":true}))
            .await;
        assert_eq!(edited.status(), 204);
        id
    }
    async fn patch(&self, changes: Value) {
        assert_eq!(
            self.owner
                .request("PATCH", &self.task, changes)
                .await
                .status(),
            204
        );
    }
    async fn comment(&self, author: &Client, comment: Value) -> Value {
        json_response(
            author
                .request("POST", &format!("{}/comments", self.task), comment)
                .await,
            201,
        )
        .await
    }
}
async fn create_assigned(owner: &Client, peer: &Client, project: &str) -> String {
    let collection = format!("{project}/tasks");
    let draft = draft(
        owner,
        &collection,
        json!({"title":"Notify me","assignee_id":peer.id()}),
    )
    .await;
    let created = json_response(owner.request("POST", &collection, draft).await, 201).await;
    format!("{collection}/{}", created["id"].as_str().expect("task ID"))
}
async fn post(client: &Client, path: &str, body: Value) -> Value {
    json_response(client.request("POST", path, body).await, 200).await
}
fn at(seconds: i64) -> String {
    OffsetDateTime::now_utc()
        .checked_add(time::Duration::seconds(seconds))
        .expect("test time in range")
        .format(&Rfc3339)
        .expect("RFC 3339")
}
async fn wait_notice(client: &Client, kind: &str) -> Value {
    timeout(Duration::from_secs(20), async {
        loop {
            let page = client.read(INBOX).await;
            if let Some(row) = page["notifications"]
                .as_array()
                .expect("notifications")
                .iter()
                .find(|notice| notice["kind"] == kind)
            {
                return row.clone();
            }
            sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .expect("timer notification")
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn inbox_deduplicates_reasons_and_marks_only_the_observed_boundary() {
    let team = Team::new().await;
    let before = team.peer.read(INBOX).await;
    assert_eq!(before["notifications"][0]["kind"], "task_assigned");
    let comment = team
        .comment(
            &team.owner,
            json!({"body":format!("Hello @{}",team.peer.login())}),
        )
        .await;
    assert_eq!(comment["mention_ids"], json!([team.peer.id()]));
    let marked = post(&team.peer, READ, json!({"through":before["read_through"]})).await;
    assert_eq!(marked["marked"], before["unread_count"]);
    let unread = team.peer.read("/api/notifications?unread_only=true").await;
    assert_eq!(unread["unread_count"], 1);
    assert_eq!(unread["notifications"][0]["kind"], "comment_mentioned");
    assert_reply(&team, &comment).await;
}
async fn assert_reply(team: &Team, comment: &Value) {
    let reply = team
        .comment(
            &team.peer,
            json!({"body":"Reply","reply_to_id":comment["id"]}),
        )
        .await;
    assert_eq!(reply["reply_to_id"], comment["id"]);
    assert_eq!(
        team.owner.read(INBOX).await["notifications"][0]["kind"],
        "comment_replied"
    );
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn subscription_and_revocation_follow_current_project_membership() {
    let team = Team::new().await;
    assert_eq!(team.subscribe(json!(["content"])).await, json!(["content"]));
    team.patch(json!({"title":"Sensitive"})).await;
    assert_eq!(
        team.peer.read(INBOX).await["notifications"][0]["kind"],
        "task_edited"
    );
    let _ = team.remind(300, None).await;
    assert_eq!(
        team.owner
            .delete(&team.peer.member_path(&team.project))
            .await,
        204
    );
    let page = team.peer.read(INBOX).await;
    assert_eq!(page["notifications"][0]["kind"], "access_revoked");
    assert!(!page.to_string().contains("Sensitive"));
    assert_eq!(team.peer.read(REMINDERS).await["reminders"], json!([]));
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn deadline_and_personal_reminder_arrive_once() {
    let team = Team::new().await;
    let id = team.remind(600, Some("Review after delivery")).await;
    let reschedule = json!({"operation":"reschedule","reminder_id":id,"remind_at":at(2)});
    let foreign = team
        .owner
        .request("POST", REMINDERS, reschedule.clone())
        .await;
    assert_eq!(foreign.status(), 404);
    let _ = post(&team.peer, REMINDERS, reschedule).await;
    team.patch(json!({"due_at":at(-1)})).await;
    assert_eq!(
        wait_notice(&team.peer, "personal_reminder").await["details"]["note"],
        "Review after delivery"
    );
    let _ = wait_notice(&team.peer, "task_overdue").await;
    let page = team.peer.read(INBOX).await;
    assert_eq!(count(&page, "task_overdue"), 1);
    assert_eq!(count(&page, "personal_reminder"), 1);
    assert_eq!(team.peer.read(REMINDERS).await["reminders"], json!([]));
}
fn count(page: &Value, kind: &str) -> usize {
    page["notifications"]
        .as_array()
        .expect("notices")
        .iter()
        .filter(|notice| notice["kind"] == kind)
        .count()
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn changing_column_configuration_updates_status_and_keeps_personal_reminders() {
    let team = Team::new().await;
    let before = team.peer.read(INBOX).await;
    team.set_column_complete().await;
    assert_eq!(team.owner.read(&team.task).await["is_complete"], true);
    assert_eq!(team.peer.read(INBOX).await, before);
    let _ = team.remind(2, None).await;
    let notice = wait_notice(&team.peer, "personal_reminder").await;
    assert!(
        notice["summary"]
            .as_str()
            .expect("display text")
            .contains("NTF-1")
    );
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn only_crossing_the_completion_boundary_notifies_the_assignee() {
    let team = Team::new().await;
    let task = team.owner.read(&team.task).await;
    let board = task["board_id"].as_str().expect("board");
    let done = team.done_column(board, "Done").await;
    let approved = team.done_column(board, "Approved").await;
    team.patch(json!({"column_id":done})).await;
    let completed = team.peer.read(INBOX).await;
    assert_eq!(completed["notifications"][0]["kind"], "task_completed");
    team.patch(json!({"column_id":approved})).await;
    assert_eq!(team.peer.read(INBOX).await, completed);
    team.patch(json!({"column_id":task["column_id"]})).await;
    let reopened = team.peer.read(INBOX).await;
    assert_eq!(reopened["notifications"][0]["kind"], "task_reopened");
    assert_eq!(count(&reopened, "task_completed"), 1);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn same_edit_delivers_one_notice_and_team_deletion_one_receipt() {
    let team = Team::new().await;
    let _ = team.subscribe(json!(["content", "deadlines"])).await;
    let before = team.peer.read(INBOX).await["unread_count"]
        .as_i64()
        .expect("count");
    team.patch(json!({"title":"Changed","due_at":at(600_000)}))
        .await;
    let page = team.peer.read(INBOX).await;
    assert_eq!(page["unread_count"], before + 1);
    assert_eq!(
        page["notifications"][0]["details"]["changes"],
        json!(["deadline_changed", "task_edited"])
    );
    let delete = format!("{}?delete_contents=true", team.space);
    assert_eq!(team.owner.delete(&delete).await, 204);
    let remaining = team.peer.read(INBOX).await;
    assert_eq!(remaining["unread_count"], 1);
    assert_eq!(remaining["notifications"][0]["kind"], "space_deleted");
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn administrators_can_read_and_change_their_own_team_subscription() {
    let team = Team::new().await;
    let space_id = team.space.rsplit('/').next().expect("space identifier");
    for project_key in [Value::Null, json!("NTF")] {
        let get = json!({"operation":"get_team","space_id":space_id,"project_key":project_key});
        assert_eq!(
            post(&team.owner, SUBSCRIPTIONS, get.clone()).await["team_changes"],
            false
        );
        let set = json!({"operation":"set_team","space_id":space_id,"project_key":project_key,"enabled":true});
        assert_eq!(
            post(&team.owner, SUBSCRIPTIONS, set).await["team_changes"],
            true
        );
        assert_eq!(
            post(&team.owner, SUBSCRIPTIONS, get).await["team_changes"],
            true
        );
    }
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn subscriber_receives_task_deletion_even_when_following_only_comments() {
    let team = Team::new().await;
    team.patch(json!({"assignee_id":null})).await;
    let _ = team.subscribe(json!(["comments"])).await;
    assert_eq!(team.owner.delete(&team.task).await, 204);
    let page = team.peer.read(INBOX).await;
    assert_eq!(page["notifications"][0]["kind"], "task_deleted");
}
