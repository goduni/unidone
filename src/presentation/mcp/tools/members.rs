use super::super::{
    input::members::{MemberAction, MemberList, Membership},
    output::{Member, Members},
};
use super::{Tracker, extended_protection};
use crate::presentation::problem::Problem;
use crate::{
    ProjectRole, SpaceRole,
    application::{projects::MemberChange, spaces::SpaceAccess},
};
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
#[tool_router(router=members_router,vis="pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(
        meta = extended_protection(),
        description = "List space or project participants. Set scope to space or project; query optionally matches name or login. Use user_id to assign a task.",
        annotations(read_only_hint = true)
    )]
    async fn list_members(
        &self,
        Parameters(input): Parameters<MemberList>,
    ) -> Result<Json<Members>, Problem> {
        let members = match input {
            MemberList::Space { space_id, query } => {
                let rows = self.stores.spaces.members(self.scope(space_id)).await?;
                let needle = query.unwrap_or_default().to_lowercase();
                rows.into_iter()
                    .filter(|row| {
                        row.name.to_lowercase().contains(&needle)
                            || row.login.to_lowercase().contains(&needle)
                    })
                    .map(Member::from)
                    .collect()
            }
            MemberList::Project {
                space_id,
                project_key,
                query,
            } => {
                let access = self.project(space_id, &project_key).await?;
                self.stores
                    .projects
                    .members(access, query.as_deref())
                    .await?
                    .into_iter()
                    .map(Member::from)
                    .collect()
            }
        };
        Ok(Json(Members { members }))
    }
    #[tool(
        meta = extended_protection(),
        description = "Add by login, set_role or remove by user_id. Choose scope=space or project explicitly.",
        annotations(destructive_hint = true)
    )]
    async fn manage_members(
        &self,
        Parameters(input): Parameters<Membership>,
    ) -> Result<(), Problem> {
        match input {
            Membership::Space { space_id, command } => {
                self.change_space_member(self.scope(space_id), command)
                    .await
            }
            Membership::Project {
                space_id,
                project_key,
                command,
            } => {
                let access = self.project(space_id, &project_key).await?;
                self.stores
                    .projects
                    .manage_member(access, project_change(command))
                    .await
                    .map_err(Problem::from)
            }
        }
    }
    async fn change_space_member(
        &self,
        access: SpaceAccess,
        command: MemberAction<SpaceRole>,
    ) -> Result<(), Problem> {
        let store = &self.stores.spaces;
        match command {
            MemberAction::Add { login, role } => store.add(access, &login, role).await,
            MemberAction::SetRole { user_id, role } => {
                store.change_role(access, user_id, role).await
            }
            MemberAction::Remove { user_id } => store.remove(access, user_id).await,
        }
        .map_err(Problem::from)
    }
}
fn project_change(action: MemberAction<ProjectRole>) -> MemberChange {
    match action {
        MemberAction::Add { login, role } => MemberChange::Add { login, role },
        MemberAction::SetRole { user_id, role } => MemberChange::Change {
            user: user_id,
            role,
        },
        MemberAction::Remove { user_id } => MemberChange::Remove { user: user_id },
    }
}
