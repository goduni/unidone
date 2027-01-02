use super::access::{Write, management, member_role};
use super::rows::CandidateRow;
use crate::infrastructure::postgres::inbox_dispatch::team::{
    MembershipNotice, MembershipScope, membership_changed,
};
use crate::{
    SpaceRole, UserProfile,
    application::spaces::{
        BatchAddOutcome, BatchAddition, MemberCandidate, SpaceAccess, SpaceFailure, StarterProject,
    },
};
use sqlx::PgPool;
use std::collections::BTreeSet;
use uuid::Uuid;

type StarterList = Result<Vec<StarterProject>, SpaceFailure>;
type LoginList = Result<Vec<String>, SpaceFailure>;

const CANDIDATES_SQL: &str = "SELECT u.id, u.name, u.login, u.avatar_url, u.is_bot
     FROM users u
     WHERE u.is_active
       AND NOT EXISTS (
           SELECT FROM space_members m
           WHERE m.space_id = $1 AND m.user_id = u.id
       )
       AND (
           $2::text IS NULL
           OR strpos(lower(u.name), lower($2)) > 0
           OR strpos(lower(u.login), lower($2)) > 0
       )
     ORDER BY u.is_bot ASC, lower(u.name), u.login
     LIMIT $3";

const STARTER_CHECK_SQL: &str = "SELECT EXISTS(
        SELECT FROM projects p
        JOIN project_members pm ON pm.project_id = p.id AND pm.space_id = p.space_id
        WHERE p.id = $1 AND p.space_id = $2 AND p.archived_at IS NULL
          AND pm.user_id = $3 AND pm.role = 'administrator'
    )";

pub(super) async fn candidates(
    pool: &PgPool,
    access: SpaceAccess,
    query: Option<&str>,
    limit: u8,
) -> Result<Vec<MemberCandidate>, SpaceFailure> {
    let (mut tx, _) = management(pool, access).await?;
    let trimmed = query.map(str::trim).filter(|text| !text.is_empty());
    let rows = sqlx::query_as::<_, CandidateRow>(CANDIDATES_SQL)
        .bind(access.space)
        .bind(trimmed)
        .bind(i64::from(limit.clamp(1, 100)))
        .fetch_all(&mut *tx)
        .await
        .map_err(SpaceFailure::storage("list space member candidates"))?;
    tx.commit()
        .await
        .map_err(SpaceFailure::storage("commit member candidates query"))?;
    Ok(rows.into_iter().map(CandidateRow::into_candidate).collect())
}

async fn active_user(tx: &mut Write, login: &str) -> Result<Uuid, SpaceFailure> {
    let canonical =
        UserProfile::canonical_login(login).map_err(|_invalid| SpaceFailure::AccountUnavailable)?;
    sqlx::query_scalar("SELECT id FROM users WHERE login=$1 AND is_active FOR SHARE")
        .bind(canonical)
        .fetch_optional(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("look up active user by login"))?
        .ok_or(SpaceFailure::AccountUnavailable)
}

pub(super) async fn add(
    pool: &PgPool,
    access: SpaceAccess,
    login: &str,
    role: SpaceRole,
) -> Result<Uuid, SpaceFailure> {
    let (mut tx, manager) = management(pool, access).await?;
    if !manager.can_assign_role(None, role) {
        return Err(SpaceFailure::OwnerRequired);
    }
    let user = active_user(&mut tx, login).await?;
    insert_member(&mut tx, access.space, user, role).await?;
    notify_space(&mut tx, access, SpaceEvent::Added(user, role.as_str())).await?;
    tx.commit()
        .await
        .map_err(SpaceFailure::storage("commit space member addition"))?;
    Ok(user)
}

pub(super) async fn add_batch(
    pool: &PgPool,
    access: SpaceAccess,
    batch: &BatchAddition<'_>,
) -> Result<BatchAddOutcome, SpaceFailure> {
    let unique = dedup_logins(batch.logins)?;
    let (mut tx, manager) = management(pool, access).await?;
    if !manager.can_assign_role(None, batch.role) {
        return Err(SpaceFailure::OwnerRequired);
    }
    let starter = validate_starter_projects(&mut tx, access, batch.projects).await?;
    let plan = BatchPlan {
        logins: &unique,
        role: batch.role,
        starter: &starter,
    };
    let outcome = apply_batch(&mut tx, access, &plan).await?;
    tx.commit()
        .await
        .map_err(SpaceFailure::storage("commit batch space member addition"))?;
    Ok(outcome)
}

