use crate::{TaskPriority, application::tasks::TaskView, domain::task::TaskWork};
use sqlx::FromRow;
use sqlx::types::Decimal;
use sqlx::types::time::OffsetDateTime;
use uuid::Uuid;

/// Task details joined with the project key and current completion state.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct TaskRow {
    key: String,
    due_at: Option<OffsetDateTime>,
    parent_reference: Option<String>,
    is_complete: bool,
    is_blocked: bool,
    comment_count: i64,
    label_ids: Vec<Uuid>,
    id: Uuid,
    project_id: Uuid,
    #[sqlx(try_from = "Decimal")]
    number: u64,
    title: String,
    description: Option<String>,
    board_id: Uuid,
    column_id: Uuid,
    #[sqlx(try_from = "i64")]
    position: u64,
    #[sqlx(try_from = "String")]
    priority: TaskPriority,
    parent_id: Option<Uuid>,
    created_by: Uuid,
    assignee_id: Option<Uuid>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TaskRow {
    #[expect(
        clippy::too_many_lines,
        reason = "Map each persisted task field into the read model"
    )]
    pub(in crate::infrastructure::postgres) fn into_view(self) -> TaskView {
        TaskView {
            id: self.id,
            project_id: self.project_id,
            number: self.number,
            reference: format!("{}-{}", self.key, self.number),
            parent_reference: self.parent_reference,
            parent_id: self.parent_id,
            created_by: self.created_by,
            created_at: self.created_at.into(),
            work: TaskWork {
                title: self.title,
                description: self.description,
                board_id: self.board_id,
                column_id: self.column_id,
                position: self.position,
                priority: self.priority,
                assignee_id: self.assignee_id,
                due_at: self.due_at.map(Into::into),
                updated_at: self.updated_at.into(),
            },
            is_complete: self.is_complete,
            is_blocked: self.is_blocked,
            comment_count: self.comment_count,
            label_ids: self.label_ids,
        }
    }
}
