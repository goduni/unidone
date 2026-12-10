use super::error::SpaceError;
use std::time::SystemTime;
use uuid::Uuid;

/// A team space in which a team organizes projects.
pub struct Space {
    id: Uuid,
    name: String,
    created_at: SystemTime,
    updated_at: SystemTime,
}

impl Space {
    /// Creates a space.
    ///
    /// # Errors
    /// Requires a nonblank name without null characters.
    pub fn new(name: String, at: SystemTime) -> Result<Self, SpaceError> {
        Self::validate_name(&name)?;
        Ok(Self {
            id: Uuid::new_v4(),
            name,
            created_at: at,
            updated_at: at,
        })
    }

    pub(crate) fn validate_name(name: &str) -> Result<(), SpaceError> {
        if name.trim().is_empty() {
            return Err(SpaceError::BlankName);
        }
        if name.contains(char::from(0)) {
            return Err(SpaceError::NullCharacter);
        }
        Ok(())
    }

    /// The space's primary key.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// Display name of the space.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// When the space was created.
    #[must_use]
    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    /// Latest change to the space.
    #[must_use]
    pub const fn updated_at(&self) -> SystemTime {
        self.updated_at
    }
}
