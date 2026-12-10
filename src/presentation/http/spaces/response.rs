use crate::application::spaces::{BatchAddOutcome, MemberCandidate, MemberView, SpaceView};
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Serialize)]
pub(super) struct SpaceResponse {
    id: Uuid,
    name: String,
    avatar_url: Option<String>,
    role: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl From<SpaceView> for SpaceResponse {
    fn from(space: SpaceView) -> Self {
        Self {
            id: space.id,
            name: space.name,
            avatar_url: space.avatar_url,
            role: space.role,
            created_at: space.created_at,
            updated_at: space.updated_at,
        }
    }
}

#[derive(Serialize)]
pub(super) struct MemberResponse {
    id: Uuid,
    space_id: Uuid,
    user_id: Uuid,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_active: bool,
    is_bot: bool,
    role: String,
    #[serde(with = "time::serde::rfc3339")]
    joined_at: OffsetDateTime,
}

impl From<MemberView> for MemberResponse {
    fn from(member: MemberView) -> Self {
        Self {
            id: member.id,
            space_id: member.space_id,
            user_id: member.user_id,
            name: member.name,
            login: member.login,
            avatar_url: member.avatar_url,
            is_active: member.is_active,
            is_bot: member.is_bot,
            role: member.role,
            joined_at: member.joined_at,
        }
    }
}

#[derive(Serialize)]
pub(super) struct CandidateResponse {
    id: Uuid,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_bot: bool,
}

impl From<MemberCandidate> for CandidateResponse {
    fn from(candidate: MemberCandidate) -> Self {
        Self {
            id: candidate.id,
            name: candidate.name,
            login: candidate.login,
            avatar_url: candidate.avatar_url,
            is_bot: candidate.is_bot,
        }
    }
}

#[derive(Serialize)]
pub(super) struct BatchAddResponse {
    added: Vec<Uuid>,
    skipped: Vec<String>,
}

impl From<BatchAddOutcome> for BatchAddResponse {
    fn from(outcome: BatchAddOutcome) -> Self {
        Self {
            added: outcome.added,
            skipped: outcome.skipped,
        }
    }
}
