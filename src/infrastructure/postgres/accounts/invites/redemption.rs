use crate::{
    application::{
        auth::{
            AcceptedInvite, AccountRole, AuthError, InvitePreview, InvitePreviewSpace,
            InviteProject, RegistrationMode,
        },
        events::LiveHub,
    },
    infrastructure::postgres::{
        accounts::load_registration_mode_override,
        cleanup_queue::Tx,
        inbox_dispatch::team::{MembershipNotice, MembershipScope, membership_changed},
    },
};
use sha2::{Digest as _, Sha256};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

const BOOTSTRAP_LOCK_KEY: i64 = 78_912_345;

type RegistrationOutcome = Result<(AccountRole, Option<ConsumedInvite>), AuthError>;
type GrantedMembership = Result<Option<(Uuid, Vec<Uuid>)>, AuthError>;
type SpaceScope = Result<(Uuid, String, String), AuthError>;
type CodeDigest = Result<Vec<u8>, AuthError>;
type AcceptTxOutcome = Result<(AcceptedInvite, Vec<Uuid>), AuthError>;

#[derive(FromRow)]
pub(in crate::infrastructure::postgres::accounts) struct ConsumedInvite {
    pub id: Uuid,
    pub created_by: Uuid,
    pub space_id: Option<Uuid>,
    pub space_role: Option<String>,
}

#[derive(FromRow)]
struct PreviewRow {
    id: Uuid,
    label: String,
    space_id: Option<Uuid>,
    space_name: Option<String>,
    space_role: Option<String>,
}

#[derive(FromRow)]
struct AcceptRow {
    id: Uuid,
    created_by: Uuid,
    space_id: Option<Uuid>,
    space_name: Option<String>,
    space_role: Option<String>,
}

#[derive(FromRow)]
struct ActiveInviteProject {
    project_id: Uuid,
    project_key: String,
    project_name: String,
    role: String,
}

struct GrantContext<'role> {
    invite_id: Uuid,
    inviter: Uuid,
    space_id: Uuid,
    space_role: &'role str,
    user_id: Uuid,
}

pub(in crate::infrastructure::postgres::accounts) async fn authorize_registration(
    tx: &mut Tx,
    env_mode: RegistrationMode,
    invite_code: Option<&str>,
) -> RegistrationOutcome {
    if !lock_and_check_existing_users(tx).await? {
        return Ok((AccountRole::Admin, None));
    }
    let effective = load_registration_mode_override(&mut **tx)
        .await
        .map_err(AuthError::internal("load registration mode override"))?
        .unwrap_or(env_mode);
    let trimmed = invite_code.map(str::trim).filter(|code| !code.is_empty());
    match (effective, trimmed) {
        (RegistrationMode::Open | RegistrationMode::Invite, Some(code)) => {
            Ok((AccountRole::Standard, Some(consume_invite(tx, code).await?)))
        }
        (RegistrationMode::Open, None) => Ok((AccountRole::Standard, None)),
        (RegistrationMode::Invite, None) => Err(AuthError::InvalidInvite),
        (RegistrationMode::Closed, _) => Err(AuthError::RegistrationClosed),
    }
}

async fn lock_and_check_existing_users(tx: &mut Tx) -> Result<bool, AuthError> {
    let _ = sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(BOOTSTRAP_LOCK_KEY)
        .execute(&mut **tx)
        .await
        .map_err(AuthError::internal("lock bootstrap registration"))?;
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM users)")
        .fetch_one(&mut **tx)
        .await
        .map_err(AuthError::internal("check bootstrap state"))
}

async fn consume_invite(tx: &mut Tx, code: &str) -> Result<ConsumedInvite, AuthError> {
    let digest = Sha256::digest(code.as_bytes());
    sqlx::query_as::<_, ConsumedInvite>(CONSUME_INVITE)
        .bind(digest.as_slice())
        .fetch_optional(&mut **tx)
        .await
        .map_err(AuthError::internal("consume registration invite"))?
        .ok_or(AuthError::InvalidInvite)
}

