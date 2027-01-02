mod accounts;
mod admin;
mod calendar;
mod channels;
mod projects;
mod spaces;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rmcp::{
    ErrorData,
    handler::server::tool::IntoCallToolResult,
    model::{CallToolResponse, CallToolResult},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Display};

#[derive(Debug, Serialize)]
pub(crate) struct Problem {
    #[serde(skip)]
    status: StatusCode,
    code: &'static str,
    message: String,
    #[serde(flatten)]
    details: BTreeMap<&'static str, Value>,
}

impl Problem {
    pub(super) fn session_required() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "session_required",
            "Sign in to start or renew the browser session.",
        )
    }
    pub(super) fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            details: BTreeMap::new(),
        }
    }
    pub(super) fn invalid(code: &'static str, field: &'static str, message: &'static str) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, code, message).with("field", field)
    }
    pub(super) fn with(mut self, key: &'static str, detail: impl Into<Value>) -> Self {
        let _ = self.details.insert(key, detail.into());
        self
    }
    fn storage(operation: &str, source: &dyn Display) -> Self {
        tracing::error!(operation, error = %source, "storage operation failed");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "storage_error",
            "The server could not complete the operation. Check the current state before retrying.",
        )
    }
}

#[derive(Serialize)]
struct ApiError<'problem> {
    error: &'problem str,
    #[serde(flatten)]
    problem: &'problem Problem,
}
impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ApiError {
                error: &self.message,
                problem: &self,
            }),
        )
            .into_response()
    }
}
impl IntoCallToolResult for Problem {
    fn into_call_tool_result(self) -> Result<CallToolResponse, ErrorData> {
        Ok(CallToolResult::structured_error(json!(self)).into())
    }
}
