mod bulk;
mod dependencies;
mod order;
mod read;
mod write;

use super::activity;
use super::projects::{
    access::{self, Write},
    read as projects,
};
use crate::application::{
    events::LiveHub,
    projects::{ProjectAccess, ProjectFailure},
    spaces::{Deletion, SpaceAccess},
    tasks::{
        ActivityPage, ActivityPageRequest, BoardTask, BulkEditOutcome, BulkEditTasks, CreateTask,
        DeadlineScope, DeadlineTask, DeadlineTaskList, DependencyEdits, EditTask, HitSearch,
        ProjectDependencyMap, SearchHit, TaskDependencies, TaskKey, TaskReferenceHit, TaskSearch,
        TaskStore, TaskView, require_writer,
    },
};
use async_trait::async_trait;
use sqlx::{PgPool, types::Decimal};
use std::mem;
use uuid::Uuid;

pub(crate) struct PgTasks {
    pool: PgPool,
    events: LiveHub,
}
enum EditLock {
    Shared,
    Exclusive,
}

#[derive(Clone, Copy)]
enum EditEvent {
    Task(Uuid),
    Project,
}

impl PgTasks {
    async fn lock_for_edit(
        &self,
        access: ProjectAccess,
        id: Uuid,
    ) -> Result<Write, ProjectFailure> {
        let mut tx = access::shared(&self.pool, access).await?;
        require_writer(&projects::one(&mut tx, access).await?)?;
        read::lock(&mut tx, access.project, id).await?;
        Ok(tx)
    }

    async fn begin_edit_tx(
        &self,
        access: ProjectAccess,
        lock: EditLock,
    ) -> Result<Write, ProjectFailure> {
        match lock {
            EditLock::Exclusive => {
                let (tx, visible) = access::exclusive(&self.pool, access).await?;
                require_writer(&visible)?;
                Ok(tx)
            }
            EditLock::Shared => {
                let mut tx = access::shared(&self.pool, access).await?;
                require_writer(&projects::one(&mut tx, access).await?)?;
                Ok(tx)
            }
        }
    }

    fn emit_edit_event(&self, access: ProjectAccess, event: EditEvent) {
        match event {
            EditEvent::Project => self
                .events
                .project_changed(access.scope.space, access.project),
            EditEvent::Task(id) => self
                .events
                .task_changed(access.scope.space, access.project, id),
        }
    }

    async fn apply_edit_in_tx(
        tx: &mut Write,
        access: ProjectAccess,
        id: Uuid,
        mut input: EditTask,
    ) -> Result<(TaskView, EditEvent), ProjectFailure> {
        let dep_edits = mem::take(&mut input.dependencies);
        if input.changes_order() {
            lock_task_board(tx, access.project, id).await?;
        }
        read::lock(tx, access.project, id).await?;
        let task = read::one(&mut **tx, access.project, id).await?;
        write::edit(tx, access.scope.actor, task, input).await?;
        let deps_changed = Self::apply_dep_edits(tx, access, id, &dep_edits).await?;
        let updated = read::one(&mut **tx, access.project, id).await?;
        let event = if deps_changed {
            EditEvent::Project
        } else {
            EditEvent::Task(id)
        };
        Ok((updated, event))
    }

    async fn apply_dep_edits(
        tx: &mut Write,
        access: ProjectAccess,
        id: Uuid,
        edits: &DependencyEdits,
    ) -> Result<bool, ProjectFailure> {
        if edits.is_empty() {
            return Ok(false);
        }
        let scope = dependencies::DependencyScope {
            project: access.project,
            actor: access.scope.actor,
        };
        dependencies::apply_edits(tx, scope, id, edits).await
    }

    pub(crate) const fn new(pool: PgPool, events: LiveHub) -> Self {
        Self { pool, events }
    }
}

async fn lock_task_board(tx: &mut Write, project: Uuid, id: Uuid) -> Result<(), ProjectFailure> {
    let _ = sqlx::query_scalar::<_, Uuid>(
        "SELECT b.id FROM boards b JOIN tasks t ON t.board_id = b.id
         WHERE t.project_id = $1 AND t.id = $2 FOR UPDATE OF b",
    )
    .bind(project)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("lock task board for ordering"))?;
    Ok(())
}

