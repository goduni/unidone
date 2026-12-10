mod redemption;

use crate::{
    SpaceRole,
    application::auth::{
        AuthError, InviteProject, IssuedInvite, RegistrationInvite, ValidatedInvite,
        ValidatedInviteScope,
    },
    infrastructure::postgres::cleanup_queue::Tx,
};
pub(super) use redemption::{
    AccountPrivilege, ConsumedInvite, accept, apply_registration_invite, authorize_registration,
    preview,
};
use sha2::{Digest as _, Sha256};
use sqlx::{FromRow, PgPool};
use std::collections::BTreeMap;
use time::OffsetDateTime;
use uuid::Uuid;

type InviteProjectMap = BTreeMap<Uuid, Vec<InviteProject>>;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum ManagerScope {
    ServerAdmin,
    SpaceManager,
    Denied,
}

#[derive(FromRow)]
struct InviteRow {
    id: Uuid,
    label: String,
    max_uses: Option<i32>,
    uses_count: i32,
    expires_at: Option<OffsetDateTime>,
    revoked_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
    space_id: Option<Uuid>,
    space_name: Option<String>,
    space_role: Option<String>,
}

#[derive(FromRow)]
struct InviteProjectRow {
    invite_id: Uuid,
    project_id: Uuid,
    project_key: String,
    project_name: String,
    role: String,
}

pub(super) async fn has_users(pool: &PgPool) -> Result<bool, AuthError> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM users)")
        .fetch_one(pool)
        .await
        .map_err(AuthError::internal("check existing users"))
}

pub(super) async fn list(
    pool: &PgPool,
    actor: Uuid,
    space_filter: Option<Uuid>,
) -> Result<Vec<RegistrationInvite>, AuthError> {
    let rows = match space_filter {
        Some(space_id) => list_for_space(pool, actor, space_id).await?,
        None => list_for_actor(pool, actor).await?,
    };
    attach_projects(pool, rows).await
}

async fn list_for_space(
    pool: &PgPool,
    actor: Uuid,
    space_id: Uuid,
) -> Result<Vec<InviteRow>, AuthError> {
    let allowed: bool = sqlx::query_scalar(CAN_LIST_SPACE_INVITES)
        .bind(actor)
        .bind(space_id)
        .fetch_one(pool)
        .await
        .map_err(AuthError::internal("check space invite list permission"))?;
    if !allowed {
        return Err(AuthError::InviteForbidden);
    }
    sqlx::query_as::<_, InviteRow>(LIST_SPACE_INVITES)
        .bind(space_id)
        .fetch_all(pool)
        .await
        .map_err(AuthError::internal("list space registration invites"))
}

async fn list_for_actor(pool: &PgPool, actor: Uuid) -> Result<Vec<InviteRow>, AuthError> {
    match manager_scope(pool, actor).await? {
        ManagerScope::Denied => Err(AuthError::InviteForbidden),
        ManagerScope::ServerAdmin => sqlx::query_as::<_, InviteRow>(LIST_ALL_INVITES)
            .fetch_all(pool)
            .await
            .map_err(AuthError::internal("list registration invites")),
        ManagerScope::SpaceManager => sqlx::query_as::<_, InviteRow>(LIST_OWN_INVITES)
            .bind(actor)
            .fetch_all(pool)
            .await
            .map_err(AuthError::internal("list registration invites")),
    }
}

async fn attach_projects(
    pool: &PgPool,
    rows: Vec<InviteRow>,
) -> Result<Vec<RegistrationInvite>, AuthError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut by_invite = load_invite_project_map(pool, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let projects = by_invite.remove(&row.id).unwrap_or_default();
            row_to_invite(row, projects)
        })
        .collect())
}

