use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
};
use serde_json::{Value, json};
use std::env;
use tower::ServiceExt as _;
use uuid::Uuid;

pub(super) struct Client {
    api: Router,
    cookie: String,
    login: String,
    id: Uuid,
    is_admin: bool,
}

pub(super) fn database_url() -> String {
    env::var("AUTH_TEST_DATABASE_URL").expect("dedicated migrated test database")
}

impl Client {
    pub(super) async fn anonymous() -> Self {
        Self {
            api: unidone::api(&database_url()).await.expect("HTTP API"),
            cookie: String::new(),
            login: Uuid::new_v4().to_string(),
            id: Uuid::nil(),
            is_admin: false,
        }
    }

    pub(super) async fn signed_in() -> Self {
        let mut client = Self::anonymous().await;
        let credentials = json!({"login":client.login,"password":"password"});
        let mut registration = credentials.clone();
        registration["name"] = json!("Space tester");
        let created = client
            .request("POST", "/api/auth/register", registration)
            .await;
        let account = json_response(created, 201).await;
        client.id = serde_json::from_value(account["id"].clone()).expect("registered user ID");
        client.is_admin = account["is_admin"].as_bool().unwrap_or(false);
        let response = client.request("POST", "/api/auth/login", credentials).await;
        assert_eq!(response.status(), StatusCode::OK);
        client.cookie = session_cookie(&response);
        client
    }

    pub(super) fn from_login_response(mut client: Self, response: &Response) -> Self {
        client.cookie = session_cookie(response);
        client
    }

    pub(super) async fn request(&self, method: &str, path: &str, payload: Value) -> Response {
        let body = if payload.is_null() {
            Body::empty()
        } else {
            Body::from(payload.to_string())
        };
        self.send(method, path, ("application/json", body)).await
    }

    pub(super) async fn send(&self, method: &str, path: &str, payload: (&str, Body)) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, payload.0)
            .body(payload.1)
            .expect("valid request");
        self.api
            .clone()
            .oneshot(request)
            .await
            .expect("infallible router")
    }

    pub(super) async fn create(&self) -> String {
        let response = self
            .request("POST", "/api/spaces", json!({"name":"Engineering"}))
            .await;
        let space = json_response(response, 201).await;
        assert_eq!(space["role"], "owner");
        assert_eq!(space["created_at"], space["updated_at"]);
        format!("/api/spaces/{}", space["id"].as_str().expect("space ID"))
    }

    pub(super) async fn add(&self, space: &str, user: &Self, role: &str) -> StatusCode {
        self.request(
            "POST",
            &format!("{space}/members"),
            json!({"login":user.login.to_ascii_uppercase(),"role":role}),
        )
        .await
        .status()
    }

    pub(super) const fn id(&self) -> Uuid {
        self.id
    }

    pub(super) const fn is_admin(&self) -> bool {
        self.is_admin
    }

    pub(super) fn login(&self) -> &str {
        &self.login
    }

    pub(super) fn member_path(&self, space: &str) -> String {
        format!("{space}/members/{}", self.id)
    }

    pub(super) async fn get(&self, path: &str) -> Response {
        self.request("GET", path, Value::Null).await
    }

    pub(super) async fn read(&self, path: &str) -> Value {
        json_response(self.get(path).await, 200).await
    }

    pub(super) async fn delete(&self, path: &str) -> StatusCode {
        self.request("DELETE", path, Value::Null).await.status()
    }

    pub(super) async fn role(&self, path: &str, role: &str) -> StatusCode {
        self.request("PATCH", path, json!({"role":role}))
            .await
            .status()
    }

    pub(super) fn authorized_get(&self, path: &str) -> Request<Body> {
        Request::builder()
            .method("GET")
            .uri(path)
            .header(header::COOKIE, &self.cookie)
            .body(Body::empty())
            .expect("valid GET request")
    }

    pub(super) fn authorized_delete(&self, path: &str) -> Request<Body> {
        Request::builder()
            .method("DELETE")
            .uri(path)
            .header(header::COOKIE, &self.cookie)
            .body(Body::empty())
            .expect("valid DELETE request")
    }

    pub(super) fn authorized_json(
        &self,
        method: &str,
        path: &str,
        payload: &Value,
    ) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .expect("valid JSON request")
    }

    pub(super) async fn rename(&self, path: &str, name: &str) -> StatusCode {
        self.request("PATCH", path, json!({"name":name}))
            .await
            .status()
    }
}

pub(super) async fn json_response(response: Response, expected: u16) -> Value {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024)
        .await
        .expect("small response");
    assert_eq!(
        status.as_u16(),
        expected,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).expect("JSON")
}

fn session_cookie(response: &Response) -> String {
    response.headers()[header::SET_COOKIE]
        .to_str()
        .expect("cookie")
        .split(';')
        .next()
        .expect("token")
        .to_owned()
}

pub(super) async fn rpc(client: &Client, token: &str, method: &str, arguments: Value) -> Response {
    let payload = json!({"jsonrpc":"2.0","id":1,"method":method,"params":arguments});
    let request = Request::post("/mcp")
        .header(header::HOST, "localhost")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::CONTENT_TYPE, "application/json")
        .header("mcp-protocol-version", "2025-11-25")
        .body(Body::from(payload.to_string()))
        .expect("MCP request");
    client.api.clone().oneshot(request).await.expect("router")
}

type FormField<'form> = (&'form str, &'form str);

pub(super) async fn form(
    client: &Client,
    path: &str,
    origin: &str,
    fields: &[FormField<'_>],
) -> Response {
    let encoded = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields.iter().copied())
        .finish();
    let request = Request::post(path)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ORIGIN, origin)
        .header(header::COOKIE, &client.cookie)
        .body(Body::from(encoded))
        .expect("form request");
    client.api.clone().oneshot(request).await.expect("router")
}
