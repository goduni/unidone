use crate::application::comments::{CommentChanges, NewComment, PageRequest};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
pub(in super::super) struct ListComments {
    pub space_id: Uuid,
    pub task_key: String,
    #[serde(flatten)]
    pub page: PageRequest,
}
#[derive(Deserialize, JsonSchema)]
pub(in super::super) struct ManageComment {
    pub space_id: Uuid,
    pub task_key: String,
    #[serde(flatten)]
    pub command: Command,
}
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(in super::super) enum Command {
    Create(NewComment),
    Update {
        comment_id: Uuid,
        changes: CommentChanges,
    },
    Delete {
        comment_id: Uuid,
    },
    ToggleReaction {
        comment_id: Uuid,
        /// Non-empty emoji token (1-32 chars, no whitespace), for example "👍".
        emoji: String,
    },
}