async fn load_invite_project_map(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<InviteProjectMap, AuthError> {
    if ids.is_empty() {
        return Ok(InviteProjectMap::new());
    }
    let project_rows = sqlx::query_as::<_, InviteProjectRow>(LIST_INVITE_PROJECTS)
        .bind(ids)
        .fetch_all(pool)
        .await
        .map_err(AuthError::internal("list registration invite projects"))?;
    Ok(group_invite_projects(project_rows))
}

fn group_invite_projects(rows: Vec<InviteProjectRow>) -> InviteProjectMap {
    let mut by_invite = InviteProjectMap::new();
    for project in rows {
        by_invite
            .entry(project.invite_id)
            .or_default()
            .push(InviteProject {
                project_id: project.project_id,
                project_key: project.project_key,
                project_name: project.project_name,
                role: project.role,
            });
    }
    by_invite
}

fn row_to_invite(row: InviteRow, projects: Vec<InviteProject>) -> RegistrationInvite {
    RegistrationInvite {
        id: row.id,
        label: row.label,
        max_uses: row.max_uses,
        uses_count: row.uses_count,
        expires_at: row.expires_at,
        revoked_at: row.revoked_at,
        created_at: row.created_at,
        space_id: row.space_id,
        space_name: row.space_name,
        space_role: row.space_role,
        projects,
    }
}

pub(super) async fn create(
    pool: &PgPool,
    actor: Uuid,
    validated: ValidatedInvite,
) -> Result<IssuedInvite, AuthError> {
    let code = generate_code()?;
    let invite_id = insert_invite_tx(pool, actor, &validated, &code).await?;
    let row = sqlx::query_as::<_, InviteRow>(GET_INVITE_BY_ID)
        .bind(invite_id)
        .fetch_one(pool)
        .await
        .map_err(AuthError::internal("load created registration invite"))?;
    let mut invites = attach_projects(pool, vec![row]).await?;
    let invite = invites.pop().ok_or_else(|| {
        AuthError::internal("load created registration invite")(sqlx::Error::RowNotFound)
    })?;
    Ok(IssuedInvite { invite, code })
}

async fn insert_invite_tx(
    pool: &PgPool,
    actor: Uuid,
    validated: &ValidatedInvite,
    code: &str,
) -> Result<Uuid, AuthError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(AuthError::internal("begin create registration invite"))?;
    authorize_create(pool, &mut tx, actor, validated.scope.as_ref()).await?;
    let invite_id = insert_invite_row(&mut tx, actor, validated, code).await?;
    if let Some(scope) = validated.scope.as_ref() {
        insert_invite_projects(&mut tx, invite_id, scope).await?;
    }
    tx.commit()
        .await
        .map_err(AuthError::internal("commit registration invite"))?;
    Ok(invite_id)
}

async fn authorize_create(
    pool: &PgPool,
    tx: &mut Tx,
    actor: Uuid,
    scope: Option<&ValidatedInviteScope>,
) -> Result<(), AuthError> {
    if let Some(bound) = scope {
        verify_invite_scope(tx, actor, bound).await
    } else if manager_scope(pool, actor).await? == ManagerScope::ServerAdmin {
        Ok(())
    } else {
        Err(AuthError::InviteForbidden)
    }
}

async fn insert_invite_row(
    tx: &mut Tx,
    actor: Uuid,
    validated: &ValidatedInvite,
    code: &str,
) -> Result<Uuid, AuthError> {
    let digest = Sha256::digest(code.as_bytes());
    let (space_id, space_role) = validated.scope.as_ref().map_or((None, None), |scope| {
        (Some(scope.space_id), Some(scope.space_role.as_str()))
    });
    sqlx::query_scalar(INSERT_INVITE)
        .bind(actor)
        .bind(&validated.label)
        .bind(digest.as_slice())
        .bind(validated.max_uses)
        .bind(validated.expires_at)
        .bind(space_id)
        .bind(space_role)
        .fetch_one(&mut **tx)
        .await
        .map_err(AuthError::internal("create registration invite"))
}

