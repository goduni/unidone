use super::{InboxResult, PgInbox, Preference, ProjectFailure, Subscription, TaskTarget};
use crate::application::notifications::{TaskSettings, TeamScope};
use sqlx::types::Json;
use uuid::Uuid;

pub(super) async fn apply(
    store: &PgInbox,
    actor: Uuid,
    command: Subscription,
) -> InboxResult<Preference> {
    match command {
        Subscription::GetTask(target) => get_task(store, actor, &target).await,
        Subscription::SetTask(settings) => set_task(store, actor, settings).await,
        Subscription::GetTeam(scope) => team(store, actor, scope, None).await,
        Subscription::SetTeam { scope, enabled } => team(store, actor, scope, Some(enabled)).await,
    }
}
async fn get_task(store: &PgInbox, actor: Uuid, target: &TaskTarget) -> InboxResult<Preference> {
    let mut task = store.task(actor, target).await?;
    let preference = sqlx::query_scalar::<_, Json<Preference>>(
        r#"SELECT coalesce((SELECT to_jsonb(s) FROM task_subscriptions s
           WHERE task_id=$1 AND user_id=$2),'{"categories":[]}')"#,
    )
    .bind(task.id)
    .bind(actor)
    .fetch_one(&mut *task.tx)
    .await
    .map_err(ProjectFailure::storage("read task subscription"))?;
    task.commit().await?;
    Ok(preference.0)
}
const SAVE_TASK: &str = "INSERT INTO task_subscriptions AS s (user_id,project_id,task_id,categories,warning_minutes)
    VALUES ($1,$2,$3,ARRAY(SELECT DISTINCT jsonb_array_elements_text($4) ORDER BY 1),$5)
    ON CONFLICT(task_id,user_id) DO UPDATE SET categories=excluded.categories,warning_minutes=excluded.warning_minutes
    RETURNING to_jsonb(s)";
async fn set_task(store: &PgInbox, actor: Uuid, settings: TaskSettings) -> InboxResult<Preference> {
    validate_warning(settings.warning_minutes)?;
    let mut task = store.task(actor, &settings.target).await?;
    let preference = sqlx::query_scalar::<_, Json<Preference>>(SAVE_TASK)
        .bind(actor)
        .bind(task.project)
        .bind(task.id)
        .bind(Json(settings.categories))
        .bind(settings.warning_minutes)
        .fetch_one(&mut *task.tx)
        .await
        .map_err(ProjectFailure::storage("save task subscription"))?;
    task.commit().await?;
    Ok(preference.0)
}
fn validate_warning(warning: Option<i32>) -> InboxResult<()> {
    if warning.is_some_and(|minutes| !(1..=525_600).contains(&minutes)) {
        return Err(ProjectFailure::InboxInput(
            "warning_minutes",
            "Choose 1 to 525600 minutes before the deadline.",
        ));
    }
    Ok(())
}

const PROJECT_TEAM: &str = "UPDATE project_members pm SET notify_team=$4 FROM projects p,space_members sm
    WHERE p.id=pm.project_id AND p.space_id=$1 AND p.key=upper(trim($2)) AND pm.user_id=$3 AND pm.role='administrator'
    AND sm.space_id=p.space_id AND sm.user_id=pm.user_id AND sm.role<>'observer' RETURNING pm.notify_team";
const SPACE_TEAM: &str = "UPDATE space_members SET notify_team=$4
    WHERE space_id=$1 AND user_id=$3 AND $2::text IS NULL AND role IN ('administrator','owner') RETURNING notify_team";
const READ_TEAM: &str = "SELECT notify_team FROM space_members WHERE space_id=$1 AND user_id=$3
    AND role IN ('administrator','owner') AND $2::text IS NULL AND $4::boolean IS NULL
    UNION ALL SELECT pm.notify_team FROM project_members pm JOIN projects p ON p.id=pm.project_id
    JOIN space_members sm ON sm.space_id=pm.space_id AND sm.user_id=pm.user_id WHERE pm.space_id=$1 AND pm.user_id=$3
    AND p.key=upper(trim($2)) AND pm.role='administrator' AND sm.role<>'observer'";

async fn team(
    store: &PgInbox,
    actor: Uuid,
    scope: TeamScope,
    enabled: Option<bool>,
) -> InboxResult<Preference> {
    let statement = match (&scope.project_key, enabled) {
        (_, None) => READ_TEAM,
        (Some(_key), Some(_)) => PROJECT_TEAM,
        (None, Some(_)) => SPACE_TEAM,
    };
    let setting = sqlx::query_scalar(statement)
        .bind(scope.space_id)
        .bind(scope.project_key)
        .bind(actor)
        .bind(enabled)
        .fetch_optional(&store.pool)
        .await
        .map_err(ProjectFailure::storage("read or update team subscription"))?
        .ok_or(ProjectFailure::TeamSubscriptionUnavailable)?;
    Ok(Preference {
        team_changes: Some(setting),
        ..Preference::default()
    })
}
