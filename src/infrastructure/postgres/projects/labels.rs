use super::{access, read};
use crate::{
    LabelColor, ProjectLabel,
    application::{
        projects::{CreateLabel, EditLabel, ProjectAccess, ProjectFailure},
        tasks::require_writer,
    },
};
use sqlx::PgPool;
use uuid::Uuid;

pub(super) async fn list(
    pool: &PgPool,
    access: ProjectAccess,
) -> Result<Vec<ProjectLabel>, ProjectFailure> {
    let mut tx = access::shared(pool, access).await?;
    let labels = sqlx::query_as::<_, ProjectLabel>(
        "SELECT id, project_id, name, color FROM project_labels WHERE project_id = $1 ORDER BY lower(name), id",
    )
    .bind(access.project)
    .fetch_all(&mut *tx)
    .await
    .map_err(ProjectFailure::storage("list project labels"))?;
    access::commit(tx).await?;
    Ok(labels)
}

pub(super) async fn create(
    pool: &PgPool,
    access: ProjectAccess,
    input: CreateLabel,
) -> Result<ProjectLabel, ProjectFailure> {
    let name = ProjectLabel::normalize_name(&input.name).ok_or(ProjectFailure::InvalidLabelName)?;
    let mut tx = access::shared(pool, access).await?;
    require_writer(&read::one(&mut tx, access).await?)?;
    let label = sqlx::query_as::<_, ProjectLabel>(
        "INSERT INTO project_labels (project_id, name, color)
         VALUES ($1, $2, $3) RETURNING id, project_id, name, color",
    )
    .bind(access.project)
    .bind(name)
    .bind(input.color.as_str())
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| label_error("create project label", error))?;
    access::commit(tx).await?;
    Ok(label)
}

pub(super) async fn update(
    pool: &PgPool,
    access: ProjectAccess,
    label_id: Uuid,
    input: EditLabel,
) -> Result<ProjectLabel, ProjectFailure> {
    let name = input
        .name
        .map(|raw| ProjectLabel::normalize_name(&raw).ok_or(ProjectFailure::InvalidLabelName))
        .transpose()?;
    let mut tx = access::shared(pool, access).await?;
    require_writer(&read::one(&mut tx, access).await?)?;
    let changes = EditLabel {
        name,
        color: input.color,
    };
    let updated = apply_label_update(&mut tx, access.project, label_id, changes).await?;
    access::commit(tx).await?;
    Ok(updated)
}

async fn apply_label_update(
    tx: &mut access::Write,
    project_id: Uuid,
    label_id: Uuid,
    changes: EditLabel,
) -> Result<ProjectLabel, ProjectFailure> {
    sqlx::query_as::<_, ProjectLabel>(
        "UPDATE project_labels
         SET name = COALESCE($3, name), color = COALESCE($4, color)
         WHERE project_id = $1 AND id = $2
         RETURNING id, project_id, name, color",
    )
    .bind(project_id)
    .bind(label_id)
    .bind(changes.name)
    .bind(changes.color.map(LabelColor::as_str))
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| label_error("update project label", error))?
    .ok_or(ProjectFailure::LabelUnavailable)
}

pub(super) async fn delete(
    pool: &PgPool,
    access: ProjectAccess,
    label_id: Uuid,
) -> Result<(), ProjectFailure> {
    let mut tx = access::shared(pool, access).await?;
    require_writer(&read::one(&mut tx, access).await?)?;
    let deleted = sqlx::query("DELETE FROM project_labels WHERE project_id = $1 AND id = $2")
        .bind(access.project)
        .bind(label_id)
        .execute(&mut *tx)
        .await
        .map_err(ProjectFailure::storage("delete project label"))?;
    if deleted.rows_affected() == 0 {
        return Err(ProjectFailure::LabelUnavailable);
    }
    access::commit(tx).await
}

fn label_error(operation: &'static str, error: sqlx::Error) -> ProjectFailure {
    let Some(db) = error.as_database_error() else {
        return ProjectFailure::storage(operation)(error);
    };
    match (db.code().as_deref(), db.constraint()) {
        (Some("23505"), Some("project_labels_unique_name")) => ProjectFailure::LabelNameTaken,
        (Some("22021"), _) => ProjectFailure::InvalidText,
        _ => ProjectFailure::storage(operation)(error),
    }
}