pub(in crate::infrastructure::postgres::accounts) async fn apply_registration_invite(
    tx: &mut Tx,
    user_id: Uuid,
    invite: &ConsumedInvite,
) -> GrantedMembership {
    let (Some(space_id), Some(space_role)) = (invite.space_id, invite.space_role.as_deref()) else {
        return Ok(None);
    };
    let grant = GrantContext {
        invite_id: invite.id,
        inviter: invite.created_by,
        space_id,
        space_role,
        user_id,
    };
    let (_, projects_added) = grant_invite_memberships(tx, &grant).await?;
    Ok(Some((space_id, projects_added)))
}

pub(in crate::infrastructure::postgres::accounts) async fn preview(
    pool: &PgPool,
    code: &str,
) -> Result<InvitePreview, AuthError> {
    let digest = hash_code(code)?;
    let row = sqlx::query_as::<_, PreviewRow>(PREVIEW_INVITE)
        .bind(digest.as_slice())
        .fetch_optional(pool)
        .await
        .map_err(AuthError::internal("preview registration invite"))?
        .ok_or(AuthError::InvalidInvite)?;
    let space = load_preview_space(pool, &row).await?;
    Ok(InvitePreview {
        label: row.label,
        space,
    })
}

async fn load_preview_space(
    pool: &PgPool,
    row: &PreviewRow,
) -> Result<Option<InvitePreviewSpace>, AuthError> {
    let (Some(id), Some(name), Some(role)) =
        (row.space_id, row.space_name.clone(), row.space_role.clone())
    else {
        return Ok(None);
    };
    let projects = load_preview_projects(pool, row.id).await?;
    Ok(Some(InvitePreviewSpace {
        id,
        name,
        role,
        projects,
    }))
}

async fn load_preview_projects(
    pool: &PgPool,
    invite_id: Uuid,
) -> Result<Vec<InviteProject>, AuthError> {
    let rows = sqlx::query_as::<_, ActiveInviteProject>(ACTIVE_INVITE_PROJECTS)
        .bind(invite_id)
        .fetch_all(pool)
        .await
        .map_err(AuthError::internal("load preview invite projects"))?;
    Ok(rows
        .into_iter()
        .map(|project| InviteProject {
            project_id: project.project_id,
            project_key: project.project_key,
            project_name: project.project_name,
            role: project.role,
        })
        .collect())
}

pub(in crate::infrastructure::postgres::accounts) async fn accept(
    pool: &PgPool,
    events: &LiveHub,
    actor: Uuid,
    code: &str,
) -> Result<AcceptedInvite, AuthError> {
    let digest = hash_code(code)?;
    verify_active_human(pool, actor).await?;
    let (accepted, added_projects) = accept_in_tx(pool, actor, &digest).await?;
    if !accepted.already_member {
        broadcast_accepted(events, actor, accepted.space_id, &added_projects);
    }
    Ok(accepted)
}

async fn accept_in_tx(pool: &PgPool, actor: Uuid, digest: &[u8]) -> AcceptTxOutcome {
    let mut tx = pool
        .begin()
        .await
        .map_err(AuthError::internal("begin accept invite"))?;
    let row = lock_accept_row(&mut tx, digest).await?;
    let meta = (row.id, row.created_by);
    let scope = require_space_scope(row.space_id, row.space_name, row.space_role)?;
    let outcome = finish_accept(&mut tx, meta, scope, actor).await?;
    tx.commit()
        .await
        .map_err(AuthError::internal("commit accept invite"))?;
    Ok(outcome)
}

async fn finish_accept(
    tx: &mut Tx,
    meta: (Uuid, Uuid),
    scope: (Uuid, String, String),
    actor: Uuid,
) -> AcceptTxOutcome {
    let (space_id, space_name, space_role) = scope;
    let grant = GrantContext {
        invite_id: meta.0,
        inviter: meta.1,
        space_id,
        space_role: &space_role,
        user_id: actor,
    };
    let (granted_any, added_projects) = apply_accept_grant(tx, &grant).await?;
    let accepted = AcceptedInvite {
        space_id,
        space_name,
        role: space_role,
        projects_added: added_projects.len(),
        already_member: !granted_any,
    };
    Ok((accepted, added_projects))
}

