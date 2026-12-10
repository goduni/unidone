use super::{
    Delivery, Tx,
    channels::{TeamEvent, enqueue_team},
    deliver,
};
use serde_json::json;
use sqlx::FromRow;
use std::collections::BTreeMap;
use uuid::Uuid;

type ScopeLabels = BTreeMap<Option<Uuid>, String>;
type DeliveryMap = BTreeMap<(Uuid, Option<Uuid>), String>;

pub(in crate::infrastructure::postgres) struct MembershipNotice<'role> {
    pub actor: Uuid,
    pub space_id: Uuid,
    pub project_ids: Vec<Uuid>,
    pub scope_kind: MembershipScope,
    pub subject: Uuid,
    pub event: &'static str,
    pub new_role: Option<&'role str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::infrastructure::postgres) enum MembershipScope {
    SpaceAndProjects,
    ProjectOnly,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::infrastructure::postgres) enum ArchiveTransition {
    Archived,
    Restored,
}

pub(in crate::infrastructure::postgres) struct ArchiveNotice<'name> {
    pub actor: Uuid,
    pub space_id: Uuid,
    pub project_id: Uuid,
    pub name: &'name str,
    pub transition: ArchiveTransition,
}

struct MembershipTarget {
    recipient: Uuid,
    project: Option<Uuid>,
    label: String,
}

struct DeletedScope {
    label: Option<String>,
    members: Vec<Uuid>,
    kind: &'static str,
}

#[derive(FromRow)]
struct NamedId {
    id: Uuid,
    name: String,
}

#[derive(FromRow)]
struct ProjectListener {
    project: Uuid,
    member: Uuid,
}

pub(in crate::infrastructure::postgres) async fn membership_changed(
    tx: &mut Tx,
    notice: &MembershipNotice<'_>,
) -> Result<(), sqlx::Error> {
    let labels = load_scope_labels(tx, notice).await?;
    let recipients = collect_recipients(tx, notice, &labels).await?;
    for ((recipient, project), label) in recipients {
        let target = MembershipTarget {
            recipient,
            project,
            label,
        };
        send_membership_delivery(tx, notice, target).await?;
    }
    enqueue_team_membership(tx, notice, &labels).await
}

async fn enqueue_team_membership(
    tx: &mut Tx,
    notice: &MembershipNotice<'_>,
    labels: &ScopeLabels,
) -> Result<(), sqlx::Error> {
    let project_id = match notice.scope_kind {
        MembershipScope::SpaceAndProjects => None,
        MembershipScope::ProjectOnly => notice.project_ids.first().copied(),
    };
    let Some(label) = labels.get(&project_id) else {
        return Ok(());
    };
    let details = membership_details(notice, project_id, label);
    let event = TeamEvent {
        space_id: notice.space_id,
        project_id,
        actor: Some(notice.actor),
        kind: notice.event,
        details: &details,
    };
    enqueue_team(tx, &event).await
}

fn membership_details(
    notice: &MembershipNotice<'_>,
    project_id: Option<Uuid>,
    label: &str,
) -> serde_json::Value {
    json!({
        "scope": project_id.map_or("space", |_| "project"),
        "name": label,
        "user_id": notice.subject,
        "role": notice.new_role,
    })
}

async fn send_membership_delivery(
    tx: &mut Tx,
    notice: &MembershipNotice<'_>,
    target: MembershipTarget,
) -> Result<(), sqlx::Error> {
    let personal = notice.event == "access_revoked" && target.recipient == notice.subject;
    let scope_name = target.project.map_or("space", |_| "project");
    let details = json!({
        "scope": scope_name,
        "name": target.label,
        "user_id": notice.subject,
        "role": notice.new_role,
    });
    let delivery = Delivery {
        recipient: target.recipient,
        actor: Some(notice.actor),
        kind: notice.event,
        space_id: (!personal).then_some(notice.space_id),
        project_id: (!personal).then_some(target.project).flatten(),
        details,
    };
    deliver(tx, delivery).await
}

async fn load_scope_labels(
    tx: &mut Tx,
    notice: &MembershipNotice<'_>,
) -> Result<ScopeLabels, sqlx::Error> {
    let mut labels = BTreeMap::new();
    if notice.scope_kind == MembershipScope::SpaceAndProjects
        && let Some(name) = load_space_name(tx, notice.space_id).await?
    {
        let _ = labels.insert(None, name);
    }
    if !notice.project_ids.is_empty() {
        for project in load_project_names(tx, notice.space_id, &notice.project_ids).await? {
            let _ = labels.insert(Some(project.id), project.name);
        }
    }
    Ok(labels)
}

async fn load_space_name(tx: &mut Tx, space_id: Uuid) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM spaces WHERE id=$1")
        .bind(space_id)
        .fetch_optional(&mut **tx)
        .await
}

async fn load_project_names(
    tx: &mut Tx,
    space_id: Uuid,
    project_ids: &[Uuid],
) -> Result<Vec<NamedId>, sqlx::Error> {
    sqlx::query_as("SELECT id, name FROM projects WHERE space_id=$1 AND id=ANY($2)")
        .bind(space_id)
        .bind(project_ids)
        .fetch_all(&mut **tx)
        .await
}

