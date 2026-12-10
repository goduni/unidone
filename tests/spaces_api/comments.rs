use super::{
    attachments::{advance_cleanup, put, stored_object, task, wait_for_cleanup},
    client::{Client, json_response},
    project_api::project,
};
use serde_json::{Value, json};

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn task_comments_publish_all_files_together_and_protect_them() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "FILES").await;
    let task = task(&admin, &project).await;
    let comments = format!("{task}/comments");
    let first = ticket(&admin, &task, "photo.gif", "image/gif").await;
    let second = ticket(&admin, &task, "clip.mp4", "video/mp4").await;
    let draft = json!({"upload_ids":[first["id"],second["id"]]});
    assert_eq!(put(&first, "one"), "200");
    assert_eq!(post(&admin, &comments, &draft).await, 409);
    assert_eq!(admin.read(&comments).await["comments"], json!([]));
    assert_eq!(put(&second, "two"), "200");
    let posted = json_response(admin.request("POST", &comments, draft.clone()).await, 201).await;
    let files = posted["attachments"].as_array().expect("attachments");
    assert_eq!(files.len(), 2);
    assert_eq!(admin.request("POST", &comments, draft).await.status(), 404);
    check_file_access(&admin, &task, &first).await;
    check_edit(&admin, &comments, &posted, [&first, &second]).await;
    check_cascade(&admin, &task, &second).await;
}