#[async_trait]
impl TaskStore for PgTasks {
    async fn board_tasks(
        &self,
        access: ProjectAccess,
        board: Uuid,
        query: &str,
    ) -> Result<Vec<BoardTask>, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT FROM boards WHERE project_id=$1 AND id=$2)")
                .bind(access.project)
                .bind(board)
                .fetch_one(&self.pool)
                .await
                .map_err(ProjectFailure::storage("find board in project"))?;
        if !exists {
            return Err(ProjectFailure::BoardUnavailable);
        }
        let pattern = read::like_pattern(query);
        sqlx::query_as(include_str!("tasks/board.sql"))
            .bind(access.project)
            .bind(board)
            .bind(query)
            .bind(pattern)
            .fetch_all(&self.pool)
            .await
            .map_err(ProjectFailure::storage("list board tasks with covers"))
    }
    async fn search_hits(
        &self,
        access: SpaceAccess,
        search: HitSearch,
    ) -> Result<Vec<SearchHit>, ProjectFailure> {
        access::verify_in_space(&self.pool, access).await?;
        let pattern = read::like_pattern(&search.query);
        sqlx::query_as(include_str!("tasks/search_hits.sql"))
            .bind(access.space)
            .bind(access.actor)
            .bind(search.project)
            .bind(search.query)
            .bind(pattern)
            .bind(i64::from(search.limit))
            .bind(i64::from(search.offset))
            .fetch_all(&self.pool)
            .await
            .map_err(ProjectFailure::storage("search visible tasks"))
    }
    async fn occupied_columns(
        &self,
        access: ProjectAccess,
        board: Uuid,
    ) -> Result<Vec<Uuid>, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        sqlx::query_scalar(
            "SELECT DISTINCT column_id FROM tasks WHERE project_id=$1 AND board_id=$2",
        )
        .bind(access.project)
        .bind(board)
        .fetch_all(&self.pool)
        .await
        .map_err(ProjectFailure::storage("list occupied board columns"))
    }
    async fn list(&self, access: ProjectAccess) -> Result<Vec<TaskView>, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        read::list(&self.pool, access.project).await
    }
    async fn by_number(
        &self,
        access: ProjectAccess,
        number: u64,
    ) -> Result<TaskView, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        read::by_number(&self.pool, access.project, number).await
    }
    async fn search(
        &self,
        access: ProjectAccess,
        filter: TaskSearch,
    ) -> Result<Vec<TaskView>, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        read::search(&self.pool, access.project, filter).await
    }
    async fn get(&self, access: ProjectAccess, id: Uuid) -> Result<TaskView, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        read::one(&self.pool, access.project, id).await
    }
    async fn create(
        &self,
        access: ProjectAccess,
        input: CreateTask,
    ) -> Result<TaskView, ProjectFailure> {
        let (mut tx, mut visible) = access::exclusive(&self.pool, access).await?;
        require_writer(&visible)?;
        let id = write::create(&mut tx, &mut visible.project, access.scope.actor, input).await?;
        let task = read::one(&mut *tx, access.project, id).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(access.scope.space, access.project, id);
        Ok(task)
    }
    async fn edit(
        &self,
        access: ProjectAccess,
        id: Uuid,
        input: EditTask,
    ) -> Result<TaskView, ProjectFailure> {
        let lock = if input.dependencies.is_empty() {
            EditLock::Shared
        } else {
            EditLock::Exclusive
        };
        let mut tx = self.begin_edit_tx(access, lock).await?;
        let (updated, event) = Self::apply_edit_in_tx(&mut tx, access, id, input).await?;
        access::commit(tx).await?;
        self.emit_edit_event(access, event);
        Ok(updated)
    }
    async fn bulk_edit(
        &self,
        access: ProjectAccess,
        input: BulkEditTasks,
    ) -> Result<BulkEditOutcome, ProjectFailure> {
        let mut tx = access::shared(&self.pool, access).await?;
        require_writer(&projects::one(&mut tx, access).await?)?;
        let outcome = bulk::apply(&mut tx, access, &input).await?;
        access::commit(tx).await?;
        self.events
            .project_changed(access.scope.space, access.project);
        Ok(outcome)
    }
    async fn delete(
        &self,
        access: ProjectAccess,
        id: Uuid,
        deletion: Deletion,
    ) -> Result<(), ProjectFailure> {
        let mut tx = match deletion {
            Deletion::Empty => self.lock_for_edit(access, id).await?,
            Deletion::WithContents => {
                let (mut tx, visible) = access::exclusive(&self.pool, access).await?;
                require_writer(&visible)?;
                read::lock(&mut tx, access.project, id).await?;
                tx
            }
        };
        write::delete(&mut tx, access, id, deletion).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(access.scope.space, access.project, id);
        Ok(())
    }
    async fn activity(
        &self,
        access: ProjectAccess,
        id: Uuid,
        page: ActivityPageRequest,
    ) -> Result<ActivityPage, ProjectFailure> {
        let mut tx = access::shared(&self.pool, access).await?;
        let _ = read::one(&mut *tx, access.project, id).await?;
        let history = activity::page(&mut tx, id, &page).await?;
        access::commit(tx).await?;
        Ok(history)
    }
    async fn by_reference(
        &self,
        access: SpaceAccess,
        key: &TaskKey<'_>,
    ) -> Result<TaskReferenceHit, ProjectFailure> {
        access::verify_in_space(&self.pool, access).await?;
        sqlx::query_as::<_, TaskReferenceHit>(
            "SELECT t.id, t.project_id, p.key || '-' || t.number AS reference,
                    t.title, c.name AS status_name, c.is_complete
             FROM tasks t
             JOIN projects p ON p.id = t.project_id
             JOIN project_members pm ON pm.project_id = p.id AND pm.user_id = $2
             JOIN board_columns c ON c.board_id = t.board_id AND c.id = t.column_id
             WHERE p.space_id = $1 AND p.key = $3 AND t.number = $4",
        )
        .bind(access.space)
        .bind(access.actor)
        .bind(key.project.to_ascii_uppercase())
        .bind(Decimal::from(key.number))
        .fetch_optional(&self.pool)
        .await
        .map_err(ProjectFailure::storage("find task by reference"))?
        .ok_or(ProjectFailure::TaskUnavailable)
    }
    async fn deadlines(
        &self,
        actor: Uuid,
        scope: DeadlineScope,
    ) -> Result<DeadlineTaskList, ProjectFailure> {
        const DEADLINE_LIMIT: usize = 500;
        let query_limit = i64::try_from(DEADLINE_LIMIT + 1).unwrap_or(i64::MAX);
        let mut tasks: Vec<DeadlineTask> = sqlx::query_as(include_str!("tasks/deadlines.sql"))
            .bind(actor)
            .bind(scope == DeadlineScope::All)
            .bind(query_limit)
            .fetch_all(&self.pool)
            .await
            .map_err(ProjectFailure::storage("list upcoming task deadlines"))?;
        let truncated = tasks.len() > DEADLINE_LIMIT;
        tasks.truncate(DEADLINE_LIMIT);
        Ok(DeadlineTaskList { tasks, truncated })
    }
    async fn dependencies(
        &self,
        access: ProjectAccess,
        id: Uuid,
    ) -> Result<TaskDependencies, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        dependencies::read_for_task(&self.pool, access.project, id).await
    }
    async fn project_dependencies(
        &self,
        access: ProjectAccess,
    ) -> Result<ProjectDependencyMap, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        dependencies::read_for_project(&self.pool, access.project).await
    }
    async fn add_dependency(
        &self,
        access: ProjectAccess,
        blocker_id: Uuid,
        dependent_id: Uuid,
    ) -> Result<TaskDependencies, ProjectFailure> {
        let (mut tx, visible) = access::exclusive(&self.pool, access).await?;
        require_writer(&visible)?;
        let scope = dependencies::DependencyScope {
            project: access.project,
            actor: access.scope.actor,
        };
        let edge = dependencies::DependencyEdge {
            blocker: blocker_id,
            dependent: dependent_id,
        };
        let changed = dependencies::add(&mut tx, scope, edge).await?;
        let current = dependencies::read_for_task_tx(&mut tx, access.project, dependent_id).await?;
        access::commit(tx).await?;
        if changed {
            self.events
                .project_changed(access.scope.space, access.project);
        }
        Ok(current)
    }
    async fn remove_dependency(
        &self,
        access: ProjectAccess,
        blocker_id: Uuid,
        dependent_id: Uuid,
    ) -> Result<(), ProjectFailure> {
        let (mut tx, visible) = access::exclusive(&self.pool, access).await?;
        require_writer(&visible)?;
        let scope = dependencies::DependencyScope {
            project: access.project,
            actor: access.scope.actor,
        };
        let edge = dependencies::DependencyEdge {
            blocker: blocker_id,
            dependent: dependent_id,
        };
        let changed = dependencies::remove(&mut tx, scope, edge).await?;
        access::commit(tx).await?;
        if changed {
            self.events
                .project_changed(access.scope.space, access.project);
        }
        Ok(())
    }
}