struct BatchPlan<'plan> {
    logins: &'plan [String],
    role: SpaceRole,
    starter: &'plan [StarterProject],
}

fn dedup_logins(logins: &[String]) -> LoginList {
    if logins.is_empty() || logins.len() > 50 {
        return Err(SpaceFailure::InvalidMemberSelection);
    }
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::with_capacity(logins.len());
    for raw in logins {
        let canonical = UserProfile::canonical_login(raw)
            .map_err(|_invalid| SpaceFailure::AccountUnavailable)?;
        if seen.insert(canonical.clone()) {
            ordered.push(canonical);
        }
    }
    Ok(ordered)
}

async fn validate_starter_projects(
    tx: &mut Write,
    access: SpaceAccess,
    projects: &[StarterProject],
) -> StarterList {
    let mut seen = BTreeSet::new();
    let mut unique = Vec::with_capacity(projects.len());
    for project in projects {
        if !seen.insert(project.project_id) {
            continue;
        }
        verify_starter_project(tx, access, project.project_id).await?;
        unique.push(*project);
    }
    Ok(unique)
}

async fn verify_starter_project(
    tx: &mut Write,
    access: SpaceAccess,
    project_id: Uuid,
) -> Result<(), SpaceFailure> {
    let manageable: bool = sqlx::query_scalar(STARTER_CHECK_SQL)
        .bind(project_id)
        .bind(access.space)
        .bind(access.actor)
        .fetch_one(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("verify starter project permissions"))?;
    if !manageable {
        return Err(SpaceFailure::StarterProjectUnavailable);
    }
    Ok(())
}

async fn apply_batch(
    tx: &mut Write,
    access: SpaceAccess,
    plan: &BatchPlan<'_>,
) -> Result<BatchAddOutcome, SpaceFailure> {
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    for canonical in plan.logins {
        let user = active_user(tx, canonical).await?;
        if try_insert_member(tx, access.space, user, plan.role).await? {
            notify_space(tx, access, SpaceEvent::Added(user, plan.role.as_str())).await?;
            add_starter_memberships(tx, access, user, plan.starter).await?;
            added.push(user);
        } else {
            skipped.push(canonical.clone());
        }
    }
    if added.is_empty() {
        return Err(SpaceFailure::AlreadyMember);
    }
    Ok(BatchAddOutcome { added, skipped })
}

async fn add_starter_memberships(
    tx: &mut Write,
    access: SpaceAccess,
    user: Uuid,
    starter: &[StarterProject],
) -> Result<(), SpaceFailure> {
    for project in starter {
        let inserted = sqlx::query(
            "INSERT INTO project_members(space_id,project_id,user_id,role)
             VALUES($1,$2,$3,$4) ON CONFLICT(project_id,user_id) DO NOTHING",
        )
        .bind(access.space)
        .bind(project.project_id)
        .bind(user)
        .bind(project.role.as_str())
        .execute(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("add starter project member"))?;
        if inserted.rows_affected() == 1 {
            notify_starter_project(tx, access, user, *project).await?;
        }
    }
    Ok(())
}

async fn notify_starter_project(
    tx: &mut Write,
    access: SpaceAccess,
    user: Uuid,
    project: StarterProject,
) -> Result<(), SpaceFailure> {
    let notice = MembershipNotice {
        actor: access.actor,
        space_id: access.space,
        project_ids: vec![project.project_id],
        scope_kind: MembershipScope::ProjectOnly,
        subject: user,
        event: "member_added",
        new_role: Some(project.role.as_str()),
    };
    membership_changed(tx, &notice)
        .await
        .map_err(SpaceFailure::storage("notify starter project membership"))
}

async fn try_insert_member(
    tx: &mut Write,
    space: Uuid,
    user: Uuid,
    role: SpaceRole,
) -> Result<bool, SpaceFailure> {
    let inserted = sqlx::query(
        "INSERT INTO space_members(space_id,user_id,role) VALUES($1,$2,$3)
        ON CONFLICT (space_id,user_id) DO NOTHING",
    )
    .bind(space)
    .bind(user)
    .bind(role.as_str())
    .execute(&mut **tx)
    .await
    .map_err(SpaceFailure::storage("insert space member"))?;
    Ok(inserted.rows_affected() == 1)
}

