use super::super::input::tasks::{BulkEdit, ListActivity};
use super::{Tracker, extended_protection};
use crate::application::{
    projects::ProjectFailure,
    tasks::{ActivityPage, BulkEditOutcome, MAX_BULK_TASKS, TaskKey},
};
use crate::presentation::problem::Problem;
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};

#[tool_router(router = tasks_router, vis = "pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(
        meta = extended_protection(),
        description = "Update 1 to 100 tasks in one atomic transaction. Set column_id to move tasks across columns or boards in the project, update priority, assignee_id, due_at, or replace/add/remove labels.",
        annotations(destructive_hint = false)
    )]
    async fn bulk_edit_tasks(
        &self,
        Parameters(input): Parameters<BulkEdit>,
    ) -> Result<Json<BulkEditOutcome>, Problem> {
        let numbers = parse_bulk_numbers(&input.project_key, &input.task_keys)?;
        let command = input.changes.into_command(numbers)?;
        let access = self.project(input.space_id, &input.project_key).await?;
        self.stores
            .tasks
            .bulk_edit(access, command)
            .await
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = extended_protection(),
        description = "Read a task's activity history newest first (status, title, assignee, priority, due date, label and attachment changes). Limit 1-100 (default 50).",
        annotations(read_only_hint = true)
    )]
    async fn list_task_activity(
        &self,
        Parameters(input): Parameters<ListActivity>,
    ) -> Result<Json<ActivityPage>, Problem> {
        let (access, task) = self.task(input.space_id(), input.task_key()).await?;
        self.stores
            .tasks
            .activity(access, task.id, input.page())
            .await
            .map(Json)
            .map_err(Problem::from)
    }
}

type TaskNumbers = Vec<u64>;

fn parse_bulk_numbers(project_key: &str, keys: &[String]) -> Result<TaskNumbers, Problem> {
    if keys.is_empty() || keys.len() > MAX_BULK_TASKS {
        return Err(ProjectFailure::InvalidBulkEdit(
            "task_keys",
            "Select between 1 and 100 tasks for a bulk edit.",
        )
        .into());
    }
    let expected = project_key.trim();
    keys.iter()
        .map(|raw| parse_project_task_number(expected, raw))
        .collect()
}

fn parse_project_task_number(expected: &str, raw: &str) -> Result<u64, Problem> {
    let TaskKey { project, number } = TaskKey::parse(raw, "task_keys")?;
    if !project.eq_ignore_ascii_case(expected) {
        return Err(Problem::invalid(
            "task_project_mismatch",
            "task_keys",
            "Every task key must belong to the selected project.",
        ));
    }
    Ok(number)
}
