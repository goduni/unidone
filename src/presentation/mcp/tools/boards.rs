use super::super::{
    input::{
        ProjectLookup, Space,
        boards::{
            BoardCommand, ColumnCommand, Location, ManageBoard, ManageColumn, ManageColumnTemplate,
            TemplateCommand,
        },
    },
    output::{BoardId, BoardList, BoardRow, ColumnList, ColumnRow, ManagedColumn, TemplateId},
    permissions::{Denial, Permissions},
};
use super::{Tracker, extended_protection};
use crate::presentation::problem::Problem;
use crate::{
    BoardColumn, Completion,
    application::projects::{
        BoardChange, BoardStore, CreateColumnTemplate, ProjectAccess, SpaceColumnTemplates,
    },
};
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
use std::collections::HashSet;
use uuid::Uuid;
#[tool_router(router=boards_router,vis="pub(super)")]

impl Tracker {
    #[tool(
        meta = extended_protection(),
        description = "List boards in a project with manage_board permissions. Use list_board_columns to inspect stages.",
        annotations(read_only_hint = true)
    )]
    async fn list_boards(
        &self,
        Parameters(input): Parameters<ProjectLookup>,
    ) -> Result<Json<BoardList>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let denial = self.workflow_denial(access).await?;
        let rows = self.stores.boards.boards(access).await?;
        let boards = rows
            .iter()
            .map(|board| BoardRow {
                board_id: board.id(),
                name: board.name().into(),
                permissions: Permissions::object(
                    denial,
                    denial.or_else(|| {
                        (!board.columns().is_empty())
                            .then_some(Denial::occupied("board_has_columns"))
                    }),
                ),
            })
            .collect();
        Ok(Json(BoardList {
            permissions: Permissions::creation(denial),
            boards,
        }))
    }
    #[tool(
        meta = extended_protection(),
        description = "List ordered columns with their IDs, completion status and manage_board_column permissions. Position is zero-based.",
        annotations(read_only_hint = true)
    )]
    async fn list_board_columns(
        &self,
        Parameters(input): Parameters<Location>,
    ) -> Result<Json<ColumnList>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let denial = self.workflow_denial(access).await?;
        let board = self.stores.boards.board(access, input.board_id).await?;
        let occupied: HashSet<_> = self
            .stores
            .tasks
            .occupied_columns(access, input.board_id)
            .await?
            .into_iter()
            .collect();
        let columns = board
            .columns()
            .iter()
            .enumerate()
            .map(|(position, column)| column_row(column, position, denial, &occupied))
            .collect();
        Ok(Json(ColumnList {
            permissions: Permissions::creation(denial),
            columns,
        }))
    }
    async fn workflow_denial(&self, access: ProjectAccess) -> Result<Option<Denial>, Problem> {
        let project = self.stores.projects.get(access).await?;
        Ok(Denial::active_admin(&project))
    }
    #[tool(
        meta = extended_protection(),
        description = "Create, rename or delete an empty board in a project. Optionally supply initial columns when creating.",
        annotations(destructive_hint = true)
    )]
    async fn manage_board(
        &self,
        Parameters(input): Parameters<ManageBoard>,
    ) -> Result<Json<BoardId>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let store = &self.stores.boards;
        let board_id = match input.command {
            BoardCommand::Create { name, columns } => {
                store.create_board(access, name, columns).await?.id()
            }
            BoardCommand::Update { board_id, changes } => {
                store
                    .change_board(access, board_id, BoardChange::Rename(changes.name))
                    .await?;
                board_id
            }
            BoardCommand::Delete { board_id } => {
                store.delete_board(access, board_id).await?;
                board_id
            }
        };
        Ok(Json(BoardId { board_id }))
    }
    #[tool(
        meta = extended_protection(),
        description = "Create, batch_create, update or delete board columns. batch_create atomically appends up to 20 columns and skips existing names. Move tasks out before deleting.",
        annotations(destructive_hint = true)
    )]
    async fn manage_board_column(
        &self,
        Parameters(input): Parameters<ManageColumn>,
    ) -> Result<Json<ManagedColumn>, Problem> {
        let access = self.project(input.space_id, &input.project_key).await?;
        let outcome = apply_column_command(
            self.stores.boards.as_ref(),
            access,
            input.board_id,
            input.command,
        )
        .await?;
        Ok(Json(outcome))
    }
    #[tool(
        meta = extended_protection(),
        description = "List saved column templates and existing visible board layouts in a space.",
        annotations(read_only_hint = true)
    )]
    async fn list_column_templates(
        &self,
        Parameters(input): Parameters<Space>,
    ) -> Result<Json<SpaceColumnTemplates>, Problem> {
        self.stores
            .boards
            .column_templates(self.scope(input.space_id))
            .await
            .map(Json)
            .map_err(Problem::from)
    }
    #[tool(
        meta = extended_protection(),
        description = "Save or delete a reusable column template in a space.",
        annotations(destructive_hint = true)
    )]
    async fn manage_column_template(
        &self,
        Parameters(input): Parameters<ManageColumnTemplate>,
    ) -> Result<Json<TemplateId>, Problem> {
        let scope = self.scope(input.space_id);
        let store = &self.stores.boards;
        let template_id = match input.command {
            TemplateCommand::Create { name, columns } => {
                store
                    .create_column_template(scope, CreateColumnTemplate { name, columns })
                    .await?
                    .id
            }
            TemplateCommand::Delete { template_id } => {
                store.delete_column_template(scope, template_id).await?;
                template_id
            }
        };
        Ok(Json(TemplateId { template_id }))
    }
}

async fn apply_column_command(
    store: &dyn BoardStore,
    access: ProjectAccess,
    board: Uuid,
    command: ColumnCommand,
) -> Result<ManagedColumn, Problem> {
    let (column_id, change) = match command {
        ColumnCommand::Create { name, is_complete } => {
            BoardChange::new_column(name, Completion::from(is_complete))
        }
        ColumnCommand::BatchCreate { columns } => {
            let outcome = store.apply_columns(access, board, columns).await?;
            return Ok(ManagedColumn::batch(outcome));
        }
        ColumnCommand::Update { column_id, changes } => {
            store
                .edit_column(access, board, changes.edit(column_id)?)
                .await?;
            return Ok(ManagedColumn::single(column_id));
        }
        ColumnCommand::Delete { column_id } => (column_id, BoardChange::Remove(column_id)),
    };
    store.change_board(access, board, change).await?;
    Ok(ManagedColumn::single(column_id))
}
fn column_row(
    column: &BoardColumn,
    position: usize,
    denial: Option<Denial>,
    occupied: &HashSet<Uuid>,
) -> ColumnRow {
    let delete = denial.or_else(|| {
        occupied
            .contains(&column.id())
            .then_some(Denial::occupied("column_has_tasks"))
    });
    ColumnRow {
        column_id: column.id(),
        name: column.name().into(),
        is_complete: column.completion() == Completion::Complete,
        position,
        permissions: Permissions::object(denial, delete),
    }
}
