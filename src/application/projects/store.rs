use super::{
    error::ProjectFailure,
    model::{
        CreateLabel, EditLabel, MemberChange, MemberView, ProjectAccess, ProjectChange,
        VisibleProject,
    },
};
use crate::{
    Board, Project, ProjectLabel, ProjectMember,
    application::spaces::{Deletion, SpaceAccess},
};
use async_trait::async_trait;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) type SharedProjects = Arc<dyn ProjectStore>;

#[async_trait]
pub(crate) trait ProjectStore: Send + Sync {
    async fn insert(
        &self,
        project: &Project,
        board: &Board,
        creator: &ProjectMember,
    ) -> Result<VisibleProject, ProjectFailure>;
    async fn list(&self, access: SpaceAccess) -> Result<Vec<VisibleProject>, ProjectFailure>;
    async fn by_key(&self, scope: SpaceAccess, key: &str) -> Result<ProjectAccess, ProjectFailure>;
    async fn get(&self, access: ProjectAccess) -> Result<VisibleProject, ProjectFailure>;
    async fn update(
        &self,
        access: ProjectAccess,
        change: ProjectChange,
    ) -> Result<(), ProjectFailure>;
    async fn delete(&self, access: ProjectAccess, deletion: Deletion)
    -> Result<(), ProjectFailure>;
    async fn members(
        &self,
        access: ProjectAccess,
        query: Option<&str>,
    ) -> Result<Vec<MemberView>, ProjectFailure>;
    async fn manage_member(
        &self,
        access: ProjectAccess,
        change: MemberChange,
    ) -> Result<(), ProjectFailure>;
    async fn labels(&self, access: ProjectAccess) -> Result<Vec<ProjectLabel>, ProjectFailure>;
    async fn create_label(
        &self,
        access: ProjectAccess,
        input: CreateLabel,
    ) -> Result<ProjectLabel, ProjectFailure>;
    async fn update_label(
        &self,
        access: ProjectAccess,
        label: Uuid,
        input: EditLabel,
    ) -> Result<ProjectLabel, ProjectFailure>;
    async fn delete_label(&self, access: ProjectAccess, label: Uuid) -> Result<(), ProjectFailure>;
}
