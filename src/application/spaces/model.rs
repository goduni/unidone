use super::error::SpaceFailure;
use crate::{ProjectRole, SpaceRole};
use std::io;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(crate) struct SpaceAccess {
    pub actor: Uuid,
    pub space: Uuid,
}

pub(crate) struct SpaceView {
    pub id: Uuid,
    pub name: String,
    pub avatar_url: Option<String>,
    pub role: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl SpaceView {
    pub(crate) fn effective_role(&self) -> Result<SpaceRole, SpaceFailure> {
        SpaceRole::parse(&self.role).ok_or_else(|| {
            SpaceFailure::storage("read the space role")(io::Error::other("unknown stored role"))
        })
    }
}

pub(crate) struct MemberView {
    pub id: Uuid,
    pub space_id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub is_active: bool,
    pub is_bot: bool,
    pub role: String,
    pub joined_at: OffsetDateTime,
}

pub(crate) struct MemberCandidate {
    pub id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub is_bot: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct StarterProject {
    pub project_id: Uuid,
    pub role: ProjectRole,
}

pub(crate) struct BatchAddition<'req> {
    pub logins: &'req [String],
    pub role: SpaceRole,
    pub projects: &'req [StarterProject],
}

pub(crate) struct BatchAddOutcome {
    pub added: Vec<Uuid>,
    pub skipped: Vec<String>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub(crate) enum Deletion {
    Empty,
    WithContents,
}

impl From<bool> for Deletion {
    fn from(delete_contents: bool) -> Self {
        if delete_contents {
            Self::WithContents
        } else {
            Self::Empty
        }
    }
}
