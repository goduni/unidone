use super::role::SpaceRole;
use std::time::SystemTime;
use uuid::Uuid;

/// A user's membership of one particular space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceMember {
    id: Uuid,
    space_id: Uuid,
    user_id: Uuid,
    role: SpaceRole,
    joined_at: SystemTime,
}

impl SpaceMember {
    /// UUID v4 primary key of this membership.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// Space to which the role applies.
    #[must_use]
    pub const fn space_id(&self) -> Uuid {
        self.space_id
    }

    /// Account holding this role.
    #[must_use]
    pub const fn user_id(&self) -> Uuid {
        self.user_id
    }

    /// Current permissions within the space.
    #[must_use]
    pub const fn role(&self) -> SpaceRole {
        self.role
    }

    /// When the user joined the space.
    #[must_use]
    pub const fn joined_at(&self) -> SystemTime {
        self.joined_at
    }

    /// Changes the role on this membership.
    pub const fn set_role(&mut self, role: SpaceRole) {
        self.role = role;
    }

    /// Records a user's role in a space.
    #[must_use]
    pub fn new(space_id: Uuid, user_id: Uuid, role: SpaceRole, joined_at: SystemTime) -> Self {
        Self {
            id: Uuid::new_v4(),
            space_id,
            user_id,
            role,
            joined_at,
        }
    }
}
