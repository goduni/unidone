use super::Problem;
use crate::application::spaces::SpaceFailure;
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

impl IntoResponse for SpaceFailure {
    fn into_response(self) -> Response {
        Problem::from(self).into_response()
    }
}
impl From<SpaceFailure> for Problem {
    #[expect(
        clippy::too_many_lines,
        reason = "Each failure maps to its public status, code and field in one exhaustive table"
    )]
    fn from(failure: SpaceFailure) -> Self {
        let message = failure.to_string();
        let missing = StatusCode::NOT_FOUND;
        match failure {
            SpaceFailure::InvalidName(_) => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_space_name",
                message,
            )
            .with("field", "name"),
            SpaceFailure::InvalidRole => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_space_role",
                message,
            )
            .with("field", "role"),
            SpaceFailure::InvalidProjectRole => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_project_role",
                message,
            )
            .with("field", "projects"),
            SpaceFailure::InvalidMemberSelection => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_member_selection",
                message,
            )
            .with("field", "logins"),
            SpaceFailure::StarterProjectUnavailable => Self::new(
                StatusCode::FORBIDDEN,
                "starter_project_unavailable",
                message,
            )
            .with("field", "projects"),
            SpaceFailure::NotFound => {
                Self::new(missing, "space_not_found", message).with("field", "space_id")
            }
            SpaceFailure::MemberUnavailable => {
                Self::new(missing, "space_member_unavailable", message).with("field", "user_id")
            }
            SpaceFailure::AccountUnavailable => {
                Self::new(missing, "account_unavailable", message).with("field", "login")
            }
            SpaceFailure::Forbidden => {
                Self::new(StatusCode::FORBIDDEN, "insufficient_space_role", message)
                    .with("required_role", "administrator")
            }
            SpaceFailure::OwnerRequired => {
                Self::new(StatusCode::FORBIDDEN, "insufficient_space_role", message)
                    .with("required_role", "owner")
            }
            SpaceFailure::AlreadyMember => {
                Self::new(StatusCode::CONFLICT, "already_space_member", message)
            }
            SpaceFailure::HasProjects => {
                Self::new(StatusCode::CONFLICT, "space_has_projects", message)
            }
            SpaceFailure::Storage { operation, source } => {
                Self::storage(operation, source.as_ref())
            }
        }
    }
}
