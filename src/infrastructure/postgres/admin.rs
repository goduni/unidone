mod overview;
mod users;

use crate::application::{
    admin::{
        AdminError, AdminUserRow, AdminUsersPage, InstanceOverview, IssuedPasswordReset,
        RegistrationPolicyStatus, RevokedSessions, RuntimeConfig, UserFilter, UserUpdate,
    },
    auth::RegistrationMode,
};
use sqlx::PgPool;
use uuid::Uuid;

pub(super) const USER_COUNTS_SQL: &str = "SELECT
    count(*)::bigint AS total,
    count(*) FILTER (WHERE is_active AND NOT is_bot)::bigint AS active,
    count(*) FILTER (WHERE NOT is_active)::bigint AS deactivated,
    count(*) FILTER (WHERE is_active AND is_admin AND NOT is_bot)::bigint AS admins,
    count(*) FILTER (WHERE is_bot)::bigint AS bots
FROM users";

pub(crate) struct PgAdmin {
    pool: PgPool,
    runtime: RuntimeConfig,
}

impl PgAdmin {
    pub(crate) const fn new(pool: PgPool, runtime: RuntimeConfig) -> Self {
        Self { pool, runtime }
    }

    pub(crate) async fn overview(&self, actor: Uuid) -> Result<InstanceOverview, AdminError> {
        require_admin(&self.pool, actor).await?;
        overview::load(&self.pool, self.runtime).await
    }

    pub(crate) async fn list_users(
        &self,
        actor: Uuid,
        query: Option<&str>,
        filter: UserFilter,
    ) -> Result<AdminUsersPage, AdminError> {
        require_admin(&self.pool, actor).await?;
        users::list(&self.pool, query, filter).await
    }

    pub(crate) async fn update_user(
        &self,
        actor: Uuid,
        target: Uuid,
        patch: UserUpdate,
    ) -> Result<AdminUserRow, AdminError> {
        users::update(&self.pool, actor, target, patch).await
    }

    pub(crate) async fn revoke_sessions(
        &self,
        actor: Uuid,
        target: Uuid,
    ) -> Result<RevokedSessions, AdminError> {
        require_admin(&self.pool, actor).await?;
        users::revoke_sessions(&self.pool, target).await
    }

    pub(crate) async fn issue_password_reset(
        &self,
        actor: Uuid,
        target: Uuid,
    ) -> Result<IssuedPasswordReset, AdminError> {
        require_admin(&self.pool, actor).await?;
        users::issue_password_reset(&self.pool, actor, target).await
    }

    pub(crate) async fn update_registration_mode(
        &self,
        actor: Uuid,
        mode: Option<RegistrationMode>,
    ) -> Result<RegistrationPolicyStatus, AdminError> {
        require_admin(&self.pool, actor).await?;
        upsert_registration_mode(&self.pool, actor, mode).await?;
        Ok(RegistrationPolicyStatus {
            effective_registration_mode: mode.unwrap_or(self.runtime.env_registration_mode),
            env_registration_mode: self.runtime.env_registration_mode,
            registration_mode_overridden: mode.is_some(),
        })
    }
}

async fn require_admin(pool: &PgPool, actor: Uuid) -> Result<(), AdminError> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE id = $1 AND is_active AND is_admin AND NOT is_bot)",
    )
    .bind(actor)
    .fetch_one(pool)
    .await
    .map_err(AdminError::internal("verify server administrator"))?;
    if allowed {
        Ok(())
    } else {
        Err(AdminError::Forbidden)
    }
}

async fn upsert_registration_mode(
    pool: &PgPool,
    actor: Uuid,
    mode: Option<RegistrationMode>,
) -> Result<(), AdminError> {
    let _ = sqlx::query(
        "INSERT INTO instance_settings (singleton, registration_mode, updated_at, updated_by)
         VALUES (true, $1, CURRENT_TIMESTAMP, $2)
         ON CONFLICT (singleton) DO UPDATE
         SET registration_mode = EXCLUDED.registration_mode,
             updated_at = EXCLUDED.updated_at,
             updated_by = EXCLUDED.updated_by",
    )
    .bind(mode.map(RegistrationMode::as_str))
    .bind(actor)
    .execute(pool)
    .await
    .map_err(AdminError::internal("update instance registration mode"))?;
    Ok(())
}
