//! Spaces, memberships and their authorization rules.
mod entity;
mod error;
mod member;
mod role;

pub use entity::Space;
pub use error::SpaceError;
pub use member::SpaceMember;
pub use role::SpaceRole;
