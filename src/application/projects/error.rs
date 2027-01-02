use crate::{ArchivedProject, BlankProjectName, CreateProjectError, EditProjectError};
use std::error::Error;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub(crate) enum ProjectFailure {
    #[error("This avatar is no longer current. Reload the project and try again.")]
    AvatarUnavailable,
    #[error("Space unavailable. Choose a space you can access.")]
    SpaceUnavailable,
    #[error("Project unavailable in this space. Check the project identifier and your membership.")]
    ProjectUnavailable,
    #[error("Task unavailable in this project. Check the task identifier.")]
    TaskUnavailable,
    #[error("Adding this dependency would create a cycle between tasks.")]
    DependencyCycle,
    #[error("Board unavailable in this project. Check the board ID.")]
    BoardUnavailable,
    #[error("Column unavailable in this project. Check the column ID.")]
    ColumnUnavailable,
    #[error("Label unavailable in this project. Check the label ID.")]
    LabelUnavailable,
    #[error("A label with this name already exists in the project.")]
    LabelNameTaken,
    #[error("Label name must contain 1 to 40 printable characters.")]
    InvalidLabelName,
    #[error("Column template unavailable in this space.")]
    TemplateUnavailable,
    #[error("A column template with this name already exists in the space.")]
    TemplateNameTaken,
    #[error("Template name must contain 1 to 80 printable characters.")]
    InvalidTemplateName,
    #[error("Provide between 1 and 20 non-blank column names up to 80 characters each.")]
    InvalidColumnBatch,
    #[error("Comment unavailable on this task. List its comments to obtain a current comment ID.")]
    CommentUnavailable,
    #[error("Reply target unavailable. Choose a comment on this task.")]
    ReplyUnavailable,
    #[error("Use a task key with a project prefix and a positive task number, such as WEB-42.")]
    InvalidTaskKey(&'static str),
    #[error(
        "Participant unavailable in this project. List the project members to obtain a current user ID."
    )]
    ProjectMemberUnavailable,
    #[error("Choose an active member of this space by login before adding them to the project.")]
    SpaceMemberUnavailable,
    #[error("Attachment {0} is unavailable on this task.")]
    AttachmentUnavailable(Uuid),
    #[error(
        "Direct task attachment {0} is unavailable. To remove a comment file, edit its comment."
    )]
    DirectAttachmentRequired(Uuid),
    #[error(
        "Attachment {0} is unavailable on this comment. List the comment attachments to check the ID."
    )]
    CommentAttachmentUnavailable(Uuid),
    #[error("Attachment {0} appears more than once in the request. Supply each ID once.")]
    DuplicateAttachment(Uuid),
    #[error("Upload {0} appears more than once. Supply each upload ID once.")]
    DuplicateUpload(Uuid),
    #[error(
        "Upload {0} is unavailable for this operation. Check the task, upload purpose and reservation expiry."
    )]
    UploadUnavailable(Uuid),
    #[error(
        "Upload {0} has no stored file yet. Finish its PUT before submitting the request again."
    )]
    UploadIncomplete(Uuid),
    #[error(
        "Upload {id} expected {expected} bytes and received {actual}. Start a new upload with the correct size."
    )]
    UploadMismatch {
        id: Uuid,
        expected: i64,
        actual: i64,
    },
    #[error("File exceeds the configured limit of {0} bytes. Choose a smaller file.")]
    UploadTooLarge(i64),
    #[error(
        "Storage quota exceeded ({used} of {quota} bytes used). Free space or contact an administrator."
    )]
    StorageQuotaExceeded { used: i64, quota: i64 },
    #[error("{0} contains a control character. Remove it and start the upload again.")]
    AttachmentControl(&'static str),
    #[error("Comment text contains a null character. Remove it before submitting.")]
    BodyInvalid,
    #[error("Comment text must contain at most 4000 characters.")]
    BodyTooLong,
    #[error("A comment requires text or at least one attachment.")]
    EmptyComment,
    #[error("Reaction emoji must contain 1 to 32 non-whitespace characters.")]
    InvalidReaction,
    #[error("Comment page limit must be between 1 and 50.")]
    PageLimit,
    #[error("Invalid comment cursor. Pass the next_cursor returned by the previous page.")]
    CommentCursor,
    #[error("Activity page limit must be between 1 and 100.")]
    ActivityPageLimit,
    #[error("Invalid activity cursor. Pass the next_cursor returned by the previous page.")]
    ActivityCursor,
    #[error("This operation requires the effective project administrator role.")]
    ProjectAdminRequired,
    #[error("Creating a project requires the space administrator or owner role.")]
    SpaceAdminRequired,
    #[error(
        "Managing column templates requires a space administrator or active project administrator role."
    )]
    TemplateManagementRequired,
    #[error("Move the tasks out of this column before deleting it.")]
    ColumnOccupied,
    #[error(transparent)]
    Task(#[from] crate::TaskError),
    #[error(
        "This task has subtasks, comments or attachments. Review them before requesting deletion with delete_contents=true."
    )]
    TaskOccupied,
    #[error("Only the author can edit this comment. A project administrator can also delete it.")]
    CommentAuthorRequired,
    #[error("assignee must be an active project participant")]
    InvalidAssignee,
    #[error(transparent)]
    Board(#[from] crate::BoardError),
    #[error("Remove the columns from this board before deleting it.")]
    BoardOccupied,
    #[error(transparent)]
    InvalidProject(#[from] CreateProjectError),
    #[error(transparent)]
    InvalidName(#[from] BlankProjectName),
    #[error(
        "A text field contains unsupported characters or exceeds the storage limit. Check text fields for null characters and shorten oversized identifiers."
    )]
    InvalidText,
    #[error("Choose a project role: observer, member or administrator.")]
    InvalidRole,
    #[error(
        "Writing tasks, files or comments requires the effective project member or administrator role."
    )]
    Forbidden,
    #[error("project key already exists in this space")]
    KeyTaken,
    #[error("user already belongs to this project")]
    AlreadyMember,
    #[error(transparent)]
    Archived(#[from] ArchivedProject),
    #[error("Review the project contents before deleting it with delete_contents=true.")]
    HasContents,
    #[error("{1}")]
    InboxInput(&'static str, &'static str),
    #[error("{1}")]
    InvalidBulkEdit(&'static str, &'static str),
    #[error("Reminder unavailable. List your pending reminders to obtain a current ID.")]
    ReminderUnavailable,
    #[error("Team settings unavailable. Choose a space or project you administer.")]
    TeamSubscriptionUnavailable,
    #[error("failed to {operation}")]
    Storage {
        operation: &'static str,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl ProjectFailure {
    pub(crate) const fn storage<E: Error + Send + Sync + 'static>(
        operation: &'static str,
    ) -> impl FnOnce(E) -> Self {
        move |source| Self::Storage {
            operation,
            source: Box::new(source),
        }
    }
}

impl From<EditProjectError> for ProjectFailure {
    fn from(error: EditProjectError) -> Self {
        match error {
            EditProjectError::Archived(archived) => Self::Archived(archived),
            EditProjectError::Name(name) => Self::InvalidName(name),
        }
    }
}
