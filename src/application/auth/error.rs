use crate::InvalidUser;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum AuthError {
    #[error(transparent)]
    Profile(#[from] InvalidUser),
    #[error("password must contain at least 8 characters")]
    ShortPassword,
    #[error("The key name must contain 1 to 80 printable characters.")]
    InvalidTokenName(&'static str),
    #[error("Upload a square RGB or RGBA PNG thumbnail up to 512 x 512 pixels.")]
    InvalidAvatar,
    #[error("profile contains unsupported text or an oversized identifier")]
    InvalidText(#[source] Box<dyn Error + Send + Sync>),
    #[error("Enter a valid email address.")]
    InvalidEmail,
    #[error("This email address is already in use.")]
    EmailTaken,
    #[error("login or email already in use")]
    Conflict,
    #[error("invalid credentials")]
    Unauthorized,
    #[error("registration is closed on this server")]
    RegistrationClosed,
    #[error("supply a valid, active registration invite code")]
    InvalidInvite,
    #[error("password reset link is invalid or has expired")]
    InvalidResetToken,
    #[error("SMTP email delivery is not configured on this server")]
    SmtpNotConfigured,
    #[error("only administrators or space owners can manage registration invites")]
    InviteForbidden,
    #[error("registration invite was not found")]
    InviteNotFound,
    #[error("{1}")]
    InvalidInviteInput(&'static str, &'static str),
    #[error("only administrators or space owners can manage service accounts")]
    BotForbidden,
    #[error("service account was not found")]
    BotNotFound,
    #[error("authentication is busy")]
    Busy,
    #[error("authentication operation failed")]
    Internal {
        operation: &'static str,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl AuthError {
    pub(crate) fn internal<E: Error + Send + Sync + 'static>(
        operation: &'static str,
    ) -> impl Fn(E) -> Self {
        move |source| Self::Internal {
            operation,
            source: Box::new(source),
        }
    }
}
