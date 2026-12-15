use crate::application::auth::BotTokenMode;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
pub(in super::super) enum BotCommand {
    Create {
        name: String,
        login: String,
        token_name: Option<String>,
    },
    Rename {
        bot_id: Uuid,
        name: String,
    },
    IssueToken {
        bot_id: Uuid,
        name: String,
        /// `"add"` (default) appends a new token; `"rotate"` revokes existing tokens first.
        #[serde(default)]
        mode: BotTokenMode,
    },
    Revoke {
        bot_id: Uuid,
    },
}
