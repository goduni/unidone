use serde::Serialize;
use std::sync::Arc;
use tokio::sync::broadcast;
use uuid::Uuid;

const CHANNEL_CAPACITY: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EventScope {
    Inbox,
    Space,
    Project,
    Task,
    Resync,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MembershipTarget {
    User(Uuid),
    Space(Uuid),
    Project(Uuid),
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct LiveNotice {
    pub scope: EventScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<Uuid>,
    #[serde(skip)]
    pub recipient: Option<Uuid>,
}

#[derive(Clone, Debug)]
pub(crate) enum LiveSignal {
    Notice(Arc<LiveNotice>),
    MembershipChanged(MembershipTarget),
}

#[derive(Clone)]
pub(crate) struct LiveHub {
    sender: broadcast::Sender<LiveSignal>,
}

impl LiveHub {
    pub(crate) fn new() -> Self {
        let (sender, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self { sender }
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<LiveSignal> {
        self.sender.subscribe()
    }

    pub(crate) fn publish(&self, notice: LiveNotice) {
        let _ = self.sender.send(LiveSignal::Notice(Arc::new(notice)));
    }

    fn invalidate_membership(&self, target: MembershipTarget) {
        let _ = self.sender.send(LiveSignal::MembershipChanged(target));
    }

    pub(crate) fn user_membership_changed(&self, user_id: Uuid) {
        self.invalidate_membership(MembershipTarget::User(user_id));
    }

    pub(crate) fn space_membership_invalidated(&self, space_id: Uuid) {
        self.invalidate_membership(MembershipTarget::Space(space_id));
    }

    pub(crate) fn project_membership_invalidated(&self, project_id: Uuid) {
        self.invalidate_membership(MembershipTarget::Project(project_id));
    }

    pub(crate) fn task_changed(&self, space_id: Uuid, project_id: Uuid, task_id: Uuid) {
        self.publish(LiveNotice {
            scope: EventScope::Task,
            space_id: Some(space_id),
            project_id: Some(project_id),
            board_id: None,
            task_id: Some(task_id),
            recipient: None,
        });
        self.project_inbox(space_id, project_id);
    }

    pub(crate) fn project_changed(&self, space_id: Uuid, project_id: Uuid) {
        self.publish(LiveNotice {
            scope: EventScope::Project,
            space_id: Some(space_id),
            project_id: Some(project_id),
            board_id: None,
            task_id: None,
            recipient: None,
        });
        self.project_inbox(space_id, project_id);
    }

    pub(crate) fn space_changed(&self, space_id: Uuid) {
        self.publish(LiveNotice {
            scope: EventScope::Space,
            space_id: Some(space_id),
            project_id: None,
            board_id: None,
            task_id: None,
            recipient: None,
        });
        self.publish(LiveNotice {
            scope: EventScope::Inbox,
            space_id: Some(space_id),
            project_id: None,
            board_id: None,
            task_id: None,
            recipient: None,
        });
    }

    pub(crate) fn inbox_changed(&self, recipient: Uuid) {
        self.publish(LiveNotice {
            scope: EventScope::Inbox,
            space_id: None,
            project_id: None,
            board_id: None,
            task_id: None,
            recipient: Some(recipient),
        });
    }

    pub(crate) fn project_inbox(&self, space_id: Uuid, project_id: Uuid) {
        self.publish(LiveNotice {
            scope: EventScope::Inbox,
            space_id: Some(space_id),
            project_id: Some(project_id),
            board_id: None,
            task_id: None,
            recipient: None,
        });
    }
}