async fn verify_invite_scope(
    tx: &mut Tx,
    actor: Uuid,
    scope: &ValidatedInviteScope,
) -> Result<(), AuthError> {
    let role_str: Option<String> = sqlx::query_scalar(VERIFY_SPACE_ROLE_SQL)
        .bind(scope.space_id)
        .bind(actor)
        .fetch_optional(&mut **tx)
        .await
        .map_err(AuthError::internal("verify invite space role"))?;
    let manager = role_str
        .as_deref()
        .and_then(SpaceRole::parse)
        .filter(|role| role.manages_settings() && role.can_assign_role(None, scope.space_role));
    if manager.is_none() {
        return Err(AuthError::InviteForbidden);
    }
    verify_invite_projects(tx, actor, scope).await
}

async fn verify_invite_projects(
    tx: &mut Tx,
    actor: Uuid,
    scope: &ValidatedInviteScope,
) -> Result<(), AuthError> {
    for project in &scope.projects {
        let manageable: bool = sqlx::query_scalar(VERIFY_PROJECT_ADMIN_SQL)
            .bind(project.project_id)
            .bind(scope.space_id)
            .bind(actor)
            .fetch_one(&mut **tx)
            .await
            .map_err(AuthError::internal("verify invite starter project"))?;
        if !manageable {
            return Err(AuthError::InvalidInviteInput(
                "projects",
                "Choose active projects you administer in the selected space.",
            ));
        }
    }
    Ok(())
}

async fn insert_invite_projects(
    tx: &mut Tx,
    invite_id: Uuid,
    scope: &ValidatedInviteScope,
) -> Result<(), AuthError> {
    for project in &scope.projects {
        let _ = sqlx::query(
            "INSERT INTO registration_invite_projects (invite_id, space_id, project_id, project_role)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(invite_id)
        .bind(scope.space_id)
        .bind(project.project_id)
        .bind(project.role.as_str())
        .execute(&mut **tx)
        .await
        .map_err(AuthError::internal("insert invite starter project"))?;
    }
    Ok(())
}

pub(super) async fn revoke(pool: &PgPool, actor: Uuid, invite_id: Uuid) -> Result<(), AuthError> {
    let scope = manager_scope(pool, actor).await?;
    let affected = match scope {
        ManagerScope::ServerAdmin => {
            execute_revoke(pool, REVOKE_ANY_INVITE, invite_id, None).await?
        }
        ManagerScope::SpaceManager => {
            execute_revoke(pool, REVOKE_MANAGED_INVITE, invite_id, Some(actor)).await?
        }
        ManagerScope::Denied => return Err(AuthError::InviteForbidden),
    };
    if affected == 0 {
        return Err(AuthError::InviteNotFound);
    }
    Ok(())
}

async fn execute_revoke(
    pool: &PgPool,
    query: &'static str,
    invite_id: Uuid,
    owner: Option<Uuid>,
) -> Result<u64, AuthError> {
    let mut statement = sqlx::query(query).bind(invite_id);
    if let Some(actor) = owner {
        statement = statement.bind(actor);
    }
    statement
        .execute(pool)
        .await
        .map(|done| done.rows_affected())
        .map_err(AuthError::internal("revoke registration invite"))
}

pub(super) async fn manager_scope(pool: &PgPool, actor: Uuid) -> Result<ManagerScope, AuthError> {
    let is_admin: Option<bool> =
        sqlx::query_scalar("SELECT is_admin FROM users WHERE id = $1 AND is_active AND NOT is_bot")
            .bind(actor)
            .fetch_optional(pool)
            .await
            .map_err(AuthError::internal("check invite permissions"))?;
    match is_admin {
        None => Ok(ManagerScope::Denied),
        Some(true) => Ok(ManagerScope::ServerAdmin),
        Some(false) => space_manager_scope(pool, actor).await,
    }
}

async fn space_manager_scope(pool: &PgPool, actor: Uuid) -> Result<ManagerScope, AuthError> {
    let manages: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT FROM space_members
            WHERE user_id = $1 AND role IN ('owner', 'administrator')
        )",
    )
    .bind(actor)
    .fetch_one(pool)
    .await
    .map_err(AuthError::internal("check space manager permissions"))?;
    Ok(if manages {
        ManagerScope::SpaceManager
    } else {
        ManagerScope::Denied
    })
}