pub(super) async fn ticket(actor: &Client, task: &str, name: &str, mime: &str) -> Value {
    let details = json!({"file_name":name,"content_type":mime,"size_bytes":3,"purpose":"comment"});
    json_response(
        actor
            .request("POST", &format!("{task}/attachments/uploads"), details)
            .await,
        201,
    )
    .await
}
async fn check_file_access(actor: &Client, task: &str, file: &Value) {
    let id = file["id"].as_str().expect("file ID");
    let files = format!("{task}/attachments");
    assert_eq!(actor.read(&files).await, json!([]));
    assert_eq!(actor.get(&format!("{files}/{id}")).await.status(), 307);
    assert_eq!(actor.delete(&format!("{files}/{id}")).await, 404);
    assert_eq!(
        actor
            .request(
                "POST",
                &format!("{files}/uploads/{id}/complete"),
                Value::Null
            )
            .await
            .status(),
        404
    );
}
async fn check_edit(actor: &Client, comments: &str, posted: &Value, [first, second]: [&Value; 2]) {
    let path = format!("{comments}/{}", posted["id"].as_str().expect("comment ID"));
    let clear = json!({"remove_attachment_ids":[first["id"],second["id"]]});
    assert_eq!(actor.request("PATCH", &path, clear).await.status(), 422);
    let change = json!({"body":"updated","remove_attachment_ids":[first["id"]]});
    let saved = json_response(actor.request("PATCH", &path, change).await, 200).await;
    assert_eq!(saved["attachments"][0]["id"], second["id"]);
    assert!(saved["edited_at"].is_string());
}
async fn check_cascade(actor: &Client, task: &str, retained_file: &Value) {
    let (store, key) = stored_object(retained_file).await;
    assert_eq!(actor.read(task).await["comment_count"], 1);
    assert_eq!(actor.delete(task).await, 409);
    assert_eq!(
        actor.delete(&format!("{task}?delete_contents=true")).await,
        204
    );
    advance_cleanup(&key).await;
    wait_for_cleanup(&store, &key).await;
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn comment_permissions_follow_authorship_and_effective_project_access() {
    let admin = Client::signed_in().await;
    let writer = Client::signed_in().await;
    let space = admin.create().await;
    let project = project(&admin, &space, "CHAT").await;
    let task = task(&admin, &project).await;
    let comments = format!("{task}/comments");
    assert_eq!(writer.get(&comments).await.status(), 404);
    assert_eq!(admin.add(&space, &writer, "member").await, 201);
    assert_eq!(admin.add(&project, &writer, "member").await, 201);
    let path = post_as_author(&writer, &comments).await;
    check_moderation(&admin, &comments, &path).await;
    assert_eq!(
        admin.role(&writer.member_path(&space), "observer").await,
        204
    );
    check_reader(&writer, &comments, &path).await;
    assert_eq!(admin.delete(&path).await, 204);
    assert_eq!(admin.read(&task).await["comment_count"], 0);
}
async fn post_as_author(writer: &Client, comments: &str) -> String {
    let sent = writer
        .request("POST", comments, json!({"body":"hello"}))
        .await;
    let posted = json_response(sent, 201).await;
    assert_eq!(posted["author"]["login"], writer.login());
    format!("{comments}/{}", posted["id"].as_str().expect("comment ID"))
}
async fn check_moderation(admin: &Client, comments: &str, path: &str) {
    let rights = &admin.read(comments).await["comments"][0]["permissions"];
    assert_eq!(rights["update"]["allowed"], false);
    assert_eq!(rights["delete"]["allowed"], true);
    assert_eq!(
        admin
            .request("PATCH", path, json!({"body":"changed"}))
            .await
            .status(),
        403
    );
}
async fn check_reader(author: &Client, comments: &str, path: &str) {
    let listed = author.read(comments).await;
    assert_eq!(listed["permissions"]["create"]["allowed"], false);
    assert_eq!(
        listed["comments"][0]["permissions"]["delete"]["allowed"],
        false
    );
    assert_eq!(author.delete(path).await, 403);
    assert_eq!(
        author
            .request("POST", comments, json!({"body":"x"}))
            .await
            .status(),
        403
    );
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn comment_pages_and_archived_tasks_remain_readable() {
    let admin = Client::signed_in().await;
    let project = project(&admin, &admin.create().await, "PAGE").await;
    let task = task(&admin, &project).await;
    let path = format!("{task}/comments");
    for body in ["   ", &"я".repeat(4001)] {
        assert_eq!(post(&admin, &path, &json!({"body":body})).await, 422);
    }
    for body in ["old", "new"] {
        assert_eq!(post(&admin, &path, &json!({"body":body})).await, 201);
    }
    check_pages(&admin, &path).await;
    assert_eq!(admin.delete(&task).await, 409);
    assert_eq!(
        post(&admin, &format!("{project}/archive"), &Value::Null).await,
        204
    );
    check_archived(&admin, &path).await;
}
async fn check_archived(admin: &Client, path: &str) {
    let archived = admin.read(path).await;
    assert_eq!(
        archived["permissions"]["create"]["reason"],
        "project_archived"
    );
    let id = archived["comments"][0]["id"].as_str().expect("ID");
    assert_eq!(
        admin.read(&format!("{path}/{id}")).await,
        archived["comments"][0]
    );
    assert_eq!(admin.delete(&format!("{path}/{id}")).await, 409);
}
async fn check_pages(actor: &Client, path: &str) {
    let recent = actor.read(&format!("{path}?limit=1")).await;
    assert_eq!(recent["comments"][0]["body"], "new");
    let cursor = recent["next_cursor"].as_str().expect("cursor");
    let older = actor.read(&format!("{path}?limit=1&cursor={cursor}")).await;
    assert_eq!(older["comments"][0]["body"], "old");
    assert!(older["next_cursor"].is_null());
    assert_eq!(actor.get(&format!("{path}?cursor=bad")).await.status(), 422);
}

async fn post(actor: &Client, path: &str, payload: &Value) -> u16 {
    actor
        .request("POST", path, payload.clone())
        .await
        .status()
        .as_u16()
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn comment_upload_is_scoped_to_its_task_and_uploader_and_claimed_once() {
    let author = Client::signed_in().await;
    let peer = Client::signed_in().await;
    let space = author.create().await;
    let project = project(&author, &space, "CLAIM").await;
    assert_eq!(author.add(&space, &peer, "member").await, 201);
    assert_eq!(author.add(&project, &peer, "member").await, 201);
    let first = task(&author, &project).await;
    let other = task(&author, &project).await;
    let file = ticket(&author, &first, "clip.mp4", "video/mp4").await;
    assert_eq!(put(&file, "vid"), "200");
    let draft = json!({"upload_ids":[file["id"]]});
    let path = format!("{first}/comments");
    assert_eq!(post(&peer, &path, &draft).await, 404);
    assert_eq!(
        post(&author, &format!("{other}/comments"), &draft).await,
        404
    );
    concurrent_claim(&author, &path, &draft).await;
    assert_eq!(author.read(&first).await["comment_count"], 1);
}

async fn concurrent_claim(author: &Client, path: &str, draft: &Value) {
    let responses = tokio::join!(post(author, path, draft), post(author, path, draft));
    let mut statuses: [u16; 2] = responses.into();
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 404]);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and a dedicated S3 bucket"]
async fn errors_identify_the_comment_or_pending_upload() {
    let actor = Client::signed_in().await;
    let project = project(&actor, &actor.create().await, "ERROR").await;
    let task = task(&actor, &project).await;
    let path = format!("{task}/comments");
    let missing = format!("{path}/{}", uuid::Uuid::new_v4());
    let rejected = actor
        .request("PATCH", &missing, json!({"body":"changed"}))
        .await;
    let problem = json_response(rejected, 404).await;
    assert_eq!(problem["code"], "comment_unavailable");
    assert_eq!(problem["message"], problem["error"]);
    let pending = ticket(&actor, &task, "movie.mp4", "video/mp4").await;
    let draft = json!({"upload_ids":[pending["id"]]});
    let incomplete = json_response(actor.request("POST", &path, draft).await, 409).await;
    assert_eq!(incomplete["code"], "upload_incomplete");
    assert_eq!(incomplete["upload_id"], pending["id"]);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn reading_one_comment_checks_project_membership_and_task_scope() {
    let author = Client::signed_in().await;
    let stranger = Client::signed_in().await;
    let project = project(&author, &author.create().await, "READ").await;
    let first = task(&author, &project).await;
    let second = task(&author, &project).await;
    let comments = format!("{first}/comments");
    let path = post_as_author(&author, &comments).await;
    let listed = author.read(&comments).await;
    assert_eq!(author.read(&path).await, listed["comments"][0]);
    assert_eq!(stranger.get(&path).await.status(), 404);
    let other_task = path.replacen(&first, &second, 1);
    assert_eq!(author.get(&other_task).await.status(), 404);
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn comment_reactions_toggle_per_user_and_enforce_project_roles() {
    let (admin, member, observer) = (
        Client::signed_in().await,
        Client::signed_in().await,
        Client::signed_in().await,
    );
    let space = admin.create().await;
    let project = project(&admin, &space, "REACT").await;
    let task = task(&admin, &project).await;
    add_role(&admin, &space, &project, (&member, "member")).await;
    add_role(&admin, &space, &project, (&observer, "observer")).await;
    let comment_path = post_as_author(&admin, &format!("{task}/comments")).await;
    let react_path = format!("{comment_path}/reactions");
    check_reaction_guards(&admin, &observer, &react_path).await;
    check_reaction_toggle(&admin, &member, &react_path).await;
}

async fn check_reaction_guards(admin: &Client, observer: &Client, path: &str) {
    assert_eq!(post(observer, path, &json!({"emoji": "👍"})).await, 403);
    assert_eq!(post(admin, path, &json!({"emoji": "  "})).await, 422);
}

async fn add_role(admin: &Client, space: &str, project: &str, (user, role): (&Client, &str)) {
    assert_eq!(admin.add(space, user, role).await, 201);
    assert_eq!(admin.add(project, user, role).await, 201);
}

async fn check_reaction_toggle(admin: &Client, member: &Client, path: &str) {
    let first = react(admin, path, " 👍 ").await;
    assert_eq!(
        (&first[0]["emoji"], &first[0]["count"], &first[0]["reacted"]),
        (&json!("👍"), &json!(1), &json!(true))
    );
    let second = react(member, path, "👍").await;
    assert_eq!(
        (&second[0]["count"], &second[0]["reacted"]),
        (&json!(2), &json!(true))
    );
    let off = react(admin, path, "👍").await;
    assert_eq!(
        (&off[0]["count"], &off[0]["reacted"]),
        (&json!(1), &json!(false))
    );
}

async fn react(actor: &Client, path: &str, emoji: &str) -> Value {
    json_response(
        actor.request("POST", path, json!({"emoji": emoji})).await,
        200,
    )
    .await
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL"]
async fn task_activity_records_changes_with_cursor_pagination_and_reference_lookup() {
    let admin = Client::signed_in().await;
    let outsider = Client::signed_in().await;
    let space = admin.create().await;
    let project = project(&admin, &space, "HIST").await;
    let task = task(&admin, &project).await;
    let patch = json!({"title": "Обновлённая", "priority": "high"});
    assert_eq!(admin.request("PATCH", &task, patch).await.status(), 204);
    check_activity_pages(&admin, &outsider, &task).await;
    check_reference_lookup(&admin, &outsider, &space).await;
}

async fn check_activity_pages(admin: &Client, outsider: &Client, task: &str) {
    let first = admin.read(&format!("{task}/activity?limit=2")).await;
    assert_eq!(first["activities"].as_array().unwrap().len(), 2);
    let cursor = first["next_cursor"].as_str().expect("next_cursor");
    let second = admin
        .read(&format!("{task}/activity?limit=2&cursor={cursor}"))
        .await;
    assert_eq!(second["activities"][0]["kind"], "created");
    assert_eq!(
        outsider.get(&format!("{task}/activity")).await.status(),
        404
    );
}

async fn check_reference_lookup(admin: &Client, outsider: &Client, space: &str) {
    let path = format!("{space}/task-reference?key=hist-1");
    let lookup = admin.read(&path).await;
    assert_eq!(lookup["reference"], "HIST-1");
    assert_eq!(lookup["title"], "Обновлённая");
    assert!(lookup["status_name"].is_string());
    assert_eq!(outsider.get(&path).await.status(), 404);
}
