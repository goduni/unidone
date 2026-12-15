use super::super::{
    input::projects::{Command, List, Manage},
    output::{ProjectCard, ProjectKey, ProjectList},
    permissions::{Denial, Permissions},
};
use super::{Tracker, extended_protection};
use crate::presentation::problem::Problem;
use crate::{
    NewProject,
    application::projects::{self, ProjectChange, ProjectFailure, VisibleProject},
    application::spaces::SpaceAccess,
};
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
#[tool_router(router=projects_router,vis="pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(
        name = "list_projects",
        meta = extended_protection(),
        description = "List visible projects and operation permissions. Supply project_key to get one project. On archived projects update.only_changes gives the permitted change.",
        annotations(read_only_hint = true)
    )]
    async fn projects_with_permissions(
        &self,
        Parameters(input): Parameters<List>,
    ) -> Result<Json<ProjectList>, Problem> {
        let scope = self.scope(input.space_id);
        let space = self.stores.spaces.get(scope).await?;
        let role = space.effective_role()?;
        let rows = self
            .visible_projects(scope, input.project_key.as_deref())
            .await?;
        let projects = rows
            .into_iter()
            .map(ProjectCard::from_visible)
            .collect::<Result<_, _>>()?;
        Ok(Json(ProjectList {
            permissions: Permissions::creation(Denial::space_admin(role)),
            projects,
        }))
    }

    async fn visible_projects(
        &self,
        scope: SpaceAccess,
        filter: Option<&str>,
    ) -> Result<Vec<VisibleProject>, ProjectFailure> {
        let store = &self.stores.projects;
        if let Some(key) = filter {
            let access = store.by_key(scope, key).await?;
            return Ok(vec![store.get(access).await?]);
        }
        store.list(scope).await
    }
    #[tool(
        meta = extended_protection(),
        description = "Create, update or delete a project. Optionally supply initial columns for the first board when creating. Updates preserve omitted settings. Use changes.archived to archive or restore. Deleting contents requires delete_contents=true.",
        annotations(destructive_hint = true)
    )]
    async fn manage_project(
        &self,
        Parameters(input): Parameters<Manage>,
    ) -> Result<Json<ProjectKey>, Problem> {
        let scope = self.scope(input.space_id);
        let key = input.project_key;
        match input.command {
            Command::Create {
                name,
                avatar_url,
                description,
                columns,
            } => {
                let details = NewProject {
                    key,
                    name,
                    avatar_url,
                    description,
                };
                let creation = projects::ProjectCreation {
                    details,
                    columns,
                    avatar: None,
                };
                let created =
                    projects::create(self.stores.projects.as_ref(), scope, creation).await?;
                return Ok(Json(ProjectKey {
                    project_key: created.project.key().into(),
                }));
            }
            Command::Update { changes } => {
                let access = self.project(scope.space, &key).await?;
                self.stores
                    .projects
                    .update(access, ProjectChange::Patch(changes.patch()?))
                    .await?;
            }
            Command::Delete { delete_contents } => {
                let access = self.project(scope.space, &key).await?;
                self.stores
                    .projects
                    .delete(access, delete_contents.into())
                    .await?;
            }
        }
        Ok(Json(ProjectKey {
            project_key: key.trim().to_ascii_uppercase(),
        }))
    }
}
