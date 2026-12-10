use core::{error::Error, fmt};

/// A task or attachment operation that the domain rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskError {
    /// The project must be restored before creating tasks.
    ProjectArchived,
    /// The title was blank.
    BlankTitle,
    /// No such parent task exists in the project.
    UnknownParent,
    /// The requested column is missing or does not match the task's location.
    UnknownColumn,
    /// The supplied project does not contain this task.
    DifferentProject,
    /// A board task can move only between columns of its board.
    DifferentBoard,
    /// The project has exhausted its task numbers.
    NumberExhausted,
    /// The attachment needs a display name.
    BlankFileName,
    /// The attachment needs a storage key.
    BlankStorageKey,
    /// The attachment needs a MIME type.
    BlankContentType,
    /// The attachment is absent from the specified task.
    UnknownAttachment,
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ProjectArchived => "Project is archived. Restore it before making this change.",
            Self::BlankTitle => "task title is required",
            Self::UnknownParent => "parent task not found in this project",
            Self::UnknownColumn => "Choose a column belonging to the selected board and project.",
            Self::DifferentProject => "task belongs to a different project",
            Self::DifferentBoard => "Choose a column on the task’s current board.",
            Self::NumberExhausted => "no task numbers remain in this project",
            Self::BlankFileName => "attachment file name is required",
            Self::BlankStorageKey => "attachment storage key is required",
            Self::BlankContentType => "attachment content type is required",
            Self::UnknownAttachment => "attachment not found on this task",
        })
    }
}
impl Error for TaskError {}
