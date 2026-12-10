use super::{
    extract::{Input, Query},
    session::CurrentAccount,
};
use crate::application::{
    auth::Auth,
    notifications::{
        InboxFilter, InboxPage, InboxResult, MarkRead, Marked, Preference, ReminderCommand,
        ReminderFilter, ReminderId, ReminderList, SharedInbox, Subscription,
    },
};
use axum::{
    Extension, Json, Router,
    routing::{get, post},
};

pub(crate) fn routes(store: SharedInbox) -> Router<Auth> {
    Router::new()
        .route("/api/notifications", get(list))
        .route("/api/notifications/read", post(mark))
        .route("/api/task-reminders", get(reminders).post(manage))
        .route("/api/notification-subscriptions", post(preferences))
        .layer(Extension(store))
}

async fn list(
    Extension(store): Extension<SharedInbox>,
    CurrentAccount(actor): CurrentAccount,
    Query(filter): Query<InboxFilter>,
) -> InboxResult<Json<InboxPage>> {
    store.list(actor.id, filter).await.map(Json)
}
async fn mark(
    Extension(store): Extension<SharedInbox>,
    CurrentAccount(actor): CurrentAccount,
    Input(selection): Input<MarkRead>,
) -> InboxResult<Json<Marked>> {
    store.mark(actor.id, selection).await.map(Json)
}
async fn reminders(
    Extension(store): Extension<SharedInbox>,
    CurrentAccount(actor): CurrentAccount,
    Query(filter): Query<ReminderFilter>,
) -> InboxResult<Json<ReminderList>> {
    Ok(Json(ReminderList {
        reminders: store.reminders(actor.id, filter).await?,
    }))
}
async fn manage(
    Extension(store): Extension<SharedInbox>,
    CurrentAccount(actor): CurrentAccount,
    Input(command): Input<ReminderCommand>,
) -> InboxResult<Json<ReminderId>> {
    Ok(Json(ReminderId {
        reminder_id: store.manage(actor.id, command).await?,
    }))
}
async fn preferences(
    Extension(store): Extension<SharedInbox>,
    CurrentAccount(actor): CurrentAccount,
    Input(command): Input<Subscription>,
) -> InboxResult<Json<Preference>> {
    store.subscription(actor.id, command).await.map(Json)
}
