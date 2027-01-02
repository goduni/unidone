use super::{ProjectFailure, Write};
use crate::{
    application::tasks::{
        ActivityEvent, DependencyActivity, DependencyEdits, ProjectDependencyMap, TaskDependencies,
        TaskDependencySummary,
    },
    infrastructure::postgres::activity,
};
use sqlx::{FromRow, PgExecutor, PgPool};
use std::collections::{BTreeMap, BTreeSet};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(super) struct DependencyScope {
    pub project: Uuid,
    pub actor: Uuid,
}

#[derive(Clone, Copy)]
pub(super) struct DependencyEdge {
    pub blocker: Uuid,
    pub dependent: Uuid,
}

#[derive(FromRow)]
struct TaskMeta {
    reference: String,
    title: String,
}

const BLOCKED_BY_SQL: &str =
    "SELECT t.id, p.key || '-' || t.number AS reference, t.title, c.is_complete
    FROM task_dependencies d
    JOIN tasks t ON t.project_id = d.project_id AND t.id = d.blocker_id
    JOIN projects p ON p.id = t.project_id
    JOIN board_columns c ON c.board_id = t.board_id AND c.id = t.column_id
    WHERE d.project_id = $1 AND d.blocked_id = $2
    ORDER BY t.number ASC";

const BLOCKS_SQL: &str =
    "SELECT t.id, p.key || '-' || t.number AS reference, t.title, c.is_complete
    FROM task_dependencies d
    JOIN tasks t ON t.project_id = d.project_id AND t.id = d.blocked_id
    JOIN projects p ON p.id = t.project_id
    JOIN board_columns c ON c.board_id = t.board_id AND c.id = t.column_id
    WHERE d.project_id = $1 AND d.blocker_id = $2
    ORDER BY t.number ASC";

const CYCLE_CHECK_SQL: &str = "WITH RECURSIVE reachable(task_id) AS (
        SELECT $2::uuid
        UNION
        SELECT d.blocked_id
        FROM task_dependencies d
        JOIN reachable r ON d.blocker_id = r.task_id
        WHERE d.project_id = $1
    )
    SELECT EXISTS(SELECT 1 FROM reachable WHERE task_id = $3)";

struct SummaryQuery {
    sql: &'static str,
    operation: &'static str,
}

const BLOCKED_BY_QUERY: SummaryQuery = SummaryQuery {
    sql: BLOCKED_BY_SQL,
    operation: "read task blockers",
};

const BLOCKS_QUERY: SummaryQuery = SummaryQuery {
    sql: BLOCKS_SQL,
    operation: "read blocked tasks",
};

const PROJECT_DEPS_SQL: &str = "SELECT d.blocker_id, d.blocked_id AS dependent_id,
       p.key || '-' || blocker.number AS blocker_reference,
       blocker.title AS blocker_title,
       blocker_col.is_complete AS blocker_complete,
       p.key || '-' || dependent.number AS dependent_reference,
       dependent.title AS dependent_title,
       dependent_col.is_complete AS dependent_complete
    FROM task_dependencies d
    JOIN projects p ON p.id = d.project_id
    JOIN tasks blocker ON blocker.project_id = d.project_id AND blocker.id = d.blocker_id
    JOIN board_columns blocker_col
      ON blocker_col.board_id = blocker.board_id AND blocker_col.id = blocker.column_id
    JOIN tasks dependent ON dependent.project_id = d.project_id AND dependent.id = d.blocked_id
    JOIN board_columns dependent_col
      ON dependent_col.board_id = dependent.board_id AND dependent_col.id = dependent.column_id
    WHERE d.project_id = $1
    ORDER BY blocker.number ASC, dependent.number ASC";

#[derive(FromRow)]
struct ProjectDepRow {
    blocker_id: Uuid,
    dependent_id: Uuid,
    blocker_reference: String,
    blocker_title: String,
    blocker_complete: bool,
    dependent_reference: String,
    dependent_title: String,
    dependent_complete: bool,
}