async fn insert_member(
    tx: &mut Write,
    space: Uuid,
    user: Uuid,
    role: SpaceRole,
) -> Result<(), SpaceFailure> {
    if !try_insert_member(tx, space, user, role).await? {
        return Err(SpaceFailure::AlreadyMember);
    }
    Ok(())
}

pub(super) async fn change(
    pool: &PgPool,
    access: SpaceAccess,
    user: Uuid,
    role: SpaceRole,
) -> Result<(), SpaceFailure> {
    let (mut tx, manager) = management(pool, access).await?;
    let current = member_role(&mut tx, access.space, user).await?;
    if !manager.can_assign_role(current, role) {
        return Err(SpaceFailure::OwnerRequired);
    }
    let previous = current.ok_or(SpaceFailure::MemberUnavailable)?;
    update_space_role(&mut tx, access.space, user, role).await?;
    if previous != role {
        notify_space(
            &mut tx,
            access,
            SpaceEvent::RoleChanged(user, role.as_str()),
        )
        .await?;
    }
    tx.commit()
        .await
        .map_err(SpaceFailure::storage("commit space role change"))
}

pub(super) async fn remove(
    pool: &PgPool,
    access: SpaceAccess,
    user: Uuid,
) -> Result<(), SpaceFailure> {
    let (mut tx, manager) = management(pool, access).await?;
    let current = member_role(&mut tx, access.space, user)
        .await?
        .ok_or(SpaceFailure::MemberUnavailable)?;
    if !manager.manages_role(current) {
        return Err(SpaceFailure::OwnerRequired);
    }
    let affected = list_member_projects(&mut tx, access.space, user).await?;
    notify_space(&mut tx, access, SpaceEvent::Revoked(user, affected)).await?;
    delete_space_membership(&mut tx, access.space, user).await?;
    tx.commit()
        .await
        .map_err(SpaceFailure::storage("commit space member removal"))
}

enum SpaceEvent<'role> {
    Added(Uuid, &'role str),
    RoleChanged(Uuid, &'role str),
    Revoked(Uuid, Vec<Uuid>),
}

impl<'role> SpaceEvent<'role> {
    fn into_notice(self, access: SpaceAccess) -> MembershipNotice<'role> {
        let (subject, event, new_role, project_ids) = match self {
            Self::Added(user, role) => (user, "member_added", Some(role), Vec::new()),
            Self::RoleChanged(user, role) => (user, "role_changed", Some(role), Vec::new()),
            Self::Revoked(user, projects) => (user, "access_revoked", None, projects),
        };
        MembershipNotice {
            actor: access.actor,
            space_id: access.space,
            project_ids,
            scope_kind: MembershipScope::SpaceAndProjects,
            subject,
            event,
            new_role,
        }
    }
}

async fn notify_space(
    tx: &mut Write,
    access: SpaceAccess,
    change: SpaceEvent<'_>,
) -> Result<(), SpaceFailure> {
    membership_changed(tx, &change.into_notice(access))
        .await
        .map_err(SpaceFailure::storage("notify space membership change"))
}

async fn update_space_role(
    tx: &mut Write,
    space: Uuid,
    user: Uuid,
    role: SpaceRole,
) -> Result<(), SpaceFailure> {
    let _ = sqlx::query("UPDATE space_members SET role=$3 WHERE space_id=$1 AND user_id=$2")
        .bind(space)
        .bind(user)
        .bind(role.as_str())
        .execute(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("update space member role"))?;
    Ok(())
}

async fn list_member_projects(
    tx: &mut Write,
    space: Uuid,
    user: Uuid,
) -> Result<Vec<Uuid>, SpaceFailure> {
    sqlx::query_scalar("SELECT project_id FROM project_members WHERE space_id=$1 AND user_id=$2")
        .bind(space)
        .bind(user)
        .fetch_all(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("list member projects"))
}

async fn delete_space_membership(
    tx: &mut Write,
    space: Uuid,
    user: Uuid,
) -> Result<(), SpaceFailure> {
    let _ = sqlx::query("DELETE FROM project_members WHERE space_id=$1 AND user_id=$2")
        .bind(space)
        .bind(user)
        .execute(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("remove project memberships"))?;
    let _ = sqlx::query("DELETE FROM space_members WHERE space_id=$1 AND user_id=$2")
        .bind(space)
        .bind(user)
        .execute(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("remove space member"))?;
    Ok(())
}
