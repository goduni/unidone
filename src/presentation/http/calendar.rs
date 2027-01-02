use super::{
    extract::{Input, Path},
    rate_limit,
    session::CurrentAccount,
};
use crate::application::{
    auth::Auth,
    calendar::{
        CalendarFeedError, CalendarFeedService, CalendarFeedStatus, IssueCalendarFeed,
        IssuedCalendarFeed, UpdateCalendarFeed,
    },
    tasks::DeadlineScope,
};
use axum::{
    Extension, Json, Router,
    http::{HeaderName, HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse as _, Response},
    routing::{MethodRouter, get, post},
};
use serde::{Deserialize, Serialize};

type IcalHeaders = [(HeaderName, HeaderValue); 4];

const ICAL_HEADERS: IcalHeaders = [
    (
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/calendar; charset=utf-8"),
    ),
    (
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=300"),
    ),
    (
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline; filename=\"unidone.ics\""),
    ),
    (
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ),
];

pub(crate) fn routes(calendar: CalendarFeedService) -> Router<Auth> {
    Router::new()
        .route(
            "/api/calendar/feed",
            get(status)
                .merge(throttled_issue())
                .patch(update)
                .delete(revoke),
        )
        .route("/api/calendar/{feed}", throttled_public_feed())
        .layer(Extension(calendar))
}

fn throttled_issue() -> MethodRouter<Auth> {
    post(issue).route_layer(middleware::from_fn_with_state(
        ("calendar_feed_issue", 15_usize),
        rate_limit::route_middleware,
    ))
}

fn throttled_public_feed() -> MethodRouter<Auth> {
    get(public_feed).route_layer(middleware::from_fn_with_state(
        ("calendar_feed_public", 60_usize),
        rate_limit::route_middleware,
    ))
}

#[derive(Serialize)]
struct FeedStatusResponse {
    feed: Option<CalendarFeedStatus>,
}

