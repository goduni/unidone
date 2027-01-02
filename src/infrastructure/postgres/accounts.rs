mod bots;
mod invites;
mod sessions;
mod tokens;

use super::models::user::UserRow;
use crate::{
    User,
    application::{
        auth::{
            AcceptedInvite, AccountRole, AccountSummary, Accounts, ActiveSession, ActorProfile,
            AuthError, AuthenticatedSession, InsertAccount, InvitePreview, IssueBotToken,
            IssuedInvite, IssuedServiceAccount, LoginAvailability, PasswordResetCandidate,
            PasswordResetPreview, PersonalToken, ProfileUpdate, RegistrationInvite,
            RegistrationMode, ServiceAccount, SessionRefresh, SessionRevocation, SessionTtl,
            TokenActor, ValidatedInvite, ValidatedServiceAccount,
        },
        events::LiveHub,
        field::Field,
        shutdown::Shutdown,
    },
    domain::locale::Locale,
};
use async_trait::async_trait;
use sha2::{Digest as _, Sha256};
use sqlx::{
    Error as SqlxError, FromRow, PgExecutor, PgPool, Row as _, postgres::PgRow,
    types::time::OffsetDateTime,
};
use tokio::task::JoinHandle;
use uuid::Uuid;

const UPDATE_PROFILE: &str = "UPDATE users
    SET name = COALESCE($2, name),
        locale = COALESCE($3, locale),
        email = CASE WHEN $4 THEN $5 ELSE email END,
        email_verified_at = CASE WHEN $4 AND email IS DISTINCT FROM $5 THEN NULL ELSE email_verified_at END,
        updated_at = now()
    WHERE id = $1 AND is_active
    RETURNING id, name, login, avatar_url, email, locale, is_admin";

const START_SESSION: &str = "WITH active_account AS (
    UPDATE users
    SET last_seen_at = greatest(last_seen_at, created_at, statement_timestamp()),
        updated_at = greatest(updated_at, created_at, statement_timestamp())
    WHERE id = $1 AND is_active AND NOT is_bot AND password_hash = $2
    RETURNING id, name, login, avatar_url, email, locale, is_admin
), new_session AS (
    INSERT INTO sessions (user_id, token_hash, expires_at, created_at, last_seen_at, user_agent)
    SELECT id, $3, statement_timestamp() + make_interval(secs => $4),
           statement_timestamp(), statement_timestamp(), $5
    FROM active_account
    RETURNING user_id
)
SELECT a.id, a.name, a.login, a.avatar_url, a.email, a.locale, a.is_admin
FROM active_account a JOIN new_session s ON s.user_id = a.id";

impl FromRow<'_, PgRow> for AccountSummary {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        let locale_raw: String = row.try_get("locale")?;
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            login: row.try_get("login")?,
            avatar_url: row.try_get("avatar_url")?,
            email: row.try_get("email")?,
            locale: Locale::from_db(&locale_raw),
            is_admin: row.try_get("is_admin")?,
        })
    }
}

impl FromRow<'_, PgRow> for AuthenticatedSession {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        let refreshed: bool = row.try_get("refreshed")?;
        Ok(Self {
            account: AccountSummary::from_row(row)?,
            refresh: if refreshed {
                SessionRefresh::Extended
            } else {
                SessionRefresh::Unchanged
            },
        })
    }
}

pub(super) async fn bot_owner_filter(
    pool: &PgPool,
    actor: Uuid,
) -> Result<Option<Uuid>, AuthError> {
    bots::owner_filter(pool, actor).await
}

pub(crate) struct PgAccounts {
    cleanup: JoinHandle<()>,
    pool: PgPool,
    events: LiveHub,
}

impl PgAccounts {
    pub(crate) fn new(pool: PgPool, events: LiveHub, shutdown: Shutdown) -> Self {
        Self {
            cleanup: tokio::spawn(sessions::cleanup(pool.clone(), shutdown)),
            pool,
            events,
        }
    }
}

fn profile_error(operation: &'static str, error: sqlx::Error) -> AuthError {
    let Some(db) = error.as_database_error() else {
        return AuthError::internal(operation)(error);
    };
    match (db.code().as_deref(), db.constraint()) {
        (Some("23505"), Some("users_login_key")) => AuthError::Conflict,
        (Some("23505"), Some("users_email_unique")) => AuthError::EmailTaken,
        (Some("22021" | "54000"), _) => AuthError::InvalidText(Box::new(error)),
        _ => AuthError::internal(operation)(error),
    }
}

