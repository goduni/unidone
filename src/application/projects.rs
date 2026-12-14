mod boards;
pub(crate) use boards::{
    BoardChange, BoardLayoutView, BoardStore, ColumnBatchOutcome, ColumnSpec, ColumnTemplateView,
    CreateColumnTemplate, EditColumn, SharedBoards, SpaceColumnTemplates, append_unique_columns,
    validate_column_specs, validate_template_name,
};
mod error;
mod model;
pub(crate) use model::{
    CreateLabel, EditLabel, MemberChange, MemberView, ProjectAccess, ProjectChange, ProjectPatch,
    VisibleProject,
};
mod store;

use super::spaces::SpaceAccess;
use crate::{NewProject, Project, ProjectMember, ProjectRole};
pub(crate) use error::ProjectFailure;
use std::time::SystemTime;
pub(crate) use store::{ProjectStore, SharedProjects};

pub(crate) struct ProjectCreation {
    pub details: NewProject,
    pub columns: Vec<ColumnSpec>,
    pub avatar: Option<super::avatars::NewAvatar>,
}

pub(crate) async fn create(
    store: &dyn ProjectStore,
    access: SpaceAccess,
    creation: ProjectCreation,
) -> Result<VisibleProject, ProjectFailure> {
    let at = SystemTime::now();
    let (mut project, mut board) = Project::create(access.space, creation.details, at)?;
    if !creation.columns.is_empty() {
        let _ = append_unique_columns(&mut board, creation.columns, at)?;
    }
    if let Some(photo) = creation.avatar {
        let url = photo
            .stage(super::avatars::AvatarOwner::Project(project.id()))
            .await
            .map_err(ProjectFailure::storage("stage new project avatar"))?;
        project.update_details(project.name().into(), Some(url), at)?;
    }
    let creator = ProjectMember::new(project.id(), access.actor, ProjectRole::Administrator, at);
    store.insert(&project, &board, &creator).await
}
