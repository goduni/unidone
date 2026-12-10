use crate::TaskPriority;
use crate::application::{
    field::{Field, specified},
    moment::Moment,
    projects::ProjectFailure,
    tasks::{BulkEditTasks, BulkLabelEdit, CreateTask},
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Create {
    title: String,
    due_at: Option<Moment>,
    description: Option<String>,
    board_id: Uuid,
    column_id: Uuid,
    parent_id: Option<Uuid>,
    assignee_id: Option<Uuid>,
    #[serde(default)]
    priority: TaskPriority,
    #[serde(default)]
    label_ids: Vec<Uuid>,
}

impl Create {
    pub(super) fn into_command(self) -> CreateTask {
        CreateTask {
            title: self.title,
            due_at: self.due_at,
            description: self.description,
            expected_board_id: Some(self.board_id),
            column_id: self.column_id,
            parent_id: self.parent_id,
            assignee_id: self.assignee_id,
            priority: self.priority,
            label_ids: self.label_ids,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BulkEdit {
    task_ids: Vec<Uuid>,
    #[serde(default, deserialize_with = "specified")]
    column_id: Field<Uuid>,
    #[serde(default, deserialize_with = "specified")]
    priority: Field<TaskPriority>,
    #[serde(default, deserialize_with = "specified")]
    assignee_id: Field<Option<Uuid>>,
    #[serde(default, deserialize_with = "specified")]
    due_at: Field<Option<Moment>>,
    #[serde(default, deserialize_with = "specified")]
    label_ids: Field<Vec<Uuid>>,
    #[serde(default)]
    add_label_ids: Vec<Uuid>,
    #[serde(default)]
    remove_label_ids: Vec<Uuid>,
}

impl BulkEdit {
    pub(super) fn into_command(self) -> Result<BulkEditTasks, ProjectFailure> {
        let labels = resolve_labels(self.label_ids, self.add_label_ids, self.remove_label_ids)?;
        Ok(BulkEditTasks {
            task_ids: self.task_ids,
            column_id: self.column_id,
            priority: self.priority,
            assignee_id: self.assignee_id,
            due_at: self.due_at,
            labels,
        })
    }
}

fn resolve_labels(
    replace: Field<Vec<Uuid>>,
    add: Vec<Uuid>,
    remove: Vec<Uuid>,
) -> Result<BulkLabelEdit, ProjectFailure> {
    let has_delta = !add.is_empty() || !remove.is_empty();
    match (replace, has_delta) {
        (Field::Set(_), true) => Err(ProjectFailure::InvalidBulkEdit(
            "label_ids",
            "Use either label_ids or add/remove_label_ids in one bulk edit.",
        )),
        (Field::Set(ids), false) => Ok(BulkLabelEdit::Replace(ids)),
        (Field::Keep, true) => Ok(BulkLabelEdit::Modify { add, remove }),
        (Field::Keep, false) => Ok(BulkLabelEdit::Keep),
    }
}
