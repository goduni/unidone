use super::super::{
    input::spaces::SpaceCommand,
    output::{SpaceContext, SpaceId, SpaceList},
    permissions::Permissions,
};
use super::{Tracker, extended_protection};
use crate::application::spaces;
use crate::presentation::problem::Problem;
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
#[tool_router(router=spaces_router,vis="pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(
        name = "list_spaces",
        meta = extended_protection(),
        description = "List your spaces and permissions for manage_space. Create applies to the collection.",
        annotations(read_only_hint = true)
    )]
    async fn spaces_with_permissions(&self) -> Result<Json<SpaceList>, Problem> {
        let rows = self.stores.spaces.list(self.actor).await?;
        let spaces = rows
            .into_iter()
            .map(SpaceContext::from_view)
            .collect::<Result<_, _>>()?;
        Ok(Json(SpaceList {
            permissions: Permissions::creation(None),
            spaces,
        }))
    }
    #[tool(
        meta = extended_protection(),
        description = "Create, update or delete a space. Deleting its projects requires delete_contents=true.",
        annotations(destructive_hint = true)
    )]
    async fn manage_space(
        &self,
        Parameters(input): Parameters<SpaceCommand>,
    ) -> Result<Json<SpaceId>, Problem> {
        let store = self.stores.spaces.as_ref();
        let space_id = match input {
            SpaceCommand::Create { name } => {
                spaces::create(store, self.actor, name, None).await?.id
            }
            SpaceCommand::Update { space_id, changes } => {
                spaces::rename(store, self.scope(space_id), &changes.name).await?;
                space_id
            }
            SpaceCommand::Delete {
                space_id,
                delete_contents,
            } => {
                store
                    .delete(self.scope(space_id), delete_contents.into())
                    .await?;
                space_id
            }
        };
        Ok(Json(SpaceId { space_id }))
    }
}
