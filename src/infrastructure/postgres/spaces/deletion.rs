use super::access::Write;
use crate::application::spaces::{Deletion, SpaceAccess, SpaceFailure};
use crate::infrastructure::postgres::{cleanup_queue, inbox_dispatch};
use uuid::Uuid;

pub(super) async fn notify_members(
    tx: &mut Write,
    access: SpaceAccess,
) -> Result<(), SpaceFailure> {
    inbox_dispatch::team::scope_deleted(tx, access.actor, access.space, None)
        .await
        .map_err(SpaceFailure::storage("notify former space members"))
}

async fn ensure_empty(tx: &mut Write, space: Uuid) -> Result<(), SpaceFailure> {
    let occupied: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT FROM projects WHERE space_id=$1)")
            .bind(space)
            .fetch_one(&mut **tx)
            .await
            .map_err(SpaceFailure::storage(
                "check whether the space contains projects",
            ))?;
    if occupied {
        Err(SpaceFailure::HasProjects)
    } else {
        Ok(())
    }
}

pub(super) async fn clear_projects(
    tx: &mut Write,
    space: Uuid,
    deletion: Deletion,
) -> Result<(), SpaceFailure> {
    if deletion == Deletion::Empty {
        return ensure_empty(tx, space).await;
    }
    cleanup_queue::enqueue_space_cleanup(tx, space)
        .await
        .map_err(SpaceFailure::storage("queue space media cleanup"))?;
    let _ = sqlx::query("DELETE FROM projects WHERE space_id=$1")
        .bind(space)
        .execute(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("delete projects in space"))?;
    Ok(())
}
