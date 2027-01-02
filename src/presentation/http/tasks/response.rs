use crate::TaskPriority;
use crate::application::moment::Moment;
use crate::application::tasks::{RelatedTask, TaskDetail, TaskView};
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
    comment_count: i64,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl From<TaskView> for TaskResponse {
    #[expect(
        clippy::too_many_lines,
        reason = "Map all fields of TaskView into the HTTP task payload"
    )]
    fn from(task: TaskView) -> Self {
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
            comment_count: task.comment_count,
            created_at: task.created_at.into(),
            updated_at: work.updated_at.into(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct TaskDetailResponse {
    #[serde(flatten)]
    task: TaskResponse,
    parent: Option<RelatedTask>,
    children: Vec<RelatedTask>,
}

impl From<TaskDetail> for TaskDetailResponse {
    fn from(detail: TaskDetail) -> Self {
        Self {
            task: detail.task.into(),
            parent: detail.parent,
            children: detail.children,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TaskDetailResponse;
    use crate::{
        TaskPriority,
        application::tasks::{RelatedTask, TaskDetail, TaskView},
        domain::task::TaskWork,
    };
    use std::time::SystemTime;
    use uuid::Uuid;

    fn sample_work(column_id: Uuid) -> TaskWork {
        TaskWork {
            title: String::from("Perf"),
            description: None,
            board_id: Uuid::new_v4(),
            column_id,
            position: 0,
            priority: TaskPriority::Medium,
            assignee_id: None,
            due_at: None,
            updated_at: SystemTime::UNIX_EPOCH,
        }
    }

    fn sample_view(parent_id: Uuid, column_id: Uuid) -> TaskView {
        TaskView {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            number: 5,
            reference: String::from("UNIDONE-5"),
            parent_reference: Some(String::from("UNIDONE-1")),
            parent_id: Some(parent_id),
            created_by: Uuid::new_v4(),
            created_at: SystemTime::UNIX_EPOCH,
            work: sample_work(column_id),
            is_complete: false,
            comment_count: 1,
            label_ids: Vec::new(),
        }
    }

    fn sample_related(id: Uuid, reference: &str, column_id: Uuid) -> RelatedTask {
        RelatedTask {
            id,
            reference: String::from(reference),
            title: String::from("Related"),
            column_id,
            is_complete: false,
        }
    }

    #[test]
    fn task_detail_response_flattens_task_fields_with_parent_and_children() {
        let parent_id = Uuid::new_v4();
        let column_id = Uuid::new_v4();
        let mut child = sample_related(Uuid::new_v4(), "UNIDONE-6", column_id);
        child.is_complete = true;
        let detail = TaskDetail {
            task: sample_view(parent_id, column_id),
            parent: Some(sample_related(parent_id, "UNIDONE-1", column_id)),
            children: vec![child],
        };
        let encoded = serde_json::to_value(TaskDetailResponse::from(detail))
            .expect("detail response should serialize");
        assert_eq!(encoded["reference"], "UNIDONE-5");
        assert_eq!(encoded["parent"]["reference"], "UNIDONE-1");
        assert_eq!(encoded["children"][0]["reference"], "UNIDONE-6");
        assert_eq!(encoded["children"][0]["is_complete"], true);
    }
}
