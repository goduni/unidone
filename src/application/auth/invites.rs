use super::error::AuthError;
use crate::{ProjectRole, SpaceRole};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, env, io};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RegistrationMode {
    #[default]
    Open,
    Invite,
    Closed,
}

impl RegistrationMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Invite => "invite",
            Self::Closed => "closed",
        }
    }

    pub(crate) fn from_env() -> io::Result<Self> {
        let setting = match env::var("REGISTRATION_MODE") {
            Ok(setting) => setting,
            Err(env::VarError::NotPresent) => return Ok(Self::Open),
            Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidInput, error)),
        };
        Self::parse(&setting).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "REGISTRATION_MODE must be one of: open, invite, closed",
            )
        })
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" => Some(Self::Open),
            "invite" => Some(Self::Invite),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct RegistrationStatus {
    pub mode: RegistrationMode,
    pub bootstrap: bool,
    pub smtp_configured: bool,
}

#[derive(Clone, Serialize)]
pub(crate) struct InviteProject {
    pub project_id: Uuid,
    pub project_key: String,
    pub project_name: String,
    pub role: String,
}

#[derive(Serialize)]
pub(crate) struct RegistrationInvite {
    pub id: Uuid,
    pub label: String,
    pub max_uses: Option<i32>,
    pub uses_count: i32,
    #[serde(with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub space_id: Option<Uuid>,
    pub space_name: Option<String>,
    pub space_role: Option<String>,
    pub projects: Vec<InviteProject>,
}

#[derive(Serialize)]
pub(crate) struct IssuedInvite {
    #[serde(flatten)]
    pub invite: RegistrationInvite,
    pub code: String,
}

#[derive(Serialize)]
pub(crate) struct InvitePreviewSpace {
    pub id: Uuid,
    pub name: String,
    pub role: String,
    pub projects: Vec<InviteProject>,
}

#[derive(Serialize)]
pub(crate) struct InvitePreview {
    pub label: String,
    pub space: Option<InvitePreviewSpace>,
}

#[derive(Serialize)]
pub(crate) struct AcceptedInvite {
    pub space_id: Uuid,
    pub space_name: String,
    pub role: String,
    pub projects_added: usize,
    pub already_member: bool,
}

pub(crate) struct InviteProjectDraft {
    pub project_id: Uuid,
    pub role: String,
}

pub(crate) struct CreateInvite {
    pub label: String,
    pub max_uses: Option<i32>,
    pub expires_in_hours: Option<u32>,
    pub space_id: Option<Uuid>,
    pub space_role: Option<String>,
    pub projects: Vec<InviteProjectDraft>,
}

#[derive(Clone, Copy)]
pub(crate) struct ValidatedInviteProject {
    pub project_id: Uuid,
    pub role: ProjectRole,
}

pub(crate) struct ValidatedInviteScope {
    pub space_id: Uuid,
    pub space_role: SpaceRole,
    pub projects: Vec<ValidatedInviteProject>,
}

pub(crate) struct ValidatedInvite {
    pub label: String,
    pub max_uses: Option<i32>,
    pub expires_at: Option<OffsetDateTime>,
    pub scope: Option<ValidatedInviteScope>,
}

impl CreateInvite {
    pub(crate) fn validate(self) -> Result<ValidatedInvite, AuthError> {
        let label = validate_label(&self.label)?;
        validate_max_uses(self.max_uses)?;
        let expires_at = validate_expiry(self.expires_in_hours)?;
        let scope = validate_scope(self.space_id, self.space_role.as_deref(), &self.projects)?;
        Ok(ValidatedInvite {
            label,
            max_uses: self.max_uses,
            expires_at,
            scope,
        })
    }
}

type ScopeResult = Result<Option<ValidatedInviteScope>, AuthError>;
type ProjectsResult = Result<Vec<ValidatedInviteProject>, AuthError>;

fn validate_scope(
    space_id: Option<Uuid>,
    space_role: Option<&str>,
    projects: &[InviteProjectDraft],
) -> ScopeResult {
    let Some(space) = space_id else {
        if space_role.is_some() || !projects.is_empty() {
            return Err(AuthError::InvalidInviteInput(
                "space_id",
                "Select a space when assigning a space role or starter projects.",
            ));
        }
        return Ok(None);
    };
    let parsed_space_role = parse_invite_space_role(space_role)?;
    Ok(Some(ValidatedInviteScope {
        space_id: space,
        space_role: parsed_space_role,
        projects: validate_projects(projects)?,
    }))
}

fn parse_invite_space_role(raw: Option<&str>) -> Result<SpaceRole, AuthError> {
    raw.and_then(SpaceRole::parse)
        .ok_or(AuthError::InvalidInviteInput(
            "space_role",
            "Choose a space role: observer, member, administrator or owner.",
        ))
}

fn validate_projects(drafts: &[InviteProjectDraft]) -> ProjectsResult {
    if drafts.len() > 50 {
        return Err(AuthError::InvalidInviteInput(
            "projects",
            "Select at most 50 starter projects.",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut unique = Vec::with_capacity(drafts.len());
    for draft in drafts {
        if seen.insert(draft.project_id) {
            unique.push(parse_invite_project(draft)?);
        }
    }
    Ok(unique)
}

fn parse_invite_project(draft: &InviteProjectDraft) -> Result<ValidatedInviteProject, AuthError> {
    let role = ProjectRole::parse(&draft.role).ok_or(AuthError::InvalidInviteInput(
        "projects",
        "Choose a project role: observer, member or administrator.",
    ))?;
    Ok(ValidatedInviteProject {
        project_id: draft.project_id,
        role,
    })
}

fn validate_label(raw: &str) -> Result<String, AuthError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 || trimmed.chars().any(char::is_control) {
        return Err(AuthError::InvalidInviteInput(
            "label",
            "The invite label must contain 1 to 80 printable characters.",
        ));
    }
    Ok(trimmed.to_owned())
}

const fn validate_max_uses(limit: Option<i32>) -> Result<(), AuthError> {
    if let Some(count) = limit
        && count < 1
    {
        return Err(AuthError::InvalidInviteInput(
            "max_uses",
            "Set max_uses to at least 1 or leave it empty for unlimited uses.",
        ));
    }
    Ok(())
}

type ExpiryResult = Result<Option<OffsetDateTime>, AuthError>;

fn validate_expiry(hours: Option<u32>) -> ExpiryResult {
    match hours {
        Some(span) if (1..=8760).contains(&span) => {
            Ok(OffsetDateTime::now_utc().checked_add(Duration::hours(i64::from(span))))
        }
        Some(_) => Err(AuthError::InvalidInviteInput(
            "expires_in_hours",
            "Choose an expiration between 1 and 8760 hours.",
        )),
        None => Ok(None),
    }
}
