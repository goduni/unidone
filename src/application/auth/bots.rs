use super::{
    account::{IssuedToken, validate_token_name},
    error::AuthError,
};
use crate::UserProfile;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct ServiceAccount {
    pub id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub is_active: bool,
    pub active_tokens: i64,
    pub active_oauth: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub created_at: OffsetDateTime,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum LoginAvailability {
    Available { canonical: String },
    Taken { canonical: String },
    Invalid,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct IssuedServiceAccount {
    #[serde(flatten)]
    pub account: ServiceAccount,
    pub token: IssuedToken,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BotTokenMode {
    #[default]
    Add,
    Rotate,
}

pub(crate) struct IssueBotToken<'name> {
    pub bot: Uuid,
    pub name: &'name str,
    pub mode: BotTokenMode,
}

pub(crate) struct CreateServiceAccount {
    pub name: String,
    pub login: String,
    pub token_name: Option<String>,
}

pub(crate) struct ValidatedServiceAccount {
    name: String,
    login: String,
    token_name: String,
}

impl ValidatedServiceAccount {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn login(&self) -> &str {
        &self.login
    }

    pub(crate) fn token_name(&self) -> &str {
        &self.token_name
    }

    pub(crate) fn into_token_name(self) -> String {
        self.token_name
    }
}

pub(crate) fn validate_bot_name(name: &str) -> Result<&str, AuthError> {
    let trimmed = name.trim();
    UserProfile::validate_name(trimmed)?;
    if trimmed.chars().count() > 80 || trimmed.chars().any(char::is_control) {
        return Err(crate::InvalidUser::Name.into());
    }
    Ok(trimmed)
}

impl CreateServiceAccount {
    pub(crate) fn validate(self) -> Result<ValidatedServiceAccount, AuthError> {
        let trimmed_name = validate_bot_name(&self.name)?;
        let login = UserProfile::canonical_login(self.login.trim())?;
        let raw_token = self.token_name.as_deref().map_or("MCP", str::trim);
        let chosen_token = if raw_token.is_empty() {
            "MCP"
        } else {
            raw_token
        };
        let token_name = validate_token_name(chosen_token, "token_name")?.to_owned();
        Ok(ValidatedServiceAccount {
            name: trimmed_name.to_owned(),
            login,
            token_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{AuthError, CreateServiceAccount};

    #[test]
    fn validates_and_canonicalizes_service_account_input() {
        let validated = CreateServiceAccount {
            name: "  Codex Agent  ".into(),
            login: "  Codex.Bot  ".into(),
            token_name: None,
        }
        .validate()
        .expect("valid bot");
        assert_eq!(validated.name(), "Codex Agent");
        assert_eq!(validated.login(), "codex.bot");
        assert_eq!(validated.token_name(), "MCP");
    }

    #[test]
    fn rejects_invalid_service_account_login_or_name() {
        assert!(
            CreateServiceAccount {
                name: "   ".into(),
                login: "codex".into(),
                token_name: None,
            }
            .validate()
            .is_err()
        );
        assert!(
            CreateServiceAccount {
                name: "Codex".into(),
                login: "bad login!".into(),
                token_name: None,
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn rejects_oversized_token_name_with_field() {
        let err = CreateServiceAccount {
            name: "Codex".into(),
            login: "codex".into(),
            token_name: Some("x".repeat(81)),
        }
        .validate()
        .err()
        .expect("oversized token_name");
        assert!(matches!(err, AuthError::InvalidTokenName("token_name")));
    }
}
