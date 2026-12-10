use core::error::Error;
use core::fmt;

/// A required account field was invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidUser {
    /// The display name was blank.
    Name,
    /// The login was empty or contained an unsupported character.
    Login,
    /// The password hash was blank.
    PasswordHash,
}

impl fmt::Display for InvalidUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Name => "name is required",
            Self::Login => {
                "login must contain one or more ASCII letters, digits, underscores, periods, or hyphens"
            }
            Self::PasswordHash => "password hash is required",
        };
        f.write_str(message)
    }
}

impl Error for InvalidUser {}

/// Why email verification could not be recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailVerificationError {
    /// The account was deactivated.
    InactiveAccount,
    /// The profile has no email address.
    MissingEmail,
    /// The confirmation predates the account.
    BeforeCreation,
}

impl fmt::Display for EmailVerificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InactiveAccount => "the account is inactive",
            Self::MissingEmail => "there is no email address to verify",
            Self::BeforeCreation => "email verification predates account creation",
        })
    }
}

impl Error for EmailVerificationError {}
