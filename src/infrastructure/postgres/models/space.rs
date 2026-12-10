use sqlx::FromRow;
use sqlx::types::time::OffsetDateTime;
use uuid::Uuid;

/// A row from the `spaces` table.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct SpaceRow {
    pub id: Uuid,
    pub name: String,
    pub avatar_url: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}
