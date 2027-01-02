//! Authentication through the HTTP API backed by a migrated test database.

#[cfg(test)]
mod tests {
    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, StatusCode, header, request::Builder},
        response::Response,
    };
    use serde_json::{Value, json};
    use sqlx::{PgPool, Postgres, Transaction};
    use std::{env, time::Duration};
    use tokio::time::{sleep, timeout};
    use tower::ServiceExt as _;
    use uuid::Uuid;

    async fn post(api: &Router, path: &str, payload: &Value) -> Response {
        let request = Request::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .expect("valid request");
        api.clone()
            .oneshot(request)
            .await
            .expect("infallible router")
    }

    async fn session(api: &Router, cookie: &str) -> Response {
        let request = Request::get("/api/auth/session")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("valid request");
        api.clone()
            .oneshot(request)
            .await
            .expect("infallible router")
    }

    async fn body(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), 4096)
            .await
            .expect("small response");
        serde_json::from_slice(&bytes).expect("JSON body")
    }

    async fn current_account(api: &Router, cookie: &str) -> Value {
        let response = session(api, cookie).await;
        assert_eq!(response.status(), StatusCode::OK);
        body(response).await
    }

    async fn assert_unauthorized_session(api: &Router, cookie: &str) {
        let response = session(api, cookie).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(response.headers().get(header::SET_COOKIE).is_none());
    }

    const PASSWORD: &str = "па роль!";
    const REGISTER: &str = "/api/auth/register";
    const LOGIN: &str = "/api/auth/login";

    async fn finish_rename_when_login_waits(
        pool: &PgPool,
        transaction: Transaction<'_, Postgres>,
        blocker: i32,
    ) {
        let wait = async {
            while !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid)))",
            )
            .bind(blocker).fetch_one(pool).await.expect("inspect row lock") {
                sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(Duration::from_secs(20), wait)
            .await
            .expect("login reaches the locked account");
        transaction.commit().await.expect("commit new name");
    }

    async fn rename_and_hold(pool: &PgPool, login: &str) -> (Transaction<'static, Postgres>, i32) {
        let mut transaction = pool.begin().await.expect("begin rename");
        let blocker = sqlx::query_scalar(
            "UPDATE users SET name='After' WHERE login=$1 RETURNING pg_backend_pid()",
        )
        .bind(login)
        .fetch_one(&mut *transaction)
        .await
        .expect("lock account");
        (transaction, blocker)
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn login_returns_the_profile_at_session_creation() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let pool = PgPool::connect(&url).await.expect("test DB");
        let login = Uuid::new_v4().to_string();
        let credentials = json!({"login":login, "password":PASSWORD});
        let registration = json!({"name":"Before", "login":login, "password":PASSWORD});
        assert_eq!(
            post(&api, REGISTER, &registration).await.status(),
            StatusCode::CREATED
        );
        let (transaction, blocker) = rename_and_hold(&pool, &login).await;
        let (response, ()) = tokio::join!(
            post(&api, LOGIN, &credentials),
            finish_rename_when_login_waits(&pool, transaction, blocker)
        );
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body(response).await["name"], "After");
    }

    async fn register(api: &Router, login: &str) -> Value {
        let short = json!({"name":"Test","login":login,"password":"ёжик"});
        assert_eq!(
            post(api, REGISTER, &short).await.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        let registration =
            json!({"name":"Test", "login":login.to_uppercase(), "password":PASSWORD});
        let created = post(api, REGISTER, &registration).await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let account = body(created).await;
        assert_registered_account(&account, login);
        assert_eq!(
            post(api, REGISTER, &registration).await.status(),
            StatusCode::CONFLICT
        );
        account
    }

    fn assert_registered_account(account: &Value, login: &str) {
        assert_eq!(account["login"], login);
        assert_eq!(account["locale"], "ru");
        assert_eq!(account.get("avatar_url"), Some(&Value::Null));
        assert_eq!(account.get("email"), Some(&Value::Null));
        assert!(account["is_admin"].is_boolean());
        assert_eq!(account.as_object().expect("account fields").len(), 7);
    }

    fn expected_session_ttl_days() -> u64 {
        env::var("SESSION_TTL_DAYS")
            .ok()
            .and_then(|raw| raw.trim().parse::<u64>().ok())
            .unwrap_or(30)
    }

    fn assert_session_cookie_flags(cookie: &str, expected_max_age: u64) {
        let max_age = format!("Max-Age={expected_max_age}");
        for flag in ["HttpOnly", "Secure", "Path=/", "SameSite=Lax", &max_age] {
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

    async fn sign_in(api: &Router, login: &str, account: &Value) -> String {
        let credentials = json!({"login":login.to_uppercase(), "password":PASSWORD});
        let response = post(api, LOGIN, &credentials).await;
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .expect("session cookie")
            .to_str()
            .expect("ASCII cookie")
            .to_owned();
        assert_session_cookie_flags(&cookie, expected_session_ttl_days().saturating_mul(86_400));
        assert_eq!(body(response).await, *account);
        cookie.split(';').next().expect("session token").to_owned()
    }

    async fn seen(pool: &PgPool, login: &str) -> bool {
        sqlx::query_scalar("SELECT last_seen_at IS NOT NULL FROM users WHERE login=$1")
            .bind(login)
            .fetch_one(pool)
            .await
            .expect("test account")
    }

    async fn reject_passwords(api: &Router, login: &str) {
        let wrong = post(api, LOGIN, &json!({"login":login, "password":"incorrect"})).await;
        let missing = post(
            api,
            LOGIN,
            &json!({"login":Uuid::new_v4(), "password":PASSWORD}),
        )
        .await;
        assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(missing.status(), wrong.status());
        assert_eq!(body(wrong).await, body(missing).await);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn external_avatar_url_is_rejected_on_registration() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let login = Uuid::new_v4().to_string();
        let registration = json!({
            "name": "Test",
            "login": login,
            "password": PASSWORD,
            "avatar_url": "https://example.org/avatar.png",
        });
        let rejected = post(&api, REGISTER, &registration).await;
        assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let clean = json!({"name":"Test","login":login,"password":PASSWORD});
        let created = post(&api, REGISTER, &clean).await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let account = body(created).await;
        assert_eq!(account["avatar_url"], Value::Null);
        let cookie = sign_in(&api, &login, &account).await;
        assert_eq!(current_account(&api, &cookie).await, account);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn concurrent_registrations_cannot_share_an_email() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let email = format!("ä{}@example.org", Uuid::new_v4());
        let first =
            json!({"name":"First","login":Uuid::new_v4(),"email":email,"password":PASSWORD});
        let second = json!({"name":"Second","login":Uuid::new_v4(),"email":email.to_uppercase(),"password":PASSWORD});
        let (left, right) =
            tokio::join!(post(&api, REGISTER, &first), post(&api, REGISTER, &second));
        let mut statuses = [left.status(), right.status()];
        statuses.sort_unstable();
        assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn registration_login_and_session() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let pool = PgPool::connect(&url).await.expect("test DB");
        let login = Uuid::new_v4().to_string();
        let account = register(&api, &login).await;
        reject_passwords(&api, &login).await;
        assert!(
            !seen(&pool, &login).await,
            "registration and failed logins are not activity"
        );
        let cookie = sign_in(&api, &login, &account).await;
        assert!(
            seen(&pool, &login).await,
            "successful login records activity"
        );
        assert_eq!(current_account(&api, &cookie).await, account);
        assert_unauthorized_session(&api, "").await;
        revoke_by_expiry_and_deactivation(&api, &pool, &cookie, &account).await;
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn blank_email_is_absent_for_each_registered_user() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let pool = PgPool::connect(&url).await.expect("database");
        for email in ["", "  "] {
            let login = Uuid::new_v4().to_string();
            let profile = json!({"name":"Tester","login":login,"password":PASSWORD,"email":email});
            assert_eq!(
                post(&api, REGISTER, &profile).await.status(),
                StatusCode::CREATED
            );
            let absent: bool = sqlx::query_scalar("SELECT email IS NULL FROM users WHERE login=$1")
                .bind(login)
                .fetch_one(&pool)
                .await
                .expect("account");
            assert!(absent);
        }
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn session_refreshes_stale_activity() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let pool = PgPool::connect(&url).await.expect("database");
        let login = Uuid::new_v4().to_string();
        let account = register(&api, &login).await;
        let cookie = sign_in(&api, &login, &account).await;
        let _ = sqlx::query("UPDATE users SET last_seen_at=now()-interval '1 hour' WHERE login=$1")
            .bind(&login)
            .execute(&pool)
            .await
            .expect("age activity");
        assert_eq!(current_account(&api, &cookie).await, account);
        let recent: bool = sqlx::query_scalar(
            "SELECT last_seen_at > now()-interval '1 minute' FROM users WHERE login=$1",
        )
        .bind(login)
        .fetch_one(&pool)
        .await
        .expect("activity");
        assert!(recent);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn token_mutations_reject_a_changed_browser_account() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let login = Uuid::new_v4().to_string();
        let account = register(&api, &login).await;
        let cookie = sign_in(&api, &login, &account).await;
        for builder in [
            Request::post("/api/auth/tokens"),
            Request::delete(format!("/api/auth/tokens/{}", Uuid::new_v4())),
        ] {
            let request = builder
                .header(header::COOKIE, &cookie)
                .header("x-unidone-account", Uuid::new_v4().to_string())
                .body(Body::empty())
                .expect("request");
            let response = api.clone().oneshot(request).await.expect("router");
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            assert_eq!(body(response).await["code"], "session_required");
        }
    }

    async fn account_request(
        api: &Router,
        builder: Builder,
        cookie: &str,
        payload: &Value,
    ) -> Response {
        let request = builder
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .expect("valid account request");
        api.clone().oneshot(request).await.expect("router")
    }

    struct Devices {
        api: Router,
        login: String,
        account: Value,
        current: String,
        other: String,
    }

    async fn devices() -> Devices {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let login = Uuid::new_v4().to_string();
        let account = register(&api, &login).await;
        let current = sign_in(&api, &login, &account).await;
        let other = sign_in(&api, &login, &account).await;
        Devices {
            api,
            login,
            account,
            current,
            other,
        }
    }

    async fn change_password(devices: &Devices, current: &str) -> StatusCode {
        let payload = json!({"current_password":current,"new_password":"another password"});
        account_request(
            &devices.api,
            Request::put("/api/auth/password"),
            &devices.current,
            &payload,
        )
        .await
        .status()
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn password_change_preserves_only_the_current_session() {
        let user = devices().await;
        assert_eq!(
            change_password(&user, "wrong").await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(current_account(&user.api, &user.other).await, user.account);
        assert_eq!(
            change_password(&user, PASSWORD).await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            current_account(&user.api, &user.current).await,
            user.account
        );
        assert_unauthorized_session(&user.api, &user.other).await;
        assert_new_login(&user).await;
    }

    async fn assert_new_login(user: &Devices) {
        for (password, status) in [
            (PASSWORD, StatusCode::UNAUTHORIZED),
            ("another password", StatusCode::OK),
        ] {
            let response = post(
                &user.api,
                LOGIN,
                &json!({"login":user.login,"password":password}),
            )
            .await;
            assert_eq!(response.status(), status);
        }
    }

    async fn listed_keys(user: &Devices, cookie: &str) -> Value {
        body(
            account_request(
                &user.api,
                Request::get("/api/auth/tokens"),
                cookie,
                &Value::Null,
            )
            .await,
        )
        .await
    }

    async fn issue_key(user: &Devices) -> Value {
        let response = account_request(
            &user.api,
            Request::post("/api/auth/tokens"),
            &user.current,
            &json!({"name": "  Сборка сайта  "}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        body(response).await
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn personal_keys_list_across_sessions_without_secrets() {
        let user = devices().await;
        let issued = issue_key(&user).await;
        let listed = listed_keys(&user, &user.other).await;
        let key = listed.get(0).expect("issued key");
        assert_eq!(key["id"], issued["id"]);
        assert!(key["created_at"].is_string());
        assert_eq!(key["name"], "Сборка сайта");
        assert_eq!(issued["name"], key["name"]);
        assert_eq!(key.as_object().expect("key metadata").len(), 3);
        let revoke = format!("/api/auth/tokens/{}", key["id"].as_str().expect("key id"));
        let revoked = account_request(
            &user.api,
            Request::delete(revoke),
            &user.other,
            &Value::Null,
        )
        .await;
        assert_eq!(revoked.status(), StatusCode::NO_CONTENT);
        assert_eq!(listed_keys(&user, &user.current).await, json!([]));
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn invalid_personal_key_names_cannot_issue_credentials() {
        let user = devices().await;
        for payload in [
            json!({}),
            json!({"name":"  "}),
            json!({"name":"a".repeat(81)}),
            json!({"name":"a\nb"}),
        ] {
            let response = account_request(
                &user.api,
                Request::post("/api/auth/tokens"),
                &user.current,
                &payload,
            )
            .await;
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
        assert_eq!(listed_keys(&user, &user.current).await, json!([]));
    }

    async fn session_count(pool: &PgPool, login: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM sessions WHERE user_id=(SELECT id FROM users WHERE login=$1)",
        )
        .bind(login)
        .fetch_one(pool)
        .await
        .expect("count remaining sessions")
    }

    fn assert_cleared_cookie(response: &Response) {
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .expect("ASCII cookie");
        assert!(cookie.starts_with("__Host-unidone_session=; "));
        assert_session_cookie_flags(cookie, 0);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn sign_out_revokes_only_the_current_session() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated database");
        let pool = PgPool::connect(&url).await.expect("test DB");
        let user = devices().await;
        let ended = account_request(
            &user.api,
            Request::delete("/api/auth/session"),
            &user.current,
            &Value::Null,
        )
        .await;
        assert_eq!(ended.status(), StatusCode::NO_CONTENT);
        assert_cleared_cookie(&ended);
        assert_eq!(session_count(&pool, &user.login).await, 1);
        assert_unauthorized_session(&user.api, &user.current).await;
        assert_eq!(
            session(&user.api, &user.other).await.status(),
            StatusCode::OK
        );
    }

    async fn session_expires_at(pool: &PgPool, login: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT extract(epoch FROM expires_at)::bigint FROM sessions
             WHERE user_id=(SELECT id FROM users WHERE login=$1)",
        )
        .bind(login)
        .fetch_one(pool)
        .await
        .expect("session expiry")
    }

    async fn age_session_below_half_ttl(pool: &PgPool, login: &str, ttl_days: u64) {
        let half_minus_hour = ttl_days.saturating_mul(43_200).saturating_sub(3_600);
        let _ = sqlx::query(
            "UPDATE sessions SET expires_at=now()+make_interval(secs=>$2)
             WHERE user_id=(SELECT id FROM users WHERE login=$1)",
        )
        .bind(login)
        .bind(f64::from(
            u32::try_from(half_minus_hour).expect("seconds fit u32"),
        ))
        .execute(pool)
        .await
        .expect("age session below half TTL");
    }

    async fn assert_fresh_session_skips_refresh(
        api: &Router,
        pool: &PgPool,
        login: &str,
        cookie: &str,
    ) {
        let initial_expiry = session_expires_at(pool, login).await;
        let fresh = session(api, cookie).await;
        assert_eq!(fresh.status(), StatusCode::OK);
        assert!(fresh.headers().get(header::SET_COOKIE).is_none());
        assert_eq!(session_expires_at(pool, login).await, initial_expiry);
    }

    async fn assert_aged_session_refreshes(api: &Router, pool: &PgPool, login: &str, cookie: &str) {
        let ttl_days = expected_session_ttl_days();
        age_session_below_half_ttl(pool, login, ttl_days).await;
        let aged_expiry = session_expires_at(pool, login).await;
        let refreshed = session(api, cookie).await;
        assert_eq!(refreshed.status(), StatusCode::OK);
        let refreshed_cookie = refreshed.headers()[header::SET_COOKIE]
            .to_str()
            .expect("ASCII cookie");
        assert_session_cookie_flags(refreshed_cookie, ttl_days.saturating_mul(86_400));
        assert!(session_expires_at(pool, login).await > aged_expiry.saturating_add(3_600));
        let after = session(api, cookie).await;
        assert!(after.headers().get(header::SET_COOKIE).is_none());
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn sliding_session_refresh_extends_expiry_past_half_ttl() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let pool = PgPool::connect(&url).await.expect("test DB");
        let login = Uuid::new_v4().to_string();
        let account = register(&api, &login).await;
        let cookie = sign_in(&api, &login, &account).await;
        assert_fresh_session_skips_refresh(&api, &pool, &login, &cookie).await;
        assert_aged_session_refreshes(&api, &pool, &login, &cookie).await;
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn registration_and_profile_update_persist_locale() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let login = Uuid::new_v4().to_string();
        let draft = json!({"name":"Alex","login":login,"password":PASSWORD,"locale":"en"});
        let created = post(&api, REGISTER, &draft).await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let account = body(created).await;
        assert_eq!(account["locale"], "en");
        let cookie = sign_in(&api, &login, &account).await;
        assert_locale_patch(&api, &cookie, "ru", StatusCode::OK).await;
        assert_locale_patch(&api, &cookie, "xx", StatusCode::UNPROCESSABLE_ENTITY).await;
    }

    async fn assert_locale_patch(api: &Router, cookie: &str, locale: &str, expected: StatusCode) {
        let req = Request::patch("/api/auth/profile");
        let resp = account_request(api, req, cookie, &json!({"locale": locale})).await;
        assert_eq!(resp.status(), expected);
        if expected == StatusCode::OK {
            assert_eq!(body(resp).await["locale"], locale);
        }
    }

    async fn revoke_by_expiry_and_deactivation(
        api: &Router,
        pool: &PgPool,
        cookie: &str,
        account: &Value,
    ) {
        let login = account["login"].as_str().expect("registered login");
        let _ = sqlx::query("UPDATE sessions SET expires_at=now() WHERE user_id=(SELECT id FROM users WHERE login=$1)")
            .bind(login).execute(pool).await.expect("expire this account's session");
        assert_unauthorized_session(api, cookie).await;
        let fresh = sign_in(api, login, account).await;
        assert_ne!(fresh, cookie);
        let _ = sqlx::query("UPDATE users SET is_active=false WHERE login=$1")
            .bind(login)
            .execute(pool)
            .await
            .expect("deactivate test account");
        assert_unauthorized_session(api, &fresh).await;
        let credentials = json!({"login": login, "password": PASSWORD});
        assert_eq!(
            post(api, LOGIN, &credentials).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    async fn sign_in_with_agent(api: &Router, login: &str, user_agent: &str) -> String {
        let credentials = json!({"login": login, "password": PASSWORD});
        let request = Request::post(LOGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::USER_AGENT, user_agent)
            .body(Body::from(credentials.to_string()))
            .expect("login request");
        let response = api.clone().oneshot(request).await.expect("router");
        assert_eq!(response.status(), StatusCode::OK);
        response.headers()[header::SET_COOKIE]
            .to_str()
            .expect("ASCII cookie")
            .split(';')
            .next()
            .expect("session cookie")
            .to_owned()
    }

    async fn patch_email(api: &Router, cookie: &str, email: Value) -> Response {
        account_request(
            api,
            Request::patch("/api/auth/profile"),
            cookie,
            &json!({"email": email}),
        )
        .await
    }

    async fn assert_email_problem(
        api: &Router,
        cookie: &str,
        email: Value,
        expected: (StatusCode, &str),
    ) {
        let resp = patch_email(api, cookie, email).await;
        assert_eq!(resp.status(), expected.0);
        assert_eq!(body(resp).await["code"], json!(expected.1));
    }

    async fn assert_email_saved(api: &Router, cookie: &str, email: Value) {
        let resp = patch_email(api, cookie, email.clone()).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(body(resp).await["email"], email);
    }

    async fn register_and_sign_in(api: &Router) -> String {
        let login = Uuid::new_v4().to_string();
        let account = register(api, &login).await;
        sign_in(api, &login, &account).await
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn profile_email_updates_clears_and_rejects_duplicates() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let (first, second) = (
            register_and_sign_in(&api).await,
            register_and_sign_in(&api).await,
        );
        let email = format!("user-{}@example.org", Uuid::new_v4());
        let bad = (StatusCode::UNPROCESSABLE_ENTITY, "invalid_email");
        assert_email_problem(&api, &first, json!("invalid-address"), bad).await;
        assert_email_saved(&api, &first, json!(email)).await;
        assert_eq!(current_account(&api, &first).await["email"], json!(email));
        let conflict = (StatusCode::CONFLICT, "email_taken");
        assert_email_problem(&api, &second, json!(email.to_uppercase()), conflict).await;
        assert_email_saved(&api, &first, Value::Null).await;
        assert_email_saved(&api, &second, json!(email)).await;
    }

    async fn find_session_id_by_agent(api: &Router, cookie: &str, expected_agent: &str) -> String {
        let resp = account_request(
            api,
            Request::get("/api/auth/sessions"),
            cookie,
            &Value::Null,
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK);
        let listed = body(resp).await;
        let rows = listed.as_array().expect("sessions array");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["is_current"], json!(true));
        rows.iter()
            .find(|row| row["user_agent"] == json!(expected_agent))
            .expect("target session")["id"]
            .as_str()
            .expect("uuid string")
            .to_owned()
    }

    async fn delete_sessions_path(api: &Router, cookie: &str, path: &str) {
        let resp = account_request(api, Request::delete(path), cookie, &Value::Null).await;
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn active_sessions_list_and_revoke_other_devices() {
        let url = env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated database");
        let api = unidone::auth_api(&url).await.expect("auth API");
        let login = Uuid::new_v4().to_string();
        let _ = register(&api, &login).await;
        let desktop = sign_in_with_agent(&api, &login, "Mozilla/5.0 Chrome/130").await;
        let phone = sign_in_with_agent(&api, &login, "Mozilla/5.0 Safari/605").await;
        let tablet = sign_in_with_agent(&api, &login, "Mozilla/5.0 Firefox/131").await;
        let phone_id = find_session_id_by_agent(&api, &desktop, "Mozilla/5.0 Safari/605").await;
        delete_sessions_path(&api, &desktop, &format!("/api/auth/sessions/{phone_id}")).await;
        assert_unauthorized_session(&api, &phone).await;
        assert_eq!(session(&api, &tablet).await.status(), StatusCode::OK);
        delete_sessions_path(&api, &desktop, "/api/auth/sessions").await;
        assert_unauthorized_session(&api, &tablet).await;
        assert_eq!(session(&api, &desktop).await.status(), StatusCode::OK);
    }
}
