use sqlx::FromRow;
use sqlx::types::Decimal;
use sqlx::types::time::OffsetDateTime;
use uuid::Uuid;

/// A row from the `projects` table.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct ProjectRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub key: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub description: Option<String>,
    #[sqlx(try_from = "Decimal")]
    pub last_task_number: u64,
    pub archived_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl ProjectRow {
    pub(in crate::infrastructure::postgres) fn into_project(self) -> crate::Project {
        let details = crate::NewProject {
            key: self.key,
            name: self.name,
            avatar_url: self.avatar_url,
            description: self.description,
        };
        crate::Project::from_parts(
            self.id,
            self.space_id,
            details,
            self.last_task_number,
            self.archived_at.map(Into::into),
            self.created_at.into(),
            self.updated_at.into(),
        )
    }
}
