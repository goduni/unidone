use super::Problem;
use crate::application::projects::ProjectFailure;
use crate::{BoardError, CreateProjectError, TaskError};
use ProjectFailure as Failure;
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

impl IntoResponse for ProjectFailure {
    fn into_response(self) -> Response {
        Problem::from(self).into_response()
    }
}
impl From<ProjectFailure> for Problem {
    fn from(failure: ProjectFailure) -> Self {
        if let Failure::Storage { operation, source } = failure {
            return Self::storage(operation, source.as_ref());
        }
        let (status, code, location) = classification(&failure);
        let mut problem = Self::new(status, code, failure.to_string());
        if let Some(field) = location {
            problem = problem.with("field", field);
        }
        add_details(problem, &failure)
    }
}
#[expect(
    clippy::wildcard_enum_match_arm,
    clippy::too_many_lines,
    reason = "This table attaches request-specific details to the already classified errors"
)]
fn add_details(problem: Problem, failure: &ProjectFailure) -> Problem {
    match failure {
        Failure::DuplicateUpload(id)
        | Failure::UploadUnavailable(id)
        | Failure::UploadIncomplete(id) => problem.with("upload_id", id.to_string()),
        Failure::UploadMismatch {
            id,
            expected,
            actual,
        } => problem
            .with("upload_id", id.to_string())
            .with("expected_bytes", *expected)
            .with("actual_bytes", *actual),
        Failure::UploadTooLarge(limit) => problem.with("limit_bytes", *limit),
        Failure::StorageQuotaExceeded { used, quota } => problem
            .with("used_bytes", *used)
            .with("quota_bytes", *quota),
        Failure::AttachmentUnavailable(id)
        | Failure::DirectAttachmentRequired(id)
        | Failure::CommentAttachmentUnavailable(id)
        | Failure::DuplicateAttachment(id) => problem.with("attachment_id", id.to_string()),
        Failure::Forbidden => problem.with("required_role", "member"),
        Failure::ProjectAdminRequired | Failure::SpaceAdminRequired => {
            problem.with("required_role", "administrator")
        }
        _ => problem,
    }
}

type Classification = (StatusCode, &'static str, Option<&'static str>);
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const MISSING: StatusCode = StatusCode::NOT_FOUND;
const DENIED: StatusCode = StatusCode::FORBIDDEN;
const CONFLICT: StatusCode = StatusCode::CONFLICT;

