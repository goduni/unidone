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
        assert_eq!(
            session(api, cookie).await.status(),
            StatusCode::UNAUTHORIZED
        );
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
        assert!(account["is_admin"].is_boolean());
        assert_eq!(account.as_object().expect("account fields").len(), 6);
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
        for flag in ["HttpOnly", "Secure", "Path=/", "SameSite=Lax"] {
            assert!(
                cookie.split("; ").any(|part| part == flag),
                "missing {flag}"
            );
        }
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

    #[tokio::test]
    #[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
    async fn sign_out_revokes_only_the_current_session() {
        let user = devices().await;
        let ended = account_request(
            &user.api,
            Request::delete("/api/auth/session"),
            &user.current,
            &Value::Null,
        )
        .await;
        assert_eq!(ended.status(), StatusCode::NO_CONTENT);
        assert_unauthorized_session(&user.api, &user.current).await;
        assert_eq!(
            session(&user.api, &user.other).await.status(),
            StatusCode::OK
        );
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
}
