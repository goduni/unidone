use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordChange {
    #[serde(rename = "current_password")]
    current: String,
    #[serde(rename = "new_password")]
    replacement: String,
}

mod account;
mod bots;
mod error;
mod invites;
mod ports;
mod session;

use account::validate_token_name;
pub(crate) use account::{
    AccountFlags, AccountKind, AccountRole, AccountSummary, ActorProfile, IssuedToken,
    PasswordResetPreview, PersonalToken, TokenActor,
};
use bots::validate_bot_name;
pub(crate) use bots::{
    BotTokenMode, CreateServiceAccount, IssueBotToken, IssuedServiceAccount, LoginAvailability,
    ServiceAccount, ValidatedServiceAccount,
};
pub(crate) use error::AuthError;
pub(crate) use invites::{
    AcceptedInvite, CreateInvite, InvitePreview, InvitePreviewSpace, InviteProject,
    InviteProjectDraft, IssuedInvite, RegistrationInvite, RegistrationMode, RegistrationStatus,
    ValidatedInvite, ValidatedInviteScope,
};
pub(crate) use ports::{Accounts, InsertAccount, Passwords};
pub(crate) use session::{AuthenticatedSession, SessionRefresh, SessionTtl};

use crate::{User, UserProfile, domain::locale::Locale};
use std::{sync::Arc, time::SystemTime};

pub(crate) struct RegisterAccount {
    pub profile: UserProfile,
    pub password: String,
    pub invite_code: Option<String>,
    pub locale: Locale,
}

#[derive(Clone)]
pub(crate) struct Auth {
    accounts: Arc<dyn Accounts>,
    passwords: Arc<dyn Passwords>,
    mode: RegistrationMode,
    session_ttl: SessionTtl,
}

impl Auth {
    pub(crate) fn new(
        accounts: impl Accounts + 'static,
        passwords: impl Passwords + 'static,
        mode: RegistrationMode,
        session_ttl: SessionTtl,
    ) -> Self {
        Self {
            accounts: Arc::new(accounts),
            passwords: Arc::new(passwords),
            mode,
            session_ttl,
        }
    }

    pub(crate) const fn session_ttl(&self) -> SessionTtl {
        self.session_ttl
    }

    pub(crate) async fn registration_status(&self) -> Result<RegistrationStatus, AuthError> {
        let has_users = self.accounts.has_users().await?;
        let mode = self.effective_mode().await?;
        Ok(RegistrationStatus {
            mode,
            bootstrap: !has_users,
        })
    }

    async fn effective_mode(&self) -> Result<RegistrationMode, AuthError> {
        Ok(self
            .accounts
            .registration_mode_override()
            .await?
            .unwrap_or(self.mode))
    }

