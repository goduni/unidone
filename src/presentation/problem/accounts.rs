use super::Problem;
use crate::{InvalidUser, application::auth::AuthError};
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        Problem::from(self).into_response()
    }
}
impl From<AuthError> for Problem {
    #[expect(
        clippy::too_many_lines,
        reason = "Each failure maps to its public status, code and field in one exhaustive table"
    )]
    fn from(failure: AuthError) -> Self {
        let message = failure.to_string();
        let invalid = StatusCode::UNPROCESSABLE_ENTITY;
        match failure {
            AuthError::InvalidTokenName(field) => {
                Self::new(invalid, "invalid_token_name", message).with("field", field)
            }
            AuthError::InvalidAvatar => Self::new(invalid, "invalid_avatar", message),
            AuthError::Profile(InvalidUser::Login) => {
                Self::new(invalid, "invalid_login", message).with("field", "login")
            }
            AuthError::Profile(InvalidUser::Name) => {
                Self::new(invalid, "invalid_name", message).with("field", "name")
            }
            AuthError::Profile(InvalidUser::PasswordHash) => Self::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "account_error",
                "Account credentials could not be prepared.",
            ),
            AuthError::InvalidText(_) => Self::new(invalid, "invalid_profile", message),
            AuthError::InvalidEmail => {
                Self::new(invalid, "invalid_email", message).with("field", "email")
            }
            AuthError::EmailTaken => {
                Self::new(StatusCode::CONFLICT, "email_taken", message).with("field", "email")
            }
            AuthError::ShortPassword => {
                Self::new(invalid, "password_too_short", message).with("field", "password")
            }
            AuthError::Conflict => Self::new(StatusCode::CONFLICT, "account_conflict", message),
            AuthError::Unauthorized => Self::new(
                StatusCode::UNAUTHORIZED,
                "invalid_credentials",
                "Sign in with valid credentials.",
            ),
            AuthError::RegistrationClosed => {
                Self::new(StatusCode::FORBIDDEN, "registration_closed", message)
            }
            AuthError::InvalidInvite => {
                Self::new(invalid, "invalid_invite", message).with("field", "invite_code")
            }
            AuthError::InvalidResetToken => {
                Self::new(invalid, "invalid_reset_token", message).with("field", "token")
            }
            AuthError::SmtpNotConfigured => Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "smtp_not_configured",
                message,
            ),
            AuthError::InviteForbidden => {
                Self::new(StatusCode::FORBIDDEN, "invite_forbidden", message)
            }
            AuthError::InviteNotFound => {
                Self::new(StatusCode::NOT_FOUND, "invite_not_found", message)
            }
            AuthError::InvalidInviteInput(field, _) => {
                Self::new(invalid, "invalid_invite_input", message).with("field", field)
            }
            AuthError::BotForbidden => Self::new(StatusCode::FORBIDDEN, "bot_forbidden", message),
            AuthError::BotNotFound => Self::new(StatusCode::NOT_FOUND, "bot_not_found", message),
            AuthError::Busy => Self::new(
                StatusCode::TOO_MANY_REQUESTS,
                "authentication_busy",
                "Authentication is busy. Try again later.",
            ),
            AuthError::Internal { operation, source } => Self::storage(operation, source.as_ref()),
        }
    }
}
