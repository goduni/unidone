use super::{
    access::{self, Write},
    write::project_write_error,
};
use crate::{
    SpaceRole,
    application::{
        projects::{
            BoardLayoutView, ColumnSpec, ColumnTemplateView, CreateColumnTemplate, ProjectFailure,
            SpaceColumnTemplates, validate_column_specs, validate_template_name,
        },
        spaces::SpaceAccess,
    },
};
use sqlx::{FromRow, PgPool};
use std::collections::{HashMap, HashSet};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(FromRow)]
struct TemplateRow {
    id: Uuid,
    name: String,
    created_by: Option<Uuid>,
    created_at: OffsetDateTime,
}

#[derive(FromRow)]
struct TemplateColumnRow {
    template_id: Uuid,
    name: String,
    is_complete: bool,
}

#[derive(FromRow)]
struct BoardLayoutColumnRow {
    board_id: Uuid,
    board_name: String,
    project_id: Uuid,
    project_name: String,
    column_name: String,
    is_complete: bool,
}

const LIST_TEMPLATES_SQL: &str = "SELECT id, name, created_by, created_at
FROM board_column_templates
WHERE space_id = $1
ORDER BY lower(name) ASC, created_at ASC";

const LIST_TEMPLATE_COLUMNS_SQL: &str = "SELECT c.template_id, c.name, c.is_complete
FROM board_column_template_columns c
JOIN board_column_templates t ON t.id = c.template_id
WHERE t.space_id = $1
ORDER BY c.template_id, c.position ASC";

const LIST_BOARD_LAYOUTS_SQL: &str = "SELECT
    b.id AS board_id,
    b.name AS board_name,
    p.id AS project_id,
    p.name AS project_name,
    c.name AS column_name,
    c.is_complete
FROM boards b
JOIN projects p ON p.id = b.project_id
JOIN project_members pm ON pm.project_id = p.id AND pm.user_id = $2
JOIN board_columns c ON c.board_id = b.id
WHERE p.space_id = $1 AND p.archived_at IS NULL
ORDER BY lower(p.name) ASC, p.id ASC, b.is_initial DESC, lower(b.name) ASC, b.id ASC, c.position ASC";

pub(super) async fn list(
    pool: &PgPool,
    scope: SpaceAccess,
) -> Result<SpaceColumnTemplates, ProjectFailure> {
    let mut tx = access::in_space(pool, scope).await?;
    let role = access::space_role(&mut tx, scope).await?;
    let templates = load_templates(&mut tx, scope, role).await?;
    let boards = load_board_layouts(&mut tx, scope).await?;
    access::commit(tx).await?;
    Ok(SpaceColumnTemplates { templates, boards })
}

async fn load_templates(
    tx: &mut Write,
    scope: SpaceAccess,
    role: SpaceRole,
) -> Result<Vec<ColumnTemplateView>, ProjectFailure> {
    let headers: Vec<TemplateRow> = sqlx::query_as(LIST_TEMPLATES_SQL)
        .bind(scope.space)
        .fetch_all(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("list column templates"))?;
    let cols: Vec<TemplateColumnRow> = sqlx::query_as(LIST_TEMPLATE_COLUMNS_SQL)
        .bind(scope.space)
        .fetch_all(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("list column template columns"))?;
    Ok(assemble_templates(headers, cols, scope.actor, role))
}

const fn can_delete_template(role: SpaceRole, created_by: Option<Uuid>, actor: Uuid) -> bool {
    if matches!(role, SpaceRole::Observer) {
        return false;
    }
    role.manages_settings()
        || match created_by {
            Some(owner) => owner.as_u128() == actor.as_u128(),
            None => false,
        }
}

fn assemble_templates(
    headers: Vec<TemplateRow>,
    cols: Vec<TemplateColumnRow>,
    actor: Uuid,
    role: SpaceRole,
) -> Vec<ColumnTemplateView> {
    let mut by_template = HashMap::new();
    for col in cols {
        by_template
            .entry(col.template_id)
            .or_insert_with(Vec::new)
            .push(ColumnSpec {
                name: col.name,
                is_complete: col.is_complete,
            });
    }
    headers
        .into_iter()
        .map(|row| ColumnTemplateView {
            id: row.id,
            name: row.name,
            columns: by_template.remove(&row.id).unwrap_or_default(),
            can_delete: can_delete_template(role, row.created_by, actor),
            created_at: row.created_at,
        })
        .collect()
}

async fn load_board_layouts(
    tx: &mut Write,
    scope: SpaceAccess,
) -> Result<Vec<BoardLayoutView>, ProjectFailure> {
    let rows: Vec<BoardLayoutColumnRow> = sqlx::query_as(LIST_BOARD_LAYOUTS_SQL)
        .bind(scope.space)
        .bind(scope.actor)
        .fetch_all(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("list visible board layouts"))?;
    Ok(group_board_layouts(rows))
}

fn group_board_layouts(rows: Vec<BoardLayoutColumnRow>) -> Vec<BoardLayoutView> {
    let mut layouts: Vec<BoardLayoutView> = Vec::new();
    for row in rows {
        match layouts
            .last_mut()
            .filter(|layout| layout.board_id == row.board_id)
        {
            Some(last) => last.columns.push(ColumnSpec {
                name: row.column_name,
                is_complete: row.is_complete,
            }),
            None => layouts.push(new_board_layout(row)),
        }
    }
    layouts
}

