//! Unidone is a task tracker for solo founders and teams.

mod application;
mod domain;
mod infrastructure;
mod presentation;
mod server;

pub use server::{api, api_with_shutdown, auth_api};

pub use domain::board::{Board, BoardColumn, BoardError, Completion};
pub use domain::project::{
    ArchivedProject, BlankProjectName, CreateProjectError, EditProjectError, NewProject, Project,
    ProjectMember, ProjectRole,
};
pub use domain::space::{Space, SpaceError, SpaceMember, SpaceRole};
pub use domain::task::{
    LabelColor, NewAttachment, NewTask, ProjectLabel, Task, TaskAttachment, TaskError, TaskPriority,
};
pub use domain::user::{EmailVerificationError, InvalidUser, User, UserProfile};
