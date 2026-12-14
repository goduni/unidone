use super::error::BoardError;
use uuid::Uuid;

/// A user-named stage of work on one board.
#[derive(Clone)]
pub struct BoardColumn {
    id: Uuid,
    board_id: Uuid,
    name: String,
    completion: Completion,
}

/// Whether work is open or complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    /// The work is open.
    Open,
    /// The work is complete.
    Complete,
}

impl BoardColumn {
    pub(super) fn validate_name(name: &str) -> Result<(), BoardError> {
        if name.trim().is_empty() {
            Err(BoardError::BlankColumnName)
        } else {
            Ok(())
        }
    }

    pub(crate) fn edit(
        &mut self,
        name: String,
        completion: Completion,
    ) -> Result<bool, BoardError> {
        Self::validate_name(&name)?;
        let changed = self.name != name || self.completion != completion;
        self.name = name;
        self.completion = completion;
        Ok(changed)
    }

    pub(super) const fn set_completion(&mut self, completion: Completion) {
        self.completion = completion;
    }

    pub(crate) const fn from_parts(
        id: Uuid,
        board_id: Uuid,
        name: String,
        completion: Completion,
    ) -> Self {
        Self {
            id,
            board_id,
            name,
            completion,
        }
    }
    /// The column's primary key.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// The board on which this column appears.
    #[must_use]
    pub const fn board_id(&self) -> Uuid {
        self.board_id
    }

    /// The status shown for tasks in the column.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether tasks in this column count as completed.
    #[must_use]
    pub const fn completion(&self) -> Completion {
        self.completion
    }
}

impl From<bool> for Completion {
    fn from(done: bool) -> Self {
        if done { Self::Complete } else { Self::Open }
    }
}
