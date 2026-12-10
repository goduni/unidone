use super::{
    super::cleanup_queue::Tx,
    invites::{ManagerScope, manager_scope},
    tokens,
};
use crate::{
    UserProfile,
    application::auth::{
        AuthError, BotTokenMode, IssueBotToken, IssuedServiceAccount, IssuedToken,
        LoginAvailability, ServiceAccount, ValidatedServiceAccount,
    },
};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

const BOT_PASSWORD_SENTINEL: &str = "!bot-no-password-login";

#[derive(sqlx::FromRow)]
struct InsertedBot {
    id: Uuid,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_active: bool,
    created_at: OffsetDateTime,
}

impl InsertedBot {
    fn into_issued(self, token: IssuedToken) -> IssuedServiceAccount {
        IssuedServiceAccount {
            account: ServiceAccount {
                id: self.id,
                name: self.name,
                login: self.login,
                avatar_url: self.avatar_url,
                is_active: self.is_active,
                active_tokens: 1,
                active_oauth: 0,
                created_at: self.created_at,
            },
            token,
        }
    }
}

pub(super) async fn owner_filter(pool: &PgPool, actor: Uuid) -> Result<Option<Uuid>, AuthError> {
    match manager_scope(pool, actor).await? {
        ManagerScope::Denied => Err(AuthError::BotForbidden),
        ManagerScope::ServerAdmin => Ok(None),
        ManagerScope::SpaceManager => Ok(Some(actor)),
    }
}

pub(super) async fn list(pool: &PgPool, actor: Uuid) -> Result<Vec<ServiceAccount>, AuthError> {
    let owner = owner_filter(pool, actor).await?;
    sqlx::query_as(LIST_BOTS)
        .bind(owner)
        .fetch_all(pool)
        .await
        .map_err(AuthError::internal("list service accounts"))
}

pub(super) async fn check_login(
    pool: &PgPool,
    actor: Uuid,
    raw: &str,
) -> Result<LoginAvailability, AuthError> {
    let _ = owner_filter(pool, actor).await?;
    let Ok(canonical) = UserProfile::canonical_login(raw.trim()) else {
        return Ok(LoginAvailability::Invalid);
    };
    let taken: bool = sqlx::query_scalar("SELECT EXISTS(SELECT FROM users WHERE login = $1)")
        .bind(&canonical)
        .fetch_one(pool)
        .await
        .map_err(AuthError::internal("check service account login"))?;
    if taken {
        Ok(LoginAvailability::Taken { canonical })
    } else {
        Ok(LoginAvailability::Available { canonical })
    }
}

pub(super) async fn create(
    pool: &PgPool,
    actor: Uuid,
    draft: ValidatedServiceAccount,
) -> Result<IssuedServiceAccount, AuthError> {
    let _ = owner_filter(pool, actor).await?;
    let mut tx = pool
        .begin()
        .await
        .map_err(AuthError::internal("begin service account creation"))?;
    let row = insert_bot_row(&mut tx, actor, &draft).await?;
    let (token_id, secret) = tokens::issue(&mut *tx, row.id, draft.token_name()).await?;
    tx.commit()
        .await
        .map_err(AuthError::internal("commit service account creation"))?;
    let token = IssuedToken {
        id: token_id,
        name: draft.into_token_name(),
        token: secret,
    };
    Ok(row.into_issued(token))
}

async fn insert_bot_row(
    tx: &mut Tx,
    actor: Uuid,
    draft: &ValidatedServiceAccount,
) -> Result<InsertedBot, AuthError> {
    sqlx::query_as::<_, InsertedBot>(INSERT_BOT)
        .bind(draft.name())
        .bind(draft.login())
        .bind(BOT_PASSWORD_SENTINEL)
        .bind(actor)
        .fetch_one(&mut **tx)
        .await
        .map_err(bot_insert_error)
}

fn bot_insert_error(error: sqlx::Error) -> AuthError {
    let Some(db) = error.as_database_error() else {
        return AuthError::internal("create service account")(error);
    };
    match (db.code().as_deref(), db.constraint()) {
        (Some("23505"), Some("users_login_key")) => AuthError::Conflict,
        (Some("22021" | "54000"), _) => AuthError::InvalidText(Box::new(error)),
        _ => AuthError::internal("create service account")(error),
    }
}

pub(super) async fn rename(
    pool: &PgPool,
    actor: Uuid,
    bot_id: Uuid,
    name: &str,
) -> Result<ServiceAccount, AuthError> {
    let owner = owner_filter(pool, actor).await?;
    sqlx::query_as(RENAME_BOT)
        .bind(bot_id)
        .bind(name)
        .bind(owner)
        .fetch_optional(pool)
        .await
        .map_err(bot_insert_error)?
        .ok_or(AuthError::BotNotFound)
}

