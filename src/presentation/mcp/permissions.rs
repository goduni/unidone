use crate::application::oauth::McpAccess;
use crate::application::{
    projects::{ProjectFailure, VisibleProject},
    tasks::require_writer,
};
use crate::{ProjectRole, SpaceRole};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, JsonSchema)]
pub(super) struct Permissions(BTreeMap<&'static str, MethodPermission>);

impl Permissions {
    fn record(&mut self, methods: &[&'static str], denial: Option<Denial>) {
        let permission = MethodPermission {
            only_changes: None,
            allowed: denial.is_none(),
            denial,
        };
        self.0
            .extend(methods.iter().map(|&method| (method, permission)));
    }
    pub(super) fn creation(denial: Option<Denial>) -> Self {
        let mut permissions = Self(BTreeMap::new());
        permissions.record(&["create"], denial);
        permissions
    }
    pub(super) fn object(update: Option<Denial>, delete: Option<Denial>) -> Self {
        let mut permissions = Self(BTreeMap::new());
        permissions.record(&["update"], update);
        permissions.record(&["delete"], delete);
        permissions
    }
    pub(super) fn for_project(
        project: &VisibleProject,
        access: McpAccess,
    ) -> Result<Self, ProjectFailure> {
        let writer = require_writer(project)
            .err()
            .map(Denial::try_from)
            .transpose()?;
        let mut rights = Self(BTreeMap::new());
        rights.record(&["create_task", "update_task"], writer);
        if access == McpAccess::Management {
            rights.management(project, writer);
        }
        Ok(rights)
    }
    fn management(&mut self, project: &VisibleProject, writer: Option<Denial>) {
        let admin = Denial::admin(project);
        self.record(TASK_WRITES, writer);
        self.record(&["manage_members"], Denial::active_admin(project));
        self.record(&["update", "delete"], admin);
        if admin.is_none()
            && project.project.archived_at().is_some()
            && let Some(update) = self.0.get_mut("update")
        {
            update.only_changes = Some(Restore { archived: false });
        }
    }
}
#[derive(Clone, Copy, Serialize, JsonSchema)]
struct Restore {
    archived: bool,
}
#[derive(Clone, Copy, Serialize, JsonSchema)]
struct MethodPermission {
    #[serde(skip_serializing_if = "Option::is_none")]
    only_changes: Option<Restore>,
    allowed: bool,
    #[serde(flatten)]
    denial: Option<Denial>,
}

#[derive(Clone, Copy, Serialize, JsonSchema)]
pub(super) struct Denial {
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    required_role: Option<&'static str>,
}

impl Denial {
    pub(super) fn admin(project: &VisibleProject) -> Option<Self> {
        (!project.role.manages_project()).then_some(Self::project_role(ProjectRole::Administrator))
    }
    pub(super) fn active_admin(project: &VisibleProject) -> Option<Self> {
        Self::admin(project).or_else(|| project.project.archived_at().map(|_| Self::archived()))
    }
    pub(super) const fn occupied(reason: &'static str) -> Self {
        Self {
            reason,
            required_role: None,
        }
    }
    pub(super) fn space_admin(role: SpaceRole) -> Option<Self> {
        (!role.manages_settings()).then_some(Self::space_role(SpaceRole::Administrator))
    }
    pub(super) fn owner(role: SpaceRole) -> Option<Self> {
        (!role.can_delete_space()).then_some(Self::space_role(SpaceRole::Owner))
    }
    const fn archived() -> Self {
        Self {
            reason: "project_archived",
            required_role: None,
        }
    }
    const fn space_role(role: SpaceRole) -> Self {
        Self {
            reason: "insufficient_space_role",
            required_role: Some(role.as_str()),
        }
    }
    const fn project_role(role: ProjectRole) -> Self {
        Self {
            reason: "insufficient_project_role",
            required_role: Some(role.as_str()),
        }
    }
}
impl TryFrom<ProjectFailure> for Denial {
    type Error = ProjectFailure;

    fn try_from(failure: ProjectFailure) -> Result<Self, Self::Error> {
        if matches!(failure, ProjectFailure::Forbidden) {
            Ok(Self::project_role(ProjectRole::Member))
        } else if matches!(failure, ProjectFailure::Archived(_)) {
            Ok(Self::archived())
        } else {
            Err(failure)
        }
    }
}

const TASK_WRITES: &[&str] = &[
    "delete_task",
    "bulk_edit_tasks",
    "manage_task_comment",
    "begin_attachment_upload",
    "complete_attachment_upload",
    "delete_attachment",
];
