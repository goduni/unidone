use super::super::input::TaskLookup;
use super::super::input::files::{DeleteTask, File, Upload};
use super::super::output::{Download, Task, TaskCard};
use super::{Tracker, extended_protection};
use crate::application::attachments::{Attachment, TaskAccess, UploadDetails, UploadTicket};
use crate::presentation::problem::Problem;
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
use uuid::Uuid;
#[tool_router(router = files_router, vis="pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    pub(super) async fn task_access(&self, space: Uuid, key: &str) -> Result<TaskAccess, Problem> {
        let (project, task) = self.task(space, key).await?;
        Ok(TaskAccess {
            project,
            task: task.id,
        })
    }

    #[tool(
        meta = extended_protection(),
        description = "Delete a task. Set delete_contents to true to also remove its subtasks, comments and files.",
        annotations(destructive_hint = true)
    )]
    async fn delete_task(&self, Parameters(input): Parameters<DeleteTask>) -> Result<(), Problem> {
        let (project, task) = self.task(input.space_id, &input.task_key).await?;
        self.stores
            .tasks
            .delete(project, task.id, input.delete_contents.into())
            .await
            .map_err(Problem::from)
    }

    #[tool(
        name = "get_task",
        meta = extended_protection(),
        description = "Read a task by key, including its blocked_by/blocks dependencies, attachment IDs and metadata.",
        annotations(read_only_hint = true)
    )]
    async fn task_with_attachments(
        &self,
        Parameters(input): Parameters<TaskLookup>,
    ) -> Result<Json<TaskCard>, Problem> {
        let (project, task) = self.task(input.space_id, &input.task_key).await?;
        let dependencies = self.stores.tasks.dependencies(project, task.id).await?;
        let attachments = self
            .stores
            .attachments
            .list(TaskAccess {
                project,
                task: task.id,
            })
            .await?;
        Ok(Json(TaskCard {
            task: Task::with_dependencies(task, dependencies),
            attachments,
        }))
    }
    #[tool(
        meta = extended_protection(),
        description = "Start a file upload. PUT the file bytes to the returned URL with the supplied headers, for purpose=task call complete_attachment_upload, for purpose=comment pass the returned id to manage_task_comment.",
        annotations(destructive_hint = false)
    )]
    async fn begin_attachment_upload(
        &self,
        Parameters(input): Parameters<Upload>,
    ) -> Result<Json<UploadTicket>, Problem> {
        let access = self.task_access(input.space_id, &input.task_key).await?;
        let details = UploadDetails {
            purpose: input.purpose,
            file_name: input.file_name,
            content_type: input
                .content_type
                .unwrap_or_else(|| "application/octet-stream".into()),
            size_bytes: input.size_bytes,
        };
        self.stores
            .attachments
            .begin(access, details)
            .await
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = extended_protection(),
        description = "Verify uploaded bytes and attach the file to this task.",
        annotations(destructive_hint = false)
    )]
    async fn complete_attachment_upload(
        &self,
        Parameters(input): Parameters<File>,
    ) -> Result<Json<Attachment>, Problem> {
        let access = self.task_access(input.space_id, &input.task_key).await?;
        self.stores
            .attachments
            .complete(access, input.attachment_id)
            .await
            .map(Json)
            .map_err(Problem::from)
    }

    #[tool(
        meta = extended_protection(),
        description = "Get a temporary URL for downloading a task attachment.",
        annotations(read_only_hint = true)
    )]
    async fn download_attachment(
        &self,
        Parameters(input): Parameters<File>,
    ) -> Result<Json<Download>, Problem> {
        let access = self.task_access(input.space_id, &input.task_key).await?;
        let url = self
            .stores
            .attachments
            .download(access, input.attachment_id)
            .await?;
        Ok(Json(Download { url }))
    }

    #[tool(
        meta = extended_protection(),
        description = "Delete an attachment from this task.",
        annotations(destructive_hint = true)
    )]
    async fn delete_attachment(&self, Parameters(input): Parameters<File>) -> Result<(), Problem> {
        let access = self.task_access(input.space_id, &input.task_key).await?;
        self.stores
            .attachments
            .remove(access, input.attachment_id)
            .await
            .map_err(Problem::from)
    }
}
