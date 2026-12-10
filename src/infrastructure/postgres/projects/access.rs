use super::read;
use crate::{
    SpaceRole,
    application::{
        projects::{ProjectAccess, ProjectFailure, VisibleProject},
        spaces::SpaceAccess,
    },
};
use sqlx::{PgPool, Postgres, Transaction};
pub(in crate::infrastructure::postgres) type Write = Transaction<'static, Postgres>;

pub(in crate::infrastructure::postgres) async fn in_space(
    pool: &PgPool,
    access: SpaceAccess,
) -> Result<Write, ProjectFailure> {
    let mut tx = pool
        .begin()
        .await
        .map_err(ProjectFailure::storage("begin project transaction"))?;
    // Space membership mutations take an exclusive lock on the same parent.
    let _ = sqlx::query(
        "SELECT id FROM spaces WHERE id=$1 AND EXISTS (
        SELECT FROM space_members WHERE space_id=$1 AND user_id=$2) FOR SHARE",
    )
    .bind(access.space)
    .bind(access.actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ProjectFailure::storage("lock project space"))?
    .ok_or(ProjectFailure::SpaceUnavailable)?;
    Ok(tx)
}

pub(super) async fn space_role(
    tx: &mut Write,
    access: SpaceAccess,
) -> Result<SpaceRole, ProjectFailure> {
    let raw: String =
        sqlx::query_scalar("SELECT role FROM space_members WHERE space_id=$1 AND user_id=$2")
            .bind(access.space)
            .bind(access.actor)
            .fetch_optional(&mut **tx)
            .await
            .map_err(ProjectFailure::storage("read space permissions"))?
            .ok_or(ProjectFailure::SpaceUnavailable)?;
    SpaceRole::parse(&raw).ok_or_else(read::invalid_role)
}

pub(in crate::infrastructure::postgres) async fn management(
    pool: &PgPool,
    access: ProjectAccess,
) -> Result<(Write, VisibleProject), ProjectFailure> {
    let (tx, visible) = exclusive(pool, access).await?;
    if !visible.role.manages_project() {
        return Err(ProjectFailure::ProjectAdminRequired);
    }
    Ok((tx, visible))
}

pub(in crate::infrastructure::postgres) async fn commit(tx: Write) -> Result<(), ProjectFailure> {
    tx.commit()
        .await
        .map_err(ProjectFailure::storage("commit project transaction"))
}

pub(in crate::infrastructure::postgres) async fn exclusive(
    pool: &PgPool,
    access: ProjectAccess,
) -> Result<(Write, VisibleProject), ProjectFailure> {
    let mut tx = in_space(pool, access.scope).await?;
    let _ = sqlx::query(
        "SELECT id FROM projects WHERE space_id=$1 AND id=$2 AND EXISTS (
        SELECT FROM project_members WHERE project_id=$2 AND user_id=$3) FOR UPDATE",
    )
    .bind(access.scope.space)
    .bind(access.project)
    .bind(access.scope.actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ProjectFailure::storage("lock project"))?
    .ok_or(ProjectFailure::ProjectUnavailable)?;
    // Re-read permissions after obtaining the project lock, including any concurrent role change.
    let visible = read::one(&mut tx, access).await?;
    Ok((tx, visible))
}

pub(in crate::infrastructure::postgres) async fn shared(
    pool: &PgPool,
    access: ProjectAccess,
) -> Result<Write, ProjectFailure> {
    let mut tx = in_space(pool, access.scope).await?;
    let _ = sqlx::query(
        "SELECT p.id FROM projects p JOIN project_members m ON m.project_id=p.id
        WHERE p.space_id=$1 AND p.id=$2 AND m.user_id=$3 FOR SHARE OF p,m",
    )
    .bind(access.scope.space)
    .bind(access.project)
    .bind(access.scope.actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ProjectFailure::storage("lock visible project"))?
    .ok_or(ProjectFailure::ProjectUnavailable)?;
    Ok(tx)
}

pub(in crate::infrastructure::postgres) async fn verify_in_space(
    pool: &PgPool,
    access: SpaceAccess,
) -> Result<(), ProjectFailure> {
    let visible: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT FROM spaces s
            JOIN space_members m ON m.space_id = s.id
            WHERE s.id = $1 AND m.user_id = $2
        )",
    )
    .bind(access.space)
    .bind(access.actor)
    .fetch_one(pool)
    .await
    .map_err(ProjectFailure::storage("check space access"))?;
    visible
        .then_some(())
        .ok_or(ProjectFailure::SpaceUnavailable)
}

pub(in crate::infrastructure::postgres) async fn verify_visible_project(
    pool: &PgPool,
    access: ProjectAccess,
) -> Result<(), ProjectFailure> {
    verify_in_space(pool, access.scope).await?;
    let visible: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT FROM projects p
            JOIN project_members m ON m.project_id = p.id
            WHERE p.space_id = $1 AND p.id = $2 AND m.user_id = $3
        )",
    )
    .bind(access.scope.space)
    .bind(access.project)
    .bind(access.scope.actor)
    .fetch_one(pool)
    .await
    .map_err(ProjectFailure::storage("check visible project"))?;
    visible
        .then_some(())
        .ok_or(ProjectFailure::ProjectUnavailable)
}
