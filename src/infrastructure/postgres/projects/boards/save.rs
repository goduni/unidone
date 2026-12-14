use super::super::{access::Write, write::project_write_error};
use crate::{
    Board, Completion,
    application::projects::{BoardChange, EditColumn, ProjectFailure},
    infrastructure::postgres::inbox_dispatch,
};
use sqlx::error::DatabaseError;
use std::time::SystemTime;
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) async fn change(
    tx: &mut Write,
    board: &mut Board,
    change: BoardChange,
) -> Result<(), ProjectFailure> {
    let columns_changed = !matches!(change, BoardChange::Rename(_));
    if let BoardChange::Remove(id) = change {
        delete_column(tx, board.id(), id).await?;
    }
    change.apply(board, SystemTime::now())?;
    if columns_changed {
        save_columns(tx, board).await?;
    }
    let _ = sqlx::query("UPDATE boards SET name=$2, updated_at=$3 WHERE id=$1")
        .bind(board.id())
        .bind(board.name())
        .bind(OffsetDateTime::from(board.updated_at()))
        .execute(&mut **tx)
        .await
        .map_err(project_write_error("update board"))?;
    Ok(())
}

pub(super) async fn edit_column(
    tx: &mut Write,
    project: Uuid,
    board: Uuid,
    edit: EditColumn,
) -> Result<(), ProjectFailure> {
    let mut column = super::read::column_for_edit(tx, board, edit.id).await?;
    let previous = column.completion();
    let name = edit.name.unwrap_or_else(|| column.name().into());
    let completion = edit.completion.unwrap_or(previous);
    if column.edit(name, completion)? {
        let target = inbox_dispatch::tasks::ColumnTarget {
            project,
            board,
            column: column.id(),
        };
        persist_column_edit(tx, target, &column, previous).await?;
    }
    Ok(())
}

async fn persist_column_edit(
    tx: &mut Write,
    target: inbox_dispatch::tasks::ColumnTarget,
    column: &crate::BoardColumn,
    previous: Completion,
) -> Result<(), ProjectFailure> {
    let now_complete = column.completion() == Completion::Complete;
    let _ = sqlx::query(EDIT_COLUMN)
        .bind(target.board)
        .bind(target.column)
        .bind(column.name())
        .bind(now_complete)
        .execute(&mut **tx)
        .await
        .map_err(project_write_error("edit board column"))?;
    if previous != Completion::Complete && now_complete {
        inbox_dispatch::tasks::dismiss_column_deadline_timers(tx, target)
            .await
            .map_err(project_write_error(
                "dismiss completed column deadline notices",
            ))?;
    }
    Ok(())
}

const EDIT_COLUMN: &str = "WITH edited AS (
    UPDATE board_columns SET name=$3,is_complete=$4 WHERE board_id=$1 AND id=$2 RETURNING board_id
) UPDATE boards SET updated_at=greatest(updated_at,statement_timestamp()) FROM edited WHERE id=edited.board_id";

async fn delete_column(tx: &mut Write, board: Uuid, id: Uuid) -> Result<(), ProjectFailure> {
    let _ = sqlx::query("DELETE FROM board_columns WHERE board_id=$1 AND id=$2")
        .bind(board)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(DatabaseError::is_foreign_key_violation)
            {
                ProjectFailure::ColumnOccupied
            } else {
                ProjectFailure::storage("delete board column")(error)
            }
        })?;
    Ok(())
}

pub(in super::super) async fn save_columns(
    tx: &mut Write,
    board: &Board,
) -> Result<(), ProjectFailure> {
    let columns = board.columns();
    let ids: Vec<_> = columns.iter().map(crate::BoardColumn::id).collect();
    let names: Vec<_> = columns.iter().map(crate::BoardColumn::name).collect();
    let complete: Vec<_> = columns
        .iter()
        .map(|column| column.completion() == Completion::Complete)
        .collect();
    let _ = sqlx::query(SAVE_COLUMNS)
        .bind(board.id())
        .bind(ids)
        .bind(names)
        .bind(complete)
        .execute(&mut **tx)
        .await
        .map_err(project_write_error("save board columns"))?;
    Ok(())
}

// The deferrable position constraint allows swaps within this single statement.
const SAVE_COLUMNS: &str = "INSERT INTO board_columns AS c (board_id,id,name,is_complete,position)
    SELECT $1,id,name,done,ordinal-1 FROM unnest($2::uuid[],$3::text[],$4::bool[])
    WITH ORDINALITY AS ordered(id,name,done,ordinal)
    ON CONFLICT (id) DO UPDATE SET name=excluded.name,is_complete=excluded.is_complete,position=excluded.position
    WHERE (c.name,c.is_complete,c.position) IS DISTINCT FROM (excluded.name,excluded.is_complete,excluded.position)";
