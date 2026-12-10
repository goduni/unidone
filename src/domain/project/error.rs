use core::{error::Error, fmt};

/// A project name was empty or contained only whitespace.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct BlankProjectName;

impl fmt::Display for BlankProjectName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("project name is required")
    }
}

impl Error for BlankProjectName {}

/// Why a project could not be created in its space.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CreateProjectError {
    /// The project name failed validation.
    Name(BlankProjectName),
    /// The key was empty or whitespace.
    BlankKey,
    /// The key does not match the project's ASCII identifier format.
    InvalidKey,
}

impl fmt::Display for CreateProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(error) => error.fmt(f),
            Self::BlankKey => f.write_str("project key is required"),
            Self::InvalidKey => f.write_str(
                "project key must contain 1 to 32 ASCII letters or digits and start with a letter",
            ),
        }
    }
}

impl Error for CreateProjectError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Name(error) => Some(error),
            Self::BlankKey | Self::InvalidKey => None,
        }
    }
}

/// The operation requires an active project.
#[derive(Debug, Clone, Copy, Eq, PartialEq, thiserror::Error)]
#[error("Project is archived. Restore it before making this change.")]
pub struct ArchivedProject;

/// Why a project settings change was rejected.
#[derive(Debug, Clone, Copy, Eq, PartialEq, thiserror::Error)]
pub enum EditProjectError {
    /// Archived projects are read-only.
    #[error(transparent)]
    Archived(#[from] ArchivedProject),
    /// The project name failed validation.
    #[error(transparent)]
    Name(#[from] BlankProjectName),
}
