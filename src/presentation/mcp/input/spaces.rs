use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
pub(in super::super) enum SpaceCommand {
    Create {
        name: String,
    },
    Update {
        space_id: Uuid,
        changes: Name,
    },
    Delete {
        space_id: Uuid,
        #[serde(default)]
        delete_contents: bool,
    },
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Name {
    pub name: String,
}
