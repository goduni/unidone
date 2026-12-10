mod read;
mod save;

use super::{
    PgProjects,
    access::{self, Write},
    write,
};
use crate::{
    Board,
    application::projects::{BoardChange, BoardStore, EditColumn, ProjectAccess, ProjectFailure},
};
use async_trait::async_trait;
use std::time::SystemTime;
use uuid::Uuid;

#[async_trait]
impl BoardStore for PgProjects {
    async fn boards(&self, access: ProjectAccess) -> Result<Vec<Board>, ProjectFailure> {
        visible_boards(&self.pool, access, None).await
    }

    async fn board(&self, access: ProjectAccess, id: Uuid) -> Result<Board, ProjectFailure> {
        visible_boards(&self.pool, access, Some(id))
            .await?
            .pop()
            .ok_or(ProjectFailure::BoardUnavailable)
    }

    async fn create_board(
        &self,
        access: ProjectAccess,
        name: String,
    ) -> Result<Board, ProjectFailure> {
        let mut tx = board_management(&self.pool, access).await?;
        let board = Board::new(access.project, name, SystemTime::now())?;
        let stored = write::insert_board(&mut tx, &board, write::BoardOrigin::Custom).await?;
        access::commit(tx).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(stored)
    }

    async fn edit_column(
        &self,
        access: ProjectAccess,
        board: Uuid,
        edit: EditColumn,
    ) -> Result<(), ProjectFailure> {
        let mut tx = board_management(&self.pool, access).await?;
        read::lock(&mut tx, access.project, board).await?;
        let id = edit.id;
        let destination = edit.position;
        save::edit_column(&mut tx, access.project, board, edit).await?;
        if let Some(position) = destination {
            let mut current = load_board(&mut tx, access, board).await?;
            save::change(&mut tx, &mut current, BoardChange::Move(id, position)).await?;
        }
        access::commit(tx).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(())
    }

    async fn change_board(
        &self,
        access: ProjectAccess,
        id: Uuid,
        change: BoardChange,
    ) -> Result<(), ProjectFailure> {
        let mut tx = board_management(&self.pool, access).await?;
        read::lock(&mut tx, access.project, id).await?;
        let mut board = load_board(&mut tx, access, id).await?;
        save::change(&mut tx, &mut board, change).await?;
        access::commit(tx).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(())
    }

    async fn delete_board(&self, access: ProjectAccess, id: Uuid) -> Result<(), ProjectFailure> {
        let mut tx = board_management(&self.pool, access).await?;
        read::lock(&mut tx, access.project, id).await?;
        let deleted = sqlx::query("DELETE FROM boards WHERE id=$1 AND NOT EXISTS (SELECT FROM board_columns WHERE board_id=$1)")
            .bind(id).execute(&mut *tx).await.map_err(ProjectFailure::storage("delete empty board"))?;
        if deleted.rows_affected() == 0 {
            return Err(ProjectFailure::BoardOccupied);
        }
        access::commit(tx).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(())
    }
}

async fn load_board(
    tx: &mut Write,
    access: ProjectAccess,
    id: Uuid,
) -> Result<Board, ProjectFailure> {
    read::load(tx, access.project, Some(id))
        .await?
        .pop()
        .ok_or(ProjectFailure::BoardUnavailable)
}
async fn board_management(
    pool: &sqlx::PgPool,
    access: ProjectAccess,
) -> Result<Write, ProjectFailure> {
    let (tx, visible) = access::management(pool, access).await?;
    visible.project.require_active()?;
    Ok(tx)
}

async fn visible_boards(
    pool: &sqlx::PgPool,
    access: ProjectAccess,
    id: Option<Uuid>,
) -> Result<Vec<Board>, ProjectFailure> {
    let mut tx = access::shared(pool, access).await?;
    let boards = read::load(&mut tx, access.project, id).await?;
    access::commit(tx).await?;
    Ok(boards)
}
