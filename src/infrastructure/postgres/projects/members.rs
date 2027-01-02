use super::{super::models::project_member::ProjectMemberRow, access::Write};
use crate::infrastructure::postgres::inbox_dispatch::team::{
    MembershipNotice, MembershipScope, membership_changed,
};
use crate::{
    ProjectRole, UserProfile,
    application::projects::{MemberChange, MemberView, ProjectAccess, ProjectFailure},
};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(FromRow)]
struct ListedMember {
    #[sqlx(flatten)]
    membership: ProjectMemberRow,
    name: String,
    login: String,
    avatar_url: Option<String>,
    is_active: bool,
    is_bot: bool,
}

impl ListedMember {
    fn into_view(self) -> MemberView {
        MemberView {
            id: self.membership.id,
            space_id: self.membership.space_id,
            project_id: self.membership.project_id,
            user_id: self.membership.user_id,
            name: self.name,
            login: self.login,
            avatar_url: self.avatar_url,
            is_active: self.is_active,
            is_bot: self.is_bot,
            role: self.membership.role,
            joined_at: self.membership.joined_at,
        }
    }
}

pub(super) async fn list(
    pool: &PgPool,
    access: ProjectAccess,
    query: Option<&str>,
) -> Result<Vec<MemberView>, ProjectFailure> {
    let mut tx = super::access::shared(pool, access).await?;
    let rows = sqlx::query_as::<_, ListedMember>(
        "SELECT m.*, u.name, u.login, u.avatar_url, u.is_active, u.is_bot FROM project_members m JOIN users u ON u.id=m.user_id
        WHERE m.space_id=$1 AND m.project_id=$2 AND ($3::text IS NULL OR strpos(lower(u.name),lower($3))>0 OR strpos(lower(u.login),lower($3))>0) ORDER BY m.joined_at,m.id",
    )
    .bind(access.scope.space)
    .bind(access.project)
    .bind(query)
    .fetch_all(&mut *tx)
    .await
    .map_err(ProjectFailure::storage("list project members"))?;
    super::access::commit(tx).await?;
    Ok(rows.into_iter().map(ListedMember::into_view).collect())
}

pub(super) async fn apply(
    tx: &mut Write,
    access: ProjectAccess,
    change: MemberChange,
) -> Result<Option<Uuid>, ProjectFailure> {
    match change {
        MemberChange::Add { login, role } => add(tx, access, &login, role).await.map(Some),
        MemberChange::Change { user, role } => {
            change_role(tx, access, user, role).await?;
            Ok(None)
        }
        MemberChange::Remove { user } => {
            remove(tx, access, user).await?;
            Ok(Some(user))
        }
    }
}

async fn change_role(
    tx: &mut Write,
    access: ProjectAccess,
    user: Uuid,
    role: ProjectRole,
) -> Result<(), ProjectFailure> {
    let old_role = read_member_role(tx, access.project, user).await?;
    let _ = sqlx::query("UPDATE project_members SET role=$3 WHERE project_id=$1 AND user_id=$2")
        .bind(access.project)
        .bind(user)
        .bind(role.as_str())
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("update project member role"))?;
    if old_role != role.as_str() {
        notify_project(tx, access, MemberEvent::RoleChanged(user, role.as_str())).await?;
    }
    Ok(())
}

async fn read_member_role(
    tx: &mut Write,
    project: Uuid,
    user: Uuid,
) -> Result<String, ProjectFailure> {
    sqlx::query_scalar(
        "SELECT role FROM project_members WHERE project_id=$1 AND user_id=$2 FOR UPDATE",
    )
    .bind(project)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("read project member role"))?
    .ok_or(ProjectFailure::ProjectMemberUnavailable)
}

const fn require_member(affected: u64) -> Result<(), ProjectFailure> {
    if affected == 0 {
        Err(ProjectFailure::ProjectMemberUnavailable)
    } else {
        Ok(())
    }
}

async fn remove(tx: &mut Write, access: ProjectAccess, user: Uuid) -> Result<(), ProjectFailure> {
    let deleted = sqlx::query("DELETE FROM project_members WHERE project_id=$1 AND user_id=$2")
        .bind(access.project)
        .bind(user)
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("remove project member"))?;
    require_member(deleted.rows_affected())?;
    notify_project(tx, access, MemberEvent::Revoked(user)).await
}

async fn add(
    tx: &mut Write,
    access: ProjectAccess,
    login: &str,
    role: ProjectRole,
) -> Result<Uuid, ProjectFailure> {
    let user = active_member(tx, access.scope.space, login).await?;
    let inserted = sqlx::query(
        "INSERT INTO project_members(space_id,project_id,user_id,role) VALUES($1,$2,$3,$4)
        ON CONFLICT(project_id,user_id) DO NOTHING",
    )
    .bind(access.scope.space)
    .bind(access.project)
    .bind(user)
    .bind(role.as_str())
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("add project member"))?;
    if inserted.rows_affected() == 0 {
        return Err(ProjectFailure::AlreadyMember);
    }
    notify_project(tx, access, MemberEvent::Added(user, role.as_str())).await?;
    Ok(user)
}

enum MemberEvent<'role> {
    Added(Uuid, &'role str),
    RoleChanged(Uuid, &'role str),
    Revoked(Uuid),
}

impl<'role> MemberEvent<'role> {
    fn into_notice(self, access: ProjectAccess) -> MembershipNotice<'role> {
        let (subject, event, new_role) = match self {
            Self::Added(user, role) => (user, "member_added", Some(role)),
            Self::RoleChanged(user, role) => (user, "role_changed", Some(role)),
            Self::Revoked(user) => (user, "access_revoked", None),
        };
        MembershipNotice {
            actor: access.scope.actor,
            space_id: access.scope.space,
            project_ids: vec![access.project],
            scope_kind: MembershipScope::ProjectOnly,
            subject,
            event,
            new_role,
        }
    }
}

async fn notify_project(
    tx: &mut Write,
    access: ProjectAccess,
    change: MemberEvent<'_>,
) -> Result<(), ProjectFailure> {
    membership_changed(tx, &change.into_notice(access))
        .await
        .map_err(ProjectFailure::storage("notify project membership change"))
}

async fn active_member(tx: &mut Write, space: Uuid, login: &str) -> Result<Uuid, ProjectFailure> {
    let canonical = UserProfile::canonical_login(login)
        .map_err(|_invalid| ProjectFailure::SpaceMemberUnavailable)?;
    sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN space_members m ON m.user_id=u.id
        WHERE m.space_id=$1 AND u.login=$2 AND u.is_active FOR SHARE OF u",
    )
    .bind(space)
    .bind(canonical)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("find active space member"))?
    .ok_or(ProjectFailure::SpaceMemberUnavailable)
}
