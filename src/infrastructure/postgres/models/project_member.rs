use sqlx::FromRow;
use sqlx::types::time::OffsetDateTime;
use uuid::Uuid;

/// A row from the `project_members` table.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct ProjectMemberRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub project_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub joined_at: OffsetDateTime,
}
