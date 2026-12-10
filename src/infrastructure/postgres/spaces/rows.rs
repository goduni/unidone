use super::super::models::{space::SpaceRow, space_member::SpaceMemberRow};
use crate::application::spaces::{MemberCandidate, MemberView, SpaceView};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(FromRow)]
pub(super) struct VisibleSpace {
    #[sqlx(flatten)]
    space: SpaceRow,
    role: String,
}

impl VisibleSpace {
    pub(super) fn into_view(self) -> SpaceView {
        SpaceView {
            id: self.space.id,
            name: self.space.name,
            avatar_url: self.space.avatar_url,
            role: self.role,
            created_at: self.space.created_at,
            updated_at: self.space.updated_at,
        }
    }
}

#[derive(FromRow)]
pub(super) struct VisibleMember {
    #[sqlx(flatten)]
    membership: SpaceMemberRow,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_active: bool,
    is_bot: bool,
}

impl VisibleMember {
    pub(super) fn into_view(self) -> MemberView {
        MemberView {
            id: self.membership.id,
            space_id: self.membership.space_id,
            user_id: self.membership.user_id,
            name: self.name,
            login: self.login,
            avatar_url: self.avatar_url,
            is_active: self.is_active,
            is_bot: self.is_bot,
            role: self.membership.role,
            joined_at: self.membership.joined_at,
        }
    }
}

#[derive(FromRow)]
pub(super) struct CandidateRow {
    id: Uuid,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_bot: bool,
}

impl CandidateRow {
    pub(super) fn into_candidate(self) -> MemberCandidate {
        MemberCandidate {
            id: self.id,
            name: self.name,
            login: self.login,
            avatar_url: self.avatar_url,
            is_bot: self.is_bot,
        }
    }
}
