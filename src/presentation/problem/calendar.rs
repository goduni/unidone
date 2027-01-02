use super::Problem;
use crate::application::calendar::CalendarFeedError;
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

impl IntoResponse for CalendarFeedError {
    fn into_response(self) -> Response {
        Problem::from(self).into_response()
    }
}

impl From<CalendarFeedError> for Problem {
    fn from(failure: CalendarFeedError) -> Self {
        let message = failure.to_string();
        match failure {
            CalendarFeedError::NotFound => {
                Self::new(StatusCode::NOT_FOUND, "calendar_feed_not_found", message)
            }
            CalendarFeedError::EmptyUpdate => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_calendar_feed",
                message,
            ),
            CalendarFeedError::Storage { operation, source } => {
                Self::storage(operation, source.as_ref())
            }
        }
    }
}
