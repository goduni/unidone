//! Space management through the HTTP API on a migrated `PostgreSQL` database.
#[cfg(test)]
#[path = "spaces_api/admin.rs"]
mod admin;
#[cfg(test)]
#[path = "spaces_api/attachments.rs"]
mod attachments;
#[cfg(test)]
#[path = "spaces_api/avatars.rs"]
mod avatars;
#[cfg(test)]
#[path = "spaces_api/boards.rs"]
mod boards;
#[cfg(test)]
#[path = "spaces_api/bulk_edit.rs"]
mod bulk_edit;
#[cfg(test)]
#[path = "spaces_api/client.rs"]
mod client;
#[cfg(test)]
#[path = "spaces_api/comments.rs"]
mod comments;
#[cfg(test)]
#[path = "spaces_api/dependencies.rs"]
mod dependencies;
#[cfg(test)]
#[path = "spaces_api/errors.rs"]
mod errors;
#[cfg(test)]
#[path = "spaces_api/mcp.rs"]
mod mcp;
#[cfg(test)]
#[path = "spaces_api/multiuser_and_channels.rs"]
mod multiuser_and_channels;
#[cfg(test)]
#[path = "spaces_api/notifications.rs"]
mod notifications;
#[cfg(test)]
#[path = "spaces_api/oauth.rs"]
mod oauth;
#[cfg(test)]
#[path = "spaces_api/project_api.rs"]
mod project_api;
#[cfg(test)]
#[path = "spaces_api/projects.rs"]
mod projects;
#[cfg(test)]
#[path = "spaces_api/tasks.rs"]
mod tasks;
#[cfg(test)]
#[path = "spaces_api/templates.rs"]
mod templates;
#[cfg(test)]
#[path = "spaces_api/v2_features.rs"]
mod v2_features;

#[cfg(test)]
mod tests {
    use super::client::{Client, database_url};
    use serde_json::json;
    use sqlx::PgPool;
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn space_and_membership_timestamps_use_rfc3339() {
        let owner = Client::signed_in().await;
        let path = owner.create().await;
        let space = owner.read(&path).await;
        let members = owner.read(&format!("{path}/members")).await;
        for field in [
            &space["created_at"],
            &space["updated_at"],
            &members[0]["joined_at"],
        ] {
            let timestamp = field.as_str().expect("timestamp string");
            let _ = OffsetDateTime::parse(timestamp, &Rfc3339).expect("RFC 3339 timestamp");
        }
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn only_members_see_the_space() {
        let owner = Client::signed_in().await;
        let space = owner.create().await;
        let outsider = Client::signed_in().await;
        assert_eq!(Client::anonymous().await.get(&space).await.status(), 401);
        assert_eq!(owner.read("/api/spaces").await[0]["name"], "Engineering");
        assert_eq!(outsider.read("/api/spaces").await, json!([]));
        for path in [space.clone(), format!("{space}/members")] {
            assert_eq!(outsider.get(&path).await.status(), 404);
        }
        assert_eq!(owner.rename(&space, "  ").await, 422);
        assert_eq!(owner.delete(&space).await, 204);
        assert_eq!(owner.get(&space).await.status(), 404);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn administrator_manages_ordinary_members_and_space_settings() {
        let owner = Client::signed_in().await;
        let space = owner.create().await;
        let admin = Client::signed_in().await;
        let reader = Client::signed_in().await;
        assert_eq!(owner.add(&space, &admin, "administrator").await, 201);
        assert_eq!(admin.add(&space, &reader, "observer").await, 201);
        assert_eq!(admin.add(&space, &reader, "member").await, 409);
        assert_eq!(reader.rename(&space, "Read only").await, 403);
        let members = reader.read(&format!("{space}/members")).await;
        let joined = members
            .as_array()
            .expect("members")
            .last()
            .expect("new member");
        assert_eq!(joined["user_id"], json!(reader.id()));
        assert_eq!(joined["role"], "observer");
        assert_eq!(admin.rename(&space, "Platform").await, 204);
        assert_eq!(reader.read(&space).await["name"], "Platform");
        check_admin_limits(&admin, &space, &owner, &reader).await;
    }

    async fn check_admin_limits(admin: &Client, space: &str, owner: &Client, reader: &Client) {
        let target = reader.member_path(space);
        assert_eq!(admin.role(&target, "member").await, 204);
        assert_eq!(admin.role(&target, "owner").await, 403);
        assert_eq!(admin.role(&target, "administrator").await, 403);
        check_owner_permissions(admin, space, owner).await;
        assert_eq!(admin.delete(&target).await, 204);
        assert_eq!(reader.get(space).await.status(), 404);
    }

    async fn check_owner_permissions(admin: &Client, space: &str, owner: &Client) {
        let protected = owner.member_path(space);
        assert_eq!(admin.role(&protected, "observer").await, 403);
        assert_eq!(admin.delete(&protected).await, 403);
        assert_eq!(
            admin.delete(&format!("{space}?delete_contents=true")).await,
            403
        );
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn ownership_can_be_shared_and_the_last_owner_can_step_down() {
        let first = Client::signed_in().await;
        let space = first.create().await;
        let second = Client::signed_in().await;
        assert_eq!(first.add(&space, &second, "owner").await, 201);
        assert_eq!(second.delete(&first.member_path(&space)).await, 204);
        assert_eq!(
            second.role(&second.member_path(&space), "member").await,
            204
        );
        assert_eq!(second.read(&space).await["role"], "member");
        assert_eq!(second.delete(&space).await, 403);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn deactivated_member_remains_in_history_and_loses_access() {
        let owner = Client::signed_in().await;
        let space = owner.create().await;
        let user = Client::signed_in().await;
        assert_eq!(owner.add(&space, &user, "member").await, 201);
        let pool = PgPool::connect(&database_url())
            .await
            .expect("test database");
        let _ = sqlx::query("UPDATE users SET is_active=false WHERE id=$1")
            .bind(user.id())
            .execute(&pool)
            .await
            .expect("deactivate account");
        assert_eq!(user.get(&space).await.status(), 401);
        let members = owner.read(&format!("{space}/members")).await;
        assert_eq!(members[1]["is_active"], false);
        assert_eq!(owner.delete(&user.member_path(&space)).await, 204);
        assert_eq!(owner.add(&space, &user, "member").await, 404);
    }
}
