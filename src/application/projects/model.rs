use super::error::ProjectFailure;
use crate::application::field::Field;
use crate::{Project, ProjectRole, application::spaces::SpaceAccess};
use std::time::SystemTime;
use time::OffsetDateTime;
use uuid::Uuid;
#[derive(Clone, Copy)]
pub(crate) struct ProjectAccess {
    pub scope: SpaceAccess,
    pub project: Uuid,
}

pub(crate) struct VisibleProject {
    pub project: Project,
    pub role: ProjectRole,
}

pub(crate) struct MemberView {
    pub id: Uuid,
    pub space_id: Uuid,
    pub project_id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub is_active: bool,
    pub is_bot: bool,
    pub role: String,
    pub joined_at: OffsetDateTime,
}

pub(crate) struct ProjectPatch {
    pub name: Option<String>,
    pub avatar_url: Field<Option<String>>,
    pub description: Field<Option<String>>,
    pub archived: Option<bool>,
}
impl ProjectPatch {
    const fn restore_only(&self) -> bool {
        matches!(self.archived, Some(false))
            && self.name.is_none()
            && matches!(self.avatar_url, Field::Keep)
            && matches!(self.description, Field::Keep)
    }

    fn apply(self, project: &mut Project, at: SystemTime) -> Result<(), ProjectFailure> {
        if !self.restore_only() {
            project.require_active()?;
            let name = self.name.unwrap_or_else(|| project.name().into());
            let avatar = self
                .avatar_url
                .or_else(|| project.avatar_url().map(str::to_owned));
            project.update_details(name, avatar, at)?;
            if let Field::Set(description) = self.description {
                project.set_description(description, at)?;
            }
        }
        match self.archived {
            Some(true) => project.archive(at),
            Some(false) => project.restore(at),
            None => {}
        }
        Ok(())
    }
}
pub(crate) enum ProjectChange {
    Patch(ProjectPatch),
    Settings {
        name: String,
        avatar_url: Option<String>,
        description: Option<String>,
    },
    Archive,
    Restore,
}

impl ProjectChange {
    pub(crate) fn apply(self, project: &mut Project, at: SystemTime) -> Result<(), ProjectFailure> {
        match self {
            Self::Settings {
                name,
                avatar_url,
                description,
            } => {
                project.update_details(name, avatar_url, at)?;
                project.set_description(description, at)?;
            }
            Self::Patch(patch) => patch.apply(project, at)?,
            Self::Archive => project.archive(at),
            Self::Restore => project.restore(at),
        }
        Ok(())
    }
}

pub(crate) enum MemberChange {
    Add { login: String, role: ProjectRole },
    Change { user: Uuid, role: ProjectRole },
    Remove { user: Uuid },
}

pub(crate) struct CreateLabel {
    pub name: String,
    pub color: crate::LabelColor,
}

pub(crate) struct EditLabel {
    pub name: Option<String>,
    pub color: Option<crate::LabelColor>,
}
