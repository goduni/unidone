mod reactions;
mod read;
mod write;
use super::{
    PgAttachments, ProjectFailure, TaskAccess, UploadPurpose, Write, access, queries, uploads,
};
use crate::application::comments::{
    self, Comment, CommentChanges, CommentPage, CommentReaction, Comments, NewComment, PageRequest,
    ReactionEmoji,
};
use crate::infrastructure::postgres::{
    cleanup_queue,
    inbox_dispatch::{
        mentions,
        tasks::{self as task_notices, CommentCreatedNotice, CommentRemovedNotice},
    },
};
use async_trait::async_trait;
use std::collections::HashSet;
use uuid::Uuid;

fn duplicate(ids: &[Uuid]) -> Option<Uuid> {
    let mut seen = HashSet::new();
    ids.iter().copied().find(|id| !seen.insert(*id))
}

// Resolve reservations under current permissions, then release all locks before contacting S3.
// Publication reclaims the same single-use reservations under the task write lock.
async fn verify(
    store: &PgAttachments,
    scope: TaskAccess,
    ids: &[Uuid],
) -> Result<(), ProjectFailure> {
    if ids.is_empty() {
        return Ok(());
    }
    if let Some(id) = duplicate(ids) {
        return Err(ProjectFailure::DuplicateUpload(id));
    }
    let mut tx = store.writer(scope).await?;
    let mut pending = Vec::with_capacity(ids.len());
    for &id in ids {
        pending.push(uploads::pending(&mut tx, scope, id, UploadPurpose::Comment).await?);
    }
    access::commit(tx).await?;
    for upload in pending {
        store.verify_size(&upload).await?;
    }
    Ok(())
}

async fn finish(
    store: &PgAttachments,
    mut tx: Write,
    scope: TaskAccess,
    id: Uuid,
) -> Result<Comment, ProjectFailure> {
    let comment = read::one(&mut tx, scope, id).await?;
    comments::require_content(comment.body.as_deref(), comment.attachments.len())?;
    queries::touch(&mut tx, scope.task).await?;
    access::commit(tx).await?;
    store
        .events
        .task_changed(scope.project.scope.space, scope.project.project, scope.task);
    Ok(comment)
}

#[async_trait]
impl Comments for PgAttachments {
    async fn get(&self, scope: TaskAccess, id: Uuid) -> Result<Comment, ProjectFailure> {
        let mut tx = self.reader(scope).await?;
        let comment = read::one(&mut tx, scope, id).await?;
        access::commit(tx).await?;
        Ok(comment)
    }

    async fn list(
        &self,
        scope: TaskAccess,
        page: PageRequest,
    ) -> Result<CommentPage, ProjectFailure> {
        let mut tx = self.reader(scope).await?;
        let timeline = read::page(&mut tx, scope, page).await?;
        access::commit(tx).await?;
        Ok(timeline)
    }

    async fn create(
        &self,
        scope: TaskAccess,
        draft: NewComment,
    ) -> Result<Comment, ProjectFailure> {
        let text = comments::body(draft.body)?;
        let uploads = draft.upload_ids;
        comments::require_content(text.as_deref(), uploads.len())?;
        verify(self, scope, &uploads).await?;
        let mut tx = self.writer(scope).await?;
        let links = CommentLinks {
            uploads: &uploads,
            reply_to_id: draft.reply_to_id,
        };
        let id = create_in_tx(&mut tx, scope, text.as_deref(), links).await?;
        finish(self, tx, scope, id).await
    }

    async fn update(
        &self,
        scope: TaskAccess,
        id: Uuid,
        changes: CommentChanges,
    ) -> Result<Comment, ProjectFailure> {
        verify(self, scope, &changes.add_upload_ids).await?;
        let mut tx = self.writer(scope).await?;
        let current = read::one(&mut tx, scope, id).await?;
        current.permissions.update.require_author_access()?;
        let text = comments::body(changes.body.or_else(|| current.body.clone()))?;
        if text == current.body
            && changes.add_upload_ids.is_empty()
            && changes.remove_attachment_ids.is_empty()
        {
            return Ok(current);
        }
        if let Some(repeated) = duplicate(&changes.remove_attachment_ids) {
            return Err(ProjectFailure::DuplicateAttachment(repeated));
        }
        write::detach(&mut tx, id, &changes.remove_attachment_ids).await?;
        write::attach(&mut tx, scope, id, &changes.add_upload_ids).await?;
        write::edit(&mut tx, scope, &current, text.as_deref()).await?;
        finish(self, tx, scope, id).await
    }

    async fn delete(&self, scope: TaskAccess, id: Uuid) -> Result<(), ProjectFailure> {
        let mut tx = self.writer(scope).await?;
        read::one(&mut tx, scope, id)
            .await?
            .permissions
            .delete
            .require_author_access()?;
        delete_in_tx(&mut tx, scope, id).await?;
        queries::touch(&mut tx, scope.task).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(scope.project.scope.space, scope.project.project, scope.task);
        Ok(())
    }

