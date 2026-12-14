use super::{
    access::{self, Write},
    read,
};
use crate::infrastructure::postgres::cleanup_queue::{
    AvatarKind, AvatarUrls, claim_avatar_reservation, managed_avatar_key, sync_avatar_change,
};
use crate::infrastructure::postgres::models::board::BoardRow;
use crate::{
    Board, Project, ProjectMember,
    application::{
        projects::{ProjectAccess, ProjectFailure, VisibleProject},
        spaces::SpaceAccess,
    },
};
use sqlx::{PgPool, types::time::OffsetDateTime};

pub(super) async fn create(
    pool: &PgPool,
    project: &Project,
    board: &Board,
    creator: &ProjectMember,
) -> Result<VisibleProject, ProjectFailure> {
    let scope = SpaceAccess {
        actor: creator.user_id(),
        space: project.space_id(),
    };
    let mut tx = access::in_space(pool, scope).await?;
    if !access::space_role(&mut tx, scope).await?.manages_settings() {
        return Err(ProjectFailure::SpaceAdminRequired);
    }
    insert_project(&mut tx, project).await?;
    let _ = insert_board(&mut tx, board, BoardOrigin::Initial).await?;
    insert_creator(&mut tx, scope, creator).await?;
    let access = ProjectAccess {
        scope,
        project: project.id(),
    };
    let visible = read::one(&mut tx, access).await?;
    access::commit(tx).await?;
    Ok(visible)
}

pub(super) fn project_write_error(
    operation: &'static str,
) -> impl FnOnce(sqlx::Error) -> ProjectFailure {
    move |error| {
        let Some(db) = error.as_database_error() else {
            return ProjectFailure::storage(operation)(error);
        };
        match (db.code().as_deref(), db.constraint()) {
            (Some("23505"), Some("projects_space_id_key_key")) => ProjectFailure::KeyTaken,
            (Some("23514"), Some("avatar_reservation")) => ProjectFailure::AvatarUnavailable,
            (Some("22021" | "54000"), _) => ProjectFailure::InvalidText,
            _ => ProjectFailure::storage(operation)(error),
        }
    }
}

async fn insert_project(tx: &mut Write, project: &Project) -> Result<(), ProjectFailure> {
    claim_new_project_avatar(tx, project).await?;
    let _ = sqlx::query(
        "INSERT INTO projects(id,space_id,key,name,avatar_url,description,created_at,updated_at)
        VALUES($1,$2,$3,$4,$5,$6,$7,$7)",
    )
    .bind(project.id())
    .bind(project.space_id())
    .bind(project.key())
    .bind(project.name())
    .bind(project.avatar_url())
    .bind(project.description())
    .bind(OffsetDateTime::from(project.created_at()))
    .execute(&mut **tx)
    .await
    .map_err(project_write_error("insert project"))?;
    Ok(())
}

async fn claim_new_project_avatar(tx: &mut Write, project: &Project) -> Result<(), ProjectFailure> {
    let Some(avatar_url) = project.avatar_url() else {
        return Ok(());
    };
    let Some(key) = managed_avatar_key(AvatarKind::Project, project.id(), Some(avatar_url)) else {
        return Err(ProjectFailure::AvatarUnavailable);
    };
    if !claim_avatar_reservation(tx, &key)
        .await
        .map_err(project_write_error("claim project avatar"))?
    {
        return Err(ProjectFailure::AvatarUnavailable);
    }
    Ok(())
}

pub(super) enum BoardOrigin {
    Initial,
    Custom,
}

pub(super) async fn insert_board(
    tx: &mut Write,
    board: &Board,
    origin: BoardOrigin,
) -> Result<Board, ProjectFailure> {
    let row = sqlx::query_as::<_, BoardRow>(
        "INSERT INTO boards(id,project_id,name,created_at,updated_at,is_initial) VALUES($1,$2,$3,$4,$4,$5) RETURNING *",
    )
    .bind(board.id())
    .bind(board.project_id())
    .bind(board.name())
    .bind(OffsetDateTime::from(board.created_at()))
    .bind(matches!(origin, BoardOrigin::Initial))
    .fetch_one(&mut **tx)
    .await
    .map_err(project_write_error("insert board"))?;
    if !board.columns().is_empty() {
        super::boards::save_columns(tx, board).await?;
    }
    Ok(row.into_board(board.columns().to_vec()))
}

async fn insert_creator(
    tx: &mut Write,
    scope: SpaceAccess,
    creator: &ProjectMember,
) -> Result<(), ProjectFailure> {
    let _ = sqlx::query(
        "INSERT INTO project_members(id,space_id,project_id,user_id,role,joined_at)
         VALUES($1,$2,$3,$4,$5,$6)",
    )
    .bind(creator.id())
    .bind(scope.space)
    .bind(creator.project_id())
    .bind(creator.user_id())
    .bind(creator.role().as_str())
    .bind(OffsetDateTime::from(creator.joined_at()))
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("insert project creator"))?;
    Ok(())
}

pub(super) async fn save(
    tx: &mut Write,
    project: &Project,
    previous_avatar: Option<&str>,
) -> Result<(), ProjectFailure> {
    sync_project_avatar(tx, project, previous_avatar).await?;
    let _ = sqlx::query(
        "UPDATE projects SET name=$2, avatar_url=$3, description=$4, archived_at=$5, updated_at=$6
         WHERE id=$1",
    )
    .bind(project.id())
    .bind(project.name())
    .bind(project.avatar_url())
    .bind(project.description())
    .bind(project.archived_at().map(OffsetDateTime::from))
    .bind(OffsetDateTime::from(project.updated_at()))
    .execute(&mut **tx)
    .await
    .map_err(project_write_error("update project"))?;
    Ok(())
}

async fn sync_project_avatar(
    tx: &mut Write,
    project: &Project,
    previous_avatar: Option<&str>,
) -> Result<(), ProjectFailure> {
    let urls = AvatarUrls {
        previous: previous_avatar,
        next: project.avatar_url(),
    };
    if !sync_avatar_change(tx, AvatarKind::Project, project.id(), urls)
        .await
        .map_err(project_write_error("sync project avatar"))?
    {
        return Err(ProjectFailure::AvatarUnavailable);
    }
    Ok(())
}
