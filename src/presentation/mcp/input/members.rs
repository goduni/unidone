use crate::{ProjectRole, SpaceRole};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
pub(in super::super) enum MemberList {
    Space {
        space_id: Uuid,
        query: Option<String>,
    },
    Project {
        space_id: Uuid,
        project_key: String,
        query: Option<String>,
    },
}
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "scope", rename_all = "snake_case")]
#[schemars(extend("type" = "object"))]
pub(in super::super) enum Membership {
    Space {
        space_id: Uuid,
        #[serde(flatten)]
        command: MemberAction<SpaceRole>,
    },
    Project {
        space_id: Uuid,
        project_key: String,
        #[serde(flatten)]
        command: MemberAction<ProjectRole>,
    },
}
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(in super::super) enum MemberAction<R> {
    Add { login: String, role: R },
    SetRole { user_id: Uuid, role: R },
    Remove { user_id: Uuid },
}