pub(super) async fn read_for_project(
    pool: &PgPool,
    project: Uuid,
) -> Result<ProjectDependencyMap, ProjectFailure> {
    let rows = sqlx::query_as::<_, ProjectDepRow>(PROJECT_DEPS_SQL)
        .bind(project)
        .fetch_all(pool)
        .await
        .map_err(ProjectFailure::storage("read project task dependencies"))?;
    Ok(group_project_rows(rows))
}

impl ProjectDepRow {
    fn into_summaries(self) -> (TaskDependencySummary, TaskDependencySummary) {
        let blocker = TaskDependencySummary {
            id: self.blocker_id,
            reference: self.blocker_reference,
            title: self.blocker_title,
            is_complete: self.blocker_complete,
        };
        let dependent = TaskDependencySummary {
            id: self.dependent_id,
            reference: self.dependent_reference,
            title: self.dependent_title,
            is_complete: self.dependent_complete,
        };
        (blocker, dependent)
    }
}

fn group_project_rows(rows: Vec<ProjectDepRow>) -> ProjectDependencyMap {
    let mut map: ProjectDependencyMap = BTreeMap::new();
    for row in rows {
        let (blocker, dependent) = row.into_summaries();
        let (blocker_id, dependent_id) = (blocker.id, dependent.id);
        map.entry(dependent_id)
            .or_default()
            .blocked_by
            .push(blocker);
        map.entry(blocker_id).or_default().blocks.push(dependent);
    }
    map
}

pub(super) async fn read_for_task(
    pool: &PgPool,
    project: Uuid,
    task_id: Uuid,
) -> Result<TaskDependencies, ProjectFailure> {
    let blocked_by = fetch_summaries(pool, &BLOCKED_BY_QUERY, project, task_id).await?;
    let blocks = fetch_summaries(pool, &BLOCKS_QUERY, project, task_id).await?;
    Ok(TaskDependencies { blocked_by, blocks })
}

pub(super) async fn read_for_task_tx(
    tx: &mut Write,
    project: Uuid,
    task_id: Uuid,
) -> Result<TaskDependencies, ProjectFailure> {
    let blocked_by = fetch_summaries(&mut **tx, &BLOCKED_BY_QUERY, project, task_id).await?;
    let blocks = fetch_summaries(&mut **tx, &BLOCKS_QUERY, project, task_id).await?;
    Ok(TaskDependencies { blocked_by, blocks })
}

async fn fetch_summaries<'exec>(
    executor: impl PgExecutor<'exec>,
    query: &SummaryQuery,
    project: Uuid,
    task_id: Uuid,
) -> Result<Vec<TaskDependencySummary>, ProjectFailure> {
    sqlx::query_as::<_, TaskDependencySummary>(query.sql)
        .bind(project)
        .bind(task_id)
        .fetch_all(executor)
        .await
        .map_err(ProjectFailure::storage(query.operation))
}

pub(super) async fn add(
    tx: &mut Write,
    scope: DependencyScope,
    edge: DependencyEdge,
) -> Result<bool, ProjectFailure> {
    let (blocker_meta, dependent_meta) = validate_new_edge(tx, scope.project, edge).await?;
    if !insert_edge(tx, scope.project, edge).await? {
        return Ok(false);
    }
    record_added(
        tx,
        scope.actor,
        (edge.blocker, &blocker_meta),
        (edge.dependent, &dependent_meta),
    )
    .await?;
    touch_both(tx, edge).await?;
    Ok(true)
}

async fn validate_new_edge(
    tx: &mut Write,
    project: Uuid,
    edge: DependencyEdge,
) -> Result<(TaskMeta, TaskMeta), ProjectFailure> {
    let blocker_meta = read_meta(tx, project, edge.blocker).await?;
    if edge.blocker == edge.dependent {
        return Err(ProjectFailure::DependencyCycle);
    }
    let dependent_meta = read_meta(tx, project, edge.dependent).await?;
    if would_create_cycle(tx, project, edge).await? {
        return Err(ProjectFailure::DependencyCycle);
    }
    Ok((blocker_meta, dependent_meta))
}

