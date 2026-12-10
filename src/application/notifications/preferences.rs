use super::TaskTarget;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Category {
    Comments,
    Status,
    Moves,
    Content,
    Files,
    Subtasks,
    Deadlines,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
pub(crate) enum Subscription {
    GetTask(TaskTarget),
    SetTask(TaskSettings),
    GetTeam(TeamScope),
    SetTeam {
        #[serde(flatten)]
        scope: TeamScope,
        enabled: bool,
    },
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskSettings {
    #[serde(flatten)]
    pub target: TaskTarget,
    pub categories: Vec<Category>,
    pub warning_minutes: Option<i32>,
}
#[derive(Deserialize, JsonSchema)]
pub(crate) struct TeamScope {
    pub space_id: Uuid,
    pub project_key: Option<String>,
}

#[derive(Default, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Preference {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories: Option<Vec<Category>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning_minutes: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_changes: Option<bool>,
}
