use super::{
    error::SpaceFailure,
    model::{
        BatchAddOutcome, BatchAddition, Deletion, MemberCandidate, MemberView, SpaceAccess,
        SpaceView,
    },
};
use crate::{Space, SpaceMember, SpaceRole};
use async_trait::async_trait;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) type SharedSpaces = Arc<dyn SpaceStore>;
pub(crate) type CandidateList = Result<Vec<MemberCandidate>, SpaceFailure>;

#[async_trait]
pub(crate) trait SpaceStore: Send + Sync {
    async fn insert(
        &self,
        space: &Space,
        owner: &SpaceMember,
        avatar_url: Option<&str>,
    ) -> Result<SpaceView, SpaceFailure>;
    async fn list(&self, actor: Uuid) -> Result<Vec<SpaceView>, SpaceFailure>;
    async fn get(&self, access: SpaceAccess) -> Result<SpaceView, SpaceFailure>;
    async fn rename(&self, access: SpaceAccess, name: &str) -> Result<(), SpaceFailure>;
    async fn delete(&self, access: SpaceAccess, deletion: Deletion) -> Result<(), SpaceFailure>;
    async fn members(&self, access: SpaceAccess) -> Result<Vec<MemberView>, SpaceFailure>;
    async fn member_candidates(
        &self,
        access: SpaceAccess,
        query: Option<&str>,
        limit: u8,
    ) -> CandidateList;
    async fn add(
        &self,
        access: SpaceAccess,
        login: &str,
        role: SpaceRole,
    ) -> Result<(), SpaceFailure>;
    async fn add_batch(
        &self,
        access: SpaceAccess,
        batch: BatchAddition<'_>,
    ) -> Result<BatchAddOutcome, SpaceFailure>;
    async fn change_role(
        &self,
        access: SpaceAccess,
        user: Uuid,
        role: SpaceRole,
    ) -> Result<(), SpaceFailure>;
    async fn remove(&self, access: SpaceAccess, user: Uuid) -> Result<(), SpaceFailure>;
}