pub(super) async fn issue_token(
    pool: &PgPool,
    actor: Uuid,
    request: IssueBotToken<'_>,
) -> Result<(Uuid, String), AuthError> {
    let owner = owner_filter(pool, actor).await?;
    let mut tx = pool
        .begin()
        .await
        .map_err(AuthError::internal("begin service account token issuance"))?;
    lock_active_bot(&mut tx, request.bot, owner).await?;
    if request.mode == BotTokenMode::Rotate {
        clear_bot_tokens(&mut tx, request.bot).await?;
    }
    let issued = tokens::issue(&mut *tx, request.bot, request.name).await?;
    tx.commit()
        .await
        .map_err(AuthError::internal("commit service account token issuance"))?;
    Ok(issued)
}

async fn lock_active_bot(tx: &mut Tx, bot_id: Uuid, owner: Option<Uuid>) -> Result<(), AuthError> {
    let locked: Option<Uuid> = sqlx::query_scalar(LOCK_ACTIVE_BOT)
        .bind(bot_id)
        .bind(owner)
        .fetch_optional(&mut **tx)
        .await
        .map_err(AuthError::internal("lock service account"))?;
    locked.map(drop).ok_or(AuthError::BotNotFound)
}

async fn clear_bot_tokens(tx: &mut Tx, bot_id: Uuid) -> Result<(), AuthError> {
    let _ = sqlx::query("DELETE FROM api_tokens WHERE user_id = $1")
        .bind(bot_id)
        .execute(&mut **tx)
        .await
        .map_err(AuthError::internal(
            "revoke existing service account tokens",
        ))?;
    Ok(())
}

pub(super) async fn revoke(pool: &PgPool, actor: Uuid, bot_id: Uuid) -> Result<(), AuthError> {
    let owner = owner_filter(pool, actor).await?;
    let mut tx = pool
        .begin()
        .await
        .map_err(AuthError::internal("begin service account revocation"))?;
    deactivate_bot(&mut tx, bot_id, owner).await?;
    purge_bot_credentials(&mut tx, bot_id).await?;
    tx.commit()
        .await
        .map_err(AuthError::internal("commit service account revocation"))
}

async fn deactivate_bot(tx: &mut Tx, bot_id: Uuid, owner: Option<Uuid>) -> Result<(), AuthError> {
    let affected = sqlx::query(REVOKE_BOT)
        .bind(bot_id)
        .bind(owner)
        .execute(&mut **tx)
        .await
        .map_err(AuthError::internal("deactivate service account"))?
        .rows_affected();
    if affected == 0 {
        return Err(AuthError::BotNotFound);
    }
    Ok(())
}

async fn purge_bot_credentials(tx: &mut Tx, bot_id: Uuid) -> Result<(), AuthError> {
    let failure = AuthError::internal("purge service account credentials");
    let _ = sqlx::query("DELETE FROM api_tokens WHERE user_id = $1")
        .bind(bot_id)
        .execute(&mut **tx)
        .await
        .map_err(&failure)?;
    let _ = sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(bot_id)
        .execute(&mut **tx)
        .await
        .map_err(&failure)?;
    let _ = sqlx::query("DELETE FROM oauth_grants WHERE user_id = $1")
        .bind(bot_id)
        .execute(&mut **tx)
        .await
        .map_err(failure)?;
    Ok(())
}

const LIST_BOTS: &str = "SELECT u.id, u.name, u.login, u.avatar_url, u.is_active,
    (SELECT count(*) FROM api_tokens t WHERE t.user_id = u.id) AS active_tokens,
    (SELECT count(*) FROM oauth_grants g
     WHERE g.user_id = u.id AND g.expires_at > now() AND g.access_hash IS NOT NULL) AS active_oauth,
    u.created_at
    FROM users u
    WHERE u.is_bot AND ($1::uuid IS NULL OR u.created_by = $1)
    ORDER BY u.created_at DESC, u.id";

const INSERT_BOT: &str =
    "INSERT INTO users (name, login, password_hash, is_active, is_admin, is_bot, created_by)
    VALUES ($1, $2, $3, true, false, true, $4)
    RETURNING id, name, login, avatar_url, is_active, created_at";

const LOCK_ACTIVE_BOT: &str = "SELECT id FROM users
    WHERE id = $1 AND is_bot AND is_active AND ($2::uuid IS NULL OR created_by = $2)
    FOR UPDATE";

const RENAME_BOT: &str = "UPDATE users u
    SET name = $2, updated_at = greatest(u.updated_at, statement_timestamp())
    WHERE u.id = $1 AND u.is_bot AND u.is_active AND ($3::uuid IS NULL OR u.created_by = $3)
    RETURNING u.id, u.name, u.login, u.avatar_url, u.is_active,
        (SELECT count(*) FROM api_tokens t WHERE t.user_id = u.id) AS active_tokens,
        (SELECT count(*) FROM oauth_grants g
         WHERE g.user_id = u.id AND g.expires_at > now() AND g.access_hash IS NOT NULL) AS active_oauth,
        u.created_at";

const REVOKE_BOT: &str = "UPDATE users SET is_active = false, updated_at = now()
    WHERE id = $1 AND is_bot AND ($2::uuid IS NULL OR created_by = $2)";
