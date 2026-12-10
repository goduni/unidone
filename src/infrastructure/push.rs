mod registration;
mod sender;
mod worker;
use crate::{
    application::{projects::ProjectFailure, shutdown::Shutdown},
    domain::locale::Locale,
};
use reqwest::StatusCode;
use sender::Sender;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::{error::Error, sync::Arc};
type Setup<T> = Result<T, Box<dyn Error + Send + Sync>>;
use tokio::task::JoinHandle;
use url::Url;
use uuid::Uuid;

pub(crate) struct WebPush {
    pool: PgPool,
    public_key: Option<String>,
    sender: Option<Arc<Sender>>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Serialize)]
pub(crate) struct TestPushResult {
    pub ok: bool,
    pub error: Option<String>,
}

impl TestPushResult {
    const fn ok() -> Self {
        Self {
            ok: true,
            error: None,
        }
    }

    fn fail(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registration {
    endpoint: String,
    previous_endpoint: Option<String>,
    #[serde(default)]
    resume: bool,
}

impl WebPush {
    pub(crate) async fn configured(
        pool: PgPool,
        public_host: Option<&str>,
        shutdown: Shutdown,
    ) -> Setup<Arc<Self>> {
        let sender = Sender::configured(&pool, public_host).await?.map(Arc::new);
        let public_key = sender.as_deref().map(Sender::public_key);
        let worker = sender
            .clone()
            .map(|transport| tokio::spawn(worker::run(pool.clone(), transport, shutdown)));
        Ok(Arc::new(Self {
            pool,
            public_key,
            sender,
            worker,
        }))
    }
    pub(crate) fn public_key(&self) -> Option<&str> {
        self.public_key.as_deref()
    }
    pub(crate) async fn owns(&self, user: Uuid, endpoint: &str) -> Result<bool, ProjectFailure> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM push_devices WHERE user_id=$1 AND endpoint=$2 AND retired_at IS NULL)",
        )
        .bind(user)
        .bind(endpoint)
        .fetch_one(&self.pool)
        .await
        .map_err(ProjectFailure::storage("check push subscription"))
    }
    pub(crate) async fn enable(
        &self,
        user: Uuid,
        device: &Registration,
    ) -> Result<bool, ProjectFailure> {
        if endpoint_url(&device.endpoint).is_none() {
            return Err(ProjectFailure::InboxInput(
                "endpoint",
                "Unsupported browser push service.",
            ));
        }
        match registration::register(&self.pool, user, device)
            .await
            .map_err(ProjectFailure::storage("register push device"))?
        {
            registration::Outcome::Registered => Ok(true),
            registration::Outcome::Conflict => Ok(false),
            registration::Outcome::LimitReached => Err(ProjectFailure::InboxInput(
                "endpoint",
                "Too many browser subscriptions for this account.",
            )),
        }
    }
    pub(crate) async fn disable(&self, user: Uuid, endpoint: &str) -> Result<(), ProjectFailure> {
        let _ = sqlx::query("DELETE FROM push_devices WHERE user_id=$1 AND endpoint=$2")
            .bind(user)
            .bind(endpoint)
            .execute(&self.pool)
            .await
            .map_err(ProjectFailure::storage("disable browser push"))?;
        Ok(())
    }
    pub(crate) async fn test(
        &self,
        user: Uuid,
        endpoint: &str,
        locale: Locale,
    ) -> Result<TestPushResult, ProjectFailure> {
        let Some(sender) = self.sender.as_deref() else {
            return Ok(TestPushResult::fail(push_text(
                locale,
                PushNotice::Disabled,
            )));
        };
        if !self.owns(user, endpoint).await? {
            return Ok(TestPushResult::fail(push_text(locale, PushNotice::Missing)));
        }
        let target = TestTarget {
            user,
            endpoint,
            locale,
        };
        self.send_test(sender, &target).await
    }
    async fn send_test(
        &self,
        sender: &Sender,
        target: &TestTarget<'_>,
    ) -> Result<TestPushResult, ProjectFailure> {
        match sender.send(target.endpoint).await {
            Ok(code) => self.classify_test_status(target, code).await,
            Err(error) => {
                tracing::warn!(error = %error, "test Web Push delivery failed");
                Ok(TestPushResult::fail(push_text(
                    target.locale,
                    PushNotice::Network,
                )))
            }
        }
    }
    async fn classify_test_status(
        &self,
        target: &TestTarget<'_>,
        code: StatusCode,
    ) -> Result<TestPushResult, ProjectFailure> {
        if code.is_success() {
            return Ok(TestPushResult::ok());
        }
        if matches!(code, StatusCode::NOT_FOUND | StatusCode::GONE) {
            self.retire_endpoint(target.user, target.endpoint).await?;
            return Ok(TestPushResult::fail(push_text(
                target.locale,
                PushNotice::Expired,
            )));
        }
        Ok(TestPushResult::fail(http_error_text(target.locale, code)))
    }
    async fn retire_endpoint(&self, user: Uuid, endpoint: &str) -> Result<(), ProjectFailure> {
        let _ = sqlx::query(
            "UPDATE push_devices SET retired_at=now(), lease=NULL WHERE user_id=$1 AND endpoint=$2",
        )
        .bind(user)
        .bind(endpoint)
        .execute(&self.pool)
        .await
        .map_err(ProjectFailure::storage("retire stale push device"))?;
        Ok(())
    }
}

