mod read;
mod save;
pub(super) use save::save_columns;

use super::{
    PgProjects,
    access::{self, Write},
    templates, write,
};
use crate::{
    Board,
    application::{
        projects::{
            BoardChange, BoardStore, ColumnBatchOutcome, ColumnSpec, ColumnTemplateView,
            CreateColumnTemplate, EditColumn, ProjectAccess, ProjectFailure, SpaceColumnTemplates,
            append_unique_columns,
        },
        spaces::SpaceAccess,
    },
};
use async_trait::async_trait;
use std::time::SystemTime;
use time::OffsetDateTime;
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
        columns: Vec<ColumnSpec>,
    ) -> Result<Board, ProjectFailure> {
        let mut tx = board_management(&self.pool, access).await?;
        let at = SystemTime::now();
        let mut board = Board::new(access.project, name, at)?;
        if !columns.is_empty() {
            let _ = append_unique_columns(&mut board, columns, at)?;
        }
        let stored = write::insert_board(&mut tx, &board, write::BoardOrigin::Custom).await?;
        access::commit(tx).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(stored)
    }

    async fn apply_columns(
        &self,
        access: ProjectAccess,
        board: Uuid,
        columns: Vec<ColumnSpec>,
    ) -> Result<ColumnBatchOutcome, ProjectFailure> {
        let mut tx = board_management(&self.pool, access).await?;
        read::lock(&mut tx, access.project, board).await?;
        let mut target = load_board(&mut tx, access, board).await?;
        let outcome = append_unique_columns(&mut target, columns, SystemTime::now())?;
        if outcome.added > 0 {
            persist_batch_columns(&mut tx, &target).await?;
        }
        access::commit(tx).await?;
        if outcome.added > 0 {
            self.events
                .project_changed(access.scope.space, access.project);
        }
        Ok(outcome)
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

    async fn column_templates(
        &self,
        scope: SpaceAccess,
    ) -> Result<SpaceColumnTemplates, ProjectFailure> {
        templates::list(&self.pool, scope).await
    }

    async fn create_column_template(
        &self,
        scope: SpaceAccess,
        input: CreateColumnTemplate,
    ) -> Result<ColumnTemplateView, ProjectFailure> {
        let created = templates::create(&self.pool, scope, input).await?;
        self.events.space_changed(scope.space);
        Ok(created)
    }

    async fn delete_column_template(
        &self,
        scope: SpaceAccess,
        template: Uuid,
    ) -> Result<(), ProjectFailure> {
        templates::delete(&self.pool, scope, template).await?;
        self.events.space_changed(scope.space);
        Ok(())
    }
}

async fn persist_batch_columns(tx: &mut Write, board: &Board) -> Result<(), ProjectFailure> {
    save_columns(tx, board).await?;
    let _ = sqlx::query("UPDATE boards SET updated_at=$2 WHERE id=$1")
        .bind(board.id())
        .bind(OffsetDateTime::from(board.updated_at()))
        .execute(&mut **tx)
        .await
        .map_err(write::project_write_error("update board timestamp"))?;
    Ok(())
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
