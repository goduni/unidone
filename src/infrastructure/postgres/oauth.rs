use crate::application::{
    auth::{AccountFlags, AccountKind, AuthError},
    oauth::{Consent, Exchange, McpAccess, McpActor, Redemption, Tokens, digest, secret},
};
use serde::Serialize;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(Clone)]
pub(crate) struct PgOAuth(PgPool);

#[derive(Serialize, FromRow)]
pub(crate) struct Connection {
    id: Uuid,
    client_id: String,
    client_name: String,
    scope: String,
    account_id: Uuid,
    account_name: String,
    account_login: String,
    account_is_bot: bool,
}

#[derive(FromRow)]
struct Grant {
    id: Uuid,
    redirect_uri: String,
    challenge: String,
    scope: String,
    spent: bool,
}

#[derive(Clone, FromRow)]
pub(crate) struct RegisteredClient {
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub auth_method: String,
    pub secret_hash: Option<Vec<u8>>,
}

impl PgOAuth {
    pub(crate) async fn register(&self, client: RegisteredClient) -> Result<Uuid, AuthError> {
        sqlx::query_scalar(
            "INSERT INTO oauth_clients(name,redirect_uris,auth_method,secret_hash)
             VALUES($1,$2,$3,$4) RETURNING id",
        )
        .bind(client.name)
        .bind(client.redirect_uris)
        .bind(client.auth_method)
        .bind(client.secret_hash)
        .fetch_one(&self.0)
        .await
        .map_err(AuthError::internal("register OAuth client"))
    }
    pub(crate) async fn registered(&self, id: Uuid) -> Result<Option<RegisteredClient>, AuthError> {
        sqlx::query_as(
            "SELECT name,redirect_uris,auth_method,secret_hash FROM oauth_clients WHERE id=$1",
        )
        .bind(id)
        .fetch_optional(&self.0)
        .await
        .map_err(AuthError::internal("find OAuth client"))
    }

    pub(crate) const fn new(pool: PgPool) -> Self {
        Self(pool)
    }
    pub(crate) async fn authorize(&self, consent: Consent<'_>) -> Result<String, AuthError> {
        let code = secret("code_")?;
        let sql = consent_sql(&consent);
        let _ = sqlx::query(sql)
            .bind(consent.user)
            .bind(consent.approver)
            .bind(consent.client_id)
            .bind(consent.client_name)
            .bind(consent.resource)
            .bind(consent.redirect_uri)
            .bind(consent.challenge)
            .bind(consent.scope)
            .bind(digest(&code))
            .fetch_optional(&self.0)
            .await
            .map_err(AuthError::internal("record OAuth consent"))?
            .ok_or(AuthError::Unauthorized)?;
        Ok(code)
    }

    pub(crate) async fn exchange(
        &self,
        input: Redemption<'_>,
    ) -> Result<Option<Tokens>, AuthError> {
        let mut tx = self.0.begin().await.map_err(failure)?;
        let Some(grant) = lock_grant(&mut tx, &input).await? else {
            return Ok(None);
        };
        if !grant.matches(&input) {
            return Ok(None);
        }
        let tokens = if grant.spent {
            reject_reuse(&mut tx, grant.id).await?;
            None
        } else {
            Some(rotate(&mut tx, &grant, input.credential).await?)
        };
        tx.commit().await.map_err(failure)?;
        Ok(tokens)
    }
    pub(crate) async fn actor(&self, token: &str, resource: &str) -> Result<McpActor, AuthError> {
        type ActorRow = (Uuid, String, bool, bool);
        let (user, scope, is_bot, is_admin): ActorRow = sqlx::query_as(
            "SELECT u.id, g.scope, u.is_bot, u.is_admin
            FROM oauth_grants g JOIN users u ON g.user_id=u.id
            WHERE access_hash=$1 AND resource=$2 AND access_expires_at>now() AND u.is_active",
        )
        .bind(digest(token))
        .bind(resource)
        .fetch_optional(&self.0)
        .await
        .map_err(AuthError::internal("authenticate MCP access token"))?
        .ok_or(AuthError::Unauthorized)?;
        let kind = AccountKind::from_flags(AccountFlags { is_bot, is_admin });
        Ok(McpActor {
            user,
            access: McpAccess::from_scope(&scope, kind),
        })
    }

    pub(crate) async fn connections(&self, user: Uuid) -> Result<Vec<Connection>, AuthError> {
        sqlx::query_as(LIST_CONNECTIONS)
            .bind(user)
            .fetch_all(&self.0)
            .await
            .map_err(AuthError::internal("list OAuth connections"))
    }

    pub(crate) async fn disconnect(&self, user: Uuid, id: Uuid) -> Result<(), AuthError> {
        let _ = sqlx::query(DISCONNECT_GRANT)
            .bind(user)
            .bind(id)
            .execute(&self.0)
            .await
            .map_err(AuthError::internal("disconnect OAuth client"))?;
        Ok(())
    }

    pub(crate) async fn revoke(&self, client: &str, token: &str) -> Result<(), AuthError> {
        let _ = sqlx::query(
            "DELETE FROM oauth_grants WHERE client_id=$1 AND
            (access_hash=$2 OR id IN (SELECT grant_id FROM oauth_grant_secrets WHERE hash=$2))",
        )
        .bind(client)
        .bind(digest(token))
        .execute(&self.0)
        .await
        .map_err(AuthError::internal("revoke OAuth token"))?;
        Ok(())
    }
}

