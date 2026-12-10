use super::{ProjectFailure, TaskAccess, Write, uploads};
use crate::application::comments::Comment;
use crate::infrastructure::postgres::{
    cleanup_queue,
    inbox_dispatch::{
        mentions,
        tasks::{self as task_notices, CommentEditNotice},
    },
};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(FromRow)]
struct DetachedFile {
    id: Uuid,
    storage_key: String,
    upload_expires_at: Option<OffsetDateTime>,
}

pub(super) async fn attach(
    tx: &mut Write,
    scope: TaskAccess,
    comment: Uuid,
    ids: &[Uuid],
) -> Result<(), ProjectFailure> {
    for &id in ids {
        let _ = uploads::publish(tx, scope, id, Some(comment)).await?;
    }
    Ok(())
}

pub(super) async fn detach(
    tx: &mut Write,
    comment: Uuid,
    ids: &[Uuid],
) -> Result<(), ProjectFailure> {
    let removed = delete_comment_attachments(tx, comment, ids).await?;
    if let Some(missing) = ids
        .iter()
        .find(|id| !removed.iter().any(|row| row.id == **id))
    {
        return Err(ProjectFailure::CommentAttachmentUnavailable(*missing));
    }
    for file in removed {
        cleanup_queue::enqueue_attachment(tx, &file.storage_key, file.upload_expires_at)
            .await
            .map_err(ProjectFailure::storage("queue detached comment file"))?;
    }
    Ok(())
}

async fn delete_comment_attachments(
    tx: &mut Write,
    comment: Uuid,
    ids: &[Uuid],
) -> Result<Vec<DetachedFile>, ProjectFailure> {
    sqlx::query_as(
        "DELETE FROM task_attachments WHERE comment_id=$1 AND id=ANY($2)
         RETURNING id, storage_key, upload_expires_at",
    )
    .bind(comment)
    .bind(ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("remove comment attachments"))
}

pub(super) async fn edit(
    tx: &mut Write,
    scope: TaskAccess,
    current: &Comment,
    body: Option<&str>,
) -> Result<(), ProjectFailure> {
    if current.body.as_deref() == body {
        let _ = sqlx::query("UPDATE task_comments SET edited_at=clock_timestamp() WHERE id=$1")
            .bind(current.id)
            .execute(&mut **tx)
            .await
            .map_err(ProjectFailure::storage("edit task comment"))?;
        return Ok(());
    }
    edit_body(tx, scope, current, body).await
}

async fn edit_body(
    tx: &mut Write,
    scope: TaskAccess,
    current: &Comment,
    body: Option<&str>,
) -> Result<(), ProjectFailure> {
    let resolved = mentions::resolve(tx, scope.project.project, body)
        .await
        .map_err(ProjectFailure::storage("resolve comment mentions"))?;
    update_comment_body(tx, current.id, body, &resolved).await?;
    let notice = CommentEditNotice {
        actor: scope.project.scope.actor,
        task_id: scope.task,
        comment_id: current.id,
        previous: &current.mention_ids,
        current: &resolved,
    };
    task_notices::comment_edited(tx, &notice)
        .await
        .map_err(ProjectFailure::storage("notify comment mentions"))
}

async fn update_comment_body(
    tx: &mut Write,
    comment_id: Uuid,
    body: Option<&str>,
    resolved: &[Uuid],
) -> Result<(), ProjectFailure> {
    let _ = sqlx::query(
        "UPDATE task_comments SET body=$2, mention_ids=$3, edited_at=clock_timestamp() WHERE id=$1",
    )
    .bind(comment_id)
    .bind(body)
    .bind(resolved)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("edit task comment"))?;
    Ok(())
}
