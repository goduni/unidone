use super::{ProjectAccess, ProjectFailure};
use crate::{Board, BoardError, Completion, application::spaces::SpaceAccess};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::SystemTime;
use time::OffsetDateTime;
use uuid::Uuid;

const MAX_BATCH_COLUMNS: usize = 20;
const MAX_COLUMN_NAME_CHARS: usize = 80;
const MAX_TEMPLATE_NAME_CHARS: usize = 80;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ColumnSpec {
    pub name: String,
    #[serde(default)]
    pub is_complete: bool,
}

type ColumnSpecs = Vec<ColumnSpec>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct ColumnBatchOutcome {
    pub added: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct ColumnTemplateView {
    pub id: Uuid,
    pub name: String,
    pub columns: Vec<ColumnSpec>,
    pub can_delete: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub created_at: OffsetDateTime,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct BoardLayoutView {
    pub board_id: Uuid,
    pub board_name: String,
    pub project_id: Uuid,
    pub project_name: String,
    pub columns: Vec<ColumnSpec>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct SpaceColumnTemplates {
    pub templates: Vec<ColumnTemplateView>,
    pub boards: Vec<BoardLayoutView>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateColumnTemplate {
    pub name: String,
    pub columns: Vec<ColumnSpec>,
}

fn validate_label(raw: &str, max_chars: usize) -> Option<String> {
    let trimmed = raw.trim();
    let invalid = trimmed.is_empty()
        || trimmed.chars().count() > max_chars
        || trimmed.chars().any(char::is_control);
    if invalid {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

pub(crate) fn validate_template_name(raw: &str) -> Result<String, ProjectFailure> {
    validate_label(raw, MAX_TEMPLATE_NAME_CHARS).ok_or(ProjectFailure::InvalidTemplateName)
}

pub(crate) fn validate_column_specs(specs: ColumnSpecs) -> Result<ColumnSpecs, ProjectFailure> {
    if specs.is_empty() || specs.len() > MAX_BATCH_COLUMNS {
        return Err(ProjectFailure::InvalidColumnBatch);
    }
    let mut normalized = Vec::with_capacity(specs.len());
    for spec in specs {
        let name = validate_label(&spec.name, MAX_COLUMN_NAME_CHARS)
            .ok_or(ProjectFailure::InvalidColumnBatch)?;
        normalized.push(ColumnSpec {
            name,
            is_complete: spec.is_complete,
        });
    }
    Ok(normalized)
}

pub(crate) fn append_unique_columns(
    board: &mut Board,
    specs: Vec<ColumnSpec>,
    at: SystemTime,
) -> Result<ColumnBatchOutcome, ProjectFailure> {
    let mut seen: HashSet<String> = board
        .columns()
        .iter()
        .map(|col| col.name().trim().to_lowercase())
        .collect();
    let mut added = 0_usize;
    let mut skipped = 0_usize;
    for spec in validate_column_specs(specs)? {
        if seen.insert(spec.name.to_lowercase()) {
            let id = Uuid::new_v4();
            board.append_column(id, spec.name, at)?;
            if spec.is_complete {
                board.set_column_completion(id, Completion::Complete, at)?;
            }
            added = added.saturating_add(1);
        } else {
            skipped = skipped.saturating_add(1);
        }
    }
    Ok(ColumnBatchOutcome { added, skipped })
}

pub(crate) struct EditColumn {
    pub id: Uuid,
    pub name: Option<String>,
    pub completion: Option<Completion>,
    pub position: Option<usize>,
}

pub(crate) enum BoardChange {
    Rename(String),
    Add(Uuid, String, Completion),
    Move(Uuid, usize),
    Remove(Uuid),
}

impl BoardChange {
    pub(crate) fn new_column(name: String, completion: Completion) -> (Uuid, Self) {
        let id = Uuid::new_v4();
        (id, Self::Add(id, name, completion))
    }

    pub(crate) fn apply(self, board: &mut Board, at: SystemTime) -> Result<(), BoardError> {
        match self {
            Self::Rename(name) => board.rename(name, at),
            Self::Add(id, name, completion) => {
                board.append_column(id, name, at)?;
                if completion == Completion::Complete {
                    board.set_column_completion(id, completion, at)?;
                }
                Ok(())
            }
            Self::Move(id, position) => board.move_column(id, position, at),
            Self::Remove(id) => board.remove_column(id, at),
        }
    }
}

pub(crate) type SharedBoards = Arc<dyn BoardStore>;

#[async_trait]
pub(crate) trait BoardStore: Send + Sync {
    async fn boards(&self, access: ProjectAccess) -> Result<Vec<Board>, ProjectFailure>;
    async fn board(&self, access: ProjectAccess, id: Uuid) -> Result<Board, ProjectFailure>;
    async fn create_board(
        &self,
        access: ProjectAccess,
        name: String,
        columns: Vec<ColumnSpec>,
    ) -> Result<Board, ProjectFailure>;
    async fn apply_columns(
        &self,
        access: ProjectAccess,
        board: Uuid,
        columns: Vec<ColumnSpec>,
    ) -> Result<ColumnBatchOutcome, ProjectFailure>;
    async fn edit_column(
        &self,
        access: ProjectAccess,
        board: Uuid,
        edit: EditColumn,
    ) -> Result<(), ProjectFailure>;
    async fn change_board(
        &self,
        access: ProjectAccess,
        id: Uuid,
        change: BoardChange,
    ) -> Result<(), ProjectFailure>;
    async fn delete_board(&self, access: ProjectAccess, id: Uuid) -> Result<(), ProjectFailure>;
    async fn column_templates(
        &self,
        scope: SpaceAccess,
    ) -> Result<SpaceColumnTemplates, ProjectFailure>;
    async fn create_column_template(
        &self,
        scope: SpaceAccess,
        input: CreateColumnTemplate,
    ) -> Result<ColumnTemplateView, ProjectFailure>;
    async fn delete_column_template(
        &self,
        scope: SpaceAccess,
        template: Uuid,
    ) -> Result<(), ProjectFailure>;
}