async fn insert_edge(
    tx: &mut Write,
    project: Uuid,
    edge: DependencyEdge,
) -> Result<bool, ProjectFailure> {
    let inserted = sqlx::query(
        "INSERT INTO task_dependencies (project_id, blocker_id, blocked_id)
         VALUES ($1, $2, $3)
         ON CONFLICT (blocker_id, blocked_id) DO NOTHING",
    )
    .bind(project)
    .bind(edge.blocker)
    .bind(edge.dependent)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("add task dependency"))?;
    Ok(inserted.rows_affected() > 0)
}

pub(super) async fn remove(
    tx: &mut Write,
    scope: DependencyScope,
    edge: DependencyEdge,
) -> Result<bool, ProjectFailure> {
    let dependent_meta = read_meta(tx, scope.project, edge.dependent).await?;
    if !delete_edge(tx, scope.project, edge).await? {
        return Ok(false);
    }
    let blocker_meta = read_meta(tx, scope.project, edge.blocker).await?;
    let blocker = (edge.blocker, &blocker_meta);
    let dependent = (edge.dependent, &dependent_meta);
    record_removed(tx, scope.actor, blocker, dependent).await?;
    touch_both(tx, edge).await?;
    Ok(true)
}

async fn delete_edge(
    tx: &mut Write,
    project: Uuid,
    edge: DependencyEdge,
) -> Result<bool, ProjectFailure> {
    let deleted = sqlx::query(
        "DELETE FROM task_dependencies
         WHERE project_id = $1 AND blocker_id = $2 AND blocked_id = $3",
    )
    .bind(project)
    .bind(edge.blocker)
    .bind(edge.dependent)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("remove task dependency"))?;
    Ok(deleted.rows_affected() > 0)
}

pub(super) async fn apply_edits(
    tx: &mut Write,
    scope: DependencyScope,
    task_id: Uuid,
    edits: &DependencyEdits,
) -> Result<bool, ProjectFailure> {
    let removed = apply_removals(tx, scope, task_id, edits).await?;
    let added = apply_additions(tx, scope, task_id, edits).await?;
    Ok(removed || added)
}

async fn apply_removals(
    tx: &mut Write,
    scope: DependencyScope,
    task_id: Uuid,
    edits: &DependencyEdits,
) -> Result<bool, ProjectFailure> {
    let blockers_changed = apply_remove_list(tx, scope, &edits.remove_blocked_by, |blocker| {
        DependencyEdge {
            blocker,
            dependent: task_id,
        }
    })
    .await?;
    let dependents_changed = apply_remove_list(tx, scope, &edits.remove_blocks, |dependent| {
        DependencyEdge {
            blocker: task_id,
            dependent,
        }
    })
    .await?;
    Ok(blockers_changed || dependents_changed)
}

async fn apply_additions(
    tx: &mut Write,
    scope: DependencyScope,
    task_id: Uuid,
    edits: &DependencyEdits,
) -> Result<bool, ProjectFailure> {
    let blockers_changed =
        apply_add_list(tx, scope, &edits.add_blocked_by, |blocker| DependencyEdge {
            blocker,
            dependent: task_id,
        })
        .await?;
    let dependents_changed =
        apply_add_list(tx, scope, &edits.add_blocks, |dependent| DependencyEdge {
            blocker: task_id,
            dependent,
        })
        .await?;
    Ok(blockers_changed || dependents_changed)
}

async fn apply_remove_list(
    tx: &mut Write,
    scope: DependencyScope,
    ids: &[Uuid],
    to_edge: impl Fn(Uuid) -> DependencyEdge,
) -> Result<bool, ProjectFailure> {
    let mut changed = false;
    for other_id in unique_ids(ids) {
        if remove(tx, scope, to_edge(other_id)).await? {
            changed = true;
        }
    }
    Ok(changed)
}

async fn apply_add_list(
    tx: &mut Write,
    scope: DependencyScope,
    ids: &[Uuid],
    to_edge: impl Fn(Uuid) -> DependencyEdge,
) -> Result<bool, ProjectFailure> {
    let mut changed = false;
    for other_id in unique_ids(ids) {
        if add(tx, scope, to_edge(other_id)).await? {
            changed = true;
        }
    }
    Ok(changed)
}

fn unique_ids(ids: &[Uuid]) -> Vec<Uuid> {
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::with_capacity(ids.len());
    for id in ids {
        if seen.insert(*id) {
            ordered.push(*id);
        }
    }
    ordered
}

