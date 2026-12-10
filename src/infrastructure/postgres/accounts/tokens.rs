use crate::application::auth::AuthError;
use sha2::{Digest as _, Sha256};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

pub(super) async fn issue<'exec, E>(
    executor: E,
    user: Uuid,
    name: &str,
) -> Result<(Uuid, String), AuthError>
where
    E: PgExecutor<'exec>,
{
    let token = generate_token()?;
    let id = sqlx::query_scalar(INSERT_TOKEN)
        .bind(user)
        .bind(Sha256::digest(token.as_bytes()).as_slice())
        .bind(name)
        .fetch_optional(executor)
        .await
        .map_err(AuthError::internal("issue API token"))?
        .ok_or(AuthError::Unauthorized)?;
    Ok((id, token))
}

fn generate_token() -> Result<String, AuthError> {
    let mut secret = [0_u8; 32];
    getrandom::fill(&mut secret).map_err(AuthError::internal("generate API token"))?;
    Ok(format!("ud_{}", hex::encode(secret)))
}

const INSERT_TOKEN: &str = "INSERT INTO api_tokens(user_id, token_hash, name)
    SELECT id,$2,$3 FROM users WHERE id=$1 AND is_active RETURNING id";

pub(super) async fn actor(pool: &PgPool, token: &str) -> Result<Option<Uuid>, AuthError> {
    sqlx::query_scalar(
        "SELECT u.id FROM api_tokens t JOIN users u ON u.id=t.user_id
        WHERE t.token_hash=$1 AND u.is_active",
    )
    .bind(Sha256::digest(token.as_bytes()).as_slice())
    .fetch_optional(pool)
    .await
    .map_err(AuthError::internal("authenticate API token"))
}
