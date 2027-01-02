mod audit;
mod overview;
mod settings;
mod users;

use super::attachments::PgAttachments;
use crate::{
    application::{
        admin::{
            AdminError, AdminSettingsStatus, AdminSettingsUpdate, AdminSmtpTestResult,
            AdminUserRow, AdminUsersPage, AnnouncementBanner, AuditLogPage, CleanupSweepReport,
            CreateAdminUser, CreatedAdminUser, InstanceOverview, IssuedPasswordReset,
            RevokedSessions, RevokedTokens, RuntimeConfig, UserFilter, UserUpdate,
        },
        mailer::{Mailer, build_admin_test_email, normalize_email_address},
    },
    domain::locale::Locale,
};
use audit::AuditEvent;
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

const CLEANUP_BATCH_LIMIT: usize = 100;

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
    attachments: Arc<PgAttachments>,
    mailer: Arc<Mailer>,
}

impl PgAdmin {
    pub(crate) const fn new(
        pool: PgPool,
        runtime: RuntimeConfig,
        attachments: Arc<PgAttachments>,
        mailer: Arc<Mailer>,
    ) -> Self {
        Self {
            pool,
            runtime,
            attachments,
            mailer,
        }
    }

    pub(crate) async fn active_announcement(
        &self,
    ) -> Result<Option<AnnouncementBanner>, AdminError> {
        settings::load_active_banner(&self.pool).await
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

    pub(crate) async fn create_user(
        &self,
        actor: Uuid,
        draft: CreateAdminUser,
    ) -> Result<CreatedAdminUser, AdminError> {
        require_admin(&self.pool, actor).await?;
        users::create_user(&self.pool, actor, draft).await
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
        users::revoke_sessions(&self.pool, actor, target).await
    }

    pub(crate) async fn revoke_tokens(
        &self,
        actor: Uuid,
        target: Uuid,
    ) -> Result<RevokedTokens, AdminError> {
        require_admin(&self.pool, actor).await?;
        users::revoke_tokens(&self.pool, actor, target).await
    }

    pub(crate) async fn issue_password_reset(
        &self,
        actor: Uuid,
        target: Uuid,
    ) -> Result<IssuedPasswordReset, AdminError> {
        require_admin(&self.pool, actor).await?;
        users::issue_password_reset(&self.pool, actor, target).await
    }

    pub(crate) async fn update_settings(
        &self,
        actor: Uuid,
        patch: AdminSettingsUpdate,
    ) -> Result<AdminSettingsStatus, AdminError> {
        require_admin(&self.pool, actor).await?;
        settings::update(&self.pool, self.runtime, actor, patch).await
    }

    pub(crate) async fn trigger_storage_cleanup(
        &self,
        actor: Uuid,
    ) -> Result<CleanupSweepReport, AdminError> {
        require_admin(&self.pool, actor).await?;
        let processed = self
            .attachments
            .run_cleanup_now(CLEANUP_BATCH_LIMIT)
            .await
            .map_err(AdminError::internal("run storage cleanup sweep"))?;
        let remaining = count_remaining_cleanup(&self.pool).await?;
        let report = CleanupSweepReport {
            processed,
            remaining,
        };
        record_cleanup_audit(&self.pool, actor, &report).await?;
        Ok(report)
    }

    pub(crate) async fn list_audit_log(
        &self,
        actor: Uuid,
        limit: i64,
    ) -> Result<AuditLogPage, AdminError> {
        require_admin(&self.pool, actor).await?;
        audit::list(&self.pool, limit).await
    }

    pub(crate) async fn send_test_email(
        &self,
        actor: Uuid,
        recipient: &str,
        locale: Locale,
    ) -> Result<AdminSmtpTestResult, AdminError> {
        require_admin(&self.pool, actor).await?;
        if !self.mailer.is_configured() {
            return Err(AdminError::SmtpNotConfigured);
        }
        let normalized = normalize_email_address(recipient)
            .map_err(|issue| AdminError::InvalidInput(issue.to_string()))?;
        let outcome = dispatch_test_email(&self.mailer, &normalized, locale).await;
        record_smtp_test_audit(&self.pool, actor, &normalized, &outcome).await?;
        Ok(outcome)
    }
}

async fn dispatch_test_email(
    mailer: &Mailer,
    recipient: &str,
    locale: Locale,
) -> AdminSmtpTestResult {
    let message = build_admin_test_email(recipient, locale);
    match mailer.send(&message).await {
        Ok(()) => AdminSmtpTestResult {
            ok: true,
            error: None,
        },
        Err(error) => AdminSmtpTestResult {
            ok: false,
            error: Some(error.to_string().chars().take(300).collect()),
        },
    }
}

async fn record_smtp_test_audit(
    pool: &PgPool,
    actor: Uuid,
    recipient: &str,
    outcome: &AdminSmtpTestResult,
) -> Result<(), AdminError> {
    let event = AuditEvent {
        actor,
        action: "smtp.test_sent",
        target: None,
        details: json!({ "to": recipient, "ok": outcome.ok }),
    };
    audit::record(pool, event).await
}

async fn record_cleanup_audit(
    pool: &PgPool,
    actor: Uuid,
    report: &CleanupSweepReport,
) -> Result<(), AdminError> {
    let details = json!({ "processed": report.processed, "remaining": report.remaining });
    let event = AuditEvent {
        actor,
        action: "storage.cleanup_triggered",
        target: None,
        details,
    };
    audit::record(pool, event).await
}

async fn count_remaining_cleanup(pool: &PgPool) -> Result<i64, AdminError> {
    sqlx::query_scalar(
        "SELECT count(*)::bigint FROM attachment_cleanup c
         WHERE NOT c.avatar_pending
           AND NOT EXISTS (SELECT 1 FROM attachment_uploads u WHERE u.storage_key = c.storage_key)",
    )
    .fetch_one(pool)
    .await
    .map_err(AdminError::internal("count remaining cleanup rows"))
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
