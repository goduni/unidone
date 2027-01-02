use crate::application::auth::{AccountSummary, Auth, AuthError, SessionRefresh, SessionTtl};
use crate::application::projects::ProjectAccess;
use crate::application::spaces::SpaceAccess;
use crate::domain::locale::Locale;
use crate::presentation::problem::Problem;
use axum::{
    extract::{FromRequestParts, Request},
    http::{HeaderMap, HeaderValue, header, request::Parts},
    middleware::Next,
    response::Response,
};
use std::sync::{Arc, OnceLock};
use uuid::Uuid;

pub(crate) const COOKIE: &str = "__Host-unidone_session";

#[derive(Clone, Default)]
struct SessionRefreshCookie(Arc<OnceLock<HeaderValue>>);

impl SessionRefreshCookie {
    fn record(&self, token: &str, ttl: SessionTtl) {
        if let Ok(cookie) = HeaderValue::from_str(&set_cookie(token, ttl)) {
            let _ = self.0.set(cookie);
        }
    }

    fn cookie(&self) -> Option<&HeaderValue> {
        self.0.get()
    }
}

pub(super) async fn attach_refreshed_cookie(mut request: Request, next: Next) -> Response {
    let slot = SessionRefreshCookie::default();
    let _ = request.extensions_mut().insert(slot.clone());
    let mut response = next.run(request).await;
    if !response.headers().contains_key(header::SET_COOKIE)
        && let Some(cookie) = slot.cookie()
    {
        let _ = response
            .headers_mut()
            .append(header::SET_COOKIE, cookie.clone());
    }
    response
}

pub(super) struct CurrentAccount(pub AccountSummary);

impl FromRequestParts<Auth> for CurrentAccount {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, state: &Auth) -> Result<Self, Self::Rejection> {
        let token = session_cookie(&parts.headers).ok_or_else(Problem::session_required)?;
        let authenticated = state.session(token).await.map_err(|error| {
            if matches!(error, AuthError::Unauthorized) {
                Problem::session_required()
            } else {
                Problem::from(error)
            }
        })?;
        check_account(&parts.headers, authenticated.account.id)?;
        if authenticated.refresh == SessionRefresh::Extended
            && let Some(slot) = parts.extensions.get::<SessionRefreshCookie>()
        {
            slot.record(token, state.session_ttl());
        }
        Ok(Self(authenticated.account))
    }
}

impl CurrentAccount {
    pub(super) const fn project_access(&self, space: Uuid, project: Uuid) -> ProjectAccess {
        ProjectAccess {
            scope: self.access(space),
            project,
        }
    }
    pub(super) const fn access(&self, space: Uuid) -> SpaceAccess {
        SpaceAccess {
            actor: self.0.id,
            space,
        }
    }
}

pub(in crate::presentation) fn check_account(
    headers: &HeaderMap,
    account: Uuid,
) -> Result<(), Problem> {
    if let Some(expected) = headers.get("x-unidone-account")
        && expected
            .to_str()
            .ok()
            .and_then(|account_id| Uuid::parse_str(account_id).ok())
            != Some(account)
    {
        return Err(Problem::session_required());
    }
    Ok(())
}

pub(crate) fn session_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(name, secret)| (name == COOKIE && secret.len() == 64).then_some(secret))
}

pub(crate) fn set_cookie(token: &str, ttl: SessionTtl) -> String {
    format_cookie(token, ttl.seconds())
}

pub(crate) fn clear_cookie() -> String {
    format_cookie("", 0)
}

fn format_cookie(token: &str, max_age_seconds: u64) -> String {
    format!("{COOKIE}={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={max_age_seconds}")
}

pub(in crate::presentation) fn locale_from_headers(headers: &HeaderMap) -> Locale {
    Locale::from_accept_language(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|raw| raw.to_str().ok()),
    )
}

