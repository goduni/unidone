use super::super::{
    input::bots::BotCommand,
    output::{ManagedServiceAccount, ServiceAccounts},
};
use super::{Tracker, extended_protection};
use crate::{
    application::auth::{Auth, CreateServiceAccount, IssueBotToken},
    presentation::problem::Problem,
};
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
use uuid::Uuid;

#[tool_router(router = bots_router, vis = "pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(
        meta = extended_protection(),
        description = "List service accounts (bots) you manage, or all service accounts on the server if you are a server administrator. Requires space owner/administrator or server administrator role.",
        annotations(read_only_hint = true)
    )]
    async fn list_service_accounts(&self) -> Result<Json<ServiceAccounts>, Problem> {
        let accounts = self.auth.list_bots(self.actor).await?;
        Ok(Json(ServiceAccounts::new(accounts)))
    }

    #[tool(
        meta = extended_protection(),
        description = "Create, rename, issue_token (add or rotate) or revoke a service account (bot). Create and issue_token return the bearer token once; add the bot to spaces or projects with manage_members.",
        annotations(destructive_hint = true)
    )]
    async fn manage_service_account(
        &self,
        Parameters(input): Parameters<BotCommand>,
    ) -> Result<Json<ManagedServiceAccount>, Problem> {
        apply_bot_command(&self.auth, self.actor, input)
            .await
            .map(Json)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Dispatches all manage_service_account operations in one exhaustive match"
)]
async fn apply_bot_command(
    auth: &Auth,
    actor: Uuid,
    command: BotCommand,
) -> Result<ManagedServiceAccount, Problem> {
    use BotCommand as Cmd;
    use ManagedServiceAccount as Out;
    Ok(match command {
        Cmd::Create {
            name,
            login,
            token_name,
        } => {
            let draft = CreateServiceAccount {
                name,
                login,
                token_name,
            };
            Out::created(auth.create_bot(actor, draft).await?)
        }
        Cmd::Rename { bot_id, name } => Out::account(auth.rename_bot(actor, bot_id, &name).await?),
        Cmd::IssueToken { bot_id, name, mode } => {
            let request = IssueBotToken {
                bot: bot_id,
                name: &name,
                mode,
            };
            Out::token(auth.issue_bot_token(actor, request).await?)
        }
        Cmd::Revoke { bot_id } => {
            auth.revoke_bot(actor, bot_id).await?;
            Out::revoked(bot_id)
        }
    })
}
