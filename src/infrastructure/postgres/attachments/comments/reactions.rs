use super::{ProjectFailure, TaskAccess, Write};
use crate::application::comments::{CommentReaction, ReactionEmoji};
use sqlx::FromRow;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(FromRow)]
struct ReactionRow {
    comment_id: Uuid,
    user_id: Uuid,
    emoji: String,
}

pub(super) type ReactionsByComment = HashMap<Uuid, Vec<CommentReaction>>;

pub(super) async fn by_comments(
    tx: &mut Write,
    ids: &[Uuid],
    actor: Uuid,
) -> Result<ReactionsByComment, ProjectFailure> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, ReactionRow>(
        "SELECT comment_id, user_id, emoji
         FROM comment_reactions
         WHERE comment_id = ANY($1)
         ORDER BY created_at, user_id",
    )
    .bind(ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("list comment reactions"))?;
    Ok(group_reactions(rows, actor))
}

fn group_reactions(rows: Vec<ReactionRow>, actor: Uuid) -> ReactionsByComment {
    let mut grouped: ReactionsByComment = HashMap::new();
    for row in rows {
        let bucket = grouped.entry(row.comment_id).or_default();
        push_reaction(bucket, row.emoji, row.user_id, actor);
    }
    grouped
}

fn push_reaction(bucket: &mut Vec<CommentReaction>, emoji: String, user_id: Uuid, actor: Uuid) {
    if let Some(existing) = bucket.iter_mut().find(|group| group.emoji == emoji) {
        existing.count = existing.count.saturating_add(1);
        existing.reacted |= user_id == actor;
        existing.user_ids.push(user_id);
    } else {
        bucket.push(CommentReaction {
            emoji,
            count: 1,
            reacted: user_id == actor,
            user_ids: vec![user_id],
        });
    }
}

pub(super) async fn toggle(
    tx: &mut Write,
    scope: TaskAccess,
    comment_id: Uuid,
    emoji: &ReactionEmoji,
) -> Result<Vec<CommentReaction>, ProjectFailure> {
    require_comment(tx, scope.task, comment_id).await?;
    let actor = scope.project.scope.actor;
    if !delete_reaction(tx, comment_id, actor, emoji.as_str()).await? {
        insert_reaction(tx, comment_id, actor, emoji.as_str()).await?;
    }
    Ok(by_comments(tx, &[comment_id], actor)
        .await?
        .remove(&comment_id)
        .unwrap_or_default())
}

async fn delete_reaction(
    tx: &mut Write,
    comment_id: Uuid,
    user_id: Uuid,
    emoji: &str,
) -> Result<bool, ProjectFailure> {
    let deleted = sqlx::query(
        "DELETE FROM comment_reactions
         WHERE comment_id = $1 AND user_id = $2 AND emoji = $3",
    )
    .bind(comment_id)
    .bind(user_id)
    .bind(emoji)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("remove comment reaction"))?;
    Ok(deleted.rows_affected() > 0)
}

async fn require_comment(
    tx: &mut Write,
    task_id: Uuid,
    comment_id: Uuid,
) -> Result<(), ProjectFailure> {
    sqlx::query("SELECT FROM task_comments WHERE task_id = $1 AND id = $2")
        .bind(task_id)
        .bind(comment_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("find reaction comment"))?
        .map(drop)
        .ok_or(ProjectFailure::CommentUnavailable)
}

async fn insert_reaction(
    tx: &mut Write,
    comment_id: Uuid,
    user_id: Uuid,
    emoji: &str,
) -> Result<(), ProjectFailure> {
    let _ = sqlx::query(
        "INSERT INTO comment_reactions (comment_id, user_id, emoji)
         VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
    )
    .bind(comment_id)
    .bind(user_id)
    .bind(emoji)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("add comment reaction"))?;
    Ok(())
}
