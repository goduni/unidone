use crate::SpaceRole;
use std::time::SystemTime;
use uuid::Uuid;

/// Permissions granted to a member of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectRole {
    /// May read the project and its tasks.
    Observer,
    /// May also work on tasks and comment.
    Member,
    /// May also manage project settings, boards, columns and memberships.
    Administrator,
}

/// A user's membership of one project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectMember {
    id: Uuid,
    project_id: Uuid,
    user_id: Uuid,
    role: ProjectRole,
    joined_at: SystemTime,
}

impl ProjectMember {
    /// UUID v4 identifying the membership.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// The project to which access was granted.
    #[must_use]
    pub const fn project_id(&self) -> Uuid {
        self.project_id
    }

    /// The account granted access.
    #[must_use]
    pub const fn user_id(&self) -> Uuid {
        self.user_id
    }

    /// The granted role, subject to the user's current space permissions.
    #[must_use]
    pub const fn role(&self) -> ProjectRole {
        self.role
    }

    /// When access was granted.
    #[must_use]
    pub const fn joined_at(&self) -> SystemTime {
        self.joined_at
    }

    /// Changes the role on this membership.
    pub const fn set_role(&mut self, role: ProjectRole) {
        self.role = role;
    }

    /// Records a user's role in a project.
    #[must_use]
    pub fn new(project_id: Uuid, user_id: Uuid, role: ProjectRole, joined_at: SystemTime) -> Self {
        Self {
            id: Uuid::new_v4(),
            project_id,
            user_id,
            role,
            joined_at,
        }
    }
}

impl ProjectRole {
    pub(crate) const fn effective(self, space_role: SpaceRole) -> Self {
        match space_role {
            SpaceRole::Observer => Self::Observer,
            SpaceRole::Member | SpaceRole::Administrator | SpaceRole::Owner => self,
        }
    }

    pub(crate) const fn manages_project(self) -> bool {
        matches!(self, Self::Administrator)
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Observer => "observer",
            Self::Member => "member",
            Self::Administrator => "administrator",
        }
    }

    pub(crate) fn parse(role: &str) -> Option<Self> {
        [Self::Observer, Self::Member, Self::Administrator]
            .into_iter()
            .find(|candidate| candidate.as_str() == role)
    }
}
