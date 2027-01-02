use crate::presentation::http::extract::{Input, Path, Query};
mod input;
mod response;
use super::{deletion::DeleteOptions, rate_limit, session::CurrentAccount};
use crate::TaskPriority;
use crate::application::{
    auth::Auth,
    projects::ProjectFailure,
    tasks::{
        ActivityPage, ActivityPageRequest, BoardTask, BulkEditOutcome, DeadlineScope,
        DeadlineTaskList, HitSearch, MyTaskList, MyTasksFilter, OwnedTaskKey, SearchHit,
        SharedTasks, TaskKey, TaskReferenceHit, TaskSort,
    },
};
use crate::presentation::task_changes::TaskChanges;
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    middleware,
    routing::{get, post},
};
use input::{BulkEdit, Create};
use response::{TaskDetailResponse, TaskResponse};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct ProjectPath {
    space: Uuid,
    project: Uuid,
}
#[derive(Deserialize)]
struct TaskPath {
    space: Uuid,
    project: Uuid,
    task: Uuid,
}

pub(crate) fn routes(store: SharedTasks) -> Router<Auth> {
    let listing = listing_routes(store.clone());
    let tasks = Router::new()
        .route("/", get(list).post(create))
        .route("/bulk", post(bulk_edit))
        .route("/{task}", get(one).patch(edit).delete(remove))
        .route("/{task}/activity", get(activity))
        .layer(Extension(store));
    listing.nest("/api/spaces/{space}/projects/{project}/tasks", tasks)
}

fn listing_routes(store: SharedTasks) -> Router<Auth> {
    let search = get(hits).route_layer(middleware::from_fn_with_state(
        ("task_search", 120_usize),
        rate_limit::route_middleware,
    ));
    Router::new()
        .route("/api/task-deadlines", get(deadlines))
        .route("/api/my-tasks", get(my_tasks))
        .route("/api/spaces/{space}/task-search", search)
        .route("/api/spaces/{space}/task-reference", get(by_reference))
        .route("/api/spaces/{space}/task-references", get(by_references))
        .route(
            "/api/spaces/{space}/projects/{project}/boards/{board}/tasks",
            get(board_rows),
        )
        .layer(Extension(store))
}
#[derive(Deserialize)]
struct BoardPath {
    space: Uuid,
    project: Uuid,
    board: Uuid,
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct BoardFilter {
    #[serde(rename = "q")]
    query: String,
}
async fn board_rows(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<BoardPath>,
    Query(filter): Query<BoardFilter>,
) -> Result<Json<Vec<BoardTask>>, ProjectFailure> {
    Ok(Json(
        store
            .board_tasks(
                actor.project_access(path.space, path.project),
                path.board,
                filter.query.trim(),
            )
            .await?,
    ))
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct SearchQuery {
    #[serde(rename = "q")]
    query: String,
    project: Option<Uuid>,
    assignee_id: Option<Uuid>,
    mine: bool,
    priority: Option<TaskPriority>,
    is_complete: Option<bool>,
    sort: TaskSort,
    offset: u32,
    limit: Option<u16>,
}
async fn hits(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(search): Query<SearchQuery>,
) -> Result<Json<Vec<SearchHit>>, ProjectFailure> {
    let assignee_id = search.mine.then_some(actor.0.id).or(search.assignee_id);
    let filter = HitSearch {
        project: search.project,
        query: search.query.trim().to_owned(),
        assignee_id,
        priority: search.priority,
        is_complete: search.is_complete,
        sort: search.sort,
        offset: search.offset,
        limit: search.limit.unwrap_or(51).clamp(1, 100),
    };
    Ok(Json(store.search_hits(actor.access(space), filter).await?))
}
async fn list(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
) -> Result<Json<Vec<TaskResponse>>, ProjectFailure> {
    let tasks = store
        .list(actor.project_access(path.space, path.project))
        .await?;
    Ok(Json(tasks.into_iter().map(TaskResponse::from).collect()))
}
async fn create(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Input(input): Input<Create>,
) -> Result<(StatusCode, Json<TaskResponse>), ProjectFailure> {
    let task = store
        .create(
            actor.project_access(path.space, path.project),
            input.into_command(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(task.into())))
}
async fn one(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<TaskPath>,
) -> Result<Json<TaskDetailResponse>, ProjectFailure> {
    Ok(Json(
        store
            .detail(actor.project_access(path.space, path.project), path.task)
            .await?
            .into(),
    ))
}
async fn edit(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<TaskPath>,
    Input(input): Input<TaskChanges>,
) -> Result<StatusCode, ProjectFailure> {
    let _ = store
        .edit(
            actor.project_access(path.space, path.project),
            path.task,
            input.into_command(),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn bulk_edit(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<ProjectPath>,
    Input(input): Input<BulkEdit>,
) -> Result<Json<BulkEditOutcome>, ProjectFailure> {
    let command = input.into_command()?;
    let outcome = store
        .bulk_edit(actor.project_access(path.space, path.project), command)
        .await?;
    Ok(Json(outcome))
}
async fn remove(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<TaskPath>,
    Query(options): Query<DeleteOptions>,
) -> Result<StatusCode, ProjectFailure> {
    store
        .delete(
            actor.project_access(path.space, path.project),
            path.task,
            options.mode(),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceQuery {
    key: String,
}

async fn by_reference(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(query): Query<ReferenceQuery>,
) -> Result<Json<TaskReferenceHit>, ProjectFailure> {
    let key = TaskKey::parse(&query.key, "key")?;
    Ok(Json(store.by_reference(actor.access(space), &key).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferencesQuery {
    keys: String,
}

async fn by_references(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(query): Query<ReferencesQuery>,
) -> Result<Json<Vec<TaskReferenceHit>>, ProjectFailure> {
    let keys = OwnedTaskKey::parse_list(&query.keys, "keys")?;
    Ok(Json(store.by_references(actor.access(space), &keys).await?))
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct DeadlineQuery {
    scope: DeadlineScope,
}

async fn deadlines(
    Extension(store): Extension<SharedTasks>,
    CurrentAccount(actor): CurrentAccount,
    Query(query): Query<DeadlineQuery>,
) -> Result<Json<DeadlineTaskList>, ProjectFailure> {
    Ok(Json(store.deadlines(actor.id, query.scope).await?))
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct MyTasksQuery {
    project: Option<Uuid>,
    priority: Option<TaskPriority>,
    is_complete: Option<bool>,
    sort: Option<TaskSort>,
    offset: u32,
    limit: Option<u16>,
}

async fn my_tasks(
    Extension(store): Extension<SharedTasks>,
    CurrentAccount(actor): CurrentAccount,
    Query(query): Query<MyTasksQuery>,
) -> Result<Json<MyTaskList>, ProjectFailure> {
    let filter = MyTasksFilter {
        project: query.project,
        priority: query.priority,
        is_complete: Some(query.is_complete.unwrap_or(false)),
        sort: query.sort.unwrap_or(TaskSort::Priority),
        offset: query.offset,
        limit: query.limit.unwrap_or(50).clamp(1, 200),
    };
    Ok(Json(store.my_tasks(actor.id, filter).await?))
}

async fn activity(
    Extension(store): Extension<SharedTasks>,
    actor: CurrentAccount,
    Path(path): Path<TaskPath>,
    Query(page): Query<ActivityPageRequest>,
) -> Result<Json<ActivityPage>, ProjectFailure> {
    Ok(Json(
        store
            .activity(
                actor.project_access(path.space, path.project),
                path.task,
                page,
            )
            .await?,
    ))
}