#[expect(
    clippy::too_many_lines,
    reason = "The exhaustive table keeps HTTP status, public code and field together for every project failure"
)]
const fn classification(failure: &ProjectFailure) -> Classification {
    match failure {
        Failure::InboxInput(field, _) => (INVALID, "invalid_notification_input", Some(field)),
        Failure::InvalidBulkEdit(field, _) => (INVALID, "invalid_bulk_edit", Some(field)),
        Failure::ReminderUnavailable => (MISSING, "reminder_unavailable", Some("reminder_id")),
        Failure::TeamSubscriptionUnavailable => (MISSING, "team_settings_unavailable", None),
        Failure::SpaceUnavailable => (MISSING, "space_not_found", Some("space_id")),
        Failure::ProjectUnavailable => (MISSING, "project_not_found", None),
        Failure::TaskUnavailable => (MISSING, "task_not_found", None),
        Failure::DependencyCycle => (CONFLICT, "dependency_cycle", None),
        Failure::BoardUnavailable => (MISSING, "board_not_found", Some("board_id")),
        Failure::ColumnUnavailable => (MISSING, "column_not_found", Some("column_id")),
        Failure::LabelUnavailable => (MISSING, "label_not_found", Some("label_id")),
        Failure::LabelNameTaken => (CONFLICT, "label_name_taken", Some("name")),
        Failure::InvalidLabelName => (INVALID, "invalid_label_name", Some("name")),
        Failure::TemplateUnavailable => (MISSING, "column_template_not_found", Some("template_id")),
        Failure::TemplateNameTaken => (CONFLICT, "column_template_name_taken", Some("name")),
        Failure::InvalidTemplateName => (INVALID, "invalid_column_template_name", Some("name")),
        Failure::InvalidColumnBatch => (INVALID, "invalid_column_batch", Some("columns")),
        Failure::CommentUnavailable => (MISSING, "comment_unavailable", Some("comment_id")),
        Failure::ReplyUnavailable => (MISSING, "comment_unavailable", Some("reply_to_id")),
        Failure::InvalidTaskKey(field) => (INVALID, "invalid_task_key", Some(field)),
        Failure::ProjectMemberUnavailable => {
            (MISSING, "project_member_unavailable", Some("user_id"))
        }
        Failure::SpaceMemberUnavailable => (MISSING, "space_member_unavailable", Some("login")),
        Failure::AttachmentUnavailable(_) => (MISSING, "attachment_unavailable", None),
        Failure::DirectAttachmentRequired(_) => (MISSING, "task_attachment_unavailable", None),
        Failure::CommentAttachmentUnavailable(_) => (
            MISSING,
            "comment_attachment_unavailable",
            Some("remove_attachment_ids"),
        ),
        Failure::DuplicateAttachment(_) => (
            INVALID,
            "duplicate_attachment_id",
            Some("remove_attachment_ids"),
        ),
        Failure::DuplicateUpload(_) => (INVALID, "duplicate_upload_id", None),
        Failure::UploadUnavailable(_) => (MISSING, "upload_unavailable", None),
        Failure::UploadIncomplete(_) => (CONFLICT, "upload_incomplete", None),
        Failure::UploadMismatch { .. } => (CONFLICT, "upload_size_mismatch", Some("size_bytes")),
        Failure::UploadTooLarge(_) => (
            StatusCode::PAYLOAD_TOO_LARGE,
            "upload_too_large",
            Some("size_bytes"),
        ),
        Failure::StorageQuotaExceeded { .. } => (
            StatusCode::PAYLOAD_TOO_LARGE,
            "storage_quota_exceeded",
            Some("size_bytes"),
        ),
        Failure::AttachmentControl(field) => (INVALID, "invalid_attachment_metadata", Some(field)),
        Failure::EmptyComment => (INVALID, "empty_comment", None),
        Failure::InvalidReaction => (INVALID, "invalid_reaction", Some("emoji")),
        Failure::BodyTooLong => (INVALID, "comment_too_long", Some("body")),
        Failure::BodyInvalid => (INVALID, "invalid_comment_body", Some("body")),
        Failure::PageLimit | Failure::ActivityPageLimit => {
            (INVALID, "invalid_page_limit", Some("limit"))
        }
        Failure::CommentCursor | Failure::ActivityCursor => {
            (INVALID, "invalid_cursor", Some("cursor"))
        }
        Failure::CommentAuthorRequired => (DENIED, "comment_author_required", None),
        Failure::ProjectAdminRequired | Failure::Forbidden => {
            (DENIED, "insufficient_project_role", None)
        }
        Failure::SpaceAdminRequired => (DENIED, "insufficient_space_role", None),
        Failure::TemplateManagementRequired => (DENIED, "insufficient_template_role", None),
        Failure::BoardOccupied => (CONFLICT, "board_has_columns", None),
        Failure::ColumnOccupied => (CONFLICT, "column_has_tasks", None),
        Failure::TaskOccupied => (CONFLICT, "task_has_contents", None),
        Failure::HasContents => (CONFLICT, "project_has_contents", None),
        Failure::InvalidAssignee => (INVALID, "invalid_assignee", Some("assignee_id")),
        Failure::Archived(_) => (CONFLICT, "project_archived", None),
        Failure::AlreadyMember => (CONFLICT, "already_project_member", None),
        Failure::InvalidRole => (INVALID, "invalid_project_role", Some("role")),
        Failure::InvalidName(_) | Failure::InvalidProject(CreateProjectError::Name(_)) => {
            (INVALID, "invalid_project_name", Some("name"))
        }
        Failure::InvalidProject(CreateProjectError::BlankKey | CreateProjectError::InvalidKey) => {
            (INVALID, "invalid_project_key", None)
        }
        Failure::KeyTaken => (CONFLICT, "project_key_taken", None),
        Failure::AvatarUnavailable => (CONFLICT, "avatar_unavailable", Some("avatar_url")),
        Failure::InvalidText => (INVALID, "invalid_text", None),
        Failure::Task(error) => task(*error),
        Failure::Board(error) => board(*error),
        Failure::Storage { .. } => (StatusCode::INTERNAL_SERVER_ERROR, "storage_error", None),
    }
}
const fn task(error: TaskError) -> Classification {
    match error {
        TaskError::ProjectArchived => (CONFLICT, "project_archived", None),
        TaskError::BlankTitle => (INVALID, "invalid_task_title", Some("title")),
        TaskError::UnknownParent => (MISSING, "parent_task_unavailable", None),
        TaskError::UnknownColumn => (INVALID, "invalid_task_column", Some("column_id")),
        TaskError::DifferentProject => (INVALID, "project_mismatch", None),
        TaskError::DifferentBoard => (INVALID, "column_board_mismatch", Some("column_id")),
        TaskError::NumberExhausted => (CONFLICT, "task_numbers_exhausted", None),
        TaskError::BlankFileName => (INVALID, "invalid_file_name", Some("file_name")),
        TaskError::BlankStorageKey => (INVALID, "invalid_storage_key", None),
        TaskError::BlankContentType => (INVALID, "invalid_content_type", Some("content_type")),
        TaskError::UnknownAttachment => (MISSING, "attachment_unavailable", None),
    }
}
const fn board(error: BoardError) -> Classification {
    match error {
        BoardError::BlankName => (INVALID, "invalid_board_name", Some("name")),
        BoardError::BlankColumnName => (INVALID, "invalid_column_name", Some("name")),
        BoardError::ColumnNotFound => (MISSING, "column_not_found", Some("column_id")),
        BoardError::InvalidPosition => (INVALID, "invalid_column_position", Some("position")),
    }
}
