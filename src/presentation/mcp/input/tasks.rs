use crate::TaskPriority;
use crate::application::{
    field::{Field, specified},
    moment::Moment,
    projects::ProjectFailure,
    tasks::{ActivityPageRequest, BulkEditTarget, BulkEditTasks},
};
use crate::presentation::task_changes::resolve_bulk_labels;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct BulkEdit {
    pub space_id: Uuid,
    pub project_key: String,
    /// Between 1 and 100 task keys in the selected project, for example `["WEB-1", "WEB-2"]`.
    pub task_keys: Vec<String>,
    /// Supply changed fields only. Setting `column_id` moves tasks across columns or boards in the project.
    pub changes: BulkTaskChanges,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct BulkTaskChanges {
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Uuid")]
    column_id: Field<Uuid>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "TaskPriority")]
    priority: Field<TaskPriority>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<Uuid>")]
    assignee_id: Field<Option<Uuid>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<String>")]
    due_at: Field<Option<Moment>>,
    /// Replace all labels on every selected task. Cannot be combined with `add_label_ids` or `remove_label_ids`.
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Vec<Uuid>")]
    label_ids: Field<Vec<Uuid>>,
    #[serde(default)]
    add_label_ids: Vec<Uuid>,
    #[serde(default)]
    remove_label_ids: Vec<Uuid>,
}

impl BulkTaskChanges {
    pub(in super::super) fn into_command(
        self,
        numbers: Vec<u64>,
    ) -> Result<BulkEditTasks, ProjectFailure> {
        let labels =
            resolve_bulk_labels(self.label_ids, self.add_label_ids, self.remove_label_ids)?;
        Ok(BulkEditTasks {
            target: BulkEditTarget::Numbers(numbers),
            column_id: self.column_id,
            priority: self.priority,
            assignee_id: self.assignee_id,
            due_at: self.due_at,
            labels,
        })
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct ListActivity {
    space_id: Uuid,
    task_key: String,
    cursor: Option<String>,
    /// Page size from 1 to 100 (default 50).
    limit: Option<u8>,
}

impl ListActivity {
    pub(in super::super) const fn space_id(&self) -> Uuid {
        self.space_id
    }

    pub(in super::super) fn task_key(&self) -> &str {
        &self.task_key
    }

    pub(in super::super) fn page(self) -> ActivityPageRequest {
        ActivityPageRequest::new(self.cursor, self.limit)
    }
}
