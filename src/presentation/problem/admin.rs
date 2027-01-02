use super::Problem;
use crate::application::admin::AdminError;
use axum::http::StatusCode;

impl From<AdminError> for Problem {
    #[expect(
        clippy::too_many_lines,
        reason = "Each admin failure maps to its public status and code in one exhaustive table"
    )]
    fn from(failure: AdminError) -> Self {
        let message = failure.to_string();
        match failure {
            AdminError::Forbidden => Self::new(StatusCode::FORBIDDEN, "admin_required", message),
            AdminError::UserNotFound => Self::new(StatusCode::NOT_FOUND, "user_not_found", message),
            AdminError::UserConflict => {
                Self::new(StatusCode::CONFLICT, "account_conflict", message)
            }
            AdminError::CannotDeactivateSelf => {
                Self::new(StatusCode::CONFLICT, "cannot_deactivate_self", message)
            }
            AdminError::CannotDemoteSelf => {
                Self::new(StatusCode::CONFLICT, "cannot_demote_self", message)
            }
            AdminError::LastAdminRequired => {
                Self::new(StatusCode::CONFLICT, "last_admin_required", message)
            }
            AdminError::BotCannotBeAdmin => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "bot_cannot_be_admin",
                message,
            ),
            AdminError::ResetUnavailable => {
                Self::new(StatusCode::CONFLICT, "reset_unavailable", message)
            }
            AdminError::SmtpNotConfigured => Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "smtp_not_configured",
                message,
            ),
            AdminError::EmptyUpdate => {
                Self::new(StatusCode::UNPROCESSABLE_ENTITY, "empty_update", message)
            }
            AdminError::InvalidInput(_) => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_admin_input",
                message,
            ),
            AdminError::Internal { operation, source } => Self::storage(operation, source.as_ref()),
        }
    }
}
