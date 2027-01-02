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
    PasswordResetCandidate, PasswordResetPreview, PersonalToken, ProfileUpdate, TokenActor,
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
pub(crate) use session::{
    ActiveSession, AuthenticatedSession, SessionRefresh, SessionRevocation, SessionTtl,
    normalize_user_agent,
};

use crate::{
    User, UserProfile,
    application::{
        field::Field,
        mailer::{Mailer, build_password_reset_email, normalize_email_address},
    },
    domain::locale::Locale,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{io, sync::Arc, time::SystemTime};
use time::{Duration, OffsetDateTime};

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
    mailer: Arc<Mailer>,
    public_base_url: Option<String>,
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
            mailer: Arc::new(Mailer::disabled()),
            public_base_url: None,
            mode,
            session_ttl,
        }
    }

    pub(crate) fn with_mailer(
        mut self,
        mailer: Arc<Mailer>,
        public_base_url: Option<String>,
    ) -> Self {
        self.mailer = mailer;
        self.public_base_url = public_base_url;
        self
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
            smtp_configured: self.mailer.is_configured(),
        })
    }

    pub(crate) async fn request_password_reset(
        &self,
        raw_email: &str,
        preferred_locale: Option<Locale>,
    ) -> Result<(), AuthError> {
        if !self.mailer.is_configured() {
            return Err(AuthError::SmtpNotConfigured);
        }
        let Ok(email) = normalize_email_address(raw_email) else {
            return Ok(());
        };
        let token = generate_reset_token()?;
        let expires_at = self_service_reset_expiry()?;
        let Some(candidate) = self
            .accounts
            .create_self_service_password_reset(&email, &token, expires_at)
            .await?
        else {
            return Ok(());
        };
        self.deliver_reset_email(&candidate, &token, preferred_locale)
            .await;
        Ok(())
    }

    async fn deliver_reset_email(
        &self,
        candidate: &PasswordResetCandidate,
        token: &str,
        preferred_locale: Option<Locale>,
    ) {
        let base = self.resolve_public_base();
        let reset_url = format!("{base}/reset-password?token={token}");
        let locale = preferred_locale.unwrap_or(candidate.locale);
        let outbound =
            build_password_reset_email(&candidate.email, &candidate.name, &reset_url, locale);
        if let Err(error) = self.mailer.send(&outbound).await {
            tracing::warn!(error = %error, "failed to send self-service password reset email");
        }
    }

    fn resolve_public_base(&self) -> &str {
        self.public_base_url.as_deref().map_or_else(
            || {
                tracing::warn!(
                    "MCP_PUBLIC_HOST / UNIDONE_HOST is not set; using http://localhost:3000 in password reset link"
                );
                "http://localhost:3000"
            },
            |configured| configured.trim_end_matches('/'),
        )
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
        update: ProfileUpdate<'_>,
    ) -> Result<AccountSummary, AuthError> {
        let name = validate_profile_name(update.name)?;
        let email = validate_profile_email(update.email)?;
        let validated = ProfileUpdate {
            name,
            locale: update.locale,
            email,
        };
        self.accounts.update_profile(user, validated).await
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
        user_agent: Option<&str>,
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
        let agent = normalize_user_agent(user_agent);
        self.accounts
            .start_session(&user, self.session_ttl, agent.as_deref())
            .await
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

    pub(crate) async fn list_sessions(
        &self,
        user: Uuid,
        current_token: &str,
    ) -> Result<Vec<ActiveSession>, AuthError> {
        self.accounts.list_sessions(user, current_token).await
    }

    pub(crate) async fn revoke_other_sessions(
        &self,
        user: Uuid,
        current_token: &str,
    ) -> Result<(), AuthError> {
        self.accounts
            .revoke_other_sessions(user, current_token)
            .await
    }

    pub(crate) async fn revoke_session(
        &self,
        user: Uuid,
        session_id: Uuid,
        current_token: &str,
    ) -> Result<SessionRevocation, AuthError> {
        self.accounts
            .revoke_session(user, session_id, current_token)
            .await
    }
}

type ValidatedName<'text> = Option<&'text str>;
type EmailPatch = Field<Option<String>>;

fn validate_profile_name(name: Option<&str>) -> Result<ValidatedName<'_>, AuthError> {
    match name {
        Some(raw) => {
            let cleaned = raw.trim();
            UserProfile::validate_name(cleaned)?;
            Ok(Some(cleaned))
        }
        None => Ok(None),
    }
}

fn validate_profile_email(email: EmailPatch) -> Result<EmailPatch, AuthError> {
    match email {
        Field::Keep => Ok(Field::Keep),
        Field::Set(None) => Ok(Field::Set(None)),
        Field::Set(Some(raw)) if raw.trim().is_empty() => Ok(Field::Set(None)),
        Field::Set(Some(raw)) => normalize_email_address(&raw)
            .map(|normalized| Field::Set(Some(normalized)))
            .map_err(|_invalid| AuthError::InvalidEmail),
    }
}

fn validate_password(password: &str) -> Result<(), AuthError> {
    if password.chars().take(8).count() < 8 {
        Err(AuthError::ShortPassword)
    } else {
        Ok(())
    }
}

fn generate_reset_token() -> Result<String, AuthError> {
    let mut secret = [0_u8; 32];
    getrandom::fill(&mut secret).map_err(AuthError::internal("generate password reset token"))?;
    Ok(URL_SAFE_NO_PAD.encode(secret))
}

fn self_service_reset_expiry() -> Result<OffsetDateTime, AuthError> {
    OffsetDateTime::now_utc()
        .checked_add(Duration::hours(1))
        .ok_or_else(|| AuthError::Internal {
            operation: "compute password reset expiry",
            source: Box::new(io::Error::other("expiry timestamp overflow")),
        })
}
