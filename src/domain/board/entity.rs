use super::{BoardColumn, BoardError, Completion};
use std::time::SystemTime;
use uuid::Uuid;

/// A named section of one project.
pub struct Board {
    id: Uuid,
    project_id: Uuid,
    name: String,
    created_at: SystemTime,
    updated_at: SystemTime,
    columns: Vec<BoardColumn>,
}

impl Board {
    pub(crate) fn move_column(
        &mut self,
        id: Uuid,
        position: usize,
        at: SystemTime,
    ) -> Result<(), BoardError> {
        let index = self.column_index(id)?;
        if position >= self.columns.len() {
            return Err(BoardError::InvalidPosition);
        }
        if index != position {
            let column = self.columns.remove(index);
            self.columns.insert(position, column);
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }

    pub(crate) fn remove_column(&mut self, id: Uuid, at: SystemTime) -> Result<(), BoardError> {
        let index = self.column_index(id)?;
        let _ = self.columns.remove(index);
        self.updated_at = self.updated_at.max(at);
        Ok(())
    }

    fn column_index(&self, id: Uuid) -> Result<usize, BoardError> {
        self.columns
            .iter()
            .position(|column| column.id() == id)
            .ok_or(BoardError::ColumnNotFound)
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "rehydration preserves stored identity, timestamps and ordered columns"
    )]
    pub(crate) const fn from_parts(
        id: Uuid,
        project_id: Uuid,
        name: String,
        created_at: SystemTime,
        updated_at: SystemTime,
        columns: Vec<BoardColumn>,
    ) -> Self {
        Self {
            id,
            project_id,
            name,
            created_at,
            updated_at,
            columns,
        }
    }
    /// Creates an empty board in the given project.
    ///
    /// # Errors
    /// Requires a nonblank name.
    pub fn new(project_id: Uuid, name: String, at: SystemTime) -> Result<Self, BoardError> {
        validate_name(&name)?;
        Ok(Self::empty(project_id, name, at))
    }

    pub(in crate::domain) fn initial(project_id: Uuid, at: SystemTime) -> Self {
        Self::empty(project_id, "Основная".into(), at)
    }

    fn empty(project_id: Uuid, name: String, at: SystemTime) -> Self {
        Self {
            id: Uuid::new_v4(),
            project_id,
            name,
            created_at: at,
            updated_at: at,
            columns: Vec::new(),
        }
    }

    /// Columns in display order. New columns appear at the end.
    #[must_use]
    pub fn columns(&self) -> &[BoardColumn] {
        &self.columns
    }

    /// Looks up a column on this board.
    #[must_use]
    pub fn column(&self, id: Uuid) -> Option<&BoardColumn> {
        self.columns.iter().find(|column| column.id() == id)
    }

    /// Appends a column to this board.
    ///
    /// # Errors
    /// Requires a nonblank column name.
    pub fn add_column(&mut self, name: String, at: SystemTime) -> Result<Uuid, BoardError> {
        let id = Uuid::new_v4();
        self.append_column(id, name, at)?;
        Ok(id)
    }

    pub(crate) fn append_column(
        &mut self,
        id: Uuid,
        name: String,
        at: SystemTime,
    ) -> Result<(), BoardError> {
        BoardColumn::validate_name(&name)?;
        self.columns
            .push(BoardColumn::from_parts(id, self.id, name, Completion::Open));
        self.updated_at = self.updated_at.max(at);
        Ok(())
    }

    /// Changes the meaning of a column on this board.
    ///
    /// # Errors
    /// The column must belong to the board.
    pub fn set_column_completion(
        &mut self,
        id: Uuid,
        completion: Completion,
        at: SystemTime,
    ) -> Result<(), BoardError> {
        let column = self
            .columns
            .iter_mut()
            .find(|column| column.id() == id)
            .ok_or(BoardError::ColumnNotFound)?;
        if column.completion() != completion {
            column.set_completion(completion);
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }

    /// The board's primary key.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// The project that contains the board.
    #[must_use]
    pub const fn project_id(&self) -> Uuid {
        self.project_id
    }

    /// Display name chosen by the project administrator.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// When the board was created.
    #[must_use]
    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    /// When the board last changed.
    #[must_use]
    pub const fn updated_at(&self) -> SystemTime {
        self.updated_at
    }

    /// Renames the board.
    ///
    /// # Errors
    /// Requires a nonblank board name.
    pub fn rename(&mut self, name: String, at: SystemTime) -> Result<(), BoardError> {
        validate_name(&name)?;
        if self.name != name {
            self.name = name;
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }
}

fn validate_name(name: &str) -> Result<(), BoardError> {
    if name.trim().is_empty() {
        Err(BoardError::BlankName)
    } else {
        Ok(())
    }
}