async fn apply_accept_grant(
    tx: &mut Tx,
    grant: &GrantContext<'_>,
) -> Result<(bool, Vec<Uuid>), AuthError> {
    let (space_added, added_projects) = grant_invite_memberships(tx, grant).await?;
    let granted_any = space_added || !added_projects.is_empty();
    if granted_any {
        increment_uses(tx, grant.invite_id).await?;
    }
    Ok((granted_any, added_projects))
}

async fn verify_active_human(pool: &PgPool, actor: Uuid) -> Result<(), AuthError> {
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM users WHERE id = $1 AND is_active AND NOT is_bot)",
    )
    .bind(actor)
    .fetch_one(pool)
    .await
    .map_err(AuthError::internal("verify invite acceptor"))?;
    if active {
        Ok(())
    } else {
        Err(AuthError::Unauthorized)
    }
}

async fn lock_accept_row(tx: &mut Tx, digest: &[u8]) -> Result<AcceptRow, AuthError> {
    sqlx::query_as::<_, AcceptRow>(LOCK_ACTIVE_INVITE)
        .bind(digest)
        .fetch_optional(&mut **tx)
        .await
        .map_err(AuthError::internal("lock registration invite"))?
        .ok_or(AuthError::InvalidInvite)
}

fn require_space_scope(
    space_id: Option<Uuid>,
    space_name: Option<String>,
    space_role: Option<String>,
) -> SpaceScope {
    match (space_id, space_name, space_role) {
        (Some(id), Some(name), Some(role)) => Ok((id, name, role)),
        _ => Err(AuthError::InvalidInviteInput(
            "code",
            "This invite is only for registering a new account.",
        )),
    }
}

async fn increment_uses(tx: &mut Tx, invite_id: Uuid) -> Result<(), AuthError> {
    let _ =
        sqlx::query("UPDATE registration_invites SET uses_count = uses_count + 1 WHERE id = $1")
            .bind(invite_id)
            .execute(&mut **tx)
            .await
            .map_err(AuthError::internal("increment invite uses"))?;
    Ok(())
}

fn broadcast_accepted(events: &LiveHub, actor: Uuid, space_id: Uuid, projects: &[Uuid]) {
    events.user_membership_changed(actor);
    events.space_changed(space_id);
    for &project_id in projects {
        events.project_changed(space_id, project_id);
    }
    events.inbox_changed(actor);
}

fn hash_code(code: &str) -> CodeDigest {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err(AuthError::InvalidInvite);
    }
    Ok(Sha256::digest(trimmed.as_bytes()).to_vec())
}

async fn grant_invite_memberships(
    tx: &mut Tx,
    grant: &GrantContext<'_>,
) -> Result<(bool, Vec<Uuid>), AuthError> {
    let space_added = grant_space_membership(tx, grant).await?;
    let projects_added = grant_project_memberships(tx, grant).await?;
    Ok((space_added, projects_added))
}

async fn grant_space_membership(tx: &mut Tx, grant: &GrantContext<'_>) -> Result<bool, AuthError> {
    let inserted = sqlx::query(
        "INSERT INTO space_members (space_id, user_id, role) VALUES ($1, $2, $3)
         ON CONFLICT (space_id, user_id) DO NOTHING",
    )
    .bind(grant.space_id)
    .bind(grant.user_id)
    .bind(grant.space_role)
    .execute(&mut **tx)
    .await
    .map_err(AuthError::internal("add invited space member"))?;
    if inserted.rows_affected() != 1 {
        return Ok(false);
    }
    notify_space_grant(tx, grant).await?;
    Ok(true)
}

