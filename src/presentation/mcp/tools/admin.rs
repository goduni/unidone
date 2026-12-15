use super::super::{
    input::admin::{Status, UserCommand, Users},
    output::{AdminStatus, AdminUserOutcome},
};
use super::{Tracker, extended_protection};
use crate::{
    application::admin::{
        AdminSettingsStatus, AdminSettingsUpdate, AdminUsersPage, CleanupSweepReport,
        CreateAdminUser,
    },
    infrastructure::postgres::admin::PgAdmin,
    presentation::problem::Problem,
};
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
use uuid::Uuid;

#[tool_router(router = admin_router, vis = "pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(
        meta = extended_protection(),
        description = "Server admin only. Read instance overview (users, workspaces, DAU/WAU/MAU, health, S3 storage, runtime settings). Pass audit_limit (1-100) to include recent admin audit entries.",
        annotations(read_only_hint = true)
    )]
    async fn admin_get_status(
        &self,
        Parameters(input): Parameters<Status>,
    ) -> Result<Json<AdminStatus>, Problem> {
        let overview = self.admin.overview(self.actor).await?;
        let audit = match input.audit_limit() {
            Some(limit) => Some(self.admin.list_audit_log(self.actor, limit).await?.entries),
            None => None,
        };
        Ok(Json(AdminStatus::new(overview, audit)))
    }

    #[tool(
        meta = extended_protection(),
        description = "Server admin only. List server accounts with sessions, tokens, OAuth grants, spaces and S3 storage usage. Filter by query (name/login/email) and account filter.",
        annotations(read_only_hint = true)
    )]
    async fn admin_list_users(
        &self,
        Parameters(input): Parameters<Users>,
    ) -> Result<Json<AdminUsersPage>, Problem> {
        self.admin
            .list_users(self.actor, input.query(), input.filter())
            .await
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = extended_protection(),
        description = "Server admin only. Manage a user account: create, update (is_active/is_admin/quota), revoke_sessions, revoke_tokens or issue_password_reset.",
        annotations(destructive_hint = true)
    )]
    async fn admin_manage_user(
        &self,
        Parameters(input): Parameters<UserCommand>,
    ) -> Result<Json<AdminUserOutcome>, Problem> {
        apply_user_command(&self.admin, self.actor, input)
            .await
            .map(Json)
    }

    #[tool(
        meta = extended_protection(),
        description = "Server admin only. Update runtime instance settings (registration_mode, upload_limit_mib, default_user_quota_bytes, banner). Omitted fields stay unchanged; null clears or resets to env default.",
        annotations(destructive_hint = false)
    )]
    async fn admin_update_settings(
        &self,
        Parameters(input): Parameters<AdminSettingsUpdate>,
    ) -> Result<Json<AdminSettingsStatus>, Problem> {
        self.admin
            .update_settings(self.actor, input)
            .await
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = extended_protection(),
        description = "Server admin only. Run one batch of pending S3 storage cleanup deletions and return processed and remaining counts.",
        annotations(destructive_hint = false, idempotent_hint = true)
    )]
    async fn admin_cleanup_storage(&self) -> Result<Json<CleanupSweepReport>, Problem> {
        self.admin
            .trigger_storage_cleanup(self.actor)
            .await
            .map(Json)
            .map_err(Problem::from)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Dispatches all admin_manage_user operations in one exhaustive match"
)]
async fn apply_user_command(
    admin: &PgAdmin,
    actor: Uuid,
    command: UserCommand,
) -> Result<AdminUserOutcome, Problem> {
    use AdminUserOutcome as Out;
    use UserCommand as Cmd;
    Ok(match command {
        Cmd::Create {
            name,
            login,
            email,
            is_admin,
        } => {
            let draft = CreateAdminUser {
                name,
                login,
                email,
                is_admin,
            };
            Out::created_user(admin.create_user(actor, draft).await?)
        }
        Cmd::Update { user_id, changes } => {
            Out::user(admin.update_user(actor, user_id, changes).await?)
        }
        Cmd::RevokeSessions { user_id } => {
            Out::revoked_sessions(admin.revoke_sessions(actor, user_id).await?)
        }
        Cmd::RevokeTokens { user_id } => {
            Out::revoked_tokens(admin.revoke_tokens(actor, user_id).await?)
        }
        Cmd::IssuePasswordReset { user_id } => {
            Out::password_reset(admin.issue_password_reset(actor, user_id).await?)
        }
    })
}