    pub(crate) async fn preview_password_reset(
        &self,
        token: &str,
    ) -> Result<PasswordResetPreview, AuthError> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Err(AuthError::InvalidResetToken);
        }
        self.accounts.preview_password_reset(trimmed).await
    }

    pub(crate) async fn complete_password_reset(
        &self,
        token: &str,
        replacement: String,
    ) -> Result<(), AuthError> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Err(AuthError::InvalidResetToken);
        }
        validate_password(&replacement)?;
        let _ = self.accounts.preview_password_reset(trimmed).await?;
        let hash = self.passwords.hash(replacement).await?;
        self.accounts.complete_password_reset(trimmed, &hash).await
    }

    pub(crate) async fn list_invites(
        &self,
        actor: Uuid,
        space_id: Option<Uuid>,
    ) -> Result<Vec<RegistrationInvite>, AuthError> {
        self.accounts.list_invites(actor, space_id).await
    }

    pub(crate) async fn create_invite(
        &self,
        actor: Uuid,
        draft: CreateInvite,
    ) -> Result<IssuedInvite, AuthError> {
        let validated = draft.validate()?;
        self.accounts.create_invite(actor, validated).await
    }

    pub(crate) async fn revoke_invite(&self, actor: Uuid, invite: Uuid) -> Result<(), AuthError> {
        self.accounts.revoke_invite(actor, invite).await
    }

    pub(crate) async fn preview_invite(&self, code: &str) -> Result<InvitePreview, AuthError> {
        self.accounts.preview_invite(code).await
    }

    pub(crate) async fn accept_invite(
        &self,
        actor: Uuid,
        code: &str,
    ) -> Result<AcceptedInvite, AuthError> {
        self.accounts.accept_invite(actor, code).await
    }

    pub(crate) async fn list_bots(&self, actor: Uuid) -> Result<Vec<ServiceAccount>, AuthError> {
        self.accounts.list_bots(actor).await
    }

    pub(crate) async fn check_bot_login(
        &self,
        actor: Uuid,
        login: &str,
    ) -> Result<LoginAvailability, AuthError> {
        self.accounts.check_bot_login(actor, login).await
    }

    pub(crate) async fn create_bot(
        &self,
        actor: Uuid,
        draft: CreateServiceAccount,
    ) -> Result<IssuedServiceAccount, AuthError> {
        let validated = draft.validate()?;
        self.accounts.create_bot(actor, validated).await
    }

    pub(crate) async fn rename_bot(
        &self,
        actor: Uuid,
        bot: Uuid,
        name: &str,
    ) -> Result<ServiceAccount, AuthError> {
        let trimmed = validate_bot_name(name)?;
        self.accounts.rename_bot(actor, bot, trimmed).await
    }

    pub(crate) async fn issue_bot_token(
        &self,
        actor: Uuid,
        request: IssueBotToken<'_>,
    ) -> Result<IssuedToken, AuthError> {
        let trimmed = validate_token_name(request.name, "name")?;
        let validated = IssueBotToken {
            bot: request.bot,
            name: trimmed,
            mode: request.mode,
        };
        let (id, token) = self.accounts.issue_bot_token(actor, validated).await?;
        Ok(IssuedToken {
            id,
            name: trimmed.to_owned(),
            token,
        })
    }

    pub(crate) async fn revoke_bot(&self, actor: Uuid, bot: Uuid) -> Result<(), AuthError> {
        self.accounts.revoke_bot(actor, bot).await
    }

    pub(crate) async fn update_profile(
        &self,
        user: Uuid,
        name: Option<&str>,
        locale: Option<Locale>,
    ) -> Result<AccountSummary, AuthError> {
        let trimmed = match name {
            Some(raw) => {
                let cleaned = raw.trim();
                UserProfile::validate_name(cleaned)?;
                Some(cleaned)
            }
            None => None,
        };
        self.accounts.update_profile(user, trimmed, locale).await
    }

    pub(crate) async fn change_password(
        &self,
        account: &AccountSummary,
        session: &str,
        passwords: PasswordChange,
    ) -> Result<(), AuthError> {
        validate_password(&passwords.replacement)?;
        let user = self
            .accounts
            .by_login(&account.login)
            .await?
            .filter(|user| user.id() == account.id && user.is_active())
            .ok_or(AuthError::Unauthorized)?;
        if !self
            .passwords
            .verify(passwords.current, Some(user.password_hash().to_owned()))
            .await?
        {
            return Err(AuthError::Unauthorized);
        }
        let hash = self.passwords.hash(passwords.replacement).await?;
        self.accounts.replace_password(&user, &hash, session).await
    }

    pub(crate) async fn tokens(&self, user: Uuid) -> Result<Vec<PersonalToken>, AuthError> {
        self.accounts.tokens(user).await
    }

    pub(crate) async fn issue_token(
        &self,
        user: Uuid,
        name: &str,
    ) -> Result<IssuedToken, AuthError> {
        let trimmed = validate_token_name(name, "name")?;
        let (id, token) = self.accounts.issue_token(user, trimmed).await?;
        Ok(IssuedToken {
            id,
            name: trimmed.to_owned(),
            token,
        })
    }

    pub(crate) async fn revoke_token(&self, user: Uuid, token: Uuid) -> Result<(), AuthError> {
        self.accounts.revoke_token(user, token).await
    }

    pub(crate) async fn token_actor(&self, token: &str) -> Result<TokenActor, AuthError> {
        self.accounts
            .token_actor(token)
            .await?
            .ok_or(AuthError::Unauthorized)
    }

    pub(crate) async fn actor_profile(&self, user: Uuid) -> Result<ActorProfile, AuthError> {
        self.accounts
            .actor_profile(user)
            .await?
            .ok_or(AuthError::Unauthorized)
    }

    pub(crate) async fn register(
        &self,
        request: RegisterAccount,
    ) -> Result<AccountSummary, AuthError> {
        request.profile.validate()?;
        validate_password(&request.password)?;
        let mode = self.effective_mode().await?;
        self.preflight_registration(mode, request.invite_code.as_deref())
            .await?;
        let hash = self.passwords.hash(request.password).await?;
        let user = User::new(request.profile, hash, SystemTime::now())?;
        let options = InsertAccount {
            env_mode: self.mode,
            invite_code: request.invite_code.as_deref(),
            locale: request.locale,
        };
        let role = self.accounts.insert(&user, options).await?;
        Ok(AccountSummary::from_registered(&user, request.locale, role))
    }

    async fn preflight_registration(
        &self,
        mode: RegistrationMode,
        invite_code: Option<&str>,
    ) -> Result<(), AuthError> {
        let trimmed = invite_code.map(str::trim).filter(|code| !code.is_empty());
        if mode == RegistrationMode::Open {
            if let Some(code) = trimmed {
                let _ = self.accounts.preview_invite(code).await?;
            }
            return Ok(());
        }
        if !self.accounts.has_users().await? {
            return Ok(());
        }
        if mode == RegistrationMode::Closed {
            return Err(AuthError::RegistrationClosed);
        }
        let code = trimmed.ok_or(AuthError::InvalidInvite)?;
        let _ = self.accounts.preview_invite(code).await?;
        Ok(())
    }

    pub(crate) async fn login(
        &self,
        login: &str,
        password: String,
    ) -> Result<(AccountSummary, String), AuthError> {
        let canonical =
            UserProfile::canonical_login(login).map_err(|_invalid| AuthError::Unauthorized)?;
        let candidate = self.accounts.by_login(&canonical).await?;
        let hash = candidate
            .as_ref()
            .map(|account| account.password_hash().to_owned());
        let valid = self.passwords.verify(password, hash).await?;
        let user = candidate
            .filter(|account| valid && account.is_active())
            .ok_or(AuthError::Unauthorized)?;
        self.accounts.start_session(&user, self.session_ttl).await
    }

    pub(crate) async fn logout(&self, token: &str, endpoints: &[String]) -> Result<(), AuthError> {
        self.accounts.end_session(token, endpoints).await
    }

    pub(crate) async fn session(&self, token: &str) -> Result<AuthenticatedSession, AuthError> {
        self.accounts
            .by_session(token, self.session_ttl)
            .await?
            .ok_or(AuthError::Unauthorized)
    }
}

fn validate_password(password: &str) -> Result<(), AuthError> {
    if password.chars().take(8).count() < 8 {
        Err(AuthError::ShortPassword)
    } else {
        Ok(())
    }
}
