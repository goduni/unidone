use core::{error::Error, fmt};
/// Why a board change was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardError {
    /// A board name must contain a non-whitespace character.
    BlankName,
    /// A column name must contain a non-whitespace character.
    BlankColumnName,
    /// This board has no column with the supplied ID.
    ColumnNotFound,
    /// The target position is outside this board.
    InvalidPosition,
}

impl fmt::Display for BoardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BlankName => "board name is required",
            Self::BlankColumnName => "column name is required",
            Self::ColumnNotFound => "column not found on this board",
            Self::InvalidPosition => {
                "Use a zero-based position within the board’s current column list."
            }
        })
    }
}

impl Error for BoardError {}
