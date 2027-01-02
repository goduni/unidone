use super::{ProjectFailure, Write};
use crate::application::tasks::{SEARCH_PAGE_SIZE, TaskSearch};
use crate::{
    BoardColumn, TaskPriority,
    application::tasks::TaskView,
    infrastructure::postgres::models::{board_column::BoardColumnRow, task::TaskRow},
};
use sqlx::{PgExecutor, types::Decimal};
use uuid::Uuid;

const MAX_PROJECT_LIST_TASKS: i64 = 5000;

macro_rules! task_query {
    ($suffix:literal) => {
        concat!(
            "SELECT t.*, p.key, c.is_complete,
                    EXISTS (
                        SELECT 1
                        FROM task_dependencies d
                        JOIN tasks blocker ON blocker.project_id = d.project_id AND blocker.id = d.blocker_id
                        JOIN board_columns bc ON bc.board_id = blocker.board_id AND bc.id = blocker.column_id
                        WHERE d.project_id = t.project_id
                          AND d.blocked_id = t.id
                          AND NOT bc.is_complete
                    ) AS is_blocked,
                    (SELECT count(*) FROM task_comments WHERE task_id = t.id) AS comment_count,
                    COALESCE((SELECT array_agg(tl.label_id ORDER BY tl.label_id)
                              FROM task_labels tl WHERE tl.task_id = t.id), '{}') AS label_ids,
                    p.key || '-' || parent.number::text AS parent_reference
             FROM tasks t
             JOIN projects p ON p.id = t.project_id
             JOIN board_columns c ON c.id = t.column_id
             LEFT JOIN tasks parent ON parent.id = t.parent_id
             WHERE t.project_id = $1",
            $suffix
        )
    };
}

pub(super) fn like_pattern(query: &str) -> String {
    let lowered = query.to_lowercase();
    let mut escaped = String::with_capacity(lowered.len().saturating_add(2));
    escaped.push('%');
    for ch in lowered.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped.push('%');
    escaped
}

pub(super) async fn list<'exec>(
    executor: impl PgExecutor<'exec>,
    project: Uuid,
) -> Result<Vec<TaskView>, ProjectFailure> {
    let rows = sqlx::query_as::<_, TaskRow>(task_query!(" ORDER BY t.position, t.number LIMIT $2"))
        .bind(project)
        .bind(MAX_PROJECT_LIST_TASKS)
        .fetch_all(executor)
        .await
        .map_err(ProjectFailure::storage("list tasks"))?;
    Ok(rows.into_iter().map(TaskRow::into_view).collect())
}

pub(super) async fn one<'exec>(
    executor: impl PgExecutor<'exec>,
    project: Uuid,
    id: Uuid,
) -> Result<TaskView, ProjectFailure> {
    sqlx::query_as::<_, TaskRow>(task_query!(" AND t.id = $2"))
        .bind(project)
        .bind(id)
        .fetch_optional(executor)
        .await
        .map_err(ProjectFailure::storage("read task"))?
        .map(TaskRow::into_view)
        .ok_or(ProjectFailure::TaskUnavailable)
}

pub(super) async fn by_number<'exec>(
    executor: impl PgExecutor<'exec>,
    project: Uuid,
    number: u64,
) -> Result<TaskView, ProjectFailure> {
    sqlx::query_as::<_, TaskRow>(task_query!(" AND t.number = $2"))
        .bind(project)
        .bind(Decimal::from(number))
        .fetch_optional(executor)
        .await
        .map_err(ProjectFailure::storage("find task by number"))?
        .map(TaskRow::into_view)
        .ok_or(ProjectFailure::TaskUnavailable)
}

const SEARCH_SQL: &str = task_query!(
    " AND t.number > $2
      AND ($3::text IS NULL OR lower(t.title) LIKE $3 ESCAPE '\\' OR lower(COALESCE(t.description, '')) LIKE $3 ESCAPE '\\')
      AND ($4::uuid IS NULL OR t.assignee_id = $4)
      AND ($5::boolean IS NULL OR c.is_complete = $5)
      AND ($6::uuid IS NULL OR t.column_id = $6)
      AND ($7::uuid IS NULL OR t.parent_id = $7)
      AND ($8::text IS NULL OR t.priority = $8)
      AND ($9::uuid IS NULL OR EXISTS(SELECT FROM task_labels tl WHERE tl.task_id = t.id AND tl.label_id = $9))
      AND ($10::uuid IS NULL OR t.board_id = $10)
      ORDER BY t.number LIMIT $11"
);

pub(super) async fn search<'exec>(
    executor: impl PgExecutor<'exec>,
    project: Uuid,
    filter: TaskSearch,
) -> Result<Vec<TaskView>, ProjectFailure> {
    let pattern = filter.query.as_deref().map(like_pattern);
    let rows = sqlx::query_as::<_, TaskRow>(SEARCH_SQL)
        .bind(project)
        .bind(Decimal::from(filter.after_number))
        .bind(pattern)
        .bind(filter.assignee_id)
        .bind(filter.is_complete)
        .bind(filter.column_id)
        .bind(filter.parent_id)
        .bind(filter.priority.map(TaskPriority::as_str))
        .bind(filter.label_id)
        .bind(filter.board_id)
        .bind(i64::from(SEARCH_PAGE_SIZE.saturating_add(1)))
        .fetch_all(executor)
        .await
        .map_err(ProjectFailure::storage("search tasks"))?;
    Ok(rows.into_iter().map(TaskRow::into_view).collect())
}

pub(super) async fn lock(tx: &mut Write, project: Uuid, id: Uuid) -> Result<(), ProjectFailure> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM tasks WHERE project_id=$1 AND id=$2 FOR UPDATE")
        .bind(project)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("lock task"))?
        .ok_or(ProjectFailure::TaskUnavailable)
        .map(drop)
}

pub(super) async fn column(
    tx: &mut Write,
    project: Uuid,
    id: Uuid,
) -> Result<BoardColumn, ProjectFailure> {
    sqlx::query_as::<_, BoardColumnRow>(
        "SELECT c.* FROM board_columns c JOIN boards b ON b.id=c.board_id
        WHERE b.project_id=$1 AND c.id=$2",
    )
    .bind(project)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("read task column"))?
    .map(BoardColumnRow::into_column)
    .ok_or(ProjectFailure::ColumnUnavailable)
}

pub(super) async fn assignee(
    tx: &mut Write,
    project: Uuid,
    user: Uuid,
) -> Result<(), ProjectFailure> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT u.id FROM project_members m JOIN users u ON u.id=m.user_id
        WHERE m.project_id=$1 AND u.id=$2 AND u.is_active FOR SHARE OF u",
    )
    .bind(project)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("check task assignee"))?
    .ok_or(ProjectFailure::InvalidAssignee)
    .map(drop)
}
