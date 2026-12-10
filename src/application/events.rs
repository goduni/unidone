use serde::Serialize;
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

#[derive(Clone)]
pub(crate) struct LiveHub {
    sender: broadcast::Sender<LiveNotice>,
}

impl LiveHub {
    pub(crate) fn new() -> Self {
        let (sender, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self { sender }
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<LiveNotice> {
        self.sender.subscribe()
    }

    pub(crate) fn publish(&self, notice: LiveNotice) {
        let _ = self.sender.send(notice);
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
