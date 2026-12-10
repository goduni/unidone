use crate::application::field::specified;
use crate::application::{field::Field, projects::ProjectPatch};
use crate::presentation::problem::Problem;
use schemars::JsonSchema;
use serde::Deserialize;
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Changes {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<String>")]
    pub avatar_url: Field<Option<String>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<String>")]
    pub description: Field<Option<String>>,
    pub archived: Option<bool>,
}
impl Changes {
    pub(super) fn patch(self) -> Result<ProjectPatch, Problem> {
        if self.name.is_none()
            && self.archived.is_none()
            && matches!(self.avatar_url, Field::Keep)
            && matches!(self.description, Field::Keep)
        {
            return Err(Problem::invalid(
                "empty_changes",
                "changes",
                "Provide name, avatar_url, description or archived to update a project.",
            ));
        }
        Ok(ProjectPatch {
            name: self.name,
            avatar_url: self.avatar_url,
            description: self.description,
            archived: self.archived,
        })
    }
}