#[cfg(test)]
mod tests {
    use super::{COOKIE, clear_cookie, set_cookie};
    use crate::{
        User, UserProfile,
        application::{
            auth::{
                AcceptedInvite, AccountRole, AccountSummary, Accounts, ActorProfile, Auth,
                AuthError, AuthenticatedSession, InsertAccount, InvitePreview, IssueBotToken,
                IssuedInvite, IssuedServiceAccount, LoginAvailability, PasswordResetCandidate,
                PasswordResetPreview, Passwords, PersonalToken, RegistrationInvite,
                RegistrationMode, ServiceAccount, SessionRefresh, SessionTtl, TokenActor,
                ValidatedInvite, ValidatedServiceAccount,
            },
            mailer::{EmailMessage, MailError, MailTransport, Mailer},
        },
        domain::locale::Locale,
        presentation::http::{
            rate_limit::{AuthRateLimiter, ProxyTrust},
            router,
        },
    };
    use async_trait::async_trait;
    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
        response::Response,
    };
    use serde_json::{Value, json};
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex, PoisonError},
        time::SystemTime,
    };
    use time::OffsetDateTime;
    use tower::ServiceExt as _;
    use uuid::Uuid;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[derive(Clone, Copy)]
    enum StoredSession {
        Fresh,
        NeedsRefresh,
        Expired,
    }

    struct StubState {
        user_id: Uuid,
        sessions: HashMap<String, StoredSession>,
        observed_ttls: Vec<SessionTtl>,
        reset_tokens: HashMap<String, OffsetDateTime>,
        updated_password_hash: Option<String>,
    }

    #[derive(Clone)]
    struct StubAccounts(Arc<Mutex<StubState>>);

    impl StubAccounts {
        fn new() -> Self {
            Self(Arc::new(Mutex::new(StubState {
                user_id: Uuid::new_v4(),
                sessions: HashMap::new(),
                observed_ttls: Vec::new(),
                reset_tokens: HashMap::new(),
                updated_password_hash: None,
            })))
        }

        fn set_session(&self, token: &str, status: StoredSession) {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = guard.sessions.insert(token.to_owned(), status);
        }

        fn has_session(&self, token: &str) -> bool {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard.sessions.contains_key(token)
        }

        fn observed_ttls(&self) -> Vec<SessionTtl> {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard.observed_ttls.clone()
        }
    }

    fn stub_user(user_id: Uuid) -> User {
        let profile = UserProfile {
            name: String::from("Alex"),
            login: String::from("alex"),
            avatar_url: None,
            email: None,
        };
        let created = SystemTime::now();
        User::restore(
            user_id,
            profile,
            String::from("secret-hash"),
            true,
            created,
            created,
            None,
            None,
        )
    }

    fn summary_for_id(user_id: Uuid) -> AccountSummary {
        AccountSummary {
            id: user_id,
            name: String::from("Alex"),
            login: String::from("alex"),
            avatar_url: None,
            locale: Locale::En,
            is_admin: false,
        }
    }

    struct StubPasswords;

    #[async_trait]
    impl Passwords for StubPasswords {
        async fn hash(&self, password: String) -> Result<String, AuthError> {
            Ok(password)
        }

        async fn verify(&self, password: String, hash: Option<String>) -> Result<bool, AuthError> {
            Ok(
                hash.is_some_and(|expected| {
                    expected == "secret-hash" && password == "correct-pass"
                }),
            )
        }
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
            email: &str,
            token: &str,
            expires_at: OffsetDateTime,
        ) -> Result<Option<PasswordResetCandidate>, AuthError> {
            if !email.eq_ignore_ascii_case("alex@example.org") {
                return Ok(None);
            }
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard.reset_tokens.clear();
            let _ = guard.reset_tokens.insert(token.to_owned(), expires_at);
            drop(guard);
            Ok(Some(PasswordResetCandidate {
                name: String::from("Alex"),
                email: String::from("alex@example.org"),
                locale: Locale::Ru,
            }))
        }
        async fn preview_password_reset(
            &self,
            token: &str,
        ) -> Result<PasswordResetPreview, AuthError> {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(&expires_at) = guard.reset_tokens.get(token) else {
                return Err(AuthError::InvalidResetToken);
            };
            drop(guard);
            Ok(PasswordResetPreview {
                name: String::from("Alex"),
                login: String::from("alex"),
                expires_at,
            })
        }
        async fn complete_password_reset(&self, token: &str, hash: &str) -> Result<(), AuthError> {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if guard.reset_tokens.remove(token).is_none() {
                return Err(AuthError::InvalidResetToken);
            }
            guard.updated_password_hash = Some(hash.to_owned());
            guard.sessions.clear();
            drop(guard);
            Ok(())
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
            Err(AuthError::Unauthorized)
        }
        async fn preview_invite(&self, _code: &str) -> Result<InvitePreview, AuthError> {
            Err(AuthError::InvalidInvite)
        }
        async fn accept_invite(
            &self,
            _actor: Uuid,
            _code: &str,
        ) -> Result<AcceptedInvite, AuthError> {
            Err(AuthError::InvalidInvite)
        }
        async fn list_bots(&self, _actor: Uuid) -> Result<Vec<ServiceAccount>, AuthError> {
            Ok(Vec::new())
        }
        async fn check_bot_login(
            &self,
            _actor: Uuid,
            _login: &str,
        ) -> Result<LoginAvailability, AuthError> {
            Err(AuthError::BotForbidden)
        }
        async fn create_bot(
            &self,
            _actor: Uuid,
            _bot: ValidatedServiceAccount,
        ) -> Result<IssuedServiceAccount, AuthError> {
            Err(AuthError::BotForbidden)
        }
        async fn rename_bot(
            &self,
            _actor: Uuid,
            _bot: Uuid,
            _name: &str,
        ) -> Result<ServiceAccount, AuthError> {
            Err(AuthError::BotForbidden)
        }
        async fn issue_bot_token(
            &self,
            _actor: Uuid,
            _request: IssueBotToken<'_>,
        ) -> Result<(Uuid, String), AuthError> {
            Err(AuthError::BotForbidden)
        }
        async fn revoke_bot(&self, _actor: Uuid, _bot: Uuid) -> Result<(), AuthError> {
            Err(AuthError::BotForbidden)
        }
        async fn tokens(&self, _user: Uuid) -> Result<Vec<PersonalToken>, AuthError> {
            Ok(Vec::new())
        }
        async fn update_profile(
            &self,
            _user: Uuid,
            _name: Option<&str>,
            _locale: Option<Locale>,
        ) -> Result<AccountSummary, AuthError> {
            Err(AuthError::Unauthorized)
        }
        async fn replace_password(
            &self,
            _user: &User,
            _hash: &str,
            _session: &str,
        ) -> Result<(), AuthError> {
            Err(AuthError::Unauthorized)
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
            Ok(AccountRole::Standard)
        }
        async fn by_login(&self, login: &str) -> Result<Option<User>, AuthError> {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            Ok((login == "alex").then(|| stub_user(guard.user_id)))
        }
        async fn start_session(
            &self,
            user: &User,
            ttl: SessionTtl,
        ) -> Result<(AccountSummary, String), AuthError> {
            {
                let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                guard.observed_ttls.push(ttl);
                let _ = guard
                    .sessions
                    .insert(TOKEN.to_owned(), StoredSession::Fresh);
            }
            Ok((summary_for_id(user.id()), TOKEN.to_owned()))
        }
        async fn end_session(&self, token: &str, _endpoints: &[String]) -> Result<(), AuthError> {
            let _ = self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .sessions
                .remove(token);
            Ok(())
        }
        async fn by_session(
            &self,
            token: &str,
            ttl: SessionTtl,
        ) -> Result<Option<AuthenticatedSession>, AuthError> {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard.observed_ttls.push(ttl);
            let session = resolve_stub_session(&mut guard, token);
            drop(guard);
            Ok(session)
        }
        async fn actor_profile(&self, _user: Uuid) -> Result<Option<ActorProfile>, AuthError> {
            Ok(None)
        }
    }

    fn resolve_stub_session(state: &mut StubState, token: &str) -> Option<AuthenticatedSession> {
        let status = state.sessions.get(token).copied()?;
        let account = summary_for_id(state.user_id);
        match status {
            StoredSession::Fresh => Some(AuthenticatedSession {
                account,
                refresh: SessionRefresh::Unchanged,
            }),
            StoredSession::NeedsRefresh => {
                let _ = state
                    .sessions
                    .insert(token.to_owned(), StoredSession::Fresh);
                Some(AuthenticatedSession {
                    account,
                    refresh: SessionRefresh::Extended,
                })
            }
            StoredSession::Expired => None,
        }
    }

    fn test_router(ttl: SessionTtl) -> (Router, StubAccounts) {
        let store = StubAccounts::new();
        let auth = Auth::new(store.clone(), StubPasswords, RegistrationMode::Open, ttl);
        let limiter = AuthRateLimiter::new(0, ProxyTrust::Direct);
        (router(auth, Router::new(), limiter), store)
    }

    fn assert_cookie_flags(cookie: &str, expected_max_age: u64) {
        let max_age = format!("Max-Age={expected_max_age}");
        for flag in ["Path=/", "HttpOnly", "Secure", "SameSite=Lax", &max_age] {
            assert!(
                cookie.split("; ").any(|part| part == flag),
                "missing {flag} in {cookie}"
            );
        }
        let max_age_count = cookie
            .split("; ")
            .filter(|part| part.starts_with("Max-Age="))
            .count();
        assert_eq!(max_age_count, 1, "expected single Max-Age in {cookie}");
    }

    async fn send(api: &Router, request: Request<Body>) -> Response {
        api.clone().oneshot(request).await.expect("router response")
    }

    fn cookie_header(response: &Response) -> Option<String> {
        response
            .headers()
            .get(header::SET_COOKIE)
            .map(|raw| raw.to_str().expect("ASCII Set-Cookie").to_owned())
    }

    #[test]
    fn formats_persistent_and_cleared_cookies() {
        let ttl = SessionTtl::from_days(7).expect("7 days");
        let login_cookie = set_cookie(TOKEN, ttl);
        assert!(
            login_cookie.starts_with(&format!("{COOKIE}={TOKEN}; ")),
            "login cookie sets token"
        );
        assert_cookie_flags(&login_cookie, 7 * 86_400);

        let cleared = clear_cookie();
        assert!(
            cleared.starts_with(&format!("{COOKIE}=; ")),
            "logout cookie clears token"
        );
        assert_cookie_flags(&cleared, 0);
    }

    #[tokio::test]
    async fn login_sets_configured_max_age_and_flags() {
        let ttl = SessionTtl::from_days(14).expect("14 days");
        let (api, store) = test_router(ttl);
        let request = Request::post("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"login":"alex","password":"correct-pass"}"#))
            .expect("login request");
        let response = send(&api, request).await;
        assert_eq!(response.status(), StatusCode::OK, "login succeeds");
        let cookie = cookie_header(&response).expect("Set-Cookie header");
        assert!(
            cookie.starts_with(&format!("{COOKIE}={TOKEN}; ")),
            "cookie carries issued token"
        );
        assert_cookie_flags(&cookie, 14 * 86_400);
        assert_eq!(store.observed_ttls(), vec![ttl], "configured TTL passed");
    }

    async fn get_session(api: &Router, extra_account: Option<Uuid>) -> Response {
        let mut builder =
            Request::get("/api/auth/session").header(header::COOKIE, format!("{COOKIE}={TOKEN}"));
        if let Some(account_id) = extra_account {
            builder = builder.header("x-unidone-account", account_id.to_string());
        }
        send(api, builder.body(Body::empty()).expect("session request")).await
    }

    #[tokio::test]
    async fn sliding_refresh_sets_cookie_only_when_extended() {
        let ttl = SessionTtl::default();
        let (api, store) = test_router(ttl);
        store.set_session(TOKEN, StoredSession::Fresh);
        let fresh = get_session(&api, None).await;
        assert_eq!(fresh.status(), StatusCode::OK, "fresh session succeeds");
        assert!(cookie_header(&fresh).is_none(), "fresh skips Set-Cookie");

        store.set_session(TOKEN, StoredSession::NeedsRefresh);
        let refreshed = get_session(&api, None).await;
        assert_eq!(refreshed.status(), StatusCode::OK, "aging session succeeds");
        assert_cookie_flags(
            &cookie_header(&refreshed).expect("refreshed cookie"),
            ttl.seconds(),
        );
    }

    #[tokio::test]
    async fn logout_clears_cookie_even_when_session_triggered_refresh() {
        let (api, store) = test_router(SessionTtl::default());
        store.set_session(TOKEN, StoredSession::NeedsRefresh);
        let response = send(
            &api,
            Request::delete("/api/auth/session")
                .header(header::COOKIE, format!("{COOKIE}={TOKEN}"))
                .body(Body::empty())
                .expect("logout request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT, "logout succeeds");
        let cookie = cookie_header(&response).expect("clear cookie");
        assert!(cookie.starts_with(&format!("{COOKIE}=; ")), "empty token");
        assert_cookie_flags(&cookie, 0);
        assert!(!store.has_session(TOKEN), "session deleted from store");
    }

    #[tokio::test]
    async fn expired_and_mismatched_sessions_never_emit_refresh_cookie() {
        let (api, store) = test_router(SessionTtl::default());
        store.set_session(TOKEN, StoredSession::Expired);
        let expired = get_session(&api, None).await;
        assert_eq!(expired.status(), StatusCode::UNAUTHORIZED, "expired 401");
        assert!(cookie_header(&expired).is_none(), "no cookie for expired");

        store.set_session(TOKEN, StoredSession::NeedsRefresh);
        let mismatched = get_session(&api, Some(Uuid::new_v4())).await;
        assert_eq!(
            mismatched.status(),
            StatusCode::UNAUTHORIZED,
            "mismatch 401"
        );
        assert!(cookie_header(&mismatched).is_none(), "no cookie mismatch");
    }

    #[derive(Default)]
    struct StubMailTransport {
        sent: Mutex<Vec<EmailMessage>>,
        fail_transient: bool,
    }

    #[async_trait]
    impl MailTransport for StubMailTransport {
        async fn send(&self, message: &EmailMessage) -> Result<(), MailError> {
            if self.fail_transient {
                return Err(MailError::Transient(String::from("421 temporary failure")));
            }
            self.sent
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(message.clone());
            Ok(())
        }
    }

    fn mailer_router(mailer: Arc<Mailer>, limiter: AuthRateLimiter) -> (Router, StubAccounts) {
        let store = StubAccounts::new();
        let auth = Auth::new(
            store.clone(),
            StubPasswords,
            RegistrationMode::Open,
            SessionTtl::default(),
        )
        .with_mailer(mailer, Some(String::from("https://tasks.example.org")));
        (router(auth, Router::new(), limiter), store)
    }

    async fn post_json(api: &Router, path: &str, payload: &Value) -> Response {
        send(
            api,
            Request::post(path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .expect("json request"),
        )
        .await
    }

    async fn read_json(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), 8192)
            .await
            .expect("json body");
        serde_json::from_slice(&bytes).expect("valid json")
    }

    async fn get_registration_status(api: &Router) -> Value {
        let reg = send(
            api,
            Request::get("/api/auth/registration")
                .body(Body::empty())
                .expect("reg request"),
        )
        .await;
        assert_eq!(reg.status(), StatusCode::OK, "registration status");
        read_json(reg).await
    }

    fn extract_reset_token(transport: &StubMailTransport) -> String {
        let sent = transport
            .sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert_eq!(sent.len(), 1, "only known user receives email");
        assert!(sent[0].subject.contains("Сброс пароля"), "uses user locale");
        sent[0]
            .text_body
            .split("token=")
            .nth(1)
            .and_then(|tail| tail.split_whitespace().next())
            .expect("reset token in email link")
            .to_owned()
    }

    async fn request_reset(api: &Router, email: &str) -> StatusCode {
        post_json(
            api,
            "/api/auth/password-reset/request",
            &json!({ "email": email }),
        )
        .await
        .status()
    }

    #[tokio::test]
    async fn registration_status_exposes_smtp_flag_and_rejects_reset_when_unconfigured() {
        let (api, _store) = test_router(SessionTtl::default());
        assert_eq!(
            get_registration_status(&api).await["smtp_configured"],
            json!(false)
        );
        assert_eq!(
            request_reset(&api, "alex@example.org").await,
            StatusCode::SERVICE_UNAVAILABLE,
            "503 when SMTP disabled"
        );
    }

    #[tokio::test]
    async fn self_service_password_reset_hides_enumeration_and_sends_token() {
        let transport = Arc::new(StubMailTransport::default());
        let mailer = Arc::new(Mailer::with_transport(
            String::from("no-reply@example.org"),
            transport.clone(),
        ));
        let (api, _store) = mailer_router(mailer, AuthRateLimiter::new(0, ProxyTrust::Direct));
        assert_eq!(
            get_registration_status(&api).await["smtp_configured"],
            json!(true)
        );
        for candidate in ["nobody@example.org", "not-an-email", "ALEX@EXAMPLE.ORG"] {
            assert_eq!(
                request_reset(&api, candidate).await,
                StatusCode::ACCEPTED,
                "uniform 202 for {candidate}"
            );
        }
        let token = extract_reset_token(&transport);
        assert!(!token.is_empty(), "issued reset token");
    }

    async fn complete_reset(api: &Router, token: &str, password: &str) -> StatusCode {
        post_json(
            api,
            "/api/auth/password-reset/complete",
            &json!({ "token": token, "new_password": password }),
        )
        .await
        .status()
    }

    type RecordingRouter = (Router, StubAccounts, Arc<StubMailTransport>);

    fn recording_mailer_router() -> RecordingRouter {
        let transport = Arc::new(StubMailTransport::default());
        let mailer = Arc::new(Mailer::with_transport(
            String::from("no-reply@example.org"),
            transport.clone(),
        ));
        let (api, store) = mailer_router(mailer, AuthRateLimiter::new(0, ProxyTrust::Direct));
        (api, store, transport)
    }

    #[tokio::test]
    async fn self_service_password_reset_completes_once_and_revokes_sessions() {
        let (api, store, transport) = recording_mailer_router();
        store.set_session(TOKEN, StoredSession::Fresh);
        assert_eq!(
            request_reset(&api, "alex@example.org").await,
            StatusCode::ACCEPTED
        );
        let token = extract_reset_token(&transport);
        let preview = post_json(
            &api,
            "/api/auth/password-reset/preview",
            &json!({ "token": token }),
        )
        .await;
        assert_eq!(preview.status(), StatusCode::OK, "preview succeeds");
        assert_eq!(read_json(preview).await["login"], json!("alex"));
        let done = complete_reset(&api, &token, "new-strong-password").await;
        assert_eq!(done, StatusCode::NO_CONTENT, "complete 204");
        assert!(!store.has_session(TOKEN), "sessions revoked on reset");
        let replay = complete_reset(&api, &token, "another-password").await;
        assert_eq!(replay, StatusCode::UNPROCESSABLE_ENTITY, "single-use");
    }

    #[tokio::test]
    async fn password_reset_hides_smtp_errors_and_enforces_rate_limit() {
        let failing = Arc::new(StubMailTransport {
            sent: Mutex::new(Vec::new()),
            fail_transient: true,
        });
        let mailer = Arc::new(Mailer::with_transport(
            String::from("no-reply@example.org"),
            failing,
        ));
        let (api, _store) = mailer_router(mailer, AuthRateLimiter::new(20, ProxyTrust::Direct));
        for attempt in 0..5 {
            assert_eq!(
                request_reset(&api, "alex@example.org").await,
                StatusCode::ACCEPTED,
                "attempt {attempt} still 202"
            );
        }
        assert_eq!(
            request_reset(&api, "alex@example.org").await,
            StatusCode::TOO_MANY_REQUESTS
        );
    }
}
