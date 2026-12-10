use crate::{
    SpaceRole,
    application::spaces::{SpaceAccess, SpaceFailure},
};
use sqlx::{PgPool, Postgres, Transaction};
use std::io;
use uuid::Uuid;

pub(super) type Write = Transaction<'static, Postgres>;

pub(super) async fn member_role(
    tx: &mut Write,
    space: Uuid,
    user: Uuid,
) -> Result<Option<SpaceRole>, SpaceFailure> {
    let role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM space_members WHERE space_id=$1 AND user_id=$2 FOR UPDATE",
    )
    .bind(space)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(SpaceFailure::storage("read space member role"))?;
    role.as_deref()
        .map(|stored| {
            SpaceRole::parse(stored).ok_or_else(|| io::Error::other("invalid stored space role"))
        })
        .transpose()
        .map_err(SpaceFailure::storage("decode space member role"))
}

pub(in crate::infrastructure::postgres) async fn management(
    pool: &PgPool,
    access: SpaceAccess,
) -> Result<(Write, SpaceRole), SpaceFailure> {
    let mut tx = pool
        .begin()
        .await
        .map_err(SpaceFailure::storage("begin space management transaction"))?;
    lock_space(&mut tx, access).await?;
    let role = member_role(&mut tx, access.space, access.actor)
        .await?
        .ok_or(SpaceFailure::NotFound)?;
    if !role.manages_settings() {
        return Err(SpaceFailure::Forbidden);
    }
    Ok((tx, role))
}

async fn lock_space(tx: &mut Write, access: SpaceAccess) -> Result<(), SpaceFailure> {
    // Serialize changes to the space before reading current roles in a fresh statement.
    let _ = sqlx::query(
        "SELECT id FROM spaces WHERE id=$1 AND EXISTS
            (SELECT FROM space_members WHERE space_id=$1 AND user_id=$2) FOR UPDATE",
    )
    .bind(access.space)
    .bind(access.actor)
    .fetch_optional(&mut **tx)
    .await
    .map_err(SpaceFailure::storage("lock space for management"))?
    .ok_or(SpaceFailure::NotFound)?;
    Ok(())
}
