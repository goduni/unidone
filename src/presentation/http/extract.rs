use crate::presentation::problem::Problem;
use axum::{
    Json,
    extract::{
        FromRequest, FromRequestParts, Path as AxumPath, Query as AxumQuery, Request,
        rejection::JsonRejection,
    },
    http::{StatusCode, request::Parts},
};
use serde::de::DeserializeOwned;
use serde_path_to_error::{Error as Located, Path as FieldPath};
use std::error::Error;

pub(in crate::presentation) const BODY_LIMIT: usize = 256 * 1024;

// Keep Axum's parsing, content-type and body limits. Expose field paths without echoing
// submitted values (a malformed authentication request can contain credentials).
pub(in crate::presentation) struct Input<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Input<T> {
    type Rejection = Problem;
    async fn from_request(req: Request, state: &S) -> Result<Self, Problem> {
        Json::<T>::from_request(req, state)
            .await
            .map(|Json(input)| Self(input))
            .map_err(json_problem)
    }
}

fn json_problem(rejection: JsonRejection) -> Problem {
    let status = rejection.status();
    match rejection {
        JsonRejection::JsonDataError(error) => data_problem(&error),
        JsonRejection::JsonSyntaxError(error) => {
            Problem::new(status, "invalid_json", error.body_text())
        }
        JsonRejection::MissingJsonContentType(_) => Problem::new(
            status,
            "json_content_type_required",
            "Send the JSON body with Content-Type: application/json.",
        ),
        JsonRejection::BytesRejection(_) => unreadable_body(status, BODY_LIMIT),
        _ => Problem::new(
            status,
            "invalid_request_body",
            "Check the JSON request body and its encoding.",
        ),
    }
}
pub(super) fn unreadable_body(status: StatusCode, limit: usize) -> Problem {
    if status != StatusCode::PAYLOAD_TOO_LARGE {
        return Problem::new(
            status,
            "request_body_unreadable",
            "The request body could not be read. Check the connection and request encoding.",
        );
    }
    Problem::new(
        status,
        "request_too_large",
        format!("The request exceeds the {limit}-byte body limit."),
    )
    .with("limit_bytes", limit)
}

fn data_problem(error: &(dyn Error + 'static)) -> Problem {
    let mut cause = Some(error);
    while let Some(current) = cause {
        if let Some(located) = current.downcast_ref::<Located<serde_json::Error>>() {
            return invalid_field(located);
        }
        cause = current.source();
    }
    Problem::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request_body",
        "Check the required JSON fields and their types.",
    )
}

fn invalid_field(located: &Located<serde_json::Error>) -> Problem {
    let detail = located.inner().to_string();
    let path = located.path();
    let missing = detail
        .strip_prefix("missing field `")
        .and_then(|text| text.split_once('`'));
    if let Some((field, _location)) = missing {
        return missing_field(path, field);
    }
    let problem = Problem::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request_body",
        "Check the field name, value type and allowed values in the request schema.",
    );
    if path.iter().next().is_some() {
        problem.with("field", path.to_string())
    } else {
        problem
    }
}

fn missing_field(path: &FieldPath, field: &str) -> Problem {
    let name = if path.iter().next().is_some() {
        format!("{path}.{field}")
    } else {
        field.to_owned()
    };
    Problem::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request_body",
        format!("Supply the required field {name}."),
    )
    .with("field", name)
}

pub(in crate::presentation) struct Path<T>(pub T);
impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Path<T> {
    type Rejection = Problem;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Problem> {
        AxumPath::<T>::from_request_parts(parts, state)
            .await
            .map(|AxumPath(path)| Self(path))
            .map_err(|error| {
                if error.status().is_server_error() {
                    Problem::new(
                        error.status(),
                        "routing_error",
                        "The server could not resolve this route.",
                    )
                } else {
                    Problem::new(
                        error.status(),
                        "invalid_path_parameter",
                        "Check the IDs in the URL. Each ID must be a UUID.",
                    )
                }
            })
    }
}

pub(super) struct Query<T>(pub T);
impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Query<T> {
    type Rejection = Problem;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Problem> {
        AxumQuery::<T>::from_request_parts(parts, state)
            .await
            .map(|AxumQuery(query)| Self(query))
            .map_err(|error| Problem::new(error.status(), "invalid_query", error.body_text()))
    }
}
