use crate::application::auth::AuthError;
use axum::{
    Json,
    extract::rejection::{FormRejection, JsonRejection, QueryRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

pub(super) enum Error {
    Protocol(&'static str),
    Request(StatusCode, &'static str),
    Internal(AuthError),
    Busy,
}
impl From<AuthError> for Error {
    fn from(error: AuthError) -> Self {
        Self::Internal(error)
    }
}
impl From<FormRejection> for Error {
    fn from(error: FormRejection) -> Self {
        Self::Request(
            error.status(),
            "Send the required fields as application/x-www-form-urlencoded.",
        )
    }
}
impl From<QueryRejection> for Error {
    fn from(error: QueryRejection) -> Self {
        Self::Request(
            error.status(),
            "Supply client_id and redirect_uri in the authorization query and check its parameters.",
        )
    }
}
impl From<JsonRejection> for Error {
    fn from(error: JsonRejection) -> Self {
        Self::Request(
            error.status(),
            "Send a JSON client registration document with a redirect_uris array.",
        )
    }
}

pub(super) fn description(code: &str) -> &'static str {
    match code {
        "invalid_request" => "Use S256 with an unpadded base64url SHA-256 code_challenge.",
        "invalid_client" => "Check the client identifier and registered authentication method.",
        "invalid_grant" => {
            "The code or refresh token could not be redeemed. Start a new authorization if it expired or was already used."
        }
        "invalid_scope" => "Request mcp. Optional scopes are mcp.manage and offline_access.",
        "invalid_target" => "Use the MCP resource URL published by this server.",
        "unsupported_response_type" => "Use response_type=code.",
        "unsupported_grant_type" => "Use authorization_code or refresh_token.",
        "invalid_redirect_uri" => "Supply 1 to 16 supported callback URLs.",
        "invalid_client_metadata" => {
            "Check the client name, callback URLs, grant types and token authentication method."
        }
        "access_denied" => "The user declined this authorization.",
        "temporarily_unavailable" => "The authorization service is busy. Try again later.",
        "server_error" => "The authorization service could not complete the request.",
        _ => "Check the required OAuth parameters and request encoding.",
    }
}

fn reply(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"error":code,"error_description":message})),
    )
        .into_response()
}
fn protocol(status: StatusCode, code: &str) -> Response {
    reply(status, code, description(code))
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        match self {
            Self::Request(status, message) => reply(status, "invalid_request", message),
            Self::Internal(AuthError::Busy) | Self::Busy => {
                protocol(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable")
            }
            Self::Internal(error) => {
                if let AuthError::Internal { operation, source } = error {
                    tracing::error!(operation, error = %source, "OAuth operation failed");
                }
                protocol(StatusCode::INTERNAL_SERVER_ERROR, "server_error")
            }
            Self::Protocol("invalid_client") => (
                [(header::WWW_AUTHENTICATE, "Basic realm=\"oauth\"")],
                protocol(StatusCode::UNAUTHORIZED, "invalid_client"),
            )
                .into_response(),
            Self::Protocol(code) => protocol(StatusCode::BAD_REQUEST, code),
        }
    }
}
