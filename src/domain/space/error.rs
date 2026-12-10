use core::{error::Error, fmt};

/// A rejected space operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceError {
    /// A space needs a nonblank name.
    BlankName,
    /// The name contains a null character.
    NullCharacter,
}

impl fmt::Display for SpaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BlankName => "space name is required",
            Self::NullCharacter => "space name contains a null character",
        })
    }
}

impl Error for SpaceError {}
