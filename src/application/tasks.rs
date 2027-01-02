mod activity;
mod key;
mod listing;
pub(crate) use activity::{ActivityEvent, ActivityPage, ActivityPageRequest, TaskActivity};
pub(crate) use listing::{
    BoardTask, DeadlineScope, DeadlineTask, DeadlineTaskList, HitSearch, MyTaskList, MyTasksFilter,
    RelatedTask, SearchHit, TaskDetail, TaskReferenceHit, TaskSort,
};
mod model;
mod store;

pub(crate) use key::{OwnedTaskKey, TaskKey};
pub(crate) use model::{
    BulkEditOutcome, BulkEditTarget, BulkEditTasks, BulkLabelEdit, ColumnMove, CreateTask,
    EditTask, MAX_BULK_TASKS, SEARCH_PAGE_SIZE, TaskIds, TaskSearch, TaskView,
};
pub(crate) use store::{SharedTasks, TaskStore};

use crate::{
    ProjectRole,
    application::projects::{ProjectFailure, VisibleProject},
};

pub(crate) fn require_writer(visible: &VisibleProject) -> Result<(), ProjectFailure> {
    if visible.role == ProjectRole::Observer {
        return Err(ProjectFailure::Forbidden);
    }
    visible.project.require_active()?;
    Ok(())
}
