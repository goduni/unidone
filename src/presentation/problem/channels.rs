use super::Problem;
use crate::application::channels::ChannelError;
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

impl IntoResponse for ChannelError {
    fn into_response(self) -> Response {
        Problem::from(self).into_response()
    }
}

impl From<ChannelError> for Problem {
    fn from(failure: ChannelError) -> Self {
        let message = failure.to_string();
        match failure {
            ChannelError::InvalidInput(field, _) => {
                Self::invalid("invalid_channel", field, "Invalid channel input.")
                    .with("detail", message)
            }
            ChannelError::ProviderNotConfigured => provider_unavailable(message),
            ChannelError::Forbidden => {
                Self::new(StatusCode::FORBIDDEN, "channel_forbidden", message)
            }
            ChannelError::NotFound => {
                Self::new(StatusCode::NOT_FOUND, "channel_not_found", message)
            }
            ChannelError::Conflict => Self::new(StatusCode::CONFLICT, "channel_conflict", message),
            ChannelError::Storage { operation, source } => {
                Self::storage(operation, source.as_ref())
            }
        }
    }
}

fn provider_unavailable(message: String) -> Problem {
    Problem::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "channel_provider_unavailable",
        message,
    )
}