    async fn toggle_reaction(
        &self,
        scope: TaskAccess,
        id: Uuid,
        emoji: ReactionEmoji,
    ) -> Result<Vec<CommentReaction>, ProjectFailure> {
        let mut tx = self.writer(scope).await?;
        let updated = reactions::toggle(&mut tx, scope, id, &emoji).await?;
        queries::touch(&mut tx, scope.task).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(scope.project.scope.space, scope.project.project, scope.task);
        Ok(updated)
    }
}

struct CommentLinks<'ids> {
    uploads: &'ids [Uuid],
    reply_to_id: Option<Uuid>,
}

async fn create_in_tx(
    tx: &mut Write,
    scope: TaskAccess,
    text: Option<&str>,
    links: CommentLinks<'_>,
) -> Result<Uuid, ProjectFailure> {
    if let Some(parent) = links.reply_to_id {
        read::require_reply(tx, scope.task, parent).await?;
    }
    let resolved = mentions::resolve(tx, scope.project.project, text)
        .await
        .map_err(ProjectFailure::storage("resolve comment mentions"))?;
    let row = NewCommentRow::new(text, links.reply_to_id, &resolved);
    let id = save_comment_and_files(tx, scope, row, links.uploads).await?;
    let meta = CommentCreatedMeta {
        mentions: &resolved,
        reply_to_id: links.reply_to_id,
    };
    notify_comment_created(tx, scope, id, meta).await?;
    Ok(id)
}

async fn save_comment_and_files(
    tx: &mut Write,
    scope: TaskAccess,
    row: NewCommentRow<'_>,
    uploads: &[Uuid],
) -> Result<Uuid, ProjectFailure> {
    let id = insert_comment_row(tx, scope, row).await?;
    write::attach(tx, scope, id, uploads).await?;
    Ok(id)
}

struct CommentCreatedMeta<'ids> {
    mentions: &'ids [Uuid],
    reply_to_id: Option<Uuid>,
}

async fn notify_comment_created(
    tx: &mut Write,
    scope: TaskAccess,
    comment_id: Uuid,
    meta: CommentCreatedMeta<'_>,
) -> Result<(), ProjectFailure> {
    let notice = CommentCreatedNotice {
        task_id: scope.task,
        comment_id,
        author_id: scope.project.scope.actor,
        mentions: meta.mentions,
        reply_to_id: meta.reply_to_id,
    };
    task_notices::comment_created(tx, &notice)
        .await
        .map_err(ProjectFailure::storage("notify task comment"))
}

async fn delete_in_tx(tx: &mut Write, scope: TaskAccess, id: Uuid) -> Result<(), ProjectFailure> {
    cleanup_queue::enqueue_comment_attachments(tx, id)
        .await
        .map_err(ProjectFailure::storage("queue comment attachment cleanup"))?;
    let author_id: Option<Uuid> = sqlx::query_scalar(
        "DELETE FROM task_comments WHERE task_id=$1 AND id=$2 RETURNING author_id",
    )
    .bind(scope.task)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("delete task comment"))?;
    if let Some(author) = author_id {
        notify_comment_removed(tx, scope, id, author).await?;
    }
    Ok(())
}

async fn notify_comment_removed(
    tx: &mut Write,
    scope: TaskAccess,
    comment_id: Uuid,
    author_id: Uuid,
) -> Result<(), ProjectFailure> {
    let notice = CommentRemovedNotice {
        actor: scope.project.scope.actor,
        task_id: scope.task,
        comment_id,
        author_id,
    };
    task_notices::comment_removed(tx, &notice)
        .await
        .map_err(ProjectFailure::storage("notify comment removal"))
}

struct NewCommentRow<'text> {
    body: Option<&'text str>,
    reply_to_id: Option<Uuid>,
    resolved: &'text [Uuid],
}

impl<'text> NewCommentRow<'text> {
    const fn new(
        body: Option<&'text str>,
        reply_to_id: Option<Uuid>,
        resolved: &'text [Uuid],
    ) -> Self {
        Self {
            body,
            reply_to_id,
            resolved,
        }
    }
}

async fn insert_comment_row(
    tx: &mut Write,
    scope: TaskAccess,
    row: NewCommentRow<'_>,
) -> Result<Uuid, ProjectFailure> {
    sqlx::query_scalar(
        "INSERT INTO task_comments(task_id,author_id,body,reply_to_id,mention_ids)
         VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(scope.task)
    .bind(scope.project.scope.actor)
    .bind(row.body)
    .bind(row.reply_to_id)
    .bind(row.resolved)
    .fetch_one(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("create task comment"))
}
