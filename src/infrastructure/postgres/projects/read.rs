use super::super::models::project::ProjectRow;
use crate::{
    ProjectRole, SpaceRole,
    application::{
        projects::{ProjectAccess, ProjectFailure, VisibleProject},
        spaces::SpaceAccess,
    },
};
use sqlx::{FromRow, PgConnection};
use std::io;

const VISIBLE: &str = "SELECT p.*, pm.role AS project_role, sm.role AS space_role
    FROM projects p JOIN project_members pm ON pm.project_id=p.id
    JOIN space_members sm ON sm.space_id=p.space_id AND sm.user_id=pm.user_id
    WHERE p.space_id=$1 AND pm.user_id=$2 AND ($3::uuid IS NULL OR p.id=$3)
    ORDER BY p.created_at, p.id";

#[derive(FromRow)]
struct ProjectWithRole {
    #[sqlx(flatten)]
    project: ProjectRow,
    project_role: String,
    space_role: String,
}

impl ProjectWithRole {
    fn into_view(self) -> Result<VisibleProject, ProjectFailure> {
        let project_role = ProjectRole::parse(&self.project_role).ok_or_else(invalid_role)?;
        let space_role = SpaceRole::parse(&self.space_role).ok_or_else(invalid_role)?;
        Ok(VisibleProject {
            project: self.project.into_project(),
            role: project_role.effective(space_role),
        })
    }
}

pub(super) fn invalid_role() -> ProjectFailure {
    ProjectFailure::storage("decode stored role")(io::Error::other("unrecognized role"))
}

pub(in crate::infrastructure::postgres) async fn one(
    conn: &mut PgConnection,
    access: ProjectAccess,
) -> Result<VisibleProject, ProjectFailure> {
    sqlx::query_as::<_, ProjectWithRole>(VISIBLE)
        .bind(access.scope.space)
        .bind(access.scope.actor)
        .bind(access.project)
        .fetch_optional(conn)
        .await
        .map_err(ProjectFailure::storage("read project"))?
        .ok_or(ProjectFailure::ProjectUnavailable)?
        .into_view()
}

pub(super) async fn list(
    conn: &mut PgConnection,
    access: SpaceAccess,
) -> Result<Vec<VisibleProject>, ProjectFailure> {
    let rows = sqlx::query_as::<_, ProjectWithRole>(VISIBLE)
        .bind(access.space)
        .bind(access.actor)
        .bind(None::<uuid::Uuid>)
        .fetch_all(conn)
        .await
        .map_err(ProjectFailure::storage("list visible projects"))?;
    rows.into_iter().map(ProjectWithRole::into_view).collect()
}
