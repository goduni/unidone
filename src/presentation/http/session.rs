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

pub(in crate::presentation) fn user_agent_from_headers(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get(header::USER_AGENT)?;
    raw.to_str().ok()
}

#[cfg(test)]
mod tests {
    use super::{COOKIE, clear_cookie, set_cookie};
    use crate::{
        User, UserProfile,
        application::{
            auth::{
                AcceptedInvite, AccountRole, AccountSummary, Accounts, ActiveSession, ActorProfile,
                Auth, AuthError, AuthenticatedSession, InsertAccount, InvitePreview, IssueBotToken,
                IssuedInvite, IssuedServiceAccount, LoginAvailability, PasswordResetCandidate,
                PasswordResetPreview, Passwords, PersonalToken, ProfileUpdate, RegistrationInvite,
                RegistrationMode, ServiceAccount, SessionRefresh, SessionRevocation, SessionTtl,
                TokenActor, ValidatedInvite, ValidatedServiceAccount,
            },
            field::Field,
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
        cmp::Reverse,
        collections::HashMap,
        sync::{Arc, Mutex, PoisonError},
        time::SystemTime,
    };
    use time::OffsetDateTime;
    use tower::ServiceExt as _;
    use uuid::Uuid;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const SECOND_TOKEN: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    #[derive(Clone, Copy)]
    enum StoredSession {
        Fresh,
        NeedsRefresh,
        Expired,
    }

    #[derive(Clone)]
    struct StubSession {
        id: Uuid,
        user_id: Uuid,
        status: StoredSession,
        created_at: OffsetDateTime,
        last_seen_at: OffsetDateTime,
        expires_at: OffsetDateTime,
        user_agent: Option<String>,
    }

    struct StubState {
        user_id: Uuid,
        name: String,
        email: Option<String>,
        locale: Locale,
        taken_emails: Vec<String>,
        sessions: HashMap<String, StubSession>,
        observed_ttls: Vec<SessionTtl>,
        reset_tokens: HashMap<String, OffsetDateTime>,
        updated_password_hash: Option<String>,
    }

    #[derive(Clone)]
    struct StubAccounts(Arc<Mutex<StubState>>);

    #[derive(Clone, Copy)]
    struct SessionSeed<'agent> {
        user_id: Uuid,
        user_agent: Option<&'agent str>,
        status: StoredSession,
    }

    impl StubAccounts {
        fn new() -> Self {
            Self(Arc::new(Mutex::new(StubState {
                user_id: Uuid::new_v4(),
                name: String::from("Alex"),
                email: None,
                locale: Locale::En,
                taken_emails: vec![String::from("taken@example.org")],
                sessions: HashMap::new(),
                observed_ttls: Vec::new(),
                reset_tokens: HashMap::new(),
                updated_password_hash: None,
            })))
        }

        fn set_session(&self, token: &str, status: StoredSession) {
            let user_id = self.owner_id();
            let _ = self.add_session(
                token,
                SessionSeed {
                    user_id,
                    user_agent: None,
                    status,
                },
            );
        }

        fn owner_id(&self) -> Uuid {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .user_id
        }

        fn add_session(&self, token: &str, seed: SessionSeed<'_>) -> Uuid {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let session_id = Uuid::new_v4();
            let now = OffsetDateTime::now_utc();
            let _ = guard.sessions.insert(
                token.to_owned(),
                StubSession {
                    id: session_id,
                    user_id: seed.user_id,
                    status: seed.status,
                    created_at: now,
                    last_seen_at: now,
                    expires_at: now.saturating_add(time::Duration::days(30)),
                    user_agent: seed.user_agent.map(str::to_owned),
                },
            );
            drop(guard);
            session_id
        }

        fn has_session(&self, token: &str) -> bool {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard.sessions.contains_key(token)
        }

        fn session_user_agent(&self, token: &str) -> Option<String> {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let agent = guard
                .sessions
                .get(token)
                .and_then(|record| record.user_agent.clone());
            drop(guard);
            agent
        }

