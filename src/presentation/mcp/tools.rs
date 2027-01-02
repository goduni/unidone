use crate::presentation::problem::Problem;
mod admin;
mod boards;
mod bots;
mod catalog;
mod comments;
mod files;
mod labels;
mod members;
mod notifications;
mod projects;
mod spaces;
mod tasks;
use super::{input, output};
use crate::TaskError;
use crate::application::{
    TrackerStores,
    auth::{ActorProfile, Auth},
    oauth::{MANAGE, McpAccess, McpActor, SCOPE},
    projects::{ProjectAccess, ProjectFailure},
    spaces::SpaceAccess,
    tasks::{CreateTask, HitSearch, SEARCH_PAGE_SIZE, TaskKey, TaskSearch, TaskView},
};
use crate::infrastructure::postgres::admin::PgAdmin;
use rmcp::{Json, handler::server::wrapper::Parameters, model::MetaObject, tool, tool_router};
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub(super) struct Tracker {
    stores: TrackerStores,
    auth: Auth,
    admin: Arc<PgAdmin>,
    actor: Uuid,
    access_level: McpAccess,
}

#[tool_router]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    pub(super) const fn new(
        stores: TrackerStores,
        auth: Auth,
        admin: Arc<PgAdmin>,
        actor: McpActor,
    ) -> Self {
        Self {
            stores,
            auth,
            admin,
            actor: actor.user,
            access_level: actor.access,
        }
    }
    const fn scope(&self, space: Uuid) -> SpaceAccess {
        SpaceAccess {
            actor: self.actor,
            space,
        }
    }

    async fn project(&self, space: Uuid, key: &str) -> Result<ProjectAccess, ProjectFailure> {
        self.stores.projects.by_key(self.scope(space), key).await
    }

    async fn task(&self, space: Uuid, key: &str) -> Result<(ProjectAccess, TaskView), Problem> {
        let TaskKey { project, number } = TaskKey::parse(key, "task_key")?;
        let access = self.project(space, project).await?;
        let task = self.stores.tasks.by_number(access, number).await?;
        Ok((access, task))
    }

    async fn parent(
        &self,
        access: ProjectAccess,
        project_key: &str,
        parent: Option<&str>,
    ) -> Result<Option<Uuid>, Problem> {
        let Some(key) = parent else { return Ok(None) };
        let TaskKey { project, number } = TaskKey::parse(key, "parent_task_key")?;
        if !project.eq_ignore_ascii_case(project_key.trim()) {
            return Err(Problem::invalid(
                "parent_project_mismatch",
                "parent_task_key",
                "Choose a parent task in the selected project.",
            ));
        }
        let task = self
            .stores
            .tasks
            .by_number(access, number)
            .await
            .map_err(parent_error)?;
        Ok(Some(task.id))
    }

    #[tool(
        meta = protection(),
        description = "Return the authenticated account's user_id, name, login, locale, whether it is a service account, and whether it is a server administrator. Use user_id to filter or assign tasks to yourself.",
        annotations(read_only_hint = true)
    )]
    async fn whoami(&self) -> Result<Json<ActorProfile>, Problem> {
        self.auth
            .actor_profile(self.actor)
            .await
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = protection(),
        description = "List open tasks with due dates across all accessible non-archived projects, ordered by earliest deadline.",
        annotations(read_only_hint = true)
    )]
    async fn list_deadlines(
        &self,
        Parameters(input): Parameters<input::Deadlines>,
    ) -> Result<Json<output::DeadlineList>, Problem> {
        self.stores
            .tasks
            .deadlines(self.actor, input.scope)
            .await
            .map(Into::into)
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = protection(),
        description = "Search tasks across all visible projects in a space by title, description, comments, or task key (for example WEB-42), ranked by relevance.",
        annotations(read_only_hint = true)
    )]
    async fn search_space_tasks(
        &self,
        Parameters(input): Parameters<input::SpaceSearch>,
    ) -> Result<Json<output::SpaceSearchHits>, Problem> {
        let project = match input.project_key.as_deref() {
            Some(key) => Some(self.project(input.space_id, key).await?.project),
            None => None,
        };
        let search = HitSearch {
            project,
            query: input.query.unwrap_or_default().trim().to_owned(),
            offset: input.offset.unwrap_or_default(),
            limit: input.limit.unwrap_or(20).clamp(1, 50),
        };
        let tasks = self
            .stores
            .tasks
            .search_hits(self.scope(input.space_id), search)
            .await?
            .into_iter()
            .map(Into::into)
            .collect();
        Ok(Json(output::SpaceSearchHits { tasks }))
    }

    #[tool(
        meta = protection(),
        description = "List spaces accessible to the token owner.",
        annotations(read_only_hint = true)
    )]
    async fn list_spaces(&self) -> Result<Json<output::Spaces>, Problem> {
        let rows = self.stores.spaces.list(self.actor).await?;
        Ok(Json(output::Spaces {
            spaces: rows
                .into_iter()
                .map(|space| output::SpaceInfo {
                    space_id: space.id,
                    name: space.name,
                    role: space.role,
                })
                .collect(),
        }))
    }

    #[tool(
        meta = protection(),
        description = "List visible projects in a space with their keys, roles and archive status.",
        annotations(read_only_hint = true)
    )]
    async fn list_projects(
        &self,
        Parameters(input): Parameters<input::Space>,
    ) -> Result<Json<output::Projects>, Problem> {
        let rows = self
            .stores
            .projects
            .list(self.scope(input.space_id))
            .await?;
        Ok(Json(output::Projects {
            projects: rows.into_iter().map(Into::into).collect(),
        }))
    }

    #[tool(
        meta = protection(),
        description = "Get effective project role, archive status, permissions by tool name, boards, ordered columns and labels in one call. Use a column ID to create or move a task. A completion column closes its tasks.",
        annotations(read_only_hint = true)
    )]
    async fn get_project_context(
        &self,
        Parameters(input): Parameters<input::ProjectLookup>,
    ) -> Result<Json<output::Context>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let boards = self.stores.boards.boards(access).await?;
        let labels = self.stores.projects.labels(access).await?;
        let visible = self.stores.projects.get(access).await?;
        output::Context::new(&visible, &boards, labels, self.access_level)
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = protection(),
        description = "List project participants, optionally matching a name or login. Assign tasks with the active member’s user_id.",
        annotations(read_only_hint = true)
    )]
    async fn list_project_members(
        &self,
        Parameters(input): Parameters<input::Members>,
    ) -> Result<Json<output::Members>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let rows = self
            .stores
            .projects
            .members(access, input.query.as_deref())
            .await?;
        Ok(Json(output::Members {
            members: rows.into_iter().map(Into::into).collect(),
        }))
    }

    #[tool(
        meta = protection(),
        description = "Find tasks in a project using text (title, description, comments, or task key) and optional filters. Ranked by relevance when query is supplied, otherwise ordered by task number.",
        annotations(read_only_hint = true)
    )]
    async fn search_tasks(
        &self,
        Parameters(input): Parameters<input::Search>,
    ) -> Result<Json<output::Page>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let parent_id = self
            .parent(access, &input.project_key, input.parent_task_key.as_deref())
            .await?;
        let cursor = input.cursor.unwrap_or_default();
        let filter = build_search_filter(&input, parent_id, cursor);
        let pagination = search_cursor_mode(&filter, cursor);
        let page = self.stores.tasks.search(access, filter).await?;
        Ok(Json(paginate_search(page, pagination)))
    }

    #[tool(
        meta = protection(),
        name = "get_task",
        description = "Read one task by its key, for example WEB-42.",
        annotations(read_only_hint = true)
    )]
    async fn read_task(
        &self,
        Parameters(input): Parameters<input::TaskLookup>,
    ) -> Result<Json<output::Task>, Problem> {
        let (_, task) = self.task(input.space_id, &input.task_key).await?;
        Ok(Json(task.into()))
    }

    #[tool(
        meta = protection(),
        description = "Create a task in a project column, optionally with a parent and an assignee.",
        annotations(destructive_hint = false)
    )]
    async fn create_task(
        &self,
        Parameters(input): Parameters<input::Create>,
    ) -> Result<Json<output::Task>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let parent_id = self
            .parent(access, &input.project_key, input.parent_task_key.as_deref())
            .await?;
        let task = self
            .stores
            .tasks
            .create(
                access,
                CreateTask {
                    title: input.title,
                    due_at: input.due_at,
                    description: input.description,
                    expected_board_id: None,
                    column_id: input.column_id,
                    parent_id,
                    assignee_id: input.assignee_id,
                    priority: input.priority,
                    label_ids: input.label_ids,
                },
            )
            .await?;
        Ok(Json(task.into()))
    }

    #[tool(
        meta = protection(),
        name = "update_task",
        description = "Edit a task by key. Set column_id to move it within its board, including completion or reopening. Omitted fields are preserved."
    )]
    async fn edit_task(
        &self,
        Parameters(input): Parameters<input::Update>,
    ) -> Result<Json<output::Task>, Problem> {
        let (access, task) = self.task(input.space_id, &input.task_key).await?;
        let updated = self
            .stores
            .tasks
            .edit(access, task.id, input.changes.into_command())
            .await?;
        Ok(Json(updated.into()))
    }
}

