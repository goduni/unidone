use crate::application::projects::ColumnSpec;
use crate::presentation::project_changes::Changes;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct List {
    pub space_id: Uuid,
    pub project_key: Option<String>,
}
#[derive(Deserialize, JsonSchema)]
pub(in super::super) struct Manage {
    pub space_id: Uuid,
    pub project_key: String,
    #[serde(flatten)]
    pub command: Command,
}
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(in super::super) enum Command {
    Create {
        name: String,
        avatar_url: Option<String>,
        description: Option<String>,
        /// Optional initial columns for the project's first board.
        #[serde(default)]
        columns: Vec<ColumnSpec>,
    },
    Update {
        changes: Changes,
    },
    Delete {
        #[serde(default)]
        delete_contents: bool,
    },
}
