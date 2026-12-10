use super::error::{ArchivedProject, BlankProjectName, CreateProjectError, EditProjectError};
use crate::domain::board::Board;
use std::time::SystemTime;
use uuid::Uuid;
/// Details supplied when creating a project.
pub struct NewProject {
    /// Stable key used in task references within the space.
    pub key: String,
    /// Project display name.
    pub name: String,
    /// Optional link to the project's avatar.
    pub avatar_url: Option<String>,
    /// Optional project description.
    pub description: Option<String>,
}

/// A private project belonging to one space.
pub struct Project {
    last_task_number: u64,
    id: Uuid,
    space_id: Uuid,
    key: String,
    name: String,
    avatar_url: Option<String>,
    description: Option<String>,
    archived_at: Option<SystemTime>,
    created_at: SystemTime,
    updated_at: SystemTime,
}

impl Project {
    #[expect(
        clippy::too_many_arguments,
        reason = "rehydration requires the persisted identity, settings, counter and timestamps"
    )]
    pub(crate) fn from_parts(
        id: Uuid,
        space_id: Uuid,
        details: NewProject,
        last_task_number: u64,
        archived_at: Option<SystemTime>,
        created_at: SystemTime,
        updated_at: SystemTime,
    ) -> Self {
        Self {
            last_task_number,
            id,
            space_id,
            key: details.key,
            name: details.name,
            avatar_url: details.avatar_url,
            description: details.description,
            archived_at,
            created_at,
            updated_at,
        }
    }

    /// Creates a project with its initial empty board.
    ///
    /// # Errors
    /// Requires a nonblank name and a key of 1–32 ASCII letters or digits starting with a letter.
    #[expect(
        clippy::type_complexity,
        reason = "Project creation returns the two records created together."
    )]
    pub fn create(
        space_id: Uuid,
        mut details: NewProject,
        at: SystemTime,
    ) -> Result<(Self, Board), CreateProjectError> {
        validate_name(&details.name).map_err(CreateProjectError::Name)?;
        details.key = validated_key(&details.key)?.to_ascii_uppercase();
        let id = Uuid::new_v4();
        let board = Board::initial(id, at);
        Ok((
            Self::from_parts(id, space_id, details, 0, None, at, at),
            board,
        ))
    }

    pub(in crate::domain) fn issue_task_number(&mut self) -> Option<u64> {
        self.last_task_number = self.last_task_number.checked_add(1)?;
        Some(self.last_task_number)
    }

    /// The project's primary key.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// The ID of the containing space.
    #[must_use]
    pub const fn space_id(&self) -> Uuid {
        self.space_id
    }

    /// Stable uppercase project key, scoped to the containing space.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Optional project description.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// When the project was archived, or `None` while active.
    #[must_use]
    pub const fn archived_at(&self) -> Option<SystemTime> {
        self.archived_at
    }

    /// The project's display name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The project's optional avatar URL.
    #[must_use]
    pub fn avatar_url(&self) -> Option<&str> {
        self.avatar_url.as_deref()
    }

    /// When the project was created.
    #[must_use]
    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    /// When the project details last changed.
    #[must_use]
    pub const fn updated_at(&self) -> SystemTime {
        self.updated_at
    }

    pub(crate) const fn require_active(&self) -> Result<(), ArchivedProject> {
        if self.archived_at.is_some() {
            Err(ArchivedProject)
        } else {
            Ok(())
        }
    }

    /// Sets or clears the project description.
    ///
    /// # Errors
    /// Returns an error if the project is archived.
    pub fn set_description(
        &mut self,
        description: Option<String>,
        at: SystemTime,
    ) -> Result<(), ArchivedProject> {
        self.require_active()?;
        if self.description != description {
            self.description = description;
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }

    /// Archives an active project. Repeated calls preserve the original archive time.
    pub fn archive(&mut self, at: SystemTime) {
        if self.archived_at.is_none() && at >= self.created_at {
            self.archived_at = Some(at);
            self.updated_at = self.updated_at.max(at);
        }
    }

    /// Restores an archived project when the observation is at or after its archive time.
    pub fn restore(&mut self, at: SystemTime) {
        if self.archived_at.is_some_and(|archived| at >= archived) {
            self.archived_at = None;
            self.updated_at = self.updated_at.max(at);
        }
    }

    /// Replaces the name and optional avatar together.
    ///
    /// # Errors
    /// Returns an error if the project is archived or the name is blank.
    pub fn update_details(
        &mut self,
        name: String,
        avatar_url: Option<String>,
        at: SystemTime,
    ) -> Result<(), EditProjectError> {
        self.require_active()?;
        validate_name(&name)?;
        if self.name != name || self.avatar_url != avatar_url {
            self.name = name;
            self.avatar_url = avatar_url;
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }
}

pub(crate) fn validated_key(supplied: &str) -> Result<&str, CreateProjectError> {
    let key = supplied.trim();
    let mut bytes = key.bytes();
    let Some(first) = bytes.next() else {
        return Err(CreateProjectError::BlankKey);
    };
    if key.len() > 32
        || !first.is_ascii_alphabetic()
        || !bytes.all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(CreateProjectError::InvalidKey);
    }
    Ok(key)
}

fn validate_name(name: &str) -> Result<(), BlankProjectName> {
    if name.trim().is_empty() {
        Err(BlankProjectName)
    } else {
        Ok(())
    }
}
