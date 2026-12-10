//! Tasks and their attachments.
mod attachment;
mod draft;
pub(crate) use draft::{ProjectItem, TaskDraft};
mod entity;
mod metadata;
mod work;
pub(crate) use work::TaskWork;
mod error;

pub use attachment::{NewAttachment, TaskAttachment};
pub use error::TaskError;
pub use metadata::{LabelColor, ProjectLabel, TaskPriority};

use super::board::Board;
use std::{collections::BTreeMap, time::SystemTime};
use uuid::Uuid;

/// Inputs for a task in the current project.
pub struct NewTask<'input> {
    /// Required title.
    pub title: String,
    /// Optional description.
    pub description: Option<String>,
    /// Board and its selected column ID.
    pub column: (&'input Board, Uuid),
    /// Optional parent in this project.
    pub parent: Option<&'input Task>,
    /// ID of the user initially responsible for the task.
    pub assignee_id: Option<Uuid>,
    /// Time of creation.
    pub created_at: SystemTime,
}

/// A task with a stable identity and project-local number.
pub struct Task {
    id: Uuid,
    project_id: Uuid,
    number: u64,
    parent_id: Option<Uuid>,
    created_by: Uuid,
    created_at: SystemTime,
    work: TaskWork,
    attachments: BTreeMap<Uuid, TaskAttachment>,
}
