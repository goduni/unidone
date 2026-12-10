use sqlx::{FromRow, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

pub(in crate::infrastructure::postgres) type Tx = Transaction<'static, Postgres>;

#[derive(Clone, Copy)]
pub(in crate::infrastructure::postgres) enum AvatarKind {
    User,
    Project,
    Space,
}

impl AvatarKind {
    const fn route_segment(self) -> &'static str {
        match self {
            Self::User => "avatars",
            Self::Project => "project-avatars",
            Self::Space => "space-avatars",
        }
    }
}

pub(in crate::infrastructure::postgres) struct AvatarUrls<'url> {
    pub previous: Option<&'url str>,
    pub next: Option<&'url str>,
}

#[derive(FromRow)]
struct ProjectAvatarRow {
    id: Uuid,
    avatar_url: Option<String>,
}

pub(in crate::infrastructure::postgres) fn managed_avatar_key(
    kind: AvatarKind,
    owner_id: Uuid,
    avatar_url: Option<&str>,
) -> Option<String> {
    let url = avatar_url?;
    let prefix = format!("/api/{}/{owner_id}/", kind.route_segment());
    let version = url.strip_prefix(&prefix)?;
    let parsed = Uuid::parse_str(version).ok()?;
    if parsed.hyphenated().to_string() != version {
        return None;
    }
    url.strip_prefix("/api/").map(str::to_owned)
}

pub(in crate::infrastructure::postgres) async fn claim_avatar_reservation(
    tx: &mut Tx,
    key: &str,
) -> Result<bool, sqlx::Error> {
    let deleted = sqlx::query(
        "DELETE FROM attachment_cleanup
         WHERE storage_key=$1 AND avatar_pending AND NOT removing AND due_at > clock_timestamp()",
    )
    .bind(key)
    .execute(&mut **tx)
    .await?;
    Ok(deleted.rows_affected() == 1)
}

pub(in crate::infrastructure::postgres) async fn retire_avatar_key(
    tx: &mut Tx,
    key: &str,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "INSERT INTO attachment_cleanup (storage_key) VALUES ($1) ON CONFLICT DO NOTHING",
    )
    .bind(key)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn sync_avatar_change(
    tx: &mut Tx,
    kind: AvatarKind,
    owner_id: Uuid,
    urls: AvatarUrls<'_>,
) -> Result<bool, sqlx::Error> {
    if urls.previous == urls.next {
        return Ok(true);
    }
    if let Some(next_url) = urls.next {
        let Some(next_key) = managed_avatar_key(kind, owner_id, Some(next_url)) else {
            return Ok(false);
        };
        if !claim_avatar_reservation(tx, &next_key).await? {
            return Ok(false);
        }
    }
    if let Some(old_key) = managed_avatar_key(kind, owner_id, urls.previous) {
        retire_avatar_key(tx, &old_key).await?;
    }
    Ok(true)
}

pub(in crate::infrastructure::postgres) async fn enqueue_attachment(
    tx: &mut Tx,
    storage_key: &str,
    upload_expires_at: Option<OffsetDateTime>,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "INSERT INTO attachment_cleanup (storage_key, due_at)
         VALUES ($1, greatest(now(), $2))
         ON CONFLICT (storage_key) DO UPDATE SET due_at = excluded.due_at, removing = false",
    )
    .bind(storage_key)
    .bind(upload_expires_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn enqueue_comment_attachments(
    tx: &mut Tx,
    comment_id: Uuid,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "INSERT INTO attachment_cleanup (storage_key, due_at)
         SELECT storage_key, greatest(now(), upload_expires_at)
         FROM task_attachments WHERE comment_id = $1
         ON CONFLICT (storage_key) DO UPDATE SET due_at = excluded.due_at, removing = false",
    )
    .bind(comment_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn enqueue_task_subtree_attachments(
    tx: &mut Tx,
    project_id: Uuid,
    root_task_id: Uuid,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "WITH RECURSIVE subtree(id) AS (
             SELECT id FROM tasks WHERE project_id=$1 AND id=$2
             UNION ALL
             SELECT child.id FROM tasks child JOIN subtree parent ON child.parent_id=parent.id
             WHERE child.project_id=$1
         )
         INSERT INTO attachment_cleanup (storage_key, due_at)
         SELECT a.storage_key, greatest(now(), a.upload_expires_at)
         FROM task_attachments a JOIN subtree s ON s.id = a.task_id
         ON CONFLICT (storage_key) DO UPDATE SET due_at = excluded.due_at, removing = false",
    )
    .bind(project_id)
    .bind(root_task_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn enqueue_project_cleanup(
    tx: &mut Tx,
    project_id: Uuid,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "INSERT INTO attachment_cleanup (storage_key, due_at)
         SELECT a.storage_key, greatest(now(), a.upload_expires_at)
         FROM task_attachments a JOIN tasks t ON t.id = a.task_id
         WHERE t.project_id = $1
         ON CONFLICT (storage_key) DO UPDATE SET due_at = excluded.due_at, removing = false",
    )
    .bind(project_id)
    .execute(&mut **tx)
    .await?;
    retire_owner_avatar(tx, AvatarKind::Project, project_id).await
}

pub(in crate::infrastructure::postgres) async fn enqueue_space_cleanup(
    tx: &mut Tx,
    space_id: Uuid,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "INSERT INTO attachment_cleanup (storage_key, due_at)
         SELECT a.storage_key, greatest(now(), a.upload_expires_at)
         FROM task_attachments a
         JOIN tasks t ON t.id = a.task_id
         JOIN projects p ON p.id = t.project_id
         WHERE p.space_id = $1
         ON CONFLICT (storage_key) DO UPDATE SET due_at = excluded.due_at, removing = false",
    )
    .bind(space_id)
    .execute(&mut **tx)
    .await?;
    retire_space_and_project_avatars(tx, space_id).await
}

async fn retire_owner_avatar(
    tx: &mut Tx,
    kind: AvatarKind,
    owner_id: Uuid,
) -> Result<(), sqlx::Error> {
    let query = match kind {
        AvatarKind::Project => "SELECT avatar_url FROM projects WHERE id=$1",
        AvatarKind::Space => "SELECT avatar_url FROM spaces WHERE id=$1",
        AvatarKind::User => "SELECT avatar_url FROM users WHERE id=$1",
    };
    let avatar: Option<String> = sqlx::query_scalar(query)
        .bind(owner_id)
        .fetch_optional(&mut **tx)
        .await?
        .flatten();
    if let Some(key) = managed_avatar_key(kind, owner_id, avatar.as_deref()) {
        retire_avatar_key(tx, &key).await?;
    }
    Ok(())
}

async fn retire_space_and_project_avatars(tx: &mut Tx, space_id: Uuid) -> Result<(), sqlx::Error> {
    let projects: Vec<ProjectAvatarRow> =
        sqlx::query_as("SELECT id, avatar_url FROM projects WHERE space_id=$1")
            .bind(space_id)
            .fetch_all(&mut **tx)
            .await?;
    for project in projects {
        if let Some(key) = managed_avatar_key(
            AvatarKind::Project,
            project.id,
            project.avatar_url.as_deref(),
        ) {
            retire_avatar_key(tx, &key).await?;
        }
    }
    retire_owner_avatar(tx, AvatarKind::Space, space_id).await
}
