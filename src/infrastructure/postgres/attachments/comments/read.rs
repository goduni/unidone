use super::{ProjectFailure, TaskAccess, Write, reactions};
use crate::application::comments::{
    Author, CollectionPermissions, Comment, CommentPage, CommentReaction, PageRequest, TimelineKey,
    format_timeline_cursor,
};
use crate::application::{attachments::Attachment, comments::CommentPermissions};
use crate::infrastructure::postgres::{models::task_attachment::TaskAttachmentRow, projects::read};
use sqlx::FromRow;
use std::collections::HashMap;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(FromRow)]
struct Row {
    id: Uuid,
    author_id: Uuid,
    reply_to_id: Option<Uuid>,
    mention_ids: Vec<Uuid>,
    login: String,
    name: String,
    is_bot: bool,
    body: Option<String>,
    created_at: OffsetDateTime,
    edited_at: Option<OffsetDateTime>,
}

macro_rules! select_comments {
    ($filter:literal) => {
        concat!("SELECT c.id,c.task_id,c.author_id,c.body,c.reply_to_id,c.mention_ids,c.created_at,c.edited_at,u.login,u.name,u.is_bot FROM task_comments c JOIN users u ON u.id=c.author_id WHERE c.task_id=$1 ", $filter)
    }
}

#[derive(FromRow)]
struct CommentFile {
    comment_id: Uuid,
    #[sqlx(flatten)]
    file: TaskAttachmentRow,
}

type FilesByComment = HashMap<Uuid, Vec<Attachment>>;
async fn files(tx: &mut Write, ids: Vec<Uuid>) -> Result<FilesByComment, ProjectFailure> {
    let files = sqlx::query_as::<_, CommentFile>(
        "SELECT * FROM task_attachments WHERE comment_id=ANY($1) ORDER BY created_at,id",
    )
    .bind(ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("list comment attachments"))?;
    let mut grouped = HashMap::<_, Vec<_>>::new();
    for row in files {
        grouped
            .entry(row.comment_id)
            .or_default()
            .push(row.file.into_metadata());
    }
    Ok(grouped)
}
impl Row {
    fn into_comment(
        self,
        permissions: CommentPermissions,
        attachments: Vec<Attachment>,
        reactions: Vec<CommentReaction>,
    ) -> Comment {
        Comment {
            id: self.id,
            reply_to_id: self.reply_to_id,
            mention_ids: self.mention_ids,
            author: Author {
                user_id: self.author_id,
                login: self.login,
                name: self.name,
                is_bot: self.is_bot,
            },
            body: self.body,
            created_at: self.created_at,
            edited_at: self.edited_at,
            attachments,
            reactions,
            permissions,
        }
    }
}
struct CommentContext<'perm> {
    actor: Uuid,
    role: crate::ProjectRole,
    permissions: &'perm CollectionPermissions,
}

async fn assemble(
    tx: &mut Write,
    scope: TaskAccess,
    rows: Vec<Row>,
) -> Result<CommentPage, ProjectFailure> {
    let project = read::one(tx, scope.project).await?;
    let permissions = CollectionPermissions::new(&project);
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let grouped_files = files(tx, ids.clone()).await?;
    let grouped_reactions = reactions::by_comments(tx, &ids, scope.project.scope.actor).await?;
    let ctx = CommentContext {
        actor: scope.project.scope.actor,
        role: project.role,
        permissions: &permissions,
    };
    let comments = map_comments(rows, &ctx, grouped_files, grouped_reactions);
    Ok(CommentPage {
        comments,
        next_cursor: None,
        permissions,
    })
}

fn map_comments(
    rows: Vec<Row>,
    ctx: &CommentContext<'_>,
    mut grouped_files: FilesByComment,
    mut grouped_reactions: reactions::ReactionsByComment,
) -> Vec<Comment> {
    rows.into_iter()
        .map(|row| {
            let rights = ctx.permissions.comment(ctx.actor, row.author_id, ctx.role);
            let attachments = grouped_files.remove(&row.id).unwrap_or_default();
            let comment_reactions = grouped_reactions.remove(&row.id).unwrap_or_default();
            row.into_comment(rights, attachments, comment_reactions)
        })
        .collect()
}

pub(super) async fn require_reply(
    tx: &mut Write,
    task: Uuid,
    id: Uuid,
) -> Result<(), ProjectFailure> {
    sqlx::query("SELECT FROM task_comments WHERE task_id=$1 AND id=$2")
        .bind(task)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("find reply target"))?
        .map(drop)
        .ok_or(ProjectFailure::ReplyUnavailable)
}

pub(super) async fn one(
    tx: &mut Write,
    scope: TaskAccess,
    id: Uuid,
) -> Result<Comment, ProjectFailure> {
    let row = sqlx::query_as(select_comments!("AND c.id=$2"))
        .bind(scope.task)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("read task comment"))?
        .ok_or(ProjectFailure::CommentUnavailable)?;
    assemble(tx, scope, vec![row])
        .await?
        .comments
        .pop()
        .ok_or(ProjectFailure::CommentUnavailable)
}

pub(super) async fn page(
    tx: &mut Write,
    scope: TaskAccess,
    page: PageRequest,
) -> Result<CommentPage, ProjectFailure> {
    let limit = page.limit()?;
    let start = page.start()?;
    let mut rows = timeline(tx, scope.task, limit, start).await?;
    let has_more = rows.len() > usize::from(limit);
    rows.truncate(usize::from(limit));
    let mut timeline = assemble(tx, scope, rows).await?;
    if has_more && let Some(last) = timeline.comments.last() {
        timeline.next_cursor = Some(format_timeline_cursor(last.created_at, last.id));
    }
    Ok(timeline)
}

async fn timeline(
    tx: &mut Write,
    task: Uuid,
    limit: u8,
    start: Option<TimelineKey>,
) -> Result<Vec<Row>, ProjectFailure> {
    sqlx::query_as::<_, Row>(select_comments!(
        "AND ($2::timestamptz IS NULL OR (c.created_at,c.id)<($2,$3::uuid))
        ORDER BY c.created_at DESC,c.id DESC LIMIT $4"
    ))
    .bind(task)
    .bind(start.map(|pair| pair.0))
    .bind(start.map(|pair| pair.1))
    .bind(i64::from(limit.saturating_add(1)))
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("read comment timeline"))
}