#[derive(Serialize)]
struct UpdatedFeedResponse {
    feed: CalendarFeedStatus,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueFeedInput {
    scope: Option<DeadlineScope>,
    include_reminders: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateFeedInput {
    scope: Option<DeadlineScope>,
    include_reminders: Option<bool>,
}

async fn status(
    Extension(calendar): Extension<CalendarFeedService>,
    CurrentAccount(user): CurrentAccount,
) -> Result<Json<FeedStatusResponse>, CalendarFeedError> {
    let feed = calendar.status(user.id).await?;
    Ok(Json(FeedStatusResponse { feed }))
}

async fn issue(
    Extension(calendar): Extension<CalendarFeedService>,
    CurrentAccount(user): CurrentAccount,
    Input(input): Input<IssueFeedInput>,
) -> Result<(StatusCode, Json<IssuedCalendarFeed>), CalendarFeedError> {
    let defaults = IssueCalendarFeed::default();
    let options = IssueCalendarFeed {
        scope: input.scope.unwrap_or(defaults.scope),
        include_reminders: input
            .include_reminders
            .unwrap_or(defaults.include_reminders),
    };
    let issued = calendar.issue_or_rotate(user.id, options).await?;
    Ok((StatusCode::CREATED, Json(issued)))
}

async fn update(
    Extension(calendar): Extension<CalendarFeedService>,
    CurrentAccount(user): CurrentAccount,
    Input(input): Input<UpdateFeedInput>,
) -> Result<Json<UpdatedFeedResponse>, CalendarFeedError> {
    let patch = UpdateCalendarFeed {
        scope: input.scope,
        include_reminders: input.include_reminders,
    };
    let feed = calendar.update(user.id, patch).await?;
    Ok(Json(UpdatedFeedResponse { feed }))
}

async fn revoke(
    Extension(calendar): Extension<CalendarFeedService>,
    CurrentAccount(user): CurrentAccount,
) -> Result<StatusCode, CalendarFeedError> {
    calendar.revoke(user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn public_feed(
    Extension(calendar): Extension<CalendarFeedService>,
    Path(feed): Path<String>,
) -> Result<Response, CalendarFeedError> {
    let token = feed
        .strip_suffix(".ics")
        .ok_or(CalendarFeedError::NotFound)?;
    let ics_body = calendar.render_by_token(token).await?;
    Ok((StatusCode::OK, ICAL_HEADERS, ics_body).into_response())
}

#[cfg(test)]
mod tests {
    use super::routes;
    use crate::{
        TaskPriority, User,
        application::{
            auth::{
                AcceptedInvite, AccountRole, AccountSummary, Accounts, ActiveSession, ActorProfile,
                Auth, AuthError, AuthenticatedSession, InsertAccount, InvitePreview, IssueBotToken,
                IssuedInvite, IssuedServiceAccount, LoginAvailability, PasswordResetCandidate,
                PasswordResetPreview, Passwords, PersonalToken, ProfileUpdate, RegistrationInvite,
                RegistrationMode, ServiceAccount, SessionRefresh, SessionRevocation, SessionTtl,
                TokenActor, ValidatedInvite, ValidatedServiceAccount,
            },
            calendar::{
                CalendarFeedError, CalendarFeedReminder, CalendarFeedService, CalendarFeedSnapshot,
                CalendarFeedStatus, CalendarFeedStore, CalendarFeedTask, IssueCalendarFeed,
                UpdateCalendarFeed,
            },
            tasks::DeadlineScope,
        },
        domain::locale::Locale,
        presentation::http::{
            rate_limit::{AuthRateLimiter, ProxyTrust},
            router,
            session::COOKIE,
        },
    };
    use async_trait::async_trait;
    use axum::{
        Router,
        body::{Body, to_bytes},
        extract::ConnectInfo,
        http::{Request, StatusCode, header},
        response::Response,
    };
    use serde_json::{Value, json};
    use std::{
        collections::BTreeMap,
        net::SocketAddr,
        sync::{Arc, Mutex, PoisonError},
    };
    use time::{Date, Month, OffsetDateTime, Time, UtcOffset};
    use tower::ServiceExt as _;
    use uuid::Uuid;

    const SESSION_TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    type TokenHash = [u8; 32];
    type TokenTable = BTreeMap<TokenHash, StoredToken>;
    type ActiveTable = BTreeMap<Uuid, bool>;

    #[derive(Clone)]
    struct StoredToken {
        id: Uuid,
        user_id: Uuid,
        scope: DeadlineScope,
        include_reminders: bool,
        created_at: OffsetDateTime,
        revoked: bool,
    }

    struct StubCalendarState {
        tokens: TokenTable,
        active_users: ActiveTable,
        tasks: Vec<CalendarFeedTask>,
        reminders: Vec<CalendarFeedReminder>,
    }

    struct StubCalendarStore {
        state: Mutex<StubCalendarState>,
    }

    struct TestHarness {
        app: Router,
        store: Arc<StubCalendarStore>,
        user_id: Uuid,
    }

    impl StubCalendarStore {
        fn with_user(user_id: Uuid) -> Self {
            let due_at = Date::from_calendar_date(2027, Month::May, 10)
                .expect("date")
                .with_time(Time::from_hms(15, 0, 0).expect("time"))
                .assume_offset(UtcOffset::UTC);
            let mut active_users = BTreeMap::new();
            let _ = active_users.insert(user_id, true);
            Self {
                state: Mutex::new(StubCalendarState {
                    tokens: BTreeMap::new(),
                    active_users,
                    tasks: vec![sample_task(due_at)],
                    reminders: vec![sample_reminder(due_at)],
                }),
            }
        }

        fn deactivate_user(&self, user_id: Uuid) {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = guard.active_users.insert(user_id, false);
            drop(guard);
        }

        fn reactivate_user(&self, user_id: Uuid) {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = guard.active_users.insert(user_id, true);
            drop(guard);
        }
    }

    fn sample_task(due_at: OffsetDateTime) -> CalendarFeedTask {
        CalendarFeedTask {
            id: Uuid::from_u128(100),
            space_id: Uuid::from_u128(101),
            project_id: Uuid::from_u128(102),
            project_name: String::from("Platform"),
            reference: String::from("PLAT-7"),
            title: String::from("Release iCal feed"),
            description: Some(String::from("Verify RFC 5545 output")),
            due_at,
            updated_at: due_at,
            priority: TaskPriority::High,
            status_name: String::from("In Progress"),
        }
    }

    fn sample_reminder(remind_at: OffsetDateTime) -> CalendarFeedReminder {
        CalendarFeedReminder {
            id: Uuid::from_u128(200),
            space_id: None,
            project_id: None,
            task_id: None,
            task_key: None,
            title: String::from("Check calendar sync"),
            remind_at,
            note: Some(String::from("Apple + Google")),
        }
    }

    const fn record_status(record: &StoredToken) -> CalendarFeedStatus {
        CalendarFeedStatus {
            id: record.id,
            scope: record.scope,
            include_reminders: record.include_reminders,
            created_at: record.created_at,
        }
    }

    fn revoke_all_for_user(tokens: &mut TokenTable, user_id: Uuid) {
        for existing in tokens.values_mut() {
            if existing.user_id == user_id {
                existing.revoked = true;
            }
        }
    }

    fn snapshot_from_state(
        state: &StubCalendarState,
        token_hash: &TokenHash,
    ) -> Option<CalendarFeedSnapshot> {
        let record = state.tokens.get(token_hash)?;
        let is_active = state
            .active_users
            .get(&record.user_id)
            .copied()
            .unwrap_or(false);
        if record.revoked || !is_active {
            return None;
        }
        let reminders = if record.include_reminders {
            state.reminders.clone()
        } else {
            Vec::new()
        };
        Some(CalendarFeedSnapshot {
            locale: Locale::En,
            tasks: state.tasks.clone(),
            reminders,
        })
    }

    #[async_trait]
    impl CalendarFeedStore for StubCalendarStore {
        async fn active_status(
            &self,
            user_id: Uuid,
        ) -> Result<Option<CalendarFeedStatus>, CalendarFeedError> {
            let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let found = guard
                .tokens
                .values()
                .find(|record| record.user_id == user_id && !record.revoked)
                .map(record_status);
            drop(guard);
            Ok(found)
        }

        async fn issue_token(
            &self,
            user_id: Uuid,
            token_hash: TokenHash,
            options: IssueCalendarFeed,
        ) -> Result<CalendarFeedStatus, CalendarFeedError> {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            revoke_all_for_user(&mut guard.tokens, user_id);
            let record = StoredToken {
                id: Uuid::new_v4(),
                user_id,
                scope: options.scope,
                include_reminders: options.include_reminders,
                created_at: OffsetDateTime::now_utc(),
                revoked: false,
            };
            let feed_status = record_status(&record);
            let _ = guard.tokens.insert(token_hash, record);
            drop(guard);
            Ok(feed_status)
        }

        async fn update_settings(
            &self,
            user_id: Uuid,
            patch: UpdateCalendarFeed,
        ) -> Result<Option<CalendarFeedStatus>, CalendarFeedError> {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let updated = guard
                .tokens
                .values_mut()
                .find(|record| record.user_id == user_id && !record.revoked)
                .map(|record| apply_patch(record, patch));
            drop(guard);
            Ok(updated)
        }

        async fn revoke_active(&self, user_id: Uuid) -> Result<(), CalendarFeedError> {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            revoke_all_for_user(&mut guard.tokens, user_id);
            drop(guard);
            Ok(())
        }

        async fn load_snapshot_by_hash(
            &self,
            token_hash: TokenHash,
        ) -> Result<Option<CalendarFeedSnapshot>, CalendarFeedError> {
            let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let snapshot = snapshot_from_state(&guard, &token_hash);
            drop(guard);
            Ok(snapshot)
        }
    }

    fn apply_patch(record: &mut StoredToken, patch: UpdateCalendarFeed) -> CalendarFeedStatus {
        if let Some(scope) = patch.scope {
            record.scope = scope;
        }
        if let Some(include) = patch.include_reminders {
            record.include_reminders = include;
        }
        record_status(record)
    }

    struct StubPasswords;

    #[async_trait]
    impl Passwords for StubPasswords {
        async fn hash(&self, password: String) -> Result<String, AuthError> {
            Ok(password)
        }
        async fn verify(
            &self,
            _password: String,
            _hash: Option<String>,
        ) -> Result<bool, AuthError> {
            Ok(false)
        }
    }

    struct StubAccounts {
        user_id: Uuid,
    }

    #[async_trait]
    impl Accounts for StubAccounts {
        async fn has_users(&self) -> Result<bool, AuthError> {
            Ok(true)
        }
        async fn registration_mode_override(&self) -> Result<Option<RegistrationMode>, AuthError> {
            Ok(None)
        }
        async fn create_self_service_password_reset(
            &self,
            _email: &str,
            _token: &str,
            _expires_at: OffsetDateTime,
        ) -> Result<Option<PasswordResetCandidate>, AuthError> {
            Ok(None)
        }
        async fn preview_password_reset(
            &self,
            _token: &str,
        ) -> Result<PasswordResetPreview, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn complete_password_reset(
            &self,
            _token: &str,
            _hash: &str,
        ) -> Result<(), AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn list_invites(
            &self,
            _actor: Uuid,
            _space_id: Option<Uuid>,
        ) -> Result<Vec<RegistrationInvite>, AuthError> {
            Ok(Vec::new())
        }
        async fn create_invite(
            &self,
            _actor: Uuid,
            _invite: ValidatedInvite,
        ) -> Result<IssuedInvite, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn revoke_invite(&self, _actor: Uuid, _invite: Uuid) -> Result<(), AuthError> {
            Ok(())
        }
        async fn preview_invite(&self, _code: &str) -> Result<InvitePreview, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn accept_invite(
            &self,
            _actor: Uuid,
            _code: &str,
        ) -> Result<AcceptedInvite, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn list_bots(&self, _actor: Uuid) -> Result<Vec<ServiceAccount>, AuthError> {
            Ok(Vec::new())
        }
        async fn check_bot_login(
            &self,
            _actor: Uuid,
            _login: &str,
        ) -> Result<LoginAvailability, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn create_bot(
            &self,
            _actor: Uuid,
            _bot: ValidatedServiceAccount,
        ) -> Result<IssuedServiceAccount, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn rename_bot(
            &self,
            _actor: Uuid,
            _bot: Uuid,
            _name: &str,
        ) -> Result<ServiceAccount, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn issue_bot_token(
            &self,
            _actor: Uuid,
            _request: IssueBotToken<'_>,
        ) -> Result<(Uuid, String), AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn revoke_bot(&self, _actor: Uuid, _bot: Uuid) -> Result<(), AuthError> {
            Ok(())
        }
        async fn tokens(&self, _user: Uuid) -> Result<Vec<PersonalToken>, AuthError> {
            Ok(Vec::new())
        }
        async fn update_profile(
            &self,
            _user: Uuid,
            _update: ProfileUpdate<'_>,
        ) -> Result<AccountSummary, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn replace_password(
            &self,
            _user: &User,
            _hash: &str,
            _session: &str,
        ) -> Result<(), AuthError> {
            Ok(())
        }
        async fn issue_token(&self, _user: Uuid, _name: &str) -> Result<(Uuid, String), AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn revoke_token(&self, _user: Uuid, _token: Uuid) -> Result<(), AuthError> {
            Ok(())
        }
        async fn token_actor(&self, _token: &str) -> Result<Option<TokenActor>, AuthError> {
            Ok(None)
        }
        async fn insert(
            &self,
            _user: &User,
            _options: InsertAccount<'_>,
        ) -> Result<AccountRole, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn by_login(&self, _login: &str) -> Result<Option<User>, AuthError> {
            Ok(None)
        }
        async fn start_session(
            &self,
            _user: &User,
            _ttl: SessionTtl,
            _user_agent: Option<&str>,
        ) -> Result<(AccountSummary, String), AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn end_session(&self, _token: &str, _endpoints: &[String]) -> Result<(), AuthError> {
            Ok(())
        }
        async fn by_session(
            &self,
            token: &str,
            _ttl: SessionTtl,
        ) -> Result<Option<AuthenticatedSession>, AuthError> {
            if token != SESSION_TOKEN {
                return Ok(None);
            }
            Ok(Some(AuthenticatedSession {
                account: AccountSummary {
                    id: self.user_id,
                    name: String::from("Calendar User"),
                    login: String::from("caluser"),
                    avatar_url: None,
                    email: None,
                    locale: Locale::En,
                    is_admin: false,
                },
                refresh: SessionRefresh::Unchanged,
            }))
        }
        async fn list_sessions(
            &self,
            _user: Uuid,
            _current_token: &str,
        ) -> Result<Vec<ActiveSession>, AuthError> {
            Ok(Vec::new())
        }
        async fn revoke_other_sessions(
            &self,
            _user: Uuid,
            _current_token: &str,
        ) -> Result<(), AuthError> {
            Ok(())
        }
        async fn revoke_session(
            &self,
            _user: Uuid,
            _session_id: Uuid,
            _current_token: &str,
        ) -> Result<SessionRevocation, AuthError> {
            Ok(SessionRevocation::OtherOrMissing)
        }
        async fn actor_profile(&self, _user: Uuid) -> Result<Option<ActorProfile>, AuthError> {
            Ok(None)
        }
    }

    fn test_harness(limiter: AuthRateLimiter) -> TestHarness {
        let user_id = Uuid::new_v4();
        let store = Arc::new(StubCalendarStore::with_user(user_id));
        let cloned = Arc::clone(&store);
        let feed_store: Arc<dyn CalendarFeedStore> = cloned;
        let calendar =
            CalendarFeedService::new(feed_store, Some(String::from("https://unidone.example")));
        let auth = Auth::new(
            StubAccounts { user_id },
            StubPasswords,
            RegistrationMode::Open,
            SessionTtl::default(),
        );
        TestHarness {
            app: router(auth, routes(calendar), limiter),
            store,
            user_id,
        }
    }

    fn authed_request(method: &str, path: &str, payload: Option<Value>) -> Request<Body> {
        let builder = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, format!("{COOKIE}={SESSION_TOKEN}"));
        let built = match payload {
            Some(json_payload) => builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json_payload.to_string())),
            None => builder.body(Body::empty()),
        };
        built.expect("request")
    }

    async fn read_json(response: Response, expected: StatusCode) -> Value {
        assert_eq!(response.status(), expected, "unexpected HTTP status");
        let bytes = to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("body");
        serde_json::from_slice(&bytes).expect("json")
    }

    async fn read_text(response: Response, expected: StatusCode) -> String {
        assert_eq!(response.status(), expected, "unexpected HTTP status");
        let bytes = to_bytes(response.into_body(), 128 * 1024)
            .await
            .expect("body");
        String::from_utf8(bytes.to_vec()).expect("utf8")
    }

    async fn send_authed(
        app: &Router,
        method: &str,
        path: &str,
        payload: Option<Value>,
    ) -> Response {
        app.clone()
            .oneshot(authed_request(method, path, payload))
            .await
            .expect("router response")
    }

    async fn send_public_get(app: &Router, path: &str, peer: Option<SocketAddr>) -> Response {
        let mut request = Request::get(path).body(Body::empty()).expect("request");
        if let Some(addr) = peer {
            let _ = request.extensions_mut().insert(ConnectInfo(addr));
        }
        app.clone().oneshot(request).await.expect("router response")
    }

    fn header_str(response: &Response, name: header::HeaderName) -> Option<&str> {
        response.headers().get(name)?.to_str().ok()
    }

    async fn issue_feed_path(app: &Router, payload: Value) -> (String, Value) {
        let response = send_authed(app, "POST", "/api/calendar/feed", Some(payload)).await;
        let body = read_json(response, StatusCode::CREATED).await;
        let path = body["path"].as_str().expect("path").to_owned();
        (path, body)
    }

    #[tokio::test]
    async fn management_requires_auth_and_issues_valid_public_feed() {
        let harness = test_harness(AuthRateLimiter::new(0, ProxyTrust::Direct));
        let unauthed = send_public_get(&harness.app, "/api/calendar/feed", None).await;
        assert_eq!(unauthed.status(), StatusCode::UNAUTHORIZED, "requires auth");

        let initial = read_json(
            send_authed(&harness.app, "GET", "/api/calendar/feed", None).await,
            StatusCode::OK,
        )
        .await;
        assert!(initial["feed"].is_null(), "initially inactive");

        let (path, issued) = issue_feed_path(
            &harness.app,
            json!({"scope": "all", "include_reminders": true}),
        )
        .await;
        assert_eq!(
            issued["url"].as_str(),
            Some(format!("https://unidone.example{path}").as_str()),
            "public url"
        );
        verify_public_ics_headers_and_body(&harness.app, &path).await;
    }

    async fn verify_public_ics_headers_and_body(app: &Router, path: &str) {
        let response = send_public_get(app, path, None).await;
        assert_eq!(
            header_str(&response, header::CONTENT_TYPE),
            Some("text/calendar; charset=utf-8"),
            "iCal content type"
        );
        assert_eq!(
            header_str(&response, header::CACHE_CONTROL),
            Some("private, max-age=300"),
            "private cache control"
        );
        let body = read_text(response, StatusCode::OK).await;
        assert!(body.contains("PLAT-7"), "contains task key");
        assert!(body.contains("Check calendar sync"), "contains reminder");
    }

    #[tokio::test]
    async fn updates_settings_without_rotating_token() {
        let harness = test_harness(AuthRateLimiter::new(0, ProxyTrust::Direct));
        let (path, _) = issue_feed_path(&harness.app, json!({})).await;
        let patched = send_authed(
            &harness.app,
            "PATCH",
            "/api/calendar/feed",
            Some(json!({"include_reminders": false})),
        )
        .await;
        let _ = read_json(patched, StatusCode::OK).await;
        let body = read_text(
            send_public_get(&harness.app, &path, None).await,
            StatusCode::OK,
        )
        .await;
        assert!(!body.contains("Check calendar sync"), "reminders disabled");
    }

    #[tokio::test]
    async fn rotates_token_and_revokes_previous_link() {
        let harness = test_harness(AuthRateLimiter::new(0, ProxyTrust::Direct));
        let (first_path, _) = issue_feed_path(&harness.app, json!({})).await;
        let (second_path, _) = issue_feed_path(&harness.app, json!({})).await;
        assert_ne!(first_path, second_path, "rotation issues fresh token");
        let stale = send_public_get(&harness.app, &first_path, None).await;
        assert_eq!(stale.status(), StatusCode::NOT_FOUND, "old token revoked");
        assert_eq!(
            header_str(&stale, header::CACHE_CONTROL),
            Some("no-store"),
            "404 stays no-store"
        );
    }

    #[tokio::test]
    async fn deactivation_and_revocation_immediately_return_not_found() {
        let harness = test_harness(AuthRateLimiter::new(0, ProxyTrust::Direct));
        let (feed_path, _) = issue_feed_path(&harness.app, json!({})).await;
        harness.store.deactivate_user(harness.user_id);
        let inactive = send_public_get(&harness.app, &feed_path, None).await;
        assert_eq!(inactive.status(), StatusCode::NOT_FOUND, "deactivated 404");
        harness.store.reactivate_user(harness.user_id);
        let deleted = send_authed(&harness.app, "DELETE", "/api/calendar/feed", None).await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT, "revoke 204");
        let gone = send_public_get(&harness.app, &feed_path, None).await;
        assert_eq!(gone.status(), StatusCode::NOT_FOUND, "revoked 404");
    }

    #[tokio::test]
    async fn public_feed_enforces_rate_limit_and_requires_ics_suffix() {
        let harness = test_harness(AuthRateLimiter::new(20, ProxyTrust::Direct));
        let peer = SocketAddr::from(([198, 51, 100, 7], 43210));

        let no_suffix =
            send_public_get(&harness.app, "/api/calendar/ics_invalid", Some(peer)).await;
        assert_eq!(
            no_suffix.status(),
            StatusCode::NOT_FOUND,
            "missing .ics suffix returns 404"
        );

        let limited = hit_rate_limit(&harness.app, "/api/calendar/ics_unknown.ics", peer, 65).await;
        assert!(
            limited,
            "public calendar feed must enforce per-IP rate limit"
        );
    }

    async fn hit_rate_limit(app: &Router, path: &str, peer: SocketAddr, attempts: usize) -> bool {
        for _ in 0..attempts {
            let response = send_public_get(app, path, Some(peer)).await;
            if response.status() == StatusCode::TOO_MANY_REQUESTS {
                return true;
            }
        }
        false
    }
}