async fn collect_recipients(
    tx: &mut Tx,
    notice: &MembershipNotice<'_>,
    labels: &ScopeLabels,
) -> Result<DeliveryMap, sqlx::Error> {
    let include_space = notice.scope_kind == MembershipScope::SpaceAndProjects;
    let mut deliveries = BTreeMap::new();
    for (project, label) in labels {
        if project.is_none() || !include_space {
            let _ = deliveries.insert((notice.subject, *project), label.clone());
        }
    }
    if include_space && let Some(space_label) = labels.get(&None) {
        add_space_admins(tx, notice, space_label, &mut deliveries).await?;
    }
    if !notice.project_ids.is_empty() {
        add_project_admins(tx, notice, labels, &mut deliveries).await?;
    }
    Ok(deliveries)
}

async fn add_space_admins(
    tx: &mut Tx,
    notice: &MembershipNotice<'_>,
    space_label: &str,
    deliveries: &mut DeliveryMap,
) -> Result<(), sqlx::Error> {
    let admins: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM space_members
         WHERE space_id=$1 AND user_id<>$2 AND notify_team AND role IN ('owner','administrator')",
    )
    .bind(notice.space_id)
    .bind(notice.subject)
    .fetch_all(&mut **tx)
    .await?;
    for admin in admins {
        let _ = deliveries.insert((admin, None), space_label.to_owned());
    }
    Ok(())
}

async fn add_project_admins(
    tx: &mut Tx,
    notice: &MembershipNotice<'_>,
    labels: &ScopeLabels,
    deliveries: &mut DeliveryMap,
) -> Result<(), sqlx::Error> {
    let listeners: Vec<ProjectListener> = sqlx::query_as(
        "SELECT pm.project_id AS project, pm.user_id AS member FROM project_members pm
         JOIN space_members sm USING (space_id, user_id)
         WHERE pm.project_id=ANY($1) AND pm.user_id<>$2 AND pm.notify_team
           AND pm.role='administrator' AND sm.role<>'observer'",
    )
    .bind(&notice.project_ids)
    .bind(notice.subject)
    .fetch_all(&mut **tx)
    .await?;
    for listener in listeners {
        if let Some(label) = labels.get(&Some(listener.project)) {
            let _ = deliveries.insert((listener.member, Some(listener.project)), label.clone());
        }
    }
    Ok(())
}

pub(in crate::infrastructure::postgres) async fn project_archive_changed(
    tx: &mut Tx,
    notice: &ArchiveNotice<'_>,
) -> Result<(), sqlx::Error> {
    let kind = match notice.transition {
        ArchiveTransition::Archived => "project_archived",
        ArchiveTransition::Restored => "project_restored",
    };
    let members = load_project_members(tx, notice.project_id).await?;
    for recipient in members {
        let delivery = Delivery {
            recipient,
            actor: Some(notice.actor),
            kind,
            space_id: Some(notice.space_id),
            project_id: Some(notice.project_id),
            details: json!({ "name": notice.name }),
        };
        deliver(tx, delivery).await?;
    }
    enqueue_team_archive(tx, notice, kind).await
}

async fn enqueue_team_archive(
    tx: &mut Tx,
    notice: &ArchiveNotice<'_>,
    kind: &'static str,
) -> Result<(), sqlx::Error> {
    let details = json!({ "name": notice.name });
    let event = TeamEvent {
        space_id: notice.space_id,
        project_id: Some(notice.project_id),
        actor: Some(notice.actor),
        kind,
        details: &details,
    };
    enqueue_team(tx, &event).await
}

async fn load_project_members(tx: &mut Tx, project_id: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT user_id FROM project_members WHERE project_id=$1 ORDER BY user_id")
        .bind(project_id)
        .fetch_all(&mut **tx)
        .await
}

pub(in crate::infrastructure::postgres) async fn scope_deleted(
    tx: &mut Tx,
    actor: Uuid,
    space_id: Uuid,
    project_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let deleted = load_deleted_scope(tx, space_id, project_id).await?;
    for recipient in deleted.members {
        let delivery = Delivery {
            recipient,
            actor: Some(actor),
            kind: deleted.kind,
            space_id: None,
            project_id: None,
            details: json!({ "name": deleted.label }),
        };
        deliver(tx, delivery).await?;
    }
    Ok(())
}

async fn load_deleted_scope(
    tx: &mut Tx,
    space_id: Uuid,
    project_id: Option<Uuid>,
) -> Result<DeletedScope, sqlx::Error> {
    if let Some(pid) = project_id {
        return load_deleted_project(tx, pid).await;
    }
    load_deleted_space(tx, space_id).await
}

async fn load_deleted_project(tx: &mut Tx, project_id: Uuid) -> Result<DeletedScope, sqlx::Error> {
    let label = sqlx::query_scalar("SELECT name FROM projects WHERE id=$1")
        .bind(project_id)
        .fetch_optional(&mut **tx)
        .await?;
    let members = load_project_members(tx, project_id).await?;
    Ok(DeletedScope {
        label,
        members,
        kind: "project_deleted",
    })
}

async fn load_deleted_space(tx: &mut Tx, space_id: Uuid) -> Result<DeletedScope, sqlx::Error> {
    let label = load_space_name(tx, space_id).await?;
    let members =
        sqlx::query_scalar("SELECT user_id FROM space_members WHERE space_id=$1 ORDER BY user_id")
            .bind(space_id)
            .fetch_all(&mut **tx)
            .await?;
    Ok(DeletedScope {
        label,
        members,
        kind: "space_deleted",
    })
}
