use crate::TaskPriority;
use crate::application::moment::Moment;
use crate::application::tasks::{TaskDependencies, TaskDependencySummary, TaskView};
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Serialize)]
pub(super) struct TaskResponse {
    id: Uuid,
    project_id: Uuid,
    number: u64,
    due_at: Option<Moment>,
    reference: String,
    title: String,
    description: Option<String>,
    board_id: Uuid,
    column_id: Uuid,
    position: u64,
    priority: TaskPriority,
    label_ids: Vec<Uuid>,
    parent_id: Option<Uuid>,
    assignee_id: Option<Uuid>,
    created_by: Uuid,
    is_complete: bool,
    is_blocked: bool,
    comment_count: i64,
    blocked_by: Vec<TaskDependencySummary>,
    blocks: Vec<TaskDependencySummary>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl TaskResponse {
    #[expect(
        clippy::too_many_lines,
        reason = "Map all fields of TaskView and its dependencies into the HTTP task payload"
    )]
    pub(super) fn from_parts(task: TaskView, dependencies: TaskDependencies) -> Self {
        let work = task.work;
        Self {
            id: task.id,
            project_id: task.project_id,
            number: task.number,
            due_at: work.due_at.map(|at| Moment(at.into())),
            reference: task.reference,
            title: work.title,
            description: work.description,
            board_id: work.board_id,
            column_id: work.column_id,
            position: work.position,
            priority: work.priority,
            label_ids: task.label_ids,
            parent_id: task.parent_id,
            assignee_id: work.assignee_id,
            created_by: task.created_by,
            is_complete: task.is_complete,
            is_blocked: task.is_blocked,
            comment_count: task.comment_count,
            blocked_by: dependencies.blocked_by,
            blocks: dependencies.blocks,
            created_at: task.created_at.into(),
            updated_at: work.updated_at.into(),
        }
    }
}