impl Drop for WebPush {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.abort();
        }
    }
}

struct TestTarget<'endpoint> {
    user: Uuid,
    endpoint: &'endpoint str,
    locale: Locale,
}

fn http_error_text(locale: Locale, code: StatusCode) -> String {
    match locale {
        Locale::Ru => format!("Push-сервис браузера вернул ошибку HTTP {code}."),
        Locale::En => format!("Browser push service returned HTTP {code}."),
    }
}

#[derive(Clone, Copy)]
enum PushNotice {
    Disabled,
    Missing,
    Expired,
    Network,
}

const fn push_text(locale: Locale, notice: PushNotice) -> &'static str {
    match locale {
        Locale::Ru => push_text_ru(notice),
        Locale::En => push_text_en(notice),
    }
}

const fn push_text_ru(notice: PushNotice) -> &'static str {
    match notice {
        PushNotice::Disabled => "Web Push не настроен на сервере.",
        PushNotice::Missing => "Подписка этого устройства не найдена. Переподключите уведомления.",
        PushNotice::Expired => {
            "Подписка браузера устарела. Отключите и снова включите уведомления."
        }
        PushNotice::Network => {
            "Не удалось связаться с push-сервисом браузера. Попробуйте ещё раз позже."
        }
    }
}

const fn push_text_en(notice: PushNotice) -> &'static str {
    match notice {
        PushNotice::Disabled => "Web Push is not configured on this server.",
        PushNotice::Missing => "This device subscription was not found. Re-enable notifications.",
        PushNotice::Expired => "Browser subscription expired. Disable and re-enable notifications.",
        PushNotice::Network => "Could not reach the browser push service. Try again later.",
    }
}

// Only browser-operated push services can receive outgoing requests or signed VAPID tokens.
fn endpoint_url(endpoint: &str) -> Option<Url> {
    if endpoint.len() > 2048 {
        return None;
    }
    let url = Url::parse(endpoint).ok()?;
    (known_service(url.host_str()?, url.path())
        && url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.as_str() == endpoint)
        .then_some(url)
}

fn known_service(host: &str, path: &str) -> bool {
    match host {
        "fcm.googleapis.com" => path.starts_with("/fcm/send/") || path.starts_with("/wp/"),
        "web.push.apple.com" => path.len() > 1,
        "updates.push.services.mozilla.com" => path.starts_with("/wpush/"),
        _ => {
            (host.ends_with(".push.apple.com")
                && host.len() > ".push.apple.com".len()
                && path.len() > 1)
                || (host.ends_with(".notify.windows.com") && path.starts_with("/w/"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::endpoint_url;
    #[test]
    fn accepts_browser_services() {
        for endpoint in [
            "https://fcm.googleapis.com/fcm/send/token",
            "https://web.push.apple.com/token",
            "https://us-west.push.apple.com/token",
            "https://updates.push.services.mozilla.com/wpush/v2/token",
            "https://wns2.example.notify.windows.com/w/?token=one",
        ] {
            assert!(
                endpoint_url(endpoint).is_some(),
                "supported browser endpoint"
            );
        }
    }
    #[test]
    fn rejects_untrusted_targets() {
        for endpoint in [
            "http://web.push.apple.com/token",
            "https://127.0.0.1/token",
            "https://web.push.apple.com.example.org/token",
            "https://fcm.googleapis.com:8080/fcm/send/token",
            "https://fcm.googleapis.com/admin",
            "https://someone@web.push.apple.com/token",
        ] {
            assert!(endpoint_url(endpoint).is_none(), "untrusted push endpoint");
        }
    }
}
