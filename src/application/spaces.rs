mod error;
mod model;
mod store;

use crate::{Space, SpaceMember, SpaceRole};
pub(crate) use error::SpaceFailure;
pub(crate) use model::{
    BatchAddOutcome, BatchAddition, Deletion, MemberCandidate, MemberView, SpaceAccess, SpaceView,
    StarterProject,
};
use std::time::SystemTime;
pub(crate) use store::{SharedSpaces, SpaceStore};
use uuid::Uuid;

pub(crate) async fn create(
    store: &dyn SpaceStore,
    actor: Uuid,
    name: String,
    avatar: Option<super::avatars::NewAvatar>,
) -> Result<SpaceView, SpaceFailure> {
    let now = SystemTime::now();
    let space = Space::new(name, now)?;
    let owner = SpaceMember::new(space.id(), actor, SpaceRole::Owner, now);
    let url = match avatar {
        Some(photo) => Some(
            photo
                .stage(super::avatars::AvatarOwner::Space(space.id()))
                .await
                .map_err(SpaceFailure::storage("stage new space avatar"))?,
        ),
        None => None,
    };
    store.insert(&space, &owner, url.as_deref()).await
}

pub(crate) async fn rename(
    store: &dyn SpaceStore,
    access: SpaceAccess,
    name: &str,
) -> Result<(), SpaceFailure> {
    Space::validate_name(name)?;
    store.rename(access, name).await
}
