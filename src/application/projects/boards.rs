use super::{ProjectAccess, ProjectFailure};
use crate::{Board, BoardError, Completion};
use async_trait::async_trait;
use std::sync::Arc;
use std::time::SystemTime;
use uuid::Uuid;

pub(crate) struct EditColumn {
    pub id: Uuid,
    pub name: Option<String>,
    pub completion: Option<Completion>,
    pub position: Option<usize>,
}

pub(crate) enum BoardChange {
    Rename(String),
    Add(Uuid, String, Completion),
    Move(Uuid, usize),
    Remove(Uuid),
}

impl BoardChange {
    pub(crate) fn new_column(name: String, completion: Completion) -> (Uuid, Self) {
        let id = Uuid::new_v4();
        (id, Self::Add(id, name, completion))
    }

    pub(crate) fn apply(self, board: &mut Board, at: SystemTime) -> Result<(), BoardError> {
        match self {
            Self::Rename(name) => board.rename(name, at),
            Self::Add(id, name, completion) => {
                board.append_column(id, name, at)?;
                if completion == Completion::Complete {
                    board.set_column_completion(id, completion, at)?;
                }
                Ok(())
            }
            Self::Move(id, position) => board.move_column(id, position, at),
            Self::Remove(id) => board.remove_column(id, at),
        }
    }
}

pub(crate) type SharedBoards = Arc<dyn BoardStore>;

#[async_trait]
pub(crate) trait BoardStore: Send + Sync {
    async fn boards(&self, access: ProjectAccess) -> Result<Vec<Board>, ProjectFailure>;
    async fn board(&self, access: ProjectAccess, id: Uuid) -> Result<Board, ProjectFailure>;
    async fn create_board(
        &self,
        access: ProjectAccess,
        name: String,
    ) -> Result<Board, ProjectFailure>;
    async fn edit_column(
        &self,
        access: ProjectAccess,
        board: Uuid,
        edit: EditColumn,
    ) -> Result<(), ProjectFailure>;
    async fn change_board(
        &self,
        access: ProjectAccess,
        id: Uuid,
        change: BoardChange,
    ) -> Result<(), ProjectFailure>;
    async fn delete_board(&self, access: ProjectAccess, id: Uuid) -> Result<(), ProjectFailure>;
}
