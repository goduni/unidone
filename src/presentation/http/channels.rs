use super::{
    extract::{Input, Path, Query},
    rate_limit,
    session::CurrentAccount,
};
use crate::{
    application::{
        auth::Auth,
        channels::{
            ChannelError, ChannelKind, ChannelProviderStatus, ChannelView, IssuedLinkToken,
            LinkTargetKind, TestDeliveryResult, UpdateChannel,
        },
    },
    infrastructure::channels::{CreateLinkRequest, NotificationChannels},
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    middleware,
    routing::{get, patch, post},
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) fn routes(channels: Arc<NotificationChannels>) -> Router<Auth> {
    Router::new()
        .route("/api/channels/providers", get(providers))
        .route("/api/channels", get(list))
        .route(
            "/api/channels/link",
            post(create_link).route_layer(middleware::from_fn_with_state(
                ("channel_link", 15_usize),
                rate_limit::route_middleware,
            )),
        )
        .route("/api/channels/{id}", patch(update).delete(remove))
        .route(
            "/api/channels/{id}/test",
            post(test).route_layer(middleware::from_fn_with_state(
                ("channel_test", 10_usize),
                rate_limit::route_middleware,
            )),
        )
        .layer(Extension(channels))
}

#[derive(Deserialize)]
struct ListQuery {
    #[serde(rename = "space_id")]
    space: Option<Uuid>,
    #[serde(rename = "project_id")]
    project: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateLinkInput {
    kind: String,
    target_kind: String,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
}

impl CreateLinkInput {
    fn parse(self) -> Result<CreateLinkRequest, ChannelError> {
        let kind = ChannelKind::parse(&self.kind).ok_or(ChannelError::InvalidInput(
            "kind",
            "Unsupported notification channel provider.",
        ))?;
        let target_kind =
            LinkTargetKind::parse(&self.target_kind).ok_or(ChannelError::InvalidInput(
                "target_kind",
                "Choose a target type: private, group or channel.",
            ))?;
        Ok(CreateLinkRequest {
            kind,
            target_kind,
            space_id: self.space_id,
            project_id: self.project_id,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateChannelInput {
    label: Option<String>,
    enabled: Option<bool>,
    events: Option<Vec<String>>,
}

async fn providers(
    Extension(channels): Extension<Arc<NotificationChannels>>,
    _actor: CurrentAccount,
) -> Json<Vec<ChannelProviderStatus>> {
    Json(channels.providers().await)
}

async fn list(
    Extension(channels): Extension<Arc<NotificationChannels>>,
    CurrentAccount(user): CurrentAccount,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<ChannelView>>, ChannelError> {
    Ok(Json(
        channels.list(user.id, query.space, query.project).await?,
    ))
}

async fn create_link(
    Extension(channels): Extension<Arc<NotificationChannels>>,
    CurrentAccount(user): CurrentAccount,
    Input(input): Input<CreateLinkInput>,
) -> Result<(StatusCode, Json<IssuedLinkToken>), ChannelError> {
    let issued = channels.create_link(user.id, input.parse()?).await?;
    Ok((StatusCode::CREATED, Json(issued)))
}

async fn update(
    Extension(channels): Extension<Arc<NotificationChannels>>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
    Input(input): Input<UpdateChannelInput>,
) -> Result<Json<ChannelView>, ChannelError> {
    let patch_body = UpdateChannel {
        label: input.label,
        enabled: input.enabled,
        events: input.events,
    };
    Ok(Json(channels.update(user.id, id, patch_body).await?))
}

async fn remove(
    Extension(channels): Extension<Arc<NotificationChannels>>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ChannelError> {
    channels.delete(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn test(
    Extension(channels): Extension<Arc<NotificationChannels>>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<TestDeliveryResult>, ChannelError> {
    Ok(Json(channels.test(user.id, id, user.locale).await?))
}
