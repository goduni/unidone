use super::error::AuthError;
use crate::{User, application::field::Field, domain::locale::Locale};
use uuid::Uuid;

#[derive(serde::Serialize, schemars::JsonSchema)]
pub(crate) struct IssuedToken {
    pub id: Uuid,
    pub name: String,
    pub token: String,
}

pub(crate) fn validate_token_name<'name>(
    name: &'name str,
    field: &'static str,
) -> Result<&'name str, AuthError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 || trimmed.chars().any(char::is_control) {
        return Err(AuthError::InvalidTokenName(field));
    }
    Ok(trimmed)
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub(crate) struct PasswordResetPreview {
    pub name: String,
    pub login: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: time::OffsetDateTime,
}

pub(crate) struct PasswordResetCandidate {
    pub name: String,
    pub email: String,
    pub locale: Locale,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub(crate) struct PersonalToken {
    pub name: String,
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
}

pub(crate) struct AccountSummary {
    pub id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub email: Option<String>,
    pub locale: Locale,
    pub is_admin: bool,
}

pub(crate) struct ProfileUpdate<'text> {
    pub name: Option<&'text str>,
    pub locale: Option<Locale>,
    pub email: Field<Option<String>>,
}

#[derive(Clone, Debug, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct ActorProfile {
    pub user_id: Uuid,
    pub name: String,
    pub login: String,
    pub locale: Locale,
    pub is_bot: bool,
    pub is_admin: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum AccountKind {
    Bot,
    Standard,
    Admin,
}

impl AccountKind {
    pub(crate) const fn from_flags(flags: AccountFlags) -> Self {
        if flags.is_bot {
            Self::Bot
        } else if flags.is_admin {
            Self::Admin
        } else {
            Self::Standard
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AccountFlags {
    pub is_bot: bool,
    pub is_admin: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) struct TokenActor {
    pub user: Uuid,
    pub kind: AccountKind,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum AccountRole {
    Standard,
    Admin,
}

impl AccountSummary {
    pub(crate) fn from_registered(user: &User, locale: Locale, role: AccountRole) -> Self {
        Self {
            id: user.id(),
            name: user.profile().name.clone(),
            login: user.profile().login.clone(),
            avatar_url: user.profile().avatar_url.clone(),
            email: user.profile().email.clone(),
            locale,
            is_admin: matches!(role, AccountRole::Admin),
        }
    }
}
