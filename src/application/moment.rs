use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(transparent)]
pub(crate) struct Moment(
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub OffsetDateTime,
);