fn protection() -> MetaObject {
    schemes(&[SCOPE])
}
fn extended_protection() -> MetaObject {
    schemes(&[SCOPE, MANAGE])
}
fn schemes(scopes: &[&str]) -> MetaObject {
    let mut meta = MetaObject::new();
    let _ = meta.insert(
        String::from("securitySchemes"),
        json!([{"type":"oauth2","scopes":scopes}]),
    );
    meta
}

#[derive(Clone, Copy)]
enum SearchCursorMode {
    ByTaskNumber,
    RankedOffset(u64),
}

fn build_search_filter(input: &input::Search, parent_id: Option<Uuid>, cursor: u64) -> TaskSearch {
    let query = input
        .query
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    TaskSearch {
        query,
        assignee_id: input.assignee_id,
        is_complete: input.is_complete,
        board_id: input.board_id,
        column_id: input.column_id,
        parent_id,
        priority: input.priority,
        label_id: input.label_id,
        after_number: cursor,
    }
}

const fn search_cursor_mode(filter: &TaskSearch, cursor: u64) -> SearchCursorMode {
    if filter.query.is_some() {
        SearchCursorMode::RankedOffset(cursor)
    } else {
        SearchCursorMode::ByTaskNumber
    }
}

fn paginate_search(mut page: Vec<TaskView>, pagination: SearchCursorMode) -> output::Page {
    let limit = usize::from(SEARCH_PAGE_SIZE);
    let has_more = page.len() > limit;
    page.truncate(limit);
    let next_cursor = if has_more {
        match pagination {
            SearchCursorMode::ByTaskNumber => page.last().map(|task| task.number),
            SearchCursorMode::RankedOffset(offset) => {
                Some(offset.saturating_add(u64::from(SEARCH_PAGE_SIZE)))
            }
        }
    } else {
        None
    };
    output::Page {
        tasks: page.into_iter().map(Into::into).collect(),
        next_cursor,
    }
}

fn parent_error(failure: ProjectFailure) -> Problem {
    if matches!(failure, ProjectFailure::TaskUnavailable) {
        Problem::from(ProjectFailure::Task(TaskError::UnknownParent))
            .with("field", "parent_task_key")
    } else {
        failure.into()
    }
}
