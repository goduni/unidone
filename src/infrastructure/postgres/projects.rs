pub(super) mod access;
mod boards;
mod labels;
mod members;
pub(super) mod read;
mod templates;
mod write;

use self::access::Write;
use crate::domain::project::validated_key;
use crate::{
    Board, Project, ProjectLabel, ProjectMember,
    application::{
        events::LiveHub,
        projects::{
            CreateLabel, EditLabel, MemberChange, MemberView, ProjectAccess, ProjectChange,
            ProjectFailure, ProjectStore, VisibleProject,
        },
        spaces::{Deletion, SpaceAccess},
    },
};
use async_trait::async_trait;
use sqlx::PgPool;
use std::time::SystemTime;
use uuid::Uuid;

pub(crate) struct PgProjects {
    pool: PgPool,
    events: LiveHub,
}

impl PgProjects {
    pub(crate) const fn new(pool: PgPool, events: LiveHub) -> Self {
        Self { pool, events }
    }
}

#[async_trait]
impl ProjectStore for PgProjects {
    async fn insert(
        &self,
        project: &Project,
        board: &Board,
        creator: &ProjectMember,
    ) -> Result<VisibleProject, ProjectFailure> {
        let created = write::create(&self.pool, project, board, creator).await?;
        self.events.user_membership_changed(creator.user_id());
        self.events.space_changed(project.space_id());
        Ok(created)
    }

    async fn list(&self, access: SpaceAccess) -> Result<Vec<VisibleProject>, ProjectFailure> {
        let mut tx = access::in_space(&self.pool, access).await?;
        let _ = access::space_role(&mut tx, access).await?;
        let projects = read::list(&mut tx, access).await?;
        access::commit(tx).await?;
        Ok(projects)
    }

    async fn by_key(&self, scope: SpaceAccess, key: &str) -> Result<ProjectAccess, ProjectFailure> {
        let project = sqlx::query_scalar(
            "SELECT p.id FROM projects p JOIN project_members m ON m.project_id=p.id
            WHERE p.space_id=$1 AND p.key=$2 AND m.user_id=$3",
        )
        .bind(scope.space)
        .bind(validated_key(key)?.to_ascii_uppercase())
        .bind(scope.actor)
        .fetch_optional(&self.pool)
        .await
        .map_err(ProjectFailure::storage("resolve project key"))?
        .ok_or(ProjectFailure::ProjectUnavailable)?;
        Ok(ProjectAccess { scope, project })
    }
    async fn get(&self, access: ProjectAccess) -> Result<VisibleProject, ProjectFailure> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(ProjectFailure::storage("connect to read project"))?;
        read::one(&mut conn, access).await
    }

    async fn update(
        &self,
        access: ProjectAccess,
        change: ProjectChange,
    ) -> Result<(), ProjectFailure> {
        let (mut tx, mut visible) = access::management(&self.pool, access).await?;
        let project = &mut visible.project;
        let was_archived = project.archived_at().is_some();
        let previous_avatar = project.avatar_url().map(str::to_owned);
        change.apply(project, SystemTime::now().max(project.updated_at()))?;
        write::save(&mut tx, project, previous_avatar.as_deref()).await?;
        if was_archived != project.archived_at().is_some() {
            handle_archive_transition(&mut tx, access, project).await?;
        }
        access::commit(tx).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(())
    }

    async fn delete(
        &self,
        access: ProjectAccess,
        deletion: Deletion,
    ) -> Result<(), ProjectFailure> {
        let (mut tx, _) = access::management(&self.pool, access).await?;
        if deletion == Deletion::Empty {
            ensure_empty(&mut tx, access.project).await?;
        }
        delete_project_in_tx(&mut tx, access).await?;
        access::commit(tx).await?;
        self.events.project_membership_invalidated(access.project);
        self.events.space_changed(access.scope.space);
        Ok(())
    }

    async fn members(
        &self,
        access: ProjectAccess,
        query: Option<&str>,
    ) -> Result<Vec<MemberView>, ProjectFailure> {
        members::list(&self.pool, access, query).await
    }

    async fn manage_member(
        &self,
        access: ProjectAccess,
        change: MemberChange,
    ) -> Result<(), ProjectFailure> {
        let (mut tx, visible) = access::management(&self.pool, access).await?;
        visible.project.require_active()?;
        let affected = members::apply(&mut tx, access, change).await?;
        access::commit(tx).await?;
        if let Some(user) = affected {
            self.events.user_membership_changed(user);
        }
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(())
    }

    async fn labels(&self, access: ProjectAccess) -> Result<Vec<ProjectLabel>, ProjectFailure> {
        labels::list(&self.pool, access).await
    }

    async fn create_label(
        &self,
        access: ProjectAccess,
        input: CreateLabel,
    ) -> Result<ProjectLabel, ProjectFailure> {
        let label = labels::create(&self.pool, access, input).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(label)
    }

    async fn update_label(
        &self,
        access: ProjectAccess,
        label: Uuid,
        input: EditLabel,
    ) -> Result<ProjectLabel, ProjectFailure> {
        let updated = labels::update(&self.pool, access, label, input).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(updated)
    }

    async fn delete_label(&self, access: ProjectAccess, label: Uuid) -> Result<(), ProjectFailure> {
        labels::delete(&self.pool, access, label).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(())
    }
}

