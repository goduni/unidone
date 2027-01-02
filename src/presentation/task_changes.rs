use crate::TaskPriority;
use crate::application::field::{Field, specified};
use crate::application::moment::Moment;
use crate::application::projects::ProjectFailure;
use crate::application::tasks::{BulkLabelEdit, ColumnMove, EditTask};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct TaskChanges {
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "String")]
    title: Field<String>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<String>")]
    due_at: Field<Option<Moment>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<String>")]
    description: Field<Option<String>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Option<Uuid>")]
    assignee_id: Field<Option<Uuid>>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Uuid")]
    column_id: Field<Uuid>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "u64")]
    position: Field<u64>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "TaskPriority")]
    priority: Field<TaskPriority>,
    #[serde(default, deserialize_with = "specified")]
    #[schemars(with = "Vec<Uuid>")]
    label_ids: Field<Vec<Uuid>>,
}

impl TaskChanges {
    pub(super) fn into_command(self) -> EditTask {
        self.into_command_with(ColumnMove::Same)
    }

    pub(super) fn into_cross_board_command(self) -> EditTask {
        self.into_command_with(ColumnMove::Any)
    }

    fn into_command_with(self, column_move: ColumnMove) -> EditTask {
        EditTask {
            title: self.title,
            due_at: self.due_at,
            description: self.description,
            assignee_id: self.assignee_id,
            column_id: self.column_id,
            column_move,
            position: self.position,
            priority: self.priority,
            label_ids: self.label_ids,
        }
    }
}

pub(super) fn resolve_bulk_labels(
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
