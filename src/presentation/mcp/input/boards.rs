use crate::Completion;
use crate::application::projects::{ColumnSpec, EditColumn};
use crate::presentation::problem::Problem;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Location {
    pub space_id: Uuid,
    pub project_key: String,
    pub board_id: Uuid,
}
#[derive(Deserialize, JsonSchema)]
pub(in super::super) struct ManageBoard {
    pub space_id: Uuid,
    pub project_key: String,
    #[serde(flatten)]
    pub command: BoardCommand,
}
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(in super::super) enum BoardCommand {
    Create {
        name: String,
        /// Optional initial columns to create on the new board.
        #[serde(default)]
        columns: Vec<ColumnSpec>,
    },
    Update {
        board_id: Uuid,
        changes: Name,
    },
    Delete {
        board_id: Uuid,
    },
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Name {
    pub name: String,
}
#[derive(Deserialize, JsonSchema)]
pub(in super::super) struct ManageColumn {
    pub space_id: Uuid,
    pub project_key: String,
    pub board_id: Uuid,
    #[serde(flatten)]
    pub command: ColumnCommand,
}
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(in super::super) enum ColumnCommand {
    Create {
        name: String,
        #[serde(default)]
        is_complete: bool,
    },
    /// Atomically add up to 20 columns, skipping any whose name already exists on the board.
    BatchCreate {
        columns: Vec<ColumnSpec>,
    },
    Update {
        column_id: Uuid,
        changes: ColumnChanges,
    },
    Delete {
        column_id: Uuid,
    },
}

#[derive(Deserialize, JsonSchema)]
pub(in super::super) struct ManageColumnTemplate {
    pub space_id: Uuid,
    #[serde(flatten)]
    pub command: TemplateCommand,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(in super::super) enum TemplateCommand {
    Create {
        name: String,
        columns: Vec<ColumnSpec>,
    },
    Delete {
        template_id: Uuid,
    },
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct ColumnChanges {
    pub name: Option<String>,
    pub is_complete: Option<bool>,
    pub position: Option<usize>,
}
impl ColumnChanges {
    pub(in super::super) fn edit(self, id: Uuid) -> Result<EditColumn, Problem> {
        if self.name.is_none() && self.is_complete.is_none() && self.position.is_none() {
            return Err(Problem::invalid(
                "empty_changes",
                "changes",
                "Provide name, is_complete or position to update a column.",
            ));
        }
        Ok(EditColumn {
            id,
            name: self.name,
            completion: self.is_complete.map(|done| {
                if done {
                    Completion::Complete
                } else {
                    Completion::Open
                }
            }),
            position: self.position,
        })
    }
}
