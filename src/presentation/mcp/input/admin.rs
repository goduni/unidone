use crate::application::admin::{UserFilter, UserUpdate};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Status {
    /// Pass 1 to 100 to also include recent admin audit entries; omit to skip audit log.
    audit_limit: Option<i64>,
}

impl Status {
    pub(in super::super) const fn audit_limit(&self) -> Option<i64> {
        self.audit_limit
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Users {
    query: Option<String>,
    #[serde(default)]
    filter: UserFilter,
}

impl Users {
    pub(in super::super) fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    pub(in super::super) const fn filter(&self) -> UserFilter {
        self.filter
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
pub(in super::super) enum UserCommand {
    Create {
        name: String,
        login: String,
        email: Option<String>,
        #[serde(default)]
        is_admin: bool,
    },
    Update {
        user_id: Uuid,
        changes: UserUpdate,
    },
    RevokeSessions {
        user_id: Uuid,
    },
    RevokeTokens {
        user_id: Uuid,
    },
    IssuePasswordReset {
        user_id: Uuid,
    },
}
