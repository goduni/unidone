use super::client::{Client, json_response};
use axum::{body::Body, response::Response};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use png::{ColorType, Encoder};
use serde_json::{Value, json};
use uuid::Uuid;

fn thumbnail() -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = Encoder::new(&mut png, 1, 1);
    encoder.set_color(ColorType::Rgb);
    let mut image = encoder.write_header().expect("PNG header");
    image
        .write_image_data(&[90, 120, 180])
        .expect("one RGB pixel");
    image.finish().expect("complete PNG");
    png
}
async fn create_photo(client: &Client, path: &str, details: Value, png: &[u8]) -> Response {
    let envelope = json!({"details":details,"avatar_png":STANDARD.encode(png)});
    client
        .send(
            "POST",
            path,
            (
                "application/vnd.unidone.avatar+json",
                Body::from(envelope.to_string()),
            ),
        )
        .await
}
#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database and S3"]
async fn space_thumbnail_is_current_and_private() {
    let owner = Client::signed_in().await;
    let member = Client::signed_in().await;
    let photo = thumbnail();
    let result = create_photo(&owner, "/api/spaces", json!({"name":"Photo space"}), &photo).await;
    let space = json_response(result, 201).await;
    let path = format!("/api/spaces/{}", space["id"].as_str().expect("space ID"));
    let url = space["avatar_url"].as_str().expect("managed photo");
    assert_eq!(owner.get(url).await.status(), 200);
    assert_eq!(member.get(url).await.status(), 404);
    assert_eq!(owner.add(&path, &member, "member").await, 201);
    assert_eq!(member.get(url).await.status(), 200);
    let edit = format!("{path}/avatar");
    let forbidden = member
        .send("PUT", &edit, ("image/png", Body::from(photo.clone())))
        .await;
    assert_eq!(forbidden.status(), 403);
    assert_eq!(owner.delete(&member.member_path(&path)).await, 204);
    assert_eq!(member.get(url).await.status(), 404);
    replace_and_clear(&owner, &path, url, photo).await;
}
async fn replace_and_clear(owner: &Client, path: &str, url: &str, photo: Vec<u8>) {
    let edit = format!("{path}/avatar");
    let replacement = owner
        .send("PUT", &edit, ("image/png", Body::from(photo)))
        .await;
    assert_eq!(replacement.status(), 204);
    assert_eq!(owner.get(url).await.status(), 404);
    assert_eq!(owner.delete(&edit).await, 204);
    assert_eq!(owner.read(path).await["avatar_url"], Value::Null);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn invalid_photo_does_not_create_space_or_account() {
    let owner = Client::signed_in().await;
    let body = json!({"name":"Invalid photo"});
    let result = create_photo(&owner, "/api/spaces", body, b"invalid").await;
    assert_eq!(json_response(result, 422).await["code"], "invalid_avatar");
    assert_eq!(owner.read("/api/spaces").await, json!([]));
    let profile = json!({"name":"New user","login":Uuid::new_v4(),"password":"test-password"});
    let rejected = create_photo(&owner, "/api/auth/register", profile.clone(), b"invalid").await;
    let error = json_response(rejected, 422).await;
    assert_eq!(error["code"], "invalid_request_body");
    let created = owner.request("POST", "/api/auth/register", profile).await;
    assert_eq!(created.status(), 201);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database and S3"]
async fn renaming_does_not_replace_the_current_project_photo() {
    let owner = Client::signed_in().await;
    let space = owner.create().await;
    let collection = format!("{space}/projects");
    let details = json!({"name":"Draft","key":"ART"});
    let result = create_photo(&owner, &collection, details, &thumbnail()).await;
    let project = json_response(result, 201).await;
    let path = format!(
        "{collection}/{}",
        project["id"].as_str().expect("project ID")
    );
    let updated = owner
        .request("PATCH", &path, json!({"name":"Published"}))
        .await;
    assert_eq!(updated.status(), 204);
    assert_eq!(owner.read(&path).await["avatar_url"], project["avatar_url"]);
    remove_and_reject_stale(&owner, &path, project["avatar_url"].clone()).await;
}

async fn remove_and_reject_stale(owner: &Client, path: &str, previous: Value) {
    let clear = owner
        .request("PATCH", path, json!({"avatar_url":null}))
        .await;
    assert_eq!(clear.status(), 204);
    let stale = owner
        .request(
            "PUT",
            path,
            json!({"name":"Stale edit","avatar_url":previous}),
        )
        .await;
    assert_eq!(
        json_response(stale, 409).await["code"],
        "avatar_unavailable"
    );
    let saved = owner.read(path).await;
    assert_eq!(saved["name"], "Published");
    assert!(saved["avatar_url"].is_null());
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database and S3"]
async fn service_account_can_be_renamed_and_have_its_avatar_changed() {
    let owner = Client::signed_in().await;
    let outsider = Client::signed_in().await;
    let _space = owner.create().await;
    let login = format!("avatar-bot-{}", Uuid::new_v4().simple());
    let draft = json!({"name": "Old Agent", "login": login});
    let bot = json_response(owner.request("POST", "/api/auth/bots", draft).await, 201).await;
    let id = bot["id"].as_str().expect("bot id");
    assert_bot_rename(&owner, &outsider, id).await;
    assert_bot_avatar_lifecycle(&owner, &outsider, id).await;
}

async fn assert_bot_rename(owner: &Client, outsider: &Client, id: &str) {
    let path = format!("/api/auth/bots/{id}");
    let denied = outsider
        .request("PATCH", &path, json!({"name": "Hijack"}))
        .await;
    assert_eq!(denied.status(), 403);
    let renamed = json_response(
        owner
            .request("PATCH", &path, json!({"name": "Renamed Agent"}))
            .await,
        200,
    )
    .await;
    assert_eq!(renamed["name"], "Renamed Agent");
}

async fn assert_bot_avatar_lifecycle(owner: &Client, outsider: &Client, id: &str) {
    let avatar_path = format!("/api/auth/bots/{id}/avatar");
    let denied = outsider
        .send("PUT", &avatar_path, ("image/png", Body::from(thumbnail())))
        .await;
    assert_eq!(denied.status(), 403);
    let uploaded = owner
        .send("PUT", &avatar_path, ("image/png", Body::from(thumbnail())))
        .await;
    assert_eq!(uploaded.status(), 204);
    assert_bot_avatar_visibility_and_clear(owner, outsider, id, &avatar_path).await;
}

async fn assert_bot_avatar_visibility_and_clear(
    owner: &Client,
    outsider: &Client,
    id: &str,
    avatar_path: &str,
) {
    let url = read_bot_avatar_url(owner, id).await;
    assert_eq!(owner.get(&url).await.status(), 200);
    assert_eq!(outsider.get(&url).await.status(), 404);
    assert_eq!(owner.delete(avatar_path).await, 204);
    assert_eq!(owner.get(&url).await.status(), 404);
}

async fn read_bot_avatar_url(owner: &Client, id: &str) -> String {
    let bots = owner.read("/api/auth/bots").await;
    bots.as_array()
        .expect("bots")
        .iter()
        .find(|row| row["id"] == id)
        .expect("bot in list")["avatar_url"]
        .as_str()
        .expect("bot avatar url")
        .to_owned()
}
