use super::super::{attachments::put, comments::ticket};
use super::{Client, INBOX, READ, SUBSCRIPTIONS, Team, count, json_response, post};
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn pagination_preserves_the_observed_boundary() {
    let team = Team::new().await;
    let first = team.peer.read("/api/notifications?limit=2").await;
    let _ = team.comment(&team.owner, json!({"body":"Later"})).await;
    let before = &first["next_before"];
    let through = &first["read_through"];
    let path = format!("{INBOX}?before={before}&limit=1");
    let older = team.peer.read(&path).await;
    assert_eq!(older["read_through"], *before);
    assert_ne!(before, through);
    let page = team
        .peer
        .read(&format!("{path}&read_through={through}"))
        .await;
    assert_eq!(page["read_through"], *through);
    let _ = post(&team.peer, READ, json!({"through":page["read_through"]})).await;
    assert_eq!(team.peer.read(INBOX).await["unread_count"], 1);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn assigned_child_emits_one_notice_for_both_reasons() {
    let team = Team::new().await;
    let _ = team.subscribe(json!(["subtasks"])).await;
    let parent = team.owner.read(&team.task).await;
    let draft = json!({"title":"Child","parent_id":parent["id"],"board_id":parent["board_id"],
        "column_id":parent["column_id"],"assignee_id":team.peer.id()});
    let path = format!("{}/tasks", team.project);
    let child = json_response(team.owner.request("POST", &path, draft).await, 201).await;
    let page = team.peer.read(INBOX).await;
    assert_eq!(count(&page, "subtask_created"), 0);
    let notice = &page["notifications"][0];
    assert_eq!(notice["kind"], "task_assigned");
    assert_eq!(notice["details"]["task_id"], child["id"]);
    assert_eq!(
        notice["details"]["changes"],
        json!(["task_assigned", "subtask_created"])
    );
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn space_revocation_keeps_project_team_updates() {
    let team = Team::new().await;
    let admin = Client::signed_in().await;
    assert_eq!(team.owner.add(&team.space, &admin, "member").await, 201);
    assert_eq!(
        team.owner.add(&team.project, &admin, "administrator").await,
        201
    );
    let command = json!({"operation":"set_team","space_id":team.space.rsplit('/').next(),
        "project_key":"NTF","enabled":true});
    let _ = post(&admin, SUBSCRIPTIONS, command).await;
    assert_eq!(
        team.owner.delete(&team.peer.member_path(&team.space)).await,
        204
    );
    assert_eq!(count(&admin.read(INBOX).await, "access_revoked"), 1);
    assert_eq!(count(&team.peer.read(INBOX).await, "access_revoked"), 1);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn adding_a_file_keeps_previously_resolved_mentions() {
    let team = Team::new().await;
    let later = Client::signed_in().await;
    let body = format!("@{}", later.login());
    let comment = team.comment(&team.owner, json!({"body":body})).await;
    assert_eq!(team.owner.add(&team.space, &later, "member").await, 201);
    assert_eq!(team.owner.add(&team.project, &later, "member").await, 201);
    let file = ticket(&team.owner, &team.task, "note.txt", "text/plain").await;
    assert_eq!(put(&file, "abc"), "200");
    let path = format!(
        "{}/comments/{}",
        team.task,
        comment["id"].as_str().expect("comment")
    );
    let changes = json!({"add_upload_ids":[file["id"]]});
    let updated = json_response(team.owner.request("PATCH", &path, changes).await, 200).await;
    assert_eq!(updated["mention_ids"], json!([]));
    assert!(updated["edited_at"].is_string());
    assert_eq!(count(&later.read(INBOX).await, "comment_mentioned"), 0);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn upload_typo_and_missing_reply_identify_the_bad_request() {
    let team = Team::new().await;
    let target = format!("{}/attachments/uploads", team.task);
    let upload = json!({"purpsoe":"comment","file_name":"notes","size_bytes":4});
    let response = team.owner.request("POST", &target, upload).await;
    assert_eq!(response.status(), 422);
    let path = format!("{}/comments", team.task);
    let comment = json!({"body":"Reply","reply_to_id":Uuid::new_v4()});
    let problem = json_response(team.owner.request("POST", &path, comment).await, 404).await;
    assert_eq!(problem["field"], "reply_to_id");
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn personal_tools_share_task_key_parsing() {
    let team = Team::new().await;
    let mut command = team.command("get_task");
    command["task_key"] = json!(" ntf-01 ");
    let _ = post(&team.peer, SUBSCRIPTIONS, command.clone()).await;
    command["task_key"] = json!("NTF-0");
    let invalid = team.peer.request("POST", SUBSCRIPTIONS, command).await;
    let problem = json_response(invalid, 422).await;
    assert_eq!(problem["code"], "invalid_task_key");
    assert_eq!(problem["field"], "task_key");
}

async fn subscribe_admin(team: &Team, admin: &Client, key: &str) {
    let command = json!({"operation":"set_team","space_id":team.space.rsplit('/').next(),
        "project_key":key,"enabled":true});
    let _ = post(admin, SUBSCRIPTIONS, command).await;
}

async fn overlapping_teams(team: &Team, other: &Client) -> String {
    let second = super::project(&team.owner, &team.space, "NEXT").await;
    assert_eq!(team.owner.add(&team.space, other, "member").await, 201);
    assert_eq!(
        team.owner.add(&team.project, other, "administrator").await,
        201
    );
    assert_eq!(
        team.owner.add(&second, &team.peer, "administrator").await,
        201
    );
    assert_eq!(team.owner.add(&second, other, "member").await, 201);
    subscribe_admin(team, other, "NTF").await;
    subscribe_admin(team, &team.peer, "NEXT").await;
    second
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn overlapping_membership_changes_deliver_to_both_users() {
    let team = Team::new().await;
    let other = Client::signed_in().await;
    let second = overlapping_teams(&team, &other).await;
    let first_member = team.peer.member_path(&team.project);
    let second_member = other.member_path(&second);
    let (first, last) = tokio::join!(
        team.owner.role(&first_member, "observer"),
        team.owner.role(&second_member, "observer")
    );
    assert_eq!((first.as_u16(), last.as_u16()), (204, 204));
    assert_eq!(count(&team.peer.read(INBOX).await, "role_changed"), 2);
    assert_eq!(count(&other.read(INBOX).await, "role_changed"), 2);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn deadline_warnings_use_each_recipients_selected_lead_time() {
    let team = Team::new().await;
    let mut command = team.command("set_task");
    command["categories"] = json!([]);
    command["warning_minutes"] = json!(1);
    let _ = post(&team.peer, SUBSCRIPTIONS, command.clone()).await;
    command["warning_minutes"] = json!(3000);
    let _ = post(&team.owner, SUBSCRIPTIONS, command).await;
    team.patch(json!({"due_at":super::at(3600)})).await;
    let _ = super::wait_notice(&team.owner, "deadline_approaching").await;
    assert_eq!(
        count(&team.peer.read(INBOX).await, "deadline_approaching"),
        0
    );
    team.patch(json!({"due_at":super::at(30)})).await;
    let _ = super::wait_notice(&team.peer, "deadline_approaching").await;
    assert_eq!(
        count(&team.peer.read(INBOX).await, "deadline_approaching"),
        1
    );
}
