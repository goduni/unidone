mod bulk;
mod order;
mod read;
mod write;

use super::activity;
use super::projects::{
    access::{self, Write},
    read as projects,
};
use crate::TaskPriority;
use crate::application::{
    events::LiveHub,
    projects::{ProjectAccess, ProjectFailure},
    spaces::{Deletion, SpaceAccess},
    tasks::{
        ActivityPage, ActivityPageRequest, BoardTask, BulkEditOutcome, BulkEditTasks, CreateTask,
        DeadlineScope, DeadlineTask, DeadlineTaskList, EditTask, HitSearch, MyTaskList,
        MyTasksFilter, OwnedTaskKey, SearchHit, TaskDetail, TaskKey, TaskReferenceHit, TaskSearch,
        TaskStore, TaskView, require_writer,
    },
};
use async_trait::async_trait;
use sqlx::{PgPool, types::Decimal};
use uuid::Uuid;

pub(crate) struct PgTasks {
    pool: PgPool,
    events: LiveHub,
}
impl PgTasks {
    async fn lock_for_edit(
        &self,
        access: ProjectAccess,
        id: Uuid,
    ) -> Result<(Write, Option<Uuid>), ProjectFailure> {
        let mut tx = access::shared(&self.pool, access).await?;
        require_writer(&projects::one(&mut tx, access).await?)?;
        let parent_id = read::lock(&mut tx, access.project, id).await?;
        Ok((tx, parent_id))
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
            .bind(search.assignee_id)
            .bind(search.priority.map(TaskPriority::as_str))
            .bind(search.is_complete)
            .bind(search.sort.as_str())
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
    async fn detail(&self, access: ProjectAccess, id: Uuid) -> Result<TaskDetail, ProjectFailure> {
        access::verify_visible_project(&self.pool, access).await?;
        let task = read::one(&self.pool, access.project, id).await?;
        let parent = match task.parent_id {
            Some(parent_id) => read::related_one(&self.pool, access.project, parent_id).await?,
            None => None,
        };
        let children = read::children(&self.pool, access.project, id).await?;
        Ok(TaskDetail {
            task,
            parent,
            children,
        })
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
        if let Some(parent_id) = task.parent_id {
            self.events
                .task_changed(access.scope.space, access.project, parent_id);
        }
        Ok(task)
    }
    async fn edit(
        &self,
        access: ProjectAccess,
        id: Uuid,
        input: EditTask,
    ) -> Result<TaskView, ProjectFailure> {
        let mut tx = access::shared(&self.pool, access).await?;
        require_writer(&projects::one(&mut tx, access).await?)?;
        if input.changes_order() {
            lock_task_board(&mut tx, access.project, id).await?;
        }
        let _ = read::lock(&mut tx, access.project, id).await?;
        let task = read::one(&mut *tx, access.project, id).await?;
        write::edit(&mut tx, access.scope.actor, task, input).await?;
        let updated = read::one(&mut *tx, access.project, id).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(access.scope.space, access.project, id);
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
        let (mut tx, parent_id) = match deletion {
            Deletion::Empty => self.lock_for_edit(access, id).await?,
            Deletion::WithContents => {
                let (mut tx, visible) = access::exclusive(&self.pool, access).await?;
                require_writer(&visible)?;
                let parent_id = read::lock(&mut tx, access.project, id).await?;
                (tx, parent_id)
            }
        };
        write::delete(&mut tx, access, id, deletion).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(access.scope.space, access.project, id);
        if let Some(parent) = parent_id {
            self.events
                .task_changed(access.scope.space, access.project, parent);
        }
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
    async fn by_references(
        &self,
        access: SpaceAccess,
        keys: &[OwnedTaskKey],
    ) -> Result<Vec<TaskReferenceHit>, ProjectFailure> {
        access::verify_in_space(&self.pool, access).await?;
        read::by_references(&self.pool, access, keys).await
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
    async fn my_tasks(
        &self,
        actor: Uuid,
        filter: MyTasksFilter,
    ) -> Result<MyTaskList, ProjectFailure> {
        let page_limit = usize::from(filter.limit);
        let query_limit = i64::from(filter.limit).saturating_add(1);
        let mut tasks: Vec<SearchHit> = sqlx::query_as(include_str!("tasks/my_tasks.sql"))
            .bind(actor)
            .bind(filter.project)
            .bind(filter.priority.map(TaskPriority::as_str))
            .bind(filter.is_complete)
            .bind(filter.sort.as_str())
            .bind(query_limit)
            .bind(i64::from(filter.offset))
            .fetch_all(&self.pool)
            .await
            .map_err(ProjectFailure::storage(
                "list assigned tasks across projects",
            ))?;
        let has_more = tasks.len() > page_limit;
        tasks.truncate(page_limit);
        Ok(MyTaskList { tasks, has_more })
    }
}