#[async_trait]
impl Accounts for PgAccounts {
    async fn has_users(&self) -> Result<bool, AuthError> {
        invites::has_users(&self.pool).await
    }

    async fn registration_mode_override(&self) -> Result<Option<RegistrationMode>, AuthError> {
        load_registration_mode_override(&self.pool)
            .await
            .map_err(AuthError::internal("load registration mode override"))
    }

    async fn create_self_service_password_reset(
        &self,
        email: &str,
        token: &str,
        expires_at: OffsetDateTime,
    ) -> Result<Option<PasswordResetCandidate>, AuthError> {
        create_self_service_reset(&self.pool, email, token, expires_at).await
    }

    async fn preview_password_reset(&self, token: &str) -> Result<PasswordResetPreview, AuthError> {
        let digest = Sha256::digest(token.as_bytes());
        sqlx::query_as(
            "SELECT u.name, u.login, r.expires_at
             FROM password_reset_tokens r
             JOIN users u ON u.id = r.user_id
             WHERE r.token_hash = $1
               AND r.used_at IS NULL
               AND r.expires_at > statement_timestamp()
               AND u.is_active AND NOT u.is_bot",
        )
        .bind(digest.as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(AuthError::internal("preview password reset token"))?
        .ok_or(AuthError::InvalidResetToken)
    }

    async fn complete_password_reset(&self, token: &str, hash: &str) -> Result<(), AuthError> {
        let failure = AuthError::internal("complete password reset");
        let digest = Sha256::digest(token.as_bytes());
        let mut tx = self.pool.begin().await.map_err(&failure)?;
        let user_id: Uuid = sqlx::query_scalar(
            "UPDATE password_reset_tokens r
             SET used_at = statement_timestamp()
             FROM users u
             WHERE r.token_hash = $1 AND r.user_id = u.id
               AND r.used_at IS NULL AND r.expires_at > statement_timestamp()
               AND u.is_active AND NOT u.is_bot
             RETURNING r.user_id",
        )
        .bind(digest.as_slice())
        .fetch_optional(&mut *tx)
        .await
        .map_err(&failure)?
        .ok_or(AuthError::InvalidResetToken)?;
        apply_reset_password(&mut tx, user_id, hash).await?;
        tx.commit().await.map_err(failure)
    }

    async fn list_invites(
        &self,
        actor: Uuid,
        space_id: Option<Uuid>,
    ) -> Result<Vec<RegistrationInvite>, AuthError> {
        invites::list(&self.pool, actor, space_id).await
    }

    async fn create_invite(
        &self,
        actor: Uuid,
        invite: ValidatedInvite,
    ) -> Result<IssuedInvite, AuthError> {
        invites::create(&self.pool, actor, invite).await
    }

    async fn revoke_invite(&self, actor: Uuid, invite: Uuid) -> Result<(), AuthError> {
        invites::revoke(&self.pool, actor, invite).await
    }

    async fn preview_invite(&self, code: &str) -> Result<InvitePreview, AuthError> {
        invites::preview(&self.pool, code).await
    }

    async fn accept_invite(&self, actor: Uuid, code: &str) -> Result<AcceptedInvite, AuthError> {
        invites::accept(&self.pool, &self.events, actor, code).await
    }

    async fn list_bots(&self, actor: Uuid) -> Result<Vec<ServiceAccount>, AuthError> {
        bots::list(&self.pool, actor).await
    }

    async fn check_bot_login(
        &self,
        actor: Uuid,
        login: &str,
    ) -> Result<LoginAvailability, AuthError> {
        bots::check_login(&self.pool, actor, login).await
    }

    async fn create_bot(
        &self,
        actor: Uuid,
        bot: ValidatedServiceAccount,
    ) -> Result<IssuedServiceAccount, AuthError> {
        bots::create(&self.pool, actor, bot).await
    }

    async fn rename_bot(
        &self,
        actor: Uuid,
        bot: Uuid,
        name: &str,
    ) -> Result<ServiceAccount, AuthError> {
        bots::rename(&self.pool, actor, bot, name).await
    }

    async fn issue_bot_token(
        &self,
        actor: Uuid,
        request: IssueBotToken<'_>,
    ) -> Result<(Uuid, String), AuthError> {
        bots::issue_token(&self.pool, actor, request).await
    }

    async fn revoke_bot(&self, actor: Uuid, bot: Uuid) -> Result<(), AuthError> {
        bots::revoke(&self.pool, actor, bot).await
    }

    async fn tokens(&self, user: Uuid) -> Result<Vec<PersonalToken>, AuthError> {
        sqlx::query_as(
            "SELECT id,name,created_at FROM api_tokens WHERE user_id=$1 ORDER BY created_at DESC,id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await
        .map_err(AuthError::internal("list personal API tokens"))
    }

    async fn update_profile(
        &self,
        user: Uuid,
        update: ProfileUpdate<'_>,
    ) -> Result<AccountSummary, AuthError> {
        let (change_email, next_email) = match update.email {
            Field::Keep => (false, None),
            Field::Set(address) => (true, address),
        };
        sqlx::query_as(UPDATE_PROFILE)
            .bind(user)
            .bind(update.name)
            .bind(update.locale.map(Locale::as_str))
            .bind(change_email)
            .bind(next_email)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| profile_error("update profile", error))?
            .ok_or(AuthError::Unauthorized)
    }

    async fn replace_password(
        &self,
        user: &User,
        hash: &str,
        session: &str,
    ) -> Result<(), AuthError> {
        let failure = AuthError::internal("change password and revoke other sessions");
        let session_hash = Sha256::digest(session.as_bytes());
        let mut tx = self.pool.begin().await.map_err(&failure)?;
        let updated = sqlx::query("UPDATE users SET password_hash=$3,updated_at=now()
            WHERE id=$1 AND password_hash=$2 AND is_active AND EXISTS
            (SELECT FROM sessions WHERE user_id=$1 AND token_hash=$4 AND expires_at>statement_timestamp())")
            .bind(user.id()).bind(user.password_hash()).bind(hash).bind(session_hash.as_slice())
            .execute(&mut *tx).await.map_err(&failure)?;
        if updated.rows_affected() != 1 {
            return Err(AuthError::Unauthorized);
        }
        let _ = sqlx::query("DELETE FROM sessions WHERE user_id=$1 AND token_hash<>$2")
            .bind(user.id())
            .bind(session_hash.as_slice())
            .execute(&mut *tx)
            .await
            .map_err(&failure)?;
        tx.commit().await.map_err(failure)
    }

    async fn issue_token(&self, user: Uuid, name: &str) -> Result<(Uuid, String), AuthError> {
        tokens::issue(&self.pool, user, name).await
    }

    async fn revoke_token(&self, user: Uuid, token: Uuid) -> Result<(), AuthError> {
        let _ = sqlx::query("DELETE FROM api_tokens WHERE user_id=$1 AND id=$2")
            .bind(user)
            .bind(token)
            .execute(&self.pool)
            .await
            .map_err(AuthError::internal("revoke API token"))?;
        Ok(())
    }

    async fn token_actor(&self, token: &str) -> Result<Option<TokenActor>, AuthError> {
        tokens::actor(&self.pool, token).await
    }

    async fn insert(
        &self,
        user: &User,
        options: InsertAccount<'_>,
    ) -> Result<AccountRole, AuthError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(AuthError::internal("begin account registration"))?;
        let (role, consumed) =
            invites::authorize_registration(&mut tx, options.env_mode, options.invite_code).await?;
        claim_user_avatar(&mut tx, user).await?;
        insert_user_row(&mut tx, user, role, options.locale).await?;
        let granted = apply_consumed_invite(&mut tx, user.id(), consumed.as_ref()).await?;
        tx.commit()
            .await
            .map_err(AuthError::internal("commit account registration"))?;
        broadcast_registration_grants(&self.events, user.id(), granted);
        Ok(role)
    }

    async fn by_login(&self, login: &str) -> Result<Option<User>, AuthError> {
        sqlx::query_as::<_, UserRow>("SELECT * FROM users WHERE login = $1 AND NOT is_bot")
            .bind(login)
            .fetch_optional(&self.pool)
            .await
            .map(|row| row.map(UserRow::into_user))
            .map_err(AuthError::internal("find account by login"))
    }

    async fn start_session(
        &self,
        user: &User,
        ttl: SessionTtl,
        user_agent: Option<&str>,
    ) -> Result<(AccountSummary, String), AuthError> {
        let mut secret = [0_u8; 32];
        getrandom::fill(&mut secret).map_err(AuthError::internal("generate session token"))?;
        let token = hex::encode(secret);
        let account = sqlx::query_as(START_SESSION)
            .bind(user.id())
            .bind(user.password_hash())
            .bind(Sha256::digest(token.as_bytes()).as_slice())
            .bind(f64::from(ttl.seconds_u32()))
            .bind(user_agent)
            .fetch_optional(&self.pool)
            .await
            .map_err(AuthError::internal("start session"))?
            .ok_or(AuthError::Unauthorized)?;
        Ok((account, token))
    }

    async fn end_session(&self, token: &str, endpoints: &[String]) -> Result<(), AuthError> {
        let _ = sqlx::query(
            "WITH ended AS (DELETE FROM sessions WHERE token_hash=$1 RETURNING user_id)
            DELETE FROM push_devices WHERE user_id IN (SELECT user_id FROM ended) AND endpoint=ANY($2)",
        )
        .bind(Sha256::digest(token.as_bytes()).as_slice())
        .bind(endpoints)
        .execute(&self.pool)
        .await
        .map_err(AuthError::internal("end browser session"))?;
        Ok(())
    }

    async fn by_session(
        &self,
        token: &str,
        ttl: SessionTtl,
    ) -> Result<Option<AuthenticatedSession>, AuthError> {
        sqlx::query_as(sessions::AUTHENTICATE)
            .bind(Sha256::digest(token.as_bytes()).as_slice())
            .bind(f64::from(ttl.seconds_u32()))
            .bind(f64::from(ttl.half_seconds_u32()))
            .fetch_optional(&self.pool)
            .await
            .map_err(AuthError::internal("authenticate session"))
    }

    async fn list_sessions(
        &self,
        user: Uuid,
        current_token: &str,
    ) -> Result<Vec<ActiveSession>, AuthError> {
        sessions::list(&self.pool, user, current_token).await
    }

    async fn revoke_other_sessions(
        &self,
        user: Uuid,
        current_token: &str,
    ) -> Result<(), AuthError> {
        sessions::revoke_others(&self.pool, user, current_token).await
    }

    async fn revoke_session(
        &self,
        user: Uuid,
        session_id: Uuid,
        current_token: &str,
    ) -> Result<SessionRevocation, AuthError> {
        sessions::revoke_one(&self.pool, user, session_id, current_token).await
    }

    async fn actor_profile(&self, user: Uuid) -> Result<Option<ActorProfile>, AuthError> {
        let row: Option<(Uuid, String, String, String, bool, bool)> = sqlx::query_as(
            "SELECT id, name, login, locale, is_bot, (is_admin AND NOT is_bot)
             FROM users WHERE id = $1 AND is_active",
        )
        .bind(user)
        .fetch_optional(&self.pool)
        .await
        .map_err(AuthError::internal("load actor profile"))?;
        Ok(row.map(
            |(user_id, name, login, locale, is_bot, is_admin)| ActorProfile {
                user_id,
                name,
                login,
                locale: Locale::from_db(&locale),
                is_bot,
                is_admin,
            },
        ))
    }
}

type GrantedInvite = Option<(Uuid, Vec<Uuid>)>;

#[derive(FromRow)]
struct ResetCandidateRow {
    id: Uuid,
    name: String,
    email: String,
    locale: String,
}

const FIND_RESET_USER_SQL: &str = "SELECT id, name, email, locale
    FROM users
    WHERE email IS NOT NULL
      AND casefold(email COLLATE pg_unicode_fast) = casefold($1 COLLATE pg_unicode_fast)
      AND is_active
      AND NOT is_bot";

const INSERT_SELF_RESET_SQL: &str = "INSERT INTO password_reset_tokens
    (user_id, created_by, token_hash, expires_at)
    VALUES ($1, $1, $2, $3)";

async fn create_self_service_reset(
    pool: &PgPool,
    email: &str,
    token: &str,
    expires_at: OffsetDateTime,
) -> Result<Option<PasswordResetCandidate>, AuthError> {
    let failure = AuthError::internal("create self-service password reset");
    let mut tx = pool.begin().await.map_err(&failure)?;
    let Some(candidate): Option<ResetCandidateRow> = sqlx::query_as(FIND_RESET_USER_SQL)
        .bind(email)
        .fetch_optional(&mut *tx)
        .await
        .map_err(&failure)?
    else {
        return Ok(None);
    };
    replace_self_reset_token(&mut tx, candidate.id, token, expires_at).await?;
    tx.commit().await.map_err(failure)?;
    Ok(Some(PasswordResetCandidate {
        name: candidate.name,
        email: candidate.email,
        locale: Locale::from_db(&candidate.locale),
    }))
}

async fn replace_self_reset_token(
    tx: &mut super::cleanup_queue::Tx,
    user_id: Uuid,
    token: &str,
    expires_at: OffsetDateTime,
) -> Result<(), AuthError> {
    let failure = AuthError::internal("store self-service password reset token");
    let digest = Sha256::digest(token.as_bytes());
    let _ = sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = $1 AND used_at IS NULL")
        .bind(user_id)
        .execute(&mut **tx)
        .await
        .map_err(&failure)?;
    let _ = sqlx::query(INSERT_SELF_RESET_SQL)
        .bind(user_id)
        .bind(digest.as_slice())
        .bind(expires_at)
        .execute(&mut **tx)
        .await
        .map_err(failure)?;
    Ok(())
}

async fn apply_reset_password(
    tx: &mut super::cleanup_queue::Tx,
    user_id: Uuid,
    hash: &str,
) -> Result<(), AuthError> {
    let failure = AuthError::internal("apply reset password");
    let _ = sqlx::query("UPDATE users SET password_hash=$2, updated_at=now() WHERE id=$1")
        .bind(user_id)
        .bind(hash)
        .execute(&mut **tx)
        .await
        .map_err(&failure)?;
    for cleanup in [
        "DELETE FROM sessions WHERE user_id=$1",
        "DELETE FROM password_reset_tokens WHERE user_id=$1 AND used_at IS NULL",
    ] {
        let _ = sqlx::query(cleanup)
            .bind(user_id)
            .execute(&mut **tx)
            .await
            .map_err(&failure)?;
    }
    Ok(())
}

async fn apply_consumed_invite(
    tx: &mut super::cleanup_queue::Tx,
    user_id: Uuid,
    consumed: Option<&invites::ConsumedInvite>,
) -> Result<GrantedInvite, AuthError> {
    if let Some(invite) = consumed {
        invites::apply_registration_invite(tx, user_id, invite).await
    } else {
        Ok(None)
    }
}

fn broadcast_registration_grants(events: &LiveHub, user_id: Uuid, granted: GrantedInvite) {
    let Some((space_id, projects)) = granted else {
        return;
    };
    events.user_membership_changed(user_id);
    events.space_changed(space_id);
    for project_id in projects {
        events.project_changed(space_id, project_id);
    }
    events.inbox_changed(user_id);
}

async fn claim_user_avatar(
    tx: &mut super::cleanup_queue::Tx,
    user: &User,
) -> Result<(), AuthError> {
    let Some(avatar_url) = user.profile().avatar_url.as_deref() else {
        return Ok(());
    };
    let Some(storage_key) = super::cleanup_queue::managed_avatar_key(
        super::cleanup_queue::AvatarKind::User,
        user.id(),
        Some(avatar_url),
    ) else {
        return Err(AuthError::InvalidAvatar);
    };
    if !super::cleanup_queue::claim_avatar_reservation(tx, &storage_key)
        .await
        .map_err(AuthError::internal("claim user avatar reservation"))?
    {
        return Err(AuthError::InvalidAvatar);
    }
    Ok(())
}

const INSERT_USER: &str = "INSERT INTO users (id, name, login, avatar_url, email, password_hash, is_admin, locale, created_at, updated_at)
 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)";