        fn observed_ttls(&self) -> Vec<SessionTtl> {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard.observed_ttls.clone()
        }
    }

    fn is_taken_email(state: &StubState, email: &Field<Option<String>>) -> bool {
        let Field::Set(Some(address)) = email else {
            return false;
        };
        state
            .taken_emails
            .iter()
            .any(|taken| taken.eq_ignore_ascii_case(address))
    }

    fn apply_stub_profile_update(
        state: &mut StubState,
        user: Uuid,
        update: ProfileUpdate<'_>,
    ) -> Result<AccountSummary, AuthError> {
        if state.user_id != user {
            return Err(AuthError::Unauthorized);
        }
        if is_taken_email(state, &update.email) {
            return Err(AuthError::EmailTaken);
        }
        if let Some(name) = update.name {
            state.name = name.to_owned();
        }
        if let Some(locale) = update.locale {
            state.locale = locale;
        }
        if let Field::Set(email) = update.email {
            state.email = email;
        }
        Ok(summary_from_state(state))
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

    fn summary_from_state(state: &StubState) -> AccountSummary {
        AccountSummary {
            id: state.user_id,
            name: state.name.clone(),
            login: String::from("alex"),
            avatar_url: None,
            email: state.email.clone(),
            locale: state.locale,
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
            user: Uuid,
            update: ProfileUpdate<'_>,
        ) -> Result<AccountSummary, AuthError> {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let updated = apply_stub_profile_update(&mut guard, user, update);
            drop(guard);
            updated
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
            user_agent: Option<&str>,
        ) -> Result<(AccountSummary, String), AuthError> {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard.observed_ttls.push(ttl);
            let now = OffsetDateTime::now_utc();
            let _ = guard.sessions.insert(
                TOKEN.to_owned(),
                StubSession {
                    id: Uuid::new_v4(),
                    user_id: user.id(),
                    status: StoredSession::Fresh,
                    created_at: now,
                    last_seen_at: now,
                    expires_at: now
                        .saturating_add(time::Duration::seconds(i64::from(ttl.seconds_u32()))),
                    user_agent: user_agent.map(str::to_owned),
                },
            );
            let summary = summary_from_state(&guard);
            drop(guard);
            Ok((summary, TOKEN.to_owned()))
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
        async fn list_sessions(
            &self,
            user: Uuid,
            current_token: &str,
        ) -> Result<Vec<ActiveSession>, AuthError> {
            let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let mut sessions: Vec<ActiveSession> = guard
                .sessions
                .iter()
                .filter(|(_, record)| {
                    record.user_id == user && !matches!(record.status, StoredSession::Expired)
                })
                .map(|(token, record)| ActiveSession {
                    id: record.id,
                    created_at: record.created_at,
                    last_seen_at: record.last_seen_at,
                    expires_at: record.expires_at,
                    user_agent: record.user_agent.clone(),
                    is_current: token == current_token,
                })
                .collect();
            sessions.sort_by_key(|session| Reverse(session.is_current));
            drop(guard);
            Ok(sessions)
        }
        async fn revoke_other_sessions(
            &self,
            user: Uuid,
            current_token: &str,
        ) -> Result<(), AuthError> {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            guard
                .sessions
                .retain(|token, record| record.user_id != user || token == current_token);
            drop(guard);
            Ok(())
        }
        async fn revoke_session(
            &self,
            user: Uuid,
            session_id: Uuid,
            current_token: &str,
        ) -> Result<SessionRevocation, AuthError> {
            let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let target = guard
                .sessions
                .iter()
                .find(|(_, record)| record.user_id == user && record.id == session_id)
                .map(|(token, _)| token.clone());
            let outcome = target.map_or(SessionRevocation::OtherOrMissing, |token| {
                let _ = guard.sessions.remove(&token);
                if token == current_token {
                    SessionRevocation::Current
                } else {
                    SessionRevocation::OtherOrMissing
                }
            });
            drop(guard);
            Ok(outcome)
        }
        async fn actor_profile(&self, _user: Uuid) -> Result<Option<ActorProfile>, AuthError> {
            Ok(None)
        }
    }

    fn resolve_stub_session(state: &mut StubState, token: &str) -> Option<AuthenticatedSession> {
        let status = state.sessions.get(token)?.status;
        let account = summary_from_state(state);
        match status {
            StoredSession::Fresh => Some(AuthenticatedSession {
                account,
                refresh: SessionRefresh::Unchanged,
            }),
            StoredSession::NeedsRefresh => {
                if let Some(record) = state.sessions.get_mut(token) {
                    record.status = StoredSession::Fresh;
                }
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

    async fn patch_profile(api: &Router, payload: &Value) -> Response {
        send(
            api,
            Request::patch("/api/auth/profile")
                .header(header::COOKIE, format!("{COOKIE}={TOKEN}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .expect("profile patch request"),
        )
        .await
    }

    async fn session_request(api: &Router, method: &str, path: &str, token: &str) -> Response {
        send(
            api,
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, format!("{COOKIE}={token}"))
                .body(Body::empty())
                .expect("session management request"),
        )
        .await
    }

    #[tokio::test]
    async fn profile_email_update_validates_conflicts_and_clears() {
        let (api, store) = test_router(SessionTtl::default());
        store.set_session(TOKEN, StoredSession::Fresh);
        assert_eq!(
            read_json(get_session(&api, None).await).await["email"],
            Value::Null
        );
        let empty = patch_profile(&api, &json!({})).await;
        assert_eq!(empty.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(read_json(empty).await["code"], json!("invalid_profile"));
        let invalid = patch_profile(&api, &json!({"email": "not-an-email"})).await;
        assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(read_json(invalid).await["code"], json!("invalid_email"));
        let taken = patch_profile(&api, &json!({"email": "TAKEN@example.org"})).await;
        assert_eq!(taken.status(), StatusCode::CONFLICT);
        assert_eq!(read_json(taken).await["code"], json!("email_taken"));
    }

    #[tokio::test]
    async fn profile_email_sets_preserves_and_clears_via_null_or_blank() {
        let (api, store) = test_router(SessionTtl::default());
        store.set_session(TOKEN, StoredSession::Fresh);
        let saved = patch_profile(&api, &json!({"email": "  alex@example.org  "})).await;
        assert_eq!(saved.status(), StatusCode::OK);
        assert_eq!(read_json(saved).await["email"], json!("alex@example.org"));
        let renamed = patch_profile(&api, &json!({"name": "Alexander"})).await;
        assert_eq!(renamed.status(), StatusCode::OK);
        let renamed_body = read_json(renamed).await;
        assert_eq!(renamed_body["name"], json!("Alexander"));
        assert_eq!(renamed_body["email"], json!("alex@example.org"));
        let cleared = patch_profile(&api, &json!({"email": null})).await;
        assert_eq!(cleared.status(), StatusCode::OK);
        assert_eq!(read_json(cleared).await["email"], Value::Null);
        let set_again = patch_profile(&api, &json!({"email": "alex2@example.org"})).await;
        assert_eq!(set_again.status(), StatusCode::OK);
        let blank_cleared = patch_profile(&api, &json!({"email": "   "})).await;
        assert_eq!(blank_cleared.status(), StatusCode::OK);
        assert_eq!(read_json(blank_cleared).await["email"], Value::Null);
    }

    #[tokio::test]
    async fn login_records_sanitized_user_agent() {
        let (api, store) = test_router(SessionTtl::default());
        let request = Request::post("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header(
                header::USER_AGENT,
                "  Mozilla/5.0\t(Macintosh; Intel Mac OS X)  Chrome/130.0  ",
            )
            .body(Body::from(r#"{"login":"alex","password":"correct-pass"}"#))
            .expect("login request");
        let response = send(&api, request).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            store.session_user_agent(TOKEN).as_deref(),
            Some("Mozilla/5.0 (Macintosh; Intel Mac OS X) Chrome/130.0")
        );
    }

    const EXPIRED_TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const FOREIGN_TOKEN: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn seed_owner_session(store: &StubAccounts, token: &str, agent: Option<&str>) -> Uuid {
        let owner = store.owner_id();
        store.add_session(
            token,
            SessionSeed {
                user_id: owner,
                user_agent: agent,
                status: StoredSession::Fresh,
            },
        )
    }

    fn seed_multi_device_sessions(store: &StubAccounts) -> (Uuid, Uuid, Uuid) {
        let current = seed_owner_session(store, TOKEN, Some("Mozilla/5.0 Chrome/130"));
        let other = seed_owner_session(store, SECOND_TOKEN, Some("Mozilla/5.0 Firefox/131"));
        let _ = store.add_session(
            EXPIRED_TOKEN,
            SessionSeed {
                user_id: store.owner_id(),
                user_agent: Some("Expired/1.0"),
                status: StoredSession::Expired,
            },
        );
        let foreign = store.add_session(
            FOREIGN_TOKEN,
            SessionSeed {
                user_id: Uuid::new_v4(),
                user_agent: Some("Foreign/1.0"),
                status: StoredSession::Fresh,
            },
        );
        (current, other, foreign)
    }

    #[tokio::test]
    async fn active_sessions_lists_only_own_live_sessions_and_isolates_revocation() {
        let (api, store) = test_router(SessionTtl::default());
        let (current_id, other_id, foreign_id) = seed_multi_device_sessions(&store);
        let listed = session_request(&api, "GET", "/api/auth/sessions", TOKEN).await;
        assert_eq!(listed.status(), StatusCode::OK);
        let sessions = read_json(listed).await;
        let rows = sessions.as_array().expect("sessions array");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["id"], json!(current_id));
        assert_eq!(rows[0]["is_current"], json!(true));
        assert_eq!(rows[1]["id"], json!(other_id));
        assert_eq!(rows[1]["is_current"], json!(false));
        assert!(rows[0].get("token_hash").is_none());
        let path = format!("/api/auth/sessions/{foreign_id}");
        let foreign_del = session_request(&api, "DELETE", &path, TOKEN).await;
        assert_eq!(foreign_del.status(), StatusCode::NO_CONTENT);
        assert!(store.has_session(FOREIGN_TOKEN));
    }

    #[tokio::test]
    async fn revoking_single_and_all_other_sessions_preserves_current() {
        let (api, store) = test_router(SessionTtl::default());
        let (_current_id, other_id, _foreign_id) = seed_multi_device_sessions(&store);
        let path = format!("/api/auth/sessions/{other_id}");
        let single = session_request(&api, "DELETE", &path, TOKEN).await;
        assert_eq!(single.status(), StatusCode::NO_CONTENT);
        assert!(cookie_header(&single).is_none());
        let revoked = session_request(&api, "GET", "/api/auth/session", SECOND_TOKEN).await;
        assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);
        let _ = seed_owner_session(&store, SECOND_TOKEN, None);
        let revoke_others = session_request(&api, "DELETE", "/api/auth/sessions", TOKEN).await;
        assert_eq!(revoke_others.status(), StatusCode::NO_CONTENT);
        assert!(cookie_header(&revoke_others).is_none());
        assert!(!store.has_session(SECOND_TOKEN));
        assert!(store.has_session(TOKEN));
    }

    #[tokio::test]
    async fn revoking_current_session_clears_cookie_and_invalidates_token() {
        let (api, store) = test_router(SessionTtl::default());
        let (current_id, _other_id, _foreign_id) = seed_multi_device_sessions(&store);
        let path = format!("/api/auth/sessions/{current_id}");
        let revoke_self = session_request(&api, "DELETE", &path, TOKEN).await;
        assert_eq!(revoke_self.status(), StatusCode::NO_CONTENT);
        assert_cookie_flags(&cookie_header(&revoke_self).expect("cleared cookie"), 0);
        assert!(!store.has_session(TOKEN));
    }
}
