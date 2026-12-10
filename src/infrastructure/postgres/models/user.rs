use sqlx::FromRow;
use sqlx::types::time::OffsetDateTime;
use uuid::Uuid;

/// A row from the `users` table.
#[derive(FromRow)]
pub(in crate::infrastructure::postgres) struct UserRow {
    pub id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub email: Option<String>,
    pub password_hash: String,
    pub is_active: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub last_seen_at: Option<OffsetDateTime>,
    pub email_verified_at: Option<OffsetDateTime>,
}

impl UserRow {
    pub(in crate::infrastructure::postgres) fn into_user(self) -> crate::User {
        crate::User::restore(
            self.id,
            crate::UserProfile {
                name: self.name,
                login: self.login,
                avatar_url: self.avatar_url,
                email: self.email,
            },
            self.password_hash,
            self.is_active,
            self.created_at.into(),
            self.updated_at.into(),
            self.last_seen_at.map(Into::into),
            self.email_verified_at.map(Into::into),
        )
    }
}
