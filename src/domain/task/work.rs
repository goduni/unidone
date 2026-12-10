use super::{TaskError, TaskPriority};
use crate::BoardColumn;
use std::time::SystemTime;
use uuid::Uuid;

pub(crate) struct TaskWork {
    pub title: String,
    pub description: Option<String>,
    pub board_id: Uuid,
    pub column_id: Uuid,
    pub position: u64,
    pub priority: TaskPriority,
    pub assignee_id: Option<Uuid>,
    pub due_at: Option<SystemTime>,
    pub updated_at: SystemTime,
}

impl TaskWork {
    pub(crate) fn validate_title(title: &str) -> Result<(), TaskError> {
        if title.trim().is_empty() {
            Err(TaskError::BlankTitle)
        } else {
            Ok(())
        }
    }

    pub(crate) fn set_assignee(&mut self, assignee_id: Option<Uuid>, at: SystemTime) {
        if self.assignee_id != assignee_id {
            self.assignee_id = assignee_id;
            self.updated_at = self.updated_at.max(at);
        }
    }

    pub(crate) fn set_due_at(&mut self, due_at: Option<SystemTime>, at: SystemTime) {
        if self.due_at != due_at {
            self.due_at = due_at;
            self.updated_at = self.updated_at.max(at);
        }
    }

    pub(crate) fn set_priority(&mut self, priority: TaskPriority, at: SystemTime) {
        if self.priority != priority {
            self.priority = priority;
            self.updated_at = self.updated_at.max(at);
        }
    }

    pub(crate) fn rename(&mut self, title: String, at: SystemTime) -> Result<(), TaskError> {
        Self::validate_title(&title)?;
        if self.title != title {
            self.title = title;
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }

    pub(crate) fn set_description(&mut self, description: Option<String>, at: SystemTime) {
        if self.description != description {
            self.description = description;
            self.updated_at = self.updated_at.max(at);
        }
    }

    pub(crate) fn move_to_column(
        &mut self,
        destination: &BoardColumn,
        at: SystemTime,
    ) -> Result<(), TaskError> {
        if self.board_id != destination.board_id() {
            return Err(TaskError::DifferentBoard);
        }
        if self.column_id != destination.id() {
            self.column_id = destination.id();
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }

    pub(crate) fn move_to_board_column(&mut self, destination: &BoardColumn, at: SystemTime) {
        if self.board_id != destination.board_id() || self.column_id != destination.id() {
            self.board_id = destination.board_id();
            self.column_id = destination.id();
            self.updated_at = self.updated_at.max(at);
        }
    }
}
