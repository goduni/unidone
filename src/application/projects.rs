mod boards;
pub(crate) use boards::{BoardChange, BoardStore, EditColumn, SharedBoards};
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

pub(crate) async fn create(
    store: &dyn ProjectStore,
    access: SpaceAccess,
    details: NewProject,
    avatar: Option<super::avatars::NewAvatar>,
) -> Result<VisibleProject, ProjectFailure> {
    let at = SystemTime::now();
    let (mut project, board) = Project::create(access.space, details, at)?;
    if let Some(photo) = avatar {
        let url = photo
            .stage(super::avatars::AvatarOwner::Project(project.id()))
            .await
            .map_err(ProjectFailure::storage("stage new project avatar"))?;
        project.update_details(project.name().into(), Some(url), at)?;
    }
    let creator = ProjectMember::new(project.id(), access.actor, ProjectRole::Administrator, at);
    store.insert(&project, &board, &creator).await
}
