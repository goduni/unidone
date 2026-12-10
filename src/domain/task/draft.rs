use super::{TaskError, TaskPriority};
use crate::BoardColumn;
use std::time::SystemTime;
use uuid::Uuid;

pub(crate) struct ProjectItem {
    pub project_id: Uuid,
    pub id: Uuid,
}

pub(crate) struct TaskDraft<'column> {
    pub title: String,
    pub description: Option<String>,
    pub board: ProjectItem,
    pub column: &'column BoardColumn,
    pub parent: Option<ProjectItem>,
    pub assignee_id: Option<Uuid>,
    pub priority: TaskPriority,
    pub due_at: Option<SystemTime>,
    pub created_at: SystemTime,
}

impl TaskDraft<'_> {
    pub(super) fn into_work(self) -> super::TaskWork {
        super::TaskWork {
            title: self.title,
            description: self.description,
            board_id: self.column.board_id(),
            column_id: self.column.id(),
            position: 0,
            priority: self.priority,
            assignee_id: self.assignee_id,
            due_at: self.due_at,
            updated_at: self.created_at,
        }
    }

    pub(super) fn check_links(&self, project: Uuid) -> Result<(), TaskError> {
        if self
            .parent
            .as_ref()
            .is_some_and(|parent| parent.project_id != project)
        {
            return Err(TaskError::UnknownParent);
        }
        if self.board.project_id != project {
            return Err(TaskError::DifferentProject);
        }
        if self.column.board_id() != self.board.id {
            return Err(TaskError::UnknownColumn);
        }
        Ok(())
    }
}