fn generate_code() -> Result<String, AuthError> {
    let mut secret = [0_u8; 24];
    getrandom::fill(&mut secret).map_err(AuthError::internal("generate registration invite"))?;
    Ok(format!("inv_{}", hex::encode(secret)))
}

const CAN_LIST_SPACE_INVITES: &str = "SELECT EXISTS(
    SELECT FROM users u
    WHERE u.id = $1 AND u.is_active AND NOT u.is_bot AND (
        u.is_admin OR EXISTS(
            SELECT FROM space_members m
            WHERE m.space_id = $2 AND m.user_id = u.id AND m.role IN ('owner', 'administrator')
        )
    )
)";

const VERIFY_SPACE_ROLE_SQL: &str = "SELECT m.role
     FROM space_members m
     JOIN users u ON u.id = m.user_id
     WHERE m.space_id = $1 AND m.user_id = $2 AND u.is_active AND NOT u.is_bot";

const VERIFY_PROJECT_ADMIN_SQL: &str = "SELECT EXISTS(
    SELECT FROM projects p
    JOIN project_members pm ON pm.project_id = p.id AND pm.space_id = p.space_id
    WHERE p.id = $1 AND p.space_id = $2 AND p.archived_at IS NULL
      AND pm.user_id = $3 AND pm.role = 'administrator'
)";

const LIST_ALL_INVITES: &str =
    "SELECT i.id, i.label, i.max_uses, i.uses_count, i.expires_at, i.revoked_at, i.created_at,
            i.space_id, s.name AS space_name, i.space_role
     FROM registration_invites i
     LEFT JOIN spaces s ON s.id = i.space_id
     ORDER BY i.created_at DESC, i.id";

const LIST_OWN_INVITES: &str =
    "SELECT i.id, i.label, i.max_uses, i.uses_count, i.expires_at, i.revoked_at, i.created_at,
            i.space_id, s.name AS space_name, i.space_role
     FROM registration_invites i
     LEFT JOIN spaces s ON s.id = i.space_id
     WHERE i.created_by = $1
        OR i.space_id IN (
            SELECT space_id FROM space_members
            WHERE user_id = $1 AND role IN ('owner', 'administrator')
        )
     ORDER BY i.created_at DESC, i.id";

const LIST_SPACE_INVITES: &str =
    "SELECT i.id, i.label, i.max_uses, i.uses_count, i.expires_at, i.revoked_at, i.created_at,
            i.space_id, s.name AS space_name, i.space_role
     FROM registration_invites i
     LEFT JOIN spaces s ON s.id = i.space_id
     WHERE i.space_id = $1
     ORDER BY i.created_at DESC, i.id";

const GET_INVITE_BY_ID: &str =
    "SELECT i.id, i.label, i.max_uses, i.uses_count, i.expires_at, i.revoked_at, i.created_at,
            i.space_id, s.name AS space_name, i.space_role
     FROM registration_invites i
     LEFT JOIN spaces s ON s.id = i.space_id
     WHERE i.id = $1";

const LIST_INVITE_PROJECTS: &str =
    "SELECT ip.invite_id, ip.project_id, p.key AS project_key, p.name AS project_name, ip.project_role AS role
     FROM registration_invite_projects ip
     JOIN projects p ON p.id = ip.project_id AND p.space_id = ip.space_id
     WHERE ip.invite_id = ANY($1)
     ORDER BY p.key, p.id";

const INSERT_INVITE: &str =
    "INSERT INTO registration_invites (created_by, label, code_hash, max_uses, expires_at, space_id, space_role)
     VALUES ($1, $2, $3, $4, $5, $6, $7)
     RETURNING id";

const REVOKE_ANY_INVITE: &str = "UPDATE registration_invites
    SET revoked_at = COALESCE(revoked_at, now()) WHERE id = $1";

const REVOKE_MANAGED_INVITE: &str = "UPDATE registration_invites
    SET revoked_at = COALESCE(revoked_at, now())
    WHERE id = $1
      AND (
          created_by = $2
          OR space_id IN (
              SELECT space_id FROM space_members
              WHERE user_id = $2 AND role IN ('owner', 'administrator')
          )
      )";
