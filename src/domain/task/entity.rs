use super::{
    NewAttachment, NewTask, ProjectItem, Task, TaskAttachment, TaskDraft, TaskError, TaskPriority,
    TaskWork,
};
use crate::domain::{
    board::{BoardColumn, Completion},
    project::{ArchivedProject, Project},
};
use std::{collections::BTreeMap, time::SystemTime};
use uuid::Uuid;

impl Task {
    /// Creates an independent task and reserves its project-local number.
    ///
    /// # Errors
    /// Requires an active project, a nonblank title, an available project number, a column in that project, and a project-local parent if supplied.
    pub fn new(
        project: &mut Project,
        created_by: Uuid,
        draft: NewTask<'_>,
    ) -> Result<Self, TaskError> {
        let (board, column_id) = draft.column;
        let resolved = TaskDraft {
            title: draft.title,
            description: draft.description,
            board: ProjectItem {
                project_id: board.project_id(),
                id: board.id(),
            },
            column: board.column(column_id).ok_or(TaskError::UnknownColumn)?,
            parent: draft.parent.map(|parent| ProjectItem {
                project_id: parent.project_id,
                id: parent.id,
            }),
            assignee_id: draft.assignee_id,
            priority: TaskPriority::None,
            due_at: None,
            created_at: draft.created_at,
        };
        Self::create(project, created_by, resolved)
    }

    pub(crate) fn create(
        project: &mut Project,
        created_by: Uuid,
        draft: TaskDraft<'_>,
    ) -> Result<Self, TaskError> {
        project
            .require_active()
            .map_err(|ArchivedProject| TaskError::ProjectArchived)?;
        TaskWork::validate_title(&draft.title)?;
        draft.check_links(project.id())?;
        let number = project
            .issue_task_number()
            .ok_or(TaskError::NumberExhausted)?;
        Ok(Self {
            id: Uuid::new_v4(),
            project_id: project.id(),
            number,
            parent_id: draft.parent.as_ref().map(|parent| parent.id),
            created_by,
            created_at: draft.created_at,
            work: draft.into_work(),
            attachments: BTreeMap::new(),
        })
    }

    /// UUID v4 primary key.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// Project containing the task.
    #[must_use]
    pub const fn project_id(&self) -> Uuid {
        self.project_id
    }

    /// Project-local task number starting at one.
    #[must_use]
    pub const fn number(&self) -> u64 {
        self.number
    }

    /// Display title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.work.title
    }

    /// Optional description.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.work.description.as_deref()
    }

    /// Board containing the task.
    #[must_use]
    pub const fn board_id(&self) -> Uuid {
        self.work.board_id
    }

    /// Project key and local task number.
    ///
    /// # Errors
    /// Requires the project that issued the task number.
    pub fn reference(&self, project: &Project) -> Result<String, TaskError> {
        self.check_project(project)?;
        Ok(format!("{}-{}", project.key(), self.number))
    }

    /// Whether the current column marks its tasks as completed.
    ///
    /// # Errors
    /// Requires the column containing this task.
    pub fn is_complete(&self, column: &BoardColumn) -> Result<bool, TaskError> {
        if self.work.column_id != column.id() {
            return Err(TaskError::UnknownColumn);
        }
        Ok(column.completion() == Completion::Complete)
    }

    /// The task's current column.
    #[must_use]
    pub const fn column_id(&self) -> Uuid {
        self.work.column_id
    }

    /// The task's parent, if any.
    #[must_use]
    pub const fn parent_id(&self) -> Option<Uuid> {
        self.parent_id
    }

    /// Account that created the task.
    #[must_use]
    pub const fn created_by(&self) -> Uuid {
        self.created_by
    }

    /// ID of the user currently responsible for the task.
    #[must_use]
    pub const fn assignee_id(&self) -> Option<Uuid> {
        self.work.assignee_id
    }

    /// Optional deadline for completing this task.
    #[must_use]
    pub const fn due_at(&self) -> Option<SystemTime> {
        self.work.due_at
    }

    /// Priority level of this task.
    #[must_use]
    pub const fn priority(&self) -> TaskPriority {
        self.work.priority
    }

    /// Sets the task priority.
    pub fn set_priority(&mut self, priority: TaskPriority, at: SystemTime) {
        self.work.set_priority(priority, at);
    }

    /// Sets or clears the task deadline.
    pub fn set_due_at(&mut self, due_at: Option<SystemTime>, at: SystemTime) {
        self.work.set_due_at(due_at, at);
    }

    /// Assigns the task to a user or clears its assignment.
    pub fn set_assignee(&mut self, assignee_id: Option<Uuid>, at: SystemTime) {
        self.work.set_assignee(assignee_id, at);
    }

    /// When the task was created.
    #[must_use]
    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    /// When the task or its attachments last changed.
    #[must_use]
    pub const fn updated_at(&self) -> SystemTime {
        self.work.updated_at
    }

    /// Looks up one attachment by its own ID.
    #[must_use]
    pub fn attachment(&self, id: Uuid) -> Option<&TaskAttachment> {
        self.attachments.get(&id)
    }

    /// The files attached to this task.
    pub fn attachments(&self) -> impl Iterator<Item = &TaskAttachment> {
        self.attachments.values()
    }

    fn check_project(&self, project: &Project) -> Result<(), TaskError> {
        if self.project_id == project.id() {
            Ok(())
        } else {
            Err(TaskError::DifferentProject)
        }
    }

    /// Changes a task's title.
    ///
    /// # Errors
    /// Requires a nonblank title.
    pub fn rename(&mut self, title: String, at: SystemTime) -> Result<(), TaskError> {
        self.work.rename(title, at)
    }

    /// Sets or clears a task's description.
    pub fn set_description(&mut self, description: Option<String>, at: SystemTime) {
        self.work.set_description(description, at);
    }

    /// Changes a board task's status by moving it to a column on the same board.
    ///
    /// # Errors
    /// Requires a board task and a destination on its board.
    pub fn move_to_column(
        &mut self,
        destination: &BoardColumn,
        at: SystemTime,
    ) -> Result<(), TaskError> {
        self.work.move_to_column(destination, at)
    }

    /// Attaches a stored file, retaining its original display name.
    ///
    /// # Errors
    /// Requires valid attachment metadata.
    pub fn attach(
        &mut self,
        uploaded_by: Uuid,
        file: NewAttachment,
        at: SystemTime,
    ) -> Result<Uuid, TaskError> {
        let attachment = TaskAttachment::new(self.id, file, uploaded_by, at)?;
        let attachment_id = attachment.id();
        let _ = self.attachments.insert(attachment_id, attachment);
        self.work.updated_at = self.work.updated_at.max(at);
        Ok(attachment_id)
    }

    /// Removes one attachment from the specified task.
    ///
    /// # Errors
    /// Requires an attachment belonging to the task.
    pub fn detach(&mut self, attachment: Uuid, at: SystemTime) -> Result<(), TaskError> {
        let _ = self
            .attachments
            .remove(&attachment)
            .ok_or(TaskError::UnknownAttachment)?;
        self.work.updated_at = self.work.updated_at.max(at);
        Ok(())
    }
}
