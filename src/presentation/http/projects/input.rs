use super::super::session::CurrentAccount;
use crate::{
    NewProject,
    application::projects::{ProjectAccess, ProjectChange},
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub(in crate::presentation::http) struct ProjectPath {
    space: Uuid,
    project: Uuid,
}

impl ProjectPath {
    pub(in crate::presentation::http) const fn access(
        &self,
        actor: &CurrentAccount,
    ) -> ProjectAccess {
        actor.project_access(self.space, self.project)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateProject {
    key: String,
    name: String,
    avatar_url: Option<String>,
    description: Option<String>,
}

impl CreateProject {
    pub(super) fn into_details(self) -> NewProject {
        NewProject {
            key: self.key,
            name: self.name,
            avatar_url: self.avatar_url,
            description: self.description,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    name: String,
    avatar_url: Option<String>,
    description: Option<String>,
}

impl Settings {
    pub(super) fn into_change(self) -> ProjectChange {
        ProjectChange::Settings {
            name: self.name,
            avatar_url: self.avatar_url,
            description: self.description,
        }
    }
}
