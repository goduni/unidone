use sqlx::FromRow;
use uuid::Uuid;

/// A row from the `board_columns` table.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct BoardColumnRow {
    id: Uuid,
    board_id: Uuid,
    name: String,
    is_complete: bool,
}

impl BoardColumnRow {
    pub(in crate::infrastructure::postgres) fn into_column(self) -> crate::BoardColumn {
        let completion = if self.is_complete {
            crate::Completion::Complete
        } else {
            crate::Completion::Open
        };
        crate::BoardColumn::from_parts(self.id, self.board_id, self.name, completion)
    }
}
