pub(crate) mod admin;
pub(crate) mod attachments;
pub(crate) mod auth;
pub(crate) mod avatars;
pub(crate) mod calendar;
pub(crate) mod channels;
pub(crate) mod comments;
pub(crate) mod events;
pub(crate) mod field;
pub(crate) mod mailer;
pub(crate) mod moment;
pub(crate) mod notifications;
pub(crate) mod projects;
pub(crate) mod spaces;
pub(crate) mod tasks;

use projects::{SharedBoards, SharedProjects};
use spaces::SharedSpaces;
use tasks::SharedTasks;

#[derive(Clone)]
pub(crate) struct TrackerStores {
    pub inbox: notifications::SharedInbox,
    pub spaces: SharedSpaces,
    pub attachments: attachments::SharedAttachments,
    pub comments: comments::SharedComments,
    pub projects: SharedProjects,
    pub boards: SharedBoards,
    pub tasks: SharedTasks,
}
pub(crate) mod oauth;
pub(crate) mod shutdown;