async fn read_meta(
    tx: &mut Write,
    project: Uuid,
    task_id: Uuid,
) -> Result<TaskMeta, ProjectFailure> {
    sqlx::query_as::<_, TaskMeta>(
        "SELECT p.key || '-' || t.number AS reference, t.title
         FROM tasks t
         JOIN projects p ON p.id = t.project_id
         WHERE t.project_id = $1 AND t.id = $2",
    )
    .bind(project)
    .bind(task_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("read dependency task metadata"))?
    .ok_or(ProjectFailure::TaskUnavailable)
}

async fn would_create_cycle(
    tx: &mut Write,
    project: Uuid,
    edge: DependencyEdge,
) -> Result<bool, ProjectFailure> {
    sqlx::query_scalar::<_, bool>(CYCLE_CHECK_SQL)
        .bind(project)
        .bind(edge.dependent)
        .bind(edge.blocker)
        .fetch_one(&mut **tx)
        .await
        .map_err(ProjectFailure::storage("check task dependency cycle"))
}

async fn record_added(
    tx: &mut Write,
    actor: Uuid,
    blocker: (Uuid, &TaskMeta),
    dependent: (Uuid, &TaskMeta),
) -> Result<(), ProjectFailure> {
    let dependent_event = ActivityEvent::DependencyAdded(DependencyActivity {
        direction: "blocked_by",
        task_id: blocker.0,
        reference: &blocker.1.reference,
        title: &blocker.1.title,
    });
    activity::record_event(tx, dependent.0, actor, &dependent_event).await?;
    let blocker_event = ActivityEvent::DependencyAdded(DependencyActivity {
        direction: "blocks",
        task_id: dependent.0,
        reference: &dependent.1.reference,
        title: &dependent.1.title,
    });
    activity::record_event(tx, blocker.0, actor, &blocker_event).await
}

async fn record_removed(
    tx: &mut Write,
    actor: Uuid,
    blocker: (Uuid, &TaskMeta),
    dependent: (Uuid, &TaskMeta),
) -> Result<(), ProjectFailure> {
    let dependent_event = ActivityEvent::DependencyRemoved(DependencyActivity {
        direction: "blocked_by",
        task_id: blocker.0,
        reference: &blocker.1.reference,
        title: &blocker.1.title,
    });
    activity::record_event(tx, dependent.0, actor, &dependent_event).await?;
    let blocker_event = ActivityEvent::DependencyRemoved(DependencyActivity {
        direction: "blocks",
        task_id: dependent.0,
        reference: &dependent.1.reference,
        title: &dependent.1.title,
    });
    activity::record_event(tx, blocker.0, actor, &blocker_event).await
}

async fn touch_both(tx: &mut Write, edge: DependencyEdge) -> Result<(), ProjectFailure> {
    let now = OffsetDateTime::now_utc();
    let _ = sqlx::query(
        "UPDATE tasks SET updated_at = GREATEST(updated_at, $3) WHERE id = $1 OR id = $2",
    )
    .bind(edge.blocker)
    .bind(edge.dependent)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("update dependency task timestamps"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{ProjectDepRow, group_project_rows, unique_ids};
    use uuid::Uuid;

    #[test]
    fn unique_ids_preserves_order_and_deduplicates() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let third = Uuid::new_v4();
        let deduped = unique_ids(&[first, second, first, third, second]);
        assert_eq!(deduped, vec![first, second, third]);
    }

    #[test]
    fn group_project_rows_maps_both_directions() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let grouped = group_project_rows(vec![ProjectDepRow {
            blocker_id: first,
            dependent_id: second,
            blocker_reference: "DEP-1".into(),
            blocker_title: "Schema".into(),
            blocker_complete: false,
            dependent_reference: "DEP-2".into(),
            dependent_title: "API".into(),
            dependent_complete: true,
        }]);
        assert_eq!(grouped[&first].blocks[0].reference, "DEP-2");
        assert_eq!(grouped[&first].blocked_by.len(), 0);
        assert_eq!(grouped[&second].blocked_by[0].reference, "DEP-1");
        assert_eq!(grouped[&second].blocks.len(), 0);
    }
}
