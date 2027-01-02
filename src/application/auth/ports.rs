use super::{
    AcceptedInvite, AccountRole, AccountSummary, ActiveSession, ActorProfile, AuthenticatedSession,
    InvitePreview, IssueBotToken, IssuedInvite, IssuedServiceAccount, LoginAvailability,
    PasswordResetCandidate, PasswordResetPreview, PersonalToken, ProfileUpdate, RegistrationInvite,
    RegistrationMode, ServiceAccount, SessionRevocation, SessionTtl, TokenActor, ValidatedInvite,
    ValidatedServiceAccount, error::AuthError,
};
use crate::{User, domain::locale::Locale};
use async_trait::async_trait;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) struct InsertAccount<'invite> {
    pub env_mode: RegistrationMode,
    pub invite_code: Option<&'invite str>,
    pub locale: Locale,
}

#[async_trait]
pub(crate) trait Accounts: Send + Sync {
    async fn has_users(&self) -> Result<bool, AuthError>;
    async fn registration_mode_override(&self) -> Result<Option<RegistrationMode>, AuthError>;
    async fn create_self_service_password_reset(
        &self,
        email: &str,
        token: &str,
        expires_at: OffsetDateTime,
    ) -> Result<Option<PasswordResetCandidate>, AuthError>;
    async fn preview_password_reset(&self, token: &str) -> Result<PasswordResetPreview, AuthError>;
    async fn complete_password_reset(&self, token: &str, hash: &str) -> Result<(), AuthError>;
    async fn list_invites(
        &self,
        actor: Uuid,
        space_id: Option<Uuid>,
    ) -> Result<Vec<RegistrationInvite>, AuthError>;
    async fn create_invite(
        &self,
        actor: Uuid,
        invite: ValidatedInvite,
    ) -> Result<IssuedInvite, AuthError>;
    async fn revoke_invite(&self, actor: Uuid, invite: Uuid) -> Result<(), AuthError>;
    async fn preview_invite(&self, code: &str) -> Result<InvitePreview, AuthError>;
    async fn accept_invite(&self, actor: Uuid, code: &str) -> Result<AcceptedInvite, AuthError>;
    async fn list_bots(&self, actor: Uuid) -> Result<Vec<ServiceAccount>, AuthError>;
    async fn check_bot_login(
        &self,
        actor: Uuid,
        login: &str,
    ) -> Result<LoginAvailability, AuthError>;
    async fn create_bot(
        &self,
        actor: Uuid,
        bot: ValidatedServiceAccount,
    ) -> Result<IssuedServiceAccount, AuthError>;
    async fn rename_bot(
        &self,
        actor: Uuid,
        bot: Uuid,
        name: &str,
    ) -> Result<ServiceAccount, AuthError>;
    async fn issue_bot_token(
        &self,
        actor: Uuid,
        request: IssueBotToken<'_>,
    ) -> Result<(Uuid, String), AuthError>;
    async fn revoke_bot(&self, actor: Uuid, bot: Uuid) -> Result<(), AuthError>;
    async fn tokens(&self, user: Uuid) -> Result<Vec<PersonalToken>, AuthError>;
    async fn update_profile(
        &self,
        user: Uuid,
        update: ProfileUpdate<'_>,
    ) -> Result<AccountSummary, AuthError>;
    async fn replace_password(
        &self,
        user: &User,
        hash: &str,
        session: &str,
    ) -> Result<(), AuthError>;
    async fn issue_token(&self, user: Uuid, name: &str) -> Result<(Uuid, String), AuthError>;
    async fn revoke_token(&self, user: Uuid, token: Uuid) -> Result<(), AuthError>;
    async fn token_actor(&self, token: &str) -> Result<Option<TokenActor>, AuthError>;
    async fn insert(
        &self,
        user: &User,
        options: InsertAccount<'_>,
    ) -> Result<AccountRole, AuthError>;
    async fn by_login(&self, login: &str) -> Result<Option<User>, AuthError>;
    /// Rechecks the credentials and active flag, records activity and opens a session atomically.
    async fn start_session(
        &self,
        user: &User,
        ttl: SessionTtl,
        user_agent: Option<&str>,
    ) -> Result<(AccountSummary, String), AuthError>;
    async fn end_session(&self, token: &str, endpoints: &[String]) -> Result<(), AuthError>;
    /// Resolves a live session for an active user, extending it when past half its lifetime.
    async fn by_session(
        &self,
        token: &str,
        ttl: SessionTtl,
    ) -> Result<Option<AuthenticatedSession>, AuthError>;
    async fn list_sessions(
        &self,
        user: Uuid,
        current_token: &str,
    ) -> Result<Vec<ActiveSession>, AuthError>;
    async fn revoke_other_sessions(&self, user: Uuid, current_token: &str)
    -> Result<(), AuthError>;
    async fn revoke_session(
        &self,
        user: Uuid,
        session_id: Uuid,
        current_token: &str,
    ) -> Result<SessionRevocation, AuthError>;
    async fn actor_profile(&self, user: Uuid) -> Result<Option<ActorProfile>, AuthError>;
}

#[async_trait]
pub(crate) trait Passwords: Send + Sync {
    async fn hash(&self, password: String) -> Result<String, AuthError>;
    async fn verify(&self, password: String, hash: Option<String>) -> Result<bool, AuthError>;
}
