use crate::{Board, Completion};
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Serialize)]
pub(super) struct BoardResponse {
    id: Uuid,
    project_id: Uuid,
    name: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
    columns: Vec<ColumnResponse>,
}

#[derive(Serialize)]
struct ColumnResponse {
    id: Uuid,
    name: String,
    is_complete: bool,
    position: usize,
}

impl From<&Board> for BoardResponse {
    fn from(board: &Board) -> Self {
        let columns = board
            .columns()
            .iter()
            .enumerate()
            .map(|(position, column)| ColumnResponse {
                id: column.id(),
                name: column.name().into(),
                is_complete: column.completion() == Completion::Complete,
                position,
            })
            .collect();
        Self {
            id: board.id(),
            project_id: board.project_id(),
            name: board.name().into(),
            created_at: board.created_at().into(),
            updated_at: board.updated_at().into(),
            columns,
        }
    }
}
