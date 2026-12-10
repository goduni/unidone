use super::super::{
    input::{LabelCommand, ManageLabel, ProjectLookup},
    output::{LabelsOutput, ManagedLabel},
};
use super::{Tracker, extended_protection, protection};
use crate::{
    ProjectLabel,
    application::projects::{CreateLabel, EditLabel, ProjectAccess, ProjectStore},
    presentation::problem::Problem,
};
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
use std::sync::Arc;
use uuid::Uuid;

#[tool_router(router = labels_router, vis = "pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(
        meta = protection(),
        description = "List all reusable labels defined in a project.",
        annotations(read_only_hint = true)
    )]
    async fn list_project_labels(
        &self,
        Parameters(input): Parameters<ProjectLookup>,
    ) -> Result<Json<LabelsOutput>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let labels = self.stores.projects.labels(access).await?;
        Ok(Json(LabelsOutput { labels }))
    }

    #[tool(
        meta = extended_protection(),
        description = "Create, update, or delete a project label.",
        annotations(destructive_hint = true)
    )]
    async fn manage_project_label(
        &self,
        Parameters(input): Parameters<ManageLabel>,
    ) -> Result<Json<ManagedLabel>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let outcome = apply_label_command(&self.stores.projects, access, input.command).await?;
        Ok(Json(outcome))
    }
}

async fn apply_label_command(
    store: &Arc<dyn ProjectStore>,
    access: ProjectAccess,
    command: LabelCommand,
) -> Result<ManagedLabel, Problem> {
    let label = match command {
        LabelCommand::Create { name, color } => Some(
            store
                .create_label(access, CreateLabel { name, color })
                .await?,
        ),
        LabelCommand::Update {
            label_id,
            name,
            color,
        } => Some(update_label(store, access, label_id, EditLabel { name, color }).await?),
        LabelCommand::Delete { label_id } => {
            store.delete_label(access, label_id).await?;
            None
        }
    };
    Ok(managed(label))
}

async fn update_label(
    store: &Arc<dyn ProjectStore>,
    access: ProjectAccess,
    label_id: Uuid,
    edit: EditLabel,
) -> Result<ProjectLabel, Problem> {
    Ok(store.update_label(access, label_id, edit).await?)
}

const fn managed(label: Option<ProjectLabel>) -> ManagedLabel {
    let deleted = label.is_none();
    ManagedLabel { label, deleted }
}