async fn notify_space_grant(tx: &mut Tx, grant: &GrantContext<'_>) -> Result<(), AuthError> {
    let notice = MembershipNotice {
        actor: grant.inviter,
        space_id: grant.space_id,
        project_ids: Vec::new(),
        scope_kind: MembershipScope::SpaceAndProjects,
        subject: grant.user_id,
        event: "member_added",
        new_role: Some(grant.space_role),
    };
    membership_changed(tx, &notice)
        .await
        .map_err(AuthError::internal("notify invited space membership"))
}

async fn grant_project_memberships(
    tx: &mut Tx,
    grant: &GrantContext<'_>,
) -> Result<Vec<Uuid>, AuthError> {
    let projects = sqlx::query_as::<_, ActiveInviteProject>(ACTIVE_INVITE_PROJECTS)
        .bind(grant.invite_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(AuthError::internal("load invite starter projects"))?;
    let mut added = Vec::new();
    for project in projects {
        if insert_invited_project(tx, grant, &project).await? {
            added.push(project.project_id);
        }
    }
    Ok(added)
}

async fn insert_invited_project(
    tx: &mut Tx,
    grant: &GrantContext<'_>,
    project: &ActiveInviteProject,
) -> Result<bool, AuthError> {
    let inserted = sqlx::query(
        "INSERT INTO project_members (space_id, project_id, user_id, role)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (project_id, user_id) DO NOTHING",
    )
    .bind(grant.space_id)
    .bind(project.project_id)
    .bind(grant.user_id)
    .bind(&project.role)
    .execute(&mut **tx)
    .await
    .map_err(AuthError::internal("add invited project member"))?;
    if inserted.rows_affected() != 1 {
        return Ok(false);
    }
    notify_project_grant(tx, grant, project).await?;
    Ok(true)
}

async fn notify_project_grant(
    tx: &mut Tx,
    grant: &GrantContext<'_>,
    project: &ActiveInviteProject,
) -> Result<(), AuthError> {
    let notice = MembershipNotice {
        actor: grant.inviter,
        space_id: grant.space_id,
        project_ids: vec![project.project_id],
        scope_kind: MembershipScope::ProjectOnly,
        subject: grant.user_id,
        event: "member_added",
        new_role: Some(&project.role),
    };
    membership_changed(tx, &notice)
        .await
        .map_err(AuthError::internal("notify invited project membership"))
}

const CONSUME_INVITE: &str = "UPDATE registration_invites
    SET uses_count = uses_count + 1
    WHERE code_hash = $1
      AND revoked_at IS NULL
      AND (expires_at IS NULL OR expires_at > now())
      AND (max_uses IS NULL OR uses_count < max_uses)
    RETURNING id, created_by, space_id, space_role";

const PREVIEW_INVITE: &str = "SELECT i.id, i.label, i.space_id, s.name AS space_name, i.space_role
    FROM registration_invites i
    LEFT JOIN spaces s ON s.id = i.space_id
    WHERE i.code_hash = $1
      AND i.revoked_at IS NULL
      AND (i.expires_at IS NULL OR i.expires_at > now())
      AND (i.max_uses IS NULL OR i.uses_count < i.max_uses)";

const LOCK_ACTIVE_INVITE: &str =
    "SELECT i.id, i.created_by, i.space_id, s.name AS space_name, i.space_role
     FROM registration_invites i
     LEFT JOIN spaces s ON s.id = i.space_id
     WHERE i.code_hash = $1
       AND i.revoked_at IS NULL
       AND (i.expires_at IS NULL OR i.expires_at > now())
       AND (i.max_uses IS NULL OR i.uses_count < i.max_uses)
     FOR UPDATE OF i";

const ACTIVE_INVITE_PROJECTS: &str =
    "SELECT ip.project_id, p.key AS project_key, p.name AS project_name, ip.project_role AS role
     FROM registration_invite_projects ip
     JOIN projects p ON p.id = ip.project_id AND p.space_id = ip.space_id
     WHERE ip.invite_id = $1 AND p.archived_at IS NULL
     ORDER BY p.key, p.id";