fn failure(error: sqlx::Error) -> AuthError {
    AuthError::internal("exchange OAuth credential")(error)
}
async fn lock_grant(
    tx: &mut Transaction<'_, Postgres>,
    input: &Redemption<'_>,
) -> Result<Option<Grant>, AuthError> {
    sqlx::query_as::<_, Grant>(
        "SELECT g.id,g.redirect_uri,g.challenge,g.scope,s.spent FROM oauth_grant_secrets s
             JOIN oauth_grants g ON g.id=s.grant_id JOIN users u ON u.id=g.user_id
             WHERE s.hash=$1 AND g.client_id=$2 AND g.resource=$3 AND g.expires_at>now()
               AND u.is_active FOR UPDATE OF g,s",
    )
    .bind(digest(input.credential))
    .bind(input.client)
    .bind(input.resource)
    .fetch_optional(&mut **tx)
    .await
    .map_err(failure)
}
impl Grant {
    fn matches(&self, input: &Redemption<'_>) -> bool {
        if input.scope.is_some_and(|scope| scope != self.scope) {
            return false;
        }
        match &input.exchange {
            Exchange::Refresh => true,
            Exchange::Code {
                redirect,
                challenge,
            } => *redirect == self.redirect_uri && *challenge == self.challenge,
        }
    }
}
async fn rotate(
    tx: &mut Transaction<'_, Postgres>,
    grant: &Grant,
    credential: &str,
) -> Result<Tokens, AuthError> {
    let tokens = Tokens::issue(grant.scope.clone())?;
    let _ = sqlx::query(
        "UPDATE oauth_grants SET access_hash=$2, access_expires_at=now()+make_interval(secs=>$3),
            expires_at=now()+interval '30 days' WHERE id=$1",
    )
    .bind(grant.id)
    .bind(digest(&tokens.access_token))
    .bind(f64::from(tokens.expires_in))
    .execute(&mut **tx)
    .await
    .map_err(failure)?;
    replace_secret(tx, grant.id, credential, &tokens.refresh_token).await?;
    Ok(tokens)
}

async fn replace_secret(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    credential: &str,
    refresh: &str,
) -> Result<(), AuthError> {
    let _ = sqlx::query("UPDATE oauth_grant_secrets SET spent=true WHERE hash=$1")
        .bind(digest(credential))
        .execute(&mut **tx)
        .await
        .map_err(failure)?;
    let _ = sqlx::query("INSERT INTO oauth_grant_secrets(grant_id,hash) VALUES($1,$2)")
        .bind(id)
        .bind(digest(refresh))
        .execute(&mut **tx)
        .await
        .map_err(failure)?;
    Ok(())
}

async fn reject_reuse(tx: &mut Transaction<'_, Postgres>, id: Uuid) -> Result<(), AuthError> {
    let _ = sqlx::query("DELETE FROM oauth_grants WHERE id=$1")
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(failure)?;
    Ok(())
}

fn consent_sql(consent: &Consent<'_>) -> &'static str {
    if consent.user == consent.approver {
        AUTHORIZE_SELF
    } else {
        AUTHORIZE_BOT
    }
}

macro_rules! managed_bot_predicate {
    ($bot:literal, $actor:literal) => {
        concat!(
            $bot,
            ".is_bot AND (",
            "EXISTS (SELECT FROM users a WHERE a.id = ",
            $actor,
            " AND a.is_active AND NOT a.is_bot AND a.is_admin) ",
            "OR (",
            $bot,
            ".created_by = ",
            $actor,
            " AND EXISTS (SELECT FROM users a WHERE a.id = ",
            $actor,
            " AND a.is_active AND NOT a.is_bot) ",
            "AND EXISTS (SELECT FROM space_members sm WHERE sm.user_id = ",
            $actor,
            " AND sm.role IN ('owner', 'administrator'))))"
        )
    };
}

const AUTHORIZE_SELF: &str = "WITH g AS (
    INSERT INTO oauth_grants(user_id,client_id,client_name,resource,redirect_uri,challenge,scope)
    SELECT id,$3,$4,$5,$6,$7,$8 FROM users WHERE id=$1 AND $1=$2 AND is_active AND NOT is_bot RETURNING id)
 INSERT INTO oauth_grant_secrets(grant_id,hash) SELECT id,$9 FROM g RETURNING id";

const AUTHORIZE_BOT: &str = concat!(
    "WITH g AS (
    INSERT INTO oauth_grants(user_id,client_id,client_name,resource,redirect_uri,challenge,scope)
    SELECT bot.id,$3,$4,$5,$6,$7,$8
    FROM users bot
    WHERE bot.id=$1 AND bot.is_active AND ",
    managed_bot_predicate!("bot", "$2"),
    " RETURNING id)
 INSERT INTO oauth_grant_secrets(grant_id,hash) SELECT id,$9 FROM g RETURNING id"
);

const LIST_CONNECTIONS: &str = concat!(
    "SELECT g.id, g.client_id, g.client_name, g.scope,
    u.id AS account_id, u.name AS account_name, u.login AS account_login,
    u.is_bot AS account_is_bot
    FROM oauth_grants g
    JOIN users u ON u.id = g.user_id
    WHERE g.expires_at > now() AND g.access_hash IS NOT NULL
      AND (g.user_id = $1 OR (",
    managed_bot_predicate!("u", "$1"),
    "))
    ORDER BY u.is_bot, g.client_name, g.id"
);

const DISCONNECT_GRANT: &str = concat!(
    "DELETE FROM oauth_grants g
    USING users u
    WHERE g.id = $2
      AND g.user_id = u.id
      AND (g.user_id = $1 OR (",
    managed_bot_predicate!("u", "$1"),
    "))"
);
