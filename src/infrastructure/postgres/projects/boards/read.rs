use super::super::access::Write;
use crate::{
    Board, BoardColumn,
    application::projects::ProjectFailure,
    infrastructure::postgres::models::{board::BoardRow, board_column::BoardColumnRow},
};
use std::collections::HashMap;
use uuid::Uuid;

pub(super) async fn load(
    tx: &mut Write,
    project: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<Board>, ProjectFailure> {
    let rows = sqlx::query_as::<_, BoardRow>("SELECT * FROM boards WHERE project_id=$1 AND ($2::uuid IS NULL OR id=$2) ORDER BY created_at,id")
        .bind(project).bind(id).fetch_all(&mut **tx).await.map_err(ProjectFailure::storage("read boards"))?;
    let ids: Vec<_> = rows.iter().map(BoardRow::id).collect();
    let mut columns = columns(tx, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let ordered = columns.remove(&row.id()).unwrap_or_default();
            row.into_board(ordered)
        })
        .collect())
}

async fn columns(
    tx: &mut Write,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<BoardColumn>>, ProjectFailure> {
    let rows = sqlx::query_as::<_, BoardColumnRow>(
        "SELECT * FROM board_columns WHERE board_id=ANY($1) ORDER BY board_id,position",
    )
    .bind(ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("read board columns"))?;
    let mut grouped = HashMap::<_, Vec<_>>::new();
    for row in rows {
        let column = row.into_column();
        grouped.entry(column.board_id()).or_default().push(column);
    }
    Ok(grouped)
}

pub(super) async fn lock(tx: &mut Write, project: Uuid, id: Uuid) -> Result<(), ProjectFailure> {
    let _ = sqlx::query("SELECT id FROM boards WHERE project_id=$1 AND id=$2 FOR UPDATE")
        .bind(project)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("lock board"))?
        .ok_or(ProjectFailure::BoardUnavailable)?;
    Ok(())
}

pub(super) async fn column_for_edit(
    tx: &mut Write,
    board: Uuid,
    id: Uuid,
) -> Result<BoardColumn, ProjectFailure> {
    let row = sqlx::query_as::<_, BoardColumnRow>(
        "SELECT id, board_id, name, is_complete FROM board_columns
         WHERE board_id=$1 AND id=$2 FOR UPDATE",
    )
    .bind(board)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("load column for editing"))?
    .ok_or(crate::BoardError::ColumnNotFound)?;
    Ok(row.into_column())
}
