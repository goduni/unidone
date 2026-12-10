use super::{extract::Input, rate_limit, session::CurrentAccount};
use crate::{
    application::auth::Auth,
    infrastructure::push::{Registration, TestPushResult, WebPush},
    presentation::problem::Problem,
};
use axum::{
    Extension, Json, Router,
    http::StatusCode,
    middleware,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
type Devices = Arc<WebPush>;

pub(crate) fn routes(store: Devices) -> Router<Auth> {
    Router::new()
        .route("/api/push", get(config))
        .route(
            "/api/push/subscription",
            post(status).put(enable).delete(disable),
        )
        .route(
            "/api/push/test",
            post(test_delivery).route_layer(middleware::from_fn_with_state(
                ("push_test", 10_usize),
                rate_limit::route_middleware,
            )),
        )
        .layer(Extension(store))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Device {
    endpoint: String,
}
#[derive(Serialize)]
struct Config {
    public_key: Option<String>,
}
async fn config(Extension(store): Extension<Devices>, _actor: CurrentAccount) -> Json<Config> {
    Json(Config {
        public_key: store.public_key().map(str::to_owned),
    })
}
async fn status(
    Extension(store): Extension<Devices>,
    CurrentAccount(user): CurrentAccount,
    Input(device): Input<Device>,
) -> Result<Json<bool>, Problem> {
    Ok(Json(store.owns(user.id, &device.endpoint).await?))
}
async fn enable(
    Extension(store): Extension<Devices>,
    CurrentAccount(user): CurrentAccount,
    Input(device): Input<Registration>,
) -> Result<StatusCode, Problem> {
    if store.public_key().is_none() {
        return Err(Problem::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "push_disabled",
            "Web Push is not configured.",
        ));
    }
    if !store.enable(user.id, &device).await? {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "push_device_in_use",
            "Renew the browser subscription before enabling it for this account.",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}
async fn disable(
    Extension(store): Extension<Devices>,
    CurrentAccount(user): CurrentAccount,
    Input(device): Input<Device>,
) -> Result<StatusCode, Problem> {
    store.disable(user.id, &device.endpoint).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn test_delivery(
    Extension(store): Extension<Devices>,
    CurrentAccount(user): CurrentAccount,
    Input(device): Input<Device>,
) -> Result<Json<TestPushResult>, Problem> {
    Ok(Json(
        store.test(user.id, &device.endpoint, user.locale).await?,
    ))
}
