use crate::{
    ProjectRole,
    application::projects::{ProjectFailure, VisibleProject},
};
use schemars::JsonSchema;
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize, JsonSchema, Clone, Copy)]
pub(crate) struct Action {
    allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    required_role: Option<&'static str>,
}

impl Action {
    const fn new(reason: Option<&'static str>, required_role: Option<&'static str>) -> Self {
        Self {
            allowed: reason.is_none(),
            reason,
            required_role,
        }
    }
    pub(crate) const fn require_author_access(self) -> Result<(), ProjectFailure> {
        if self.allowed {
            Ok(())
        } else {
            Err(ProjectFailure::CommentAuthorRequired)
        }
    }
}

#[derive(Serialize, JsonSchema, Clone, Copy)]
pub(crate) struct CollectionPermissions {
    create: Action,
}

impl CollectionPermissions {
    pub(crate) fn new(project: &VisibleProject) -> Self {
        let create = if project.role == ProjectRole::Observer {
            Action::new(Some("insufficient_project_role"), Some("member"))
        } else if project.project.archived_at().is_some() {
            Action::new(Some("project_archived"), None)
        } else {
            Action::new(None, None)
        };
        Self { create }
    }
    pub(crate) fn comment(
        self,
        actor: Uuid,
        author: Uuid,
        role: ProjectRole,
    ) -> CommentPermissions {
        let update = if self.create.allowed && actor != author {
            Action::new(Some("comment_author_required"), None)
        } else {
            self.create
        };
        CommentPermissions {
            update,
            delete: if role.manages_project() {
                self.create
            } else {
                update
            },
        }
    }
}

#[derive(Serialize, JsonSchema, Clone, Copy)]
pub(crate) struct CommentPermissions {
    pub update: Action,
    pub delete: Action,
}
