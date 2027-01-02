use super::{
    ActivityPage, ActivityPageRequest, BulkEditOutcome, BulkEditTasks, CreateTask, DeadlineScope,
    DeadlineTaskList, EditTask, HitSearch, MyTaskList, MyTasksFilter, OwnedTaskKey, TaskDetail,
    TaskKey, TaskReferenceHit, TaskSearch, TaskView,
};
use crate::application::{
    projects::{ProjectAccess, ProjectFailure},
    spaces::{Deletion, SpaceAccess},
};
use async_trait::async_trait;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) type SharedTasks = Arc<dyn TaskStore>;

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
    async fn detail(&self, access: ProjectAccess, id: Uuid) -> Result<TaskDetail, ProjectFailure>;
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
    async fn by_references(
        &self,
        access: SpaceAccess,
        keys: &[OwnedTaskKey],
    ) -> Result<Vec<TaskReferenceHit>, ProjectFailure>;
    async fn deadlines(
        &self,
        actor: Uuid,
        scope: DeadlineScope,
    ) -> Result<DeadlineTaskList, ProjectFailure>;
    async fn my_tasks(
        &self,
        actor: Uuid,
        filter: MyTasksFilter,
    ) -> Result<MyTaskList, ProjectFailure>;
}
