use crate::TaskPriority;
use crate::application::{
    comments::{Author, TimelineKey, parse_timeline_cursor},
    projects::ProjectFailure,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

#[derive(Serialize, JsonSchema)]
pub(crate) struct TaskActivity {
    pub id: Uuid,
    pub kind: String,
    pub actor: Author,
    pub details: Value,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub created_at: OffsetDateTime,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ActivityPage {
    pub activities: Vec<TaskActivity>,
    pub next_cursor: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ActivityPageRequest {
    cursor: Option<String>,
    limit: Option<u8>,
}

type ActivityResult<T> = Result<T, ProjectFailure>;

impl ActivityPageRequest {
    pub(crate) const fn new(cursor: Option<String>, limit: Option<u8>) -> Self {
        Self { cursor, limit }
    }

    pub(crate) fn limit(&self) -> ActivityResult<u8> {
        let limit = self.limit.unwrap_or(50);
        if !(1..=100).contains(&limit) {
            return Err(ProjectFailure::ActivityPageLimit);
        }
        Ok(limit)
    }

    pub(crate) fn start(&self) -> ActivityResult<Option<TimelineKey>> {
        let Some(cursor) = &self.cursor else {
            return Ok(None);
        };
        parse_timeline_cursor(cursor)
            .map(Some)
            .ok_or(ProjectFailure::ActivityCursor)
    }
}

pub(crate) struct DependencyActivity<'event> {
    pub direction: &'event str,
    pub task_id: Uuid,
    pub reference: &'event str,
    pub title: &'event str,
}

pub(crate) enum ActivityEvent<'event> {
    Created {
        column: &'event str,
    },
    TitleChanged {
        from: &'event str,
        to: &'event str,
    },
    DescriptionChanged {
        cleared: bool,
    },
    StatusChanged {
        from: Option<&'event str>,
        to: Option<&'event str>,
    },
    AssigneeChanged {
        from_name: Option<&'event str>,
        to_name: Option<&'event str>,
    },
    PriorityChanged {
        from: TaskPriority,
        to: TaskPriority,
    },
    DueChanged {
        from: Option<OffsetDateTime>,
        to: Option<OffsetDateTime>,
    },
    LabelsChanged {
        added: Vec<String>,
        removed: Vec<String>,
    },
    AttachmentAdded {
        file_name: &'event str,
    },
    AttachmentRemoved {
        file_name: &'event str,
    },
    DependencyAdded(DependencyActivity<'event>),
    DependencyRemoved(DependencyActivity<'event>),
}

impl ActivityEvent<'_> {
    pub(crate) const fn kind(&self) -> &'static str {
        match self {
            Self::Created { .. } => "created",
            Self::TitleChanged { .. } => "title_changed",
            Self::DescriptionChanged { .. } => "description_changed",
            Self::StatusChanged { .. } => "status_changed",
            Self::AssigneeChanged { .. } => "assignee_changed",
            Self::PriorityChanged { .. } => "priority_changed",
            Self::DueChanged { .. } => "due_changed",
            Self::LabelsChanged { .. } => "labels_changed",
            Self::AttachmentAdded { .. } => "attachment_added",
            Self::AttachmentRemoved { .. } => "attachment_removed",
            Self::DependencyAdded(_) => "dependency_added",
            Self::DependencyRemoved(_) => "dependency_removed",
        }
    }

    pub(crate) fn details(&self) -> Value {
        match self {
            Self::Created { column } => json!({ "column": column }),
            Self::TitleChanged { from, to } => pair_json(from, to),
            Self::DescriptionChanged { cleared } => json!({ "cleared": cleared }),
            Self::StatusChanged { from, to } => pair_json(from, to),
            Self::AssigneeChanged { from_name, to_name } => {
                json!({ "from_name": from_name, "to_name": to_name })
            }
            Self::PriorityChanged { from, to } => pair_json(from.as_str(), to.as_str()),
            Self::DueChanged { from, to } => pair_json(format_time(*from), format_time(*to)),
            Self::LabelsChanged { added, removed } => json!({ "added": added, "removed": removed }),
            Self::AttachmentAdded { file_name } | Self::AttachmentRemoved { file_name } => {
                json!({ "file_name": file_name })
            }
            Self::DependencyAdded(change) | Self::DependencyRemoved(change) => {
                dependency_json(change)
            }
        }
    }
}

fn dependency_json(change: &DependencyActivity<'_>) -> Value {
    json!({
        "direction": change.direction,
        "task_id": change.task_id,
        "reference": change.reference,
        "title": change.title,
    })
}

fn pair_json<T: Serialize>(from: T, to: T) -> Value {
    json!({ "from": from, "to": to })
}

fn format_time(moment: Option<OffsetDateTime>) -> Option<String> {
    let stamp = moment?;
    stamp.format(&Rfc3339).ok()
}

#[cfg(test)]
mod tests {
    use super::{ActivityEvent, DependencyActivity};
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn dependency_activity_serializes_kind_and_details() {
        let id = Uuid::new_v4();
        let added = ActivityEvent::DependencyAdded(DependencyActivity {
            direction: "blocked_by",
            task_id: id,
            reference: "UNIDONE-1",
            title: "Setup",
        });
        assert_eq!(added.kind(), "dependency_added");
        assert_eq!(
            added.details(),
            json!({"direction": "blocked_by", "task_id": id, "reference": "UNIDONE-1", "title": "Setup"})
        );
        let removed = ActivityEvent::DependencyRemoved(DependencyActivity {
            direction: "blocks",
            task_id: id,
            reference: "UNIDONE-2",
            title: "Ship",
        });
        assert_eq!(removed.kind(), "dependency_removed");
    }
}
