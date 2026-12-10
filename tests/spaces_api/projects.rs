use super::client::{Client, database_url};
use sqlx::PgPool;
use uuid::Uuid;

fn space_id(path: &str) -> Uuid {
    path.rsplit('/')
        .next()
        .expect("ID segment")
        .parse()
        .expect("UUID")
}

async fn populate(pool: &PgPool, path: &str, user: Uuid) -> Uuid {
    sqlx::query_scalar(include_str!("project.sql"))
        .bind(space_id(path))
        .bind(user)
        .fetch_one(pool)
        .await
        .expect("populated archived project")
}

async fn attachment_exists(pool: &PgPool, attachment: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM task_attachments WHERE id=$1)")
        .bind(attachment)
        .fetch_one(pool)
        .await
        .expect("attachment lookup")
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn deleting_project_contents_requires_explicit_confirmation() {
    let pool = PgPool::connect(&database_url()).await.expect("test DB");
    let owner = Client::signed_in().await;
    let target = owner.create().await;
    let other = owner.create().await;
    let doomed = populate(&pool, &target, owner.id()).await;
    let preserved = populate(&pool, &other, owner.id()).await;
    check_deletion_guard(&owner, &pool, &target, doomed).await;
    let confirmed = format!("{target}?delete_contents=true");
    assert_eq!(owner.delete(&confirmed).await, 204);
    assert!(
        !attachment_exists(&pool, doomed).await,
        "attachment removed"
    );
    assert!(
        attachment_exists(&pool, preserved).await,
        "other space survives"
    );
    assert_eq!(owner.get(&target).await.status(), 404);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn removing_membership_revokes_only_that_spaces_project_access() {
    let pool = PgPool::connect(&database_url()).await.expect("test DB");
    let owner = Client::signed_in().await;
    let user = Client::signed_in().await;
    let target = owner.create().await;
    let other = owner.create().await;
    for path in [&target, &other] {
        assert_eq!(owner.add(path, &user, "member").await, 201);
        let _ = populate(&pool, path, user.id()).await;
    }
    assert_eq!(owner.delete(&user.member_path(&target)).await, 204);
    check_remaining_access(&pool, user.id(), space_id(&other)).await;
}

async fn check_remaining_access(pool: &PgPool, user: Uuid, other: Uuid) {
    let remaining: Vec<Uuid> =
        sqlx::query_scalar("SELECT space_id FROM project_members WHERE user_id=$1")
            .bind(user)
            .fetch_all(pool)
            .await
            .expect("project memberships");
    assert_eq!(remaining, [other]);
    let history: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE created_by=$1")
        .bind(user)
        .fetch_one(pool)
        .await
        .expect("task attribution");
    assert_eq!(history, 2);
}

async fn check_deletion_guard(owner: &Client, pool: &PgPool, space: &str, attachment: Uuid) {
    for suffix in ["", "?delete_contents=false"] {
        assert_eq!(owner.delete(&format!("{space}{suffix}")).await, 409);
        assert!(
            attachment_exists(pool, attachment).await,
            "default deletion preserves attachments"
        );
    }
}
