use super::{
    extract::{Input, Path, Query},
    rate_limit,
    session::CurrentAccount,
};
use crate::{
    application::{
        auth::Auth,
        channels::{
            ChannelError, ChannelKind, ChannelProviderStatus, ChannelView, ChannelWithSecret,
            CreateChannel, DirectChannelTarget, IssuedLinkToken, LinkTargetKind,
            TestDeliveryResult, UpdateChannel,
        },
    },
    infrastructure::channels::{CreateLinkRequest, NotificationChannels},
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    middleware,
    routing::{MethodRouter, get, patch, post},
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) fn routes(channels: Arc<NotificationChannels>) -> Router<Auth> {
    Router::new()
        .route("/api/channels/providers", get(providers))
        .route("/api/channels", get(list).merge(throttled_create()))
        .route("/api/channels/link", throttled_link())
        .route("/api/channels/{id}", patch(update).delete(remove))
        .route("/api/channels/{id}/test", throttled_test())
        .layer(Extension(channels))
}

fn throttled_create() -> MethodRouter<Auth> {
    post(create).route_layer(middleware::from_fn_with_state(
        ("channel_create", 15_usize),
        rate_limit::route_middleware,
    ))
}

fn throttled_link() -> MethodRouter<Auth> {
    post(create_link).route_layer(middleware::from_fn_with_state(
        ("channel_link", 15_usize),
        rate_limit::route_middleware,
    ))
}

fn throttled_test() -> MethodRouter<Auth> {
    post(test).route_layer(middleware::from_fn_with_state(
        ("channel_test", 10_usize),
        rate_limit::route_middleware,
    ))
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
struct CreateChannelInput {
    kind: String,
    #[serde(default)]
    label: String,
    url: Option<String>,
    email: Option<String>,
    #[serde(default)]
    events: Vec<String>,
    timeout_secs: Option<u64>,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
}

impl CreateChannelInput {
    fn parse(self) -> Result<CreateChannel, ChannelError> {
        let kind = ChannelKind::parse(&self.kind).ok_or(ChannelError::InvalidInput(
            "kind",
            "Unsupported notification channel provider.",
        ))?;
        let target = parse_direct_target(kind, self.url, self.timeout_secs, self.email)?;
        Ok(CreateChannel {
            space_id: self.space_id,
            project_id: self.project_id,
            label: self.label,
            events: self.events,
            target,
        })
    }
}

fn parse_direct_target(
    kind: ChannelKind,
    url: Option<String>,
    timeout_secs: Option<u64>,
    email: Option<String>,
) -> Result<DirectChannelTarget, ChannelError> {
    match kind {
        ChannelKind::Webhook => Ok(DirectChannelTarget::Webhook {
            url: url.ok_or(ChannelError::InvalidInput(
                "url",
                "Webhook URL is required.",
            ))?,
            timeout_secs,
        }),
        ChannelKind::Email => Ok(DirectChannelTarget::Email {
            email: email.ok_or(ChannelError::InvalidInput(
                "email",
                "Enter a destination email address.",
            ))?,
        }),
        ChannelKind::Telegram => Err(ChannelError::InvalidInput(
            "kind",
            "Telegram channels must be connected via /api/channels/link.",
        )),
    }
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
    url: Option<String>,
    timeout_secs: Option<u64>,
    rotate_secret: Option<bool>,
    email: Option<String>,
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

async fn create(
    Extension(channels): Extension<Arc<NotificationChannels>>,
    CurrentAccount(user): CurrentAccount,
    Input(input): Input<CreateChannelInput>,
) -> Result<(StatusCode, Json<ChannelWithSecret>), ChannelError> {
    let created = channels.create(user.id, input.parse()?).await?;
    Ok((StatusCode::CREATED, Json(created)))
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
) -> Result<Json<ChannelWithSecret>, ChannelError> {
    let patch_body = UpdateChannel {
        label: input.label,
        enabled: input.enabled,
        events: input.events,
        url: input.url,
        timeout_secs: input.timeout_secs,
        rotate_secret: input.rotate_secret,
        email: input.email,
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
