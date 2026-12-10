/// A user's permissions within a space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SpaceRole {
    /// Can view projects and tasks.
    Observer,
    /// Can also work on tasks and comment.
    Member,
    /// Can also manage projects, settings, members and observers.
    Administrator,
    /// Can also manage administrators and owners, and delete the space.
    Owner,
}

impl SpaceRole {
    pub(crate) const fn manages_settings(self) -> bool {
        matches!(self, Self::Owner | Self::Administrator)
    }

    pub(crate) const fn manages_role(self, role: Self) -> bool {
        match self {
            Self::Owner => true,
            Self::Administrator => matches!(role, Self::Member | Self::Observer),
            Self::Observer | Self::Member => false,
        }
    }

    pub(crate) fn can_assign_role(self, current: Option<Self>, proposed: Self) -> bool {
        self.manages_role(proposed) && current.is_none_or(|role| self.manages_role(role))
    }

    pub(crate) const fn can_delete_space(self) -> bool {
        matches!(self, Self::Owner)
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Administrator => "administrator",
            Self::Member => "member",
            Self::Observer => "observer",
        }
    }

    pub(crate) fn parse(role: &str) -> Option<Self> {
        [
            Self::Owner,
            Self::Administrator,
            Self::Member,
            Self::Observer,
        ]
        .into_iter()
        .find(|candidate| candidate.as_str() == role)
    }
}