async fn handle_archive_transition(
    tx: &mut Write,
    access: ProjectAccess,
    project: &Project,
) -> Result<(), ProjectFailure> {
    if project.archived_at().is_some() {
        super::inbox_dispatch::tasks::dismiss_project_deadline_timers(tx, project.id())
            .await
            .map_err(ProjectFailure::storage("dismiss archived deadlines"))?;
    }
    notify_archive_change(tx, access, project).await
}

async fn notify_archive_change(
    tx: &mut Write,
    access: ProjectAccess,
    project: &Project,
) -> Result<(), ProjectFailure> {
    let transition = if project.archived_at().is_some() {
        super::inbox_dispatch::team::ArchiveTransition::Archived
    } else {
        super::inbox_dispatch::team::ArchiveTransition::Restored
    };
    let notice = super::inbox_dispatch::team::ArchiveNotice {
        actor: access.scope.actor,
        space_id: access.scope.space,
        project_id: project.id(),
        name: project.name(),
        transition,
    };
    super::inbox_dispatch::team::project_archive_changed(tx, &notice)
        .await
        .map_err(ProjectFailure::storage("notify project archive change"))
}

async fn delete_project_in_tx(tx: &mut Write, access: ProjectAccess) -> Result<(), ProjectFailure> {
    super::inbox_dispatch::team::scope_deleted(
        tx,
        access.scope.actor,
        access.scope.space,
        Some(access.project),
    )
    .await
    .map_err(ProjectFailure::storage("notify project deletion"))?;
    super::cleanup_queue::enqueue_project_cleanup(tx, access.project)
        .await
        .map_err(ProjectFailure::storage("queue project media cleanup"))?;
    let _ = sqlx::query("DELETE FROM projects WHERE id=$1")
        .bind(access.project)
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("delete project and contents"))?;
    Ok(())
}

async fn ensure_empty(tx: &mut Write, project: Uuid) -> Result<(), ProjectFailure> {
    // The project lock protects boards and tasks. Lock boards before checking for columns.
    let _ = sqlx::query("SELECT id FROM boards WHERE project_id=$1 ORDER BY id FOR UPDATE")
        .bind(project)
        .execute(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("lock project boards"))?;
    let occupied: bool = sqlx::query_scalar(HAS_CONTENTS)
        .bind(project)
        .fetch_one(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("check project contents"))?;
    if occupied {
        Err(ProjectFailure::HasContents)
    } else {
        Ok(())
    }
}

const HAS_CONTENTS: &str = "SELECT EXISTS (SELECT FROM tasks WHERE project_id=$1)
        OR EXISTS (SELECT FROM boards WHERE project_id=$1 AND NOT is_initial)
        OR EXISTS (SELECT FROM board_columns c JOIN boards b ON b.id=c.board_id WHERE b.project_id=$1)";
