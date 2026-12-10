use sqlx::FromRow;
use sqlx::types::time::OffsetDateTime;
use uuid::Uuid;

/// A row from the `boards` table.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct BoardRow {
    id: Uuid,
    project_id: Uuid,
    name: String,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl BoardRow {
    pub(in crate::infrastructure::postgres) const fn id(&self) -> Uuid {
        self.id
    }

    pub(in crate::infrastructure::postgres) fn into_board(
        self,
        columns: Vec<crate::BoardColumn>,
    ) -> crate::Board {
        crate::Board::from_parts(
            self.id,
            self.project_id,
            self.name,
            self.created_at.into(),
            self.updated_at.into(),
            columns,
        )
    }
}