fn new_board_layout(row: BoardLayoutColumnRow) -> BoardLayoutView {
    BoardLayoutView {
        board_id: row.board_id,
        board_name: row.board_name,
        project_id: row.project_id,
        project_name: row.project_name,
        columns: vec![ColumnSpec {
            name: row.column_name,
            is_complete: row.is_complete,
        }],
    }
}

pub(super) async fn create(
    pool: &PgPool,
    scope: SpaceAccess,
    input: CreateColumnTemplate,
) -> Result<ColumnTemplateView, ProjectFailure> {
    let name = validate_template_name(&input.name)?;
    let columns = dedupe_specs(validate_column_specs(input.columns)?);
    let mut tx = access::in_space(pool, scope).await?;
    ensure_can_create(&mut tx, scope).await?;
    let id = Uuid::new_v4();
    let created_at = insert_template_header(&mut tx, id, scope, &name).await?;
    insert_template_columns(&mut tx, id, &columns).await?;
    access::commit(tx).await?;
    Ok(ColumnTemplateView {
        id,
        name,
        columns,
        can_delete: true,
        created_at,
    })
}

fn dedupe_specs(specs: Vec<ColumnSpec>) -> Vec<ColumnSpec> {
    let mut seen = HashSet::new();
    specs
        .into_iter()
        .filter(|spec| seen.insert(spec.name.to_lowercase()))
        .collect()
}

const PROJECT_ADMIN_SQL: &str = "SELECT EXISTS(
    SELECT 1 FROM project_members pm
    JOIN projects p ON p.id = pm.project_id
    WHERE pm.space_id = $1 AND pm.user_id = $2
      AND pm.role = 'administrator' AND p.archived_at IS NULL
)";

async fn ensure_can_create(tx: &mut Write, scope: SpaceAccess) -> Result<(), ProjectFailure> {
    let role = access::space_role(tx, scope).await?;
    if matches!(role, SpaceRole::Observer) {
        return Err(ProjectFailure::TemplateManagementRequired);
    }
    if role.manages_settings() {
        return Ok(());
    }
    let project_admin: bool = sqlx::query_scalar(PROJECT_ADMIN_SQL)
        .bind(scope.space)
        .bind(scope.actor)
        .fetch_one(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("check template creation access"))?;
    if project_admin {
        Ok(())
    } else {
        Err(ProjectFailure::TemplateManagementRequired)
    }
}

async fn insert_template_header(
    tx: &mut Write,
    id: Uuid,
    scope: SpaceAccess,
    name: &str,
) -> Result<OffsetDateTime, ProjectFailure> {
    sqlx::query_scalar(
        "INSERT INTO board_column_templates (id, space_id, name, created_by)
         VALUES ($1, $2, $3, $4)
         RETURNING created_at",
    )
    .bind(id)
    .bind(scope.space)
    .bind(name)
    .bind(scope.actor)
    .fetch_one(&mut **tx)
    .await
    .map_err(map_template_write_error)
}

async fn insert_template_columns(
    tx: &mut Write,
    template_id: Uuid,
    columns: &[ColumnSpec],
) -> Result<(), ProjectFailure> {
    let names: Vec<&str> = columns.iter().map(|col| col.name.as_str()).collect();
    let complete: Vec<bool> = columns.iter().map(|col| col.is_complete).collect();
    let _ = sqlx::query(
        "INSERT INTO board_column_template_columns (template_id, position, name, is_complete)
         SELECT $1, (ordinal - 1)::integer, name, done
         FROM unnest($2::text[], $3::bool[]) WITH ORDINALITY AS ordered(name, done, ordinal)",
    )
    .bind(template_id)
    .bind(names)
    .bind(complete)
    .execute(&mut **tx)
    .await
    .map_err(project_write_error("insert column template columns"))?;
    Ok(())
}

fn map_template_write_error(error: sqlx::Error) -> ProjectFailure {
    if let Some(db) = error.as_database_error()
        && db.code().as_deref() == Some("23505")
        && db.constraint() == Some("board_column_templates_space_name_idx")
    {
        return ProjectFailure::TemplateNameTaken;
    }
    project_write_error("insert column template")(error)
}

pub(super) async fn delete(
    pool: &PgPool,
    scope: SpaceAccess,
    template_id: Uuid,
) -> Result<(), ProjectFailure> {
    let mut tx = access::in_space(pool, scope).await?;
    let role = access::space_role(&mut tx, scope).await?;
    let created_by = load_template_owner(&mut tx, scope.space, template_id).await?;
    if !can_delete_template(role, created_by, scope.actor) {
        return Err(ProjectFailure::TemplateManagementRequired);
    }
    let _ = sqlx::query("DELETE FROM board_column_templates WHERE id = $1 AND space_id = $2")
        .bind(template_id)
        .bind(scope.space)
        .execute(&mut *tx)
        .await
        .map_err(ProjectFailure::storage("delete column template"))?;
    access::commit(tx).await
}

async fn load_template_owner(
    tx: &mut Write,
    space: Uuid,
    template_id: Uuid,
) -> Result<Option<Uuid>, ProjectFailure> {
    sqlx::query_scalar(
        "SELECT created_by FROM board_column_templates WHERE id = $1 AND space_id = $2",
    )
    .bind(template_id)
    .bind(space)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("load column template owner"))?
    .ok_or(ProjectFailure::TemplateUnavailable)
}
