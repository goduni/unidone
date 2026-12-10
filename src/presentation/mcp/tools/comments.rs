use super::super::{
    input::comments::{Command, ListComments, ManageComment},
    output::CommentId,
};
use super::{Tracker, extended_protection};
use crate::application::comments::CommentPage;
use crate::presentation::problem::Problem;
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
#[tool_router(router=comments_router, vis="pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(meta=extended_protection(),description="Read a task's comments newest first. Includes authors, attachment IDs, create/update/delete permissions and next_cursor. Limit 1–50 (default 20).",annotations(read_only_hint=true))]
    async fn list_task_comments(
        &self,
        Parameters(input): Parameters<ListComments>,
    ) -> Result<Json<CommentPage>, Problem> {
        let scope = self.task_access(input.space_id, &input.task_key).await?;
        self.stores
            .comments
            .list(scope, input.page)
            .await
            .map(Json)
            .map_err(Problem::from)
    }
    #[tool(meta=extended_protection(),description="Create, edit or delete one task comment. Supply text (up to 4000 characters), uploaded files, or both. Use @login for mentions and reply_to_id to reply on this task. Use begin_attachment_upload with purpose=comment and PUT each file before passing its id. Update changes may include body (null clears), add_upload_ids and remove_attachment_ids.",annotations(destructive_hint=true))]
    async fn manage_task_comment(
        &self,
        Parameters(input): Parameters<ManageComment>,
    ) -> Result<Json<CommentId>, Problem> {
        let scope = self.task_access(input.space_id, &input.task_key).await?;
        let store = &self.stores.comments;
        let comment_id = match input.command {
            Command::Create(draft) => store.create(scope, draft).await?.id,
            Command::Update {
                comment_id,
                changes,
            } => store.update(scope, comment_id, changes).await?.id,
            Command::Delete { comment_id } => {
                store.delete(scope, comment_id).await?;
                comment_id
            }
        };
        Ok(Json(CommentId { comment_id }))
    }
}
