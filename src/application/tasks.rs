mod activity;
mod key;
mod listing;
pub(crate) use activity::{
    ActivityEvent, ActivityPage, ActivityPageRequest, DependencyActivity, TaskActivity,
};
pub(crate) use listing::{
    BoardTask, DeadlineScope, DeadlineTask, DeadlineTaskList, HitSearch, SearchHit,
    TaskReferenceHit,
};
mod model;
mod store;

pub(crate) use key::TaskKey;
pub(crate) use model::{
    BulkEditOutcome, BulkEditTarget, BulkEditTasks, BulkLabelEdit, ColumnMove, CreateTask,
    DependencyEdits, EditTask, MAX_BULK_TASKS, SEARCH_PAGE_SIZE, TaskDependencies,
    TaskDependencySummary, TaskIds, TaskSearch, TaskView,
};
pub(crate) use store::{ProjectDependencyMap, SharedTasks, TaskStore};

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