async fn insert_user_row(
    tx: &mut super::cleanup_queue::Tx,
    user: &User,
    role: AccountRole,
    locale: Locale,
) -> Result<(), AuthError> {
    let profile = user.profile();
    let _ = sqlx::query(INSERT_USER)
        .bind(user.id())
        .bind(&profile.name)
        .bind(&profile.login)
        .bind(&profile.avatar_url)
        .bind(&profile.email)
        .bind(user.password_hash())
        .bind(role == AccountRole::Admin)
        .bind(locale.as_str())
        .bind(OffsetDateTime::from(user.created_at()))
        .execute(&mut **tx)
        .await
        .map_err(|error| profile_error("register account", error))?;
    Ok(())
}

pub(super) async fn load_registration_mode_override<'exec, Exec: PgExecutor<'exec>>(
    exec: Exec,
) -> Result<Option<RegistrationMode>, SqlxError> {
    let raw: Option<Option<String>> =
        sqlx::query_scalar("SELECT registration_mode FROM instance_settings WHERE singleton")
            .fetch_optional(exec)
            .await?;
    Ok(raw
        .flatten()
        .and_then(|mode| RegistrationMode::parse(&mode)))
}

impl Drop for PgAccounts {
    fn drop(&mut self) {
        self.cleanup.abort();
    }
}
