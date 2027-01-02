use super::{
    ActivityPage, ActivityPageRequest, BulkEditOutcome, BulkEditTasks, CreateTask, DeadlineScope,
    DeadlineTaskList, EditTask, HitSearch, TaskDependencies, TaskKey, TaskReferenceHit, TaskSearch,
    TaskView,
};
use crate::application::{
    projects::{ProjectAccess, ProjectFailure},
    spaces::{Deletion, SpaceAccess},
};
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) type SharedTasks = Arc<dyn TaskStore>;
pub(crate) type ProjectDependencyMap = BTreeMap<Uuid, TaskDependencies>;

#[async_trait]
pub(crate) trait TaskStore: Send + Sync {
    async fn create(
        &self,
        access: ProjectAccess,
        input: CreateTask,
    ) -> Result<TaskView, ProjectFailure>;
    async fn board_tasks(
        &self,
        access: ProjectAccess,
        board: Uuid,
        query: &str,
    ) -> Result<Vec<super::BoardTask>, ProjectFailure>;
    async fn search_hits(
        &self,
        access: SpaceAccess,
        search: HitSearch,
    ) -> Result<Vec<super::SearchHit>, ProjectFailure>;
    async fn occupied_columns(
        &self,
        access: ProjectAccess,
        board: Uuid,
    ) -> Result<Vec<Uuid>, ProjectFailure>;
    async fn list(&self, access: ProjectAccess) -> Result<Vec<TaskView>, ProjectFailure>;
    async fn by_number(
        &self,
        access: ProjectAccess,
        number: u64,
    ) -> Result<TaskView, ProjectFailure>;
    async fn search(
        &self,
        access: ProjectAccess,
        filter: TaskSearch,
    ) -> Result<Vec<TaskView>, ProjectFailure>;
    async fn get(&self, access: ProjectAccess, id: Uuid) -> Result<TaskView, ProjectFailure>;
    async fn edit(
        &self,
        access: ProjectAccess,
        id: Uuid,
        input: EditTask,
    ) -> Result<TaskView, ProjectFailure>;
    async fn bulk_edit(
        &self,
        access: ProjectAccess,
        input: BulkEditTasks,
    ) -> Result<BulkEditOutcome, ProjectFailure>;
    async fn delete(
        &self,
        access: ProjectAccess,
        id: Uuid,
        deletion: Deletion,
    ) -> Result<(), ProjectFailure>;
    async fn activity(
        &self,
        access: ProjectAccess,
        id: Uuid,
        page: ActivityPageRequest,
    ) -> Result<ActivityPage, ProjectFailure>;
    async fn by_reference(
        &self,
        access: SpaceAccess,
        key: &TaskKey<'_>,
    ) -> Result<TaskReferenceHit, ProjectFailure>;
    async fn deadlines(
        &self,
        actor: Uuid,
        scope: DeadlineScope,
    ) -> Result<DeadlineTaskList, ProjectFailure>;
    async fn dependencies(
        &self,
        access: ProjectAccess,
        id: Uuid,
    ) -> Result<TaskDependencies, ProjectFailure>;
    async fn project_dependencies(
        &self,
        access: ProjectAccess,
    ) -> Result<ProjectDependencyMap, ProjectFailure>;
    async fn add_dependency(
        &self,
        access: ProjectAccess,
        blocker_id: Uuid,
        dependent_id: Uuid,
    ) -> Result<TaskDependencies, ProjectFailure>;
    async fn remove_dependency(
        &self,
        access: ProjectAccess,
        blocker_id: Uuid,
        dependent_id: Uuid,
    ) -> Result<(), ProjectFailure>;
}
