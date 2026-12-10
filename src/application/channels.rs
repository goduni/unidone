use crate::domain::locale::Locale;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeSet, error::Error};
use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) const EVENT_CATEGORIES: [&str; 5] =
    ["tasks", "comments", "deadlines", "team", "reminders"];

/// Supported external notification channel providers.
///
/// New providers (e.g. Discord webhook, Slack webhook, Email digest) can be
/// added as variants here and registered in `ChannelRegistry` without changing
/// event emission, outbox storage, or retry logic.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ChannelKind {
    Telegram,
}

impl ChannelKind {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Telegram => "telegram",
        }
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "telegram" => Some(Self::Telegram),
            _ => None,
        }
    }
}

/// Target chat/destination type requested when creating a linking flow.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LinkTargetKind {
    Private,
    Group,
    Channel,
}

impl LinkTargetKind {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Group => "group",
            Self::Channel => "channel",
        }
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "private" => Some(Self::Private),
            "group" => Some(Self::Group),
            "channel" => Some(Self::Channel),
            _ => None,
        }
    }
}

/// Provider-specific destination configuration stored as JSONB in `notification_channels.config`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "snake_case")]
pub(crate) enum ChannelConfig {
    Telegram {
        chat_id: i64,
        chat_type: String,
        chat_title: Option<String>,
        chat_username: Option<String>,
        message_thread_id: Option<i64>,
    },
}

/// Outgoing notification message delivered to any `ChannelSender`.
#[derive(Clone, Debug)]
pub(crate) struct ChannelMessage {
    pub summary: String,
    pub details: Value,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub public_base_url: Option<String>,
    pub locale: Locale,
}

/// Result of attempting a single external delivery.
#[derive(Debug)]
pub(crate) enum DeliveryOutcome {
    Sent,
    Retry(String),
    PermanentFailure(String),
}

/// Pluggable transport interface for an external notification channel provider.
#[async_trait]
pub(crate) trait ChannelSender: Send + Sync {
    fn kind(&self) -> ChannelKind;
    fn is_configured(&self) -> bool;
    async fn status(&self) -> ChannelProviderStatus;
    async fn send(&self, config: &ChannelConfig, message: &ChannelMessage) -> DeliveryOutcome;
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ChannelProviderStatus {
    pub kind: ChannelKind,
    pub configured: bool,
    pub bot_username: Option<String>,
    pub bot_name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ChannelView {
    pub id: Uuid,
    pub kind: ChannelKind,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub label: String,
    pub enabled: bool,
    pub events: Vec<String>,
    pub chat_type: Option<String>,
    pub chat_title: Option<String>,
    pub chat_username: Option<String>,
    pub message_thread_id: Option<i64>,
    pub last_error: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_delivered_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct IssuedLinkToken {
    pub id: Uuid,
    pub kind: ChannelKind,
    pub target_kind: LinkTargetKind,
    pub token: String,
    pub deep_link: Option<String>,
    pub command: String,
    pub bot_username: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct TestDeliveryResult {
    pub ok: bool,
    pub error: Option<String>,
}

pub(crate) struct UpdateChannel {
    pub label: Option<String>,
    pub enabled: Option<bool>,
    pub events: Option<Vec<String>>,
}

#[derive(Debug, Error)]
pub(crate) enum ChannelError {
    #[error("{1}")]
    InvalidInput(&'static str, &'static str),
    #[error("This notification provider is not configured on this server.")]
    ProviderNotConfigured,
    #[error("You do not have permission to manage notification channels for this scope.")]
    Forbidden,
    #[error("Notification channel was not found.")]
    NotFound,
    #[error("failed to {operation}")]
    Storage {
        operation: &'static str,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl ChannelError {
    pub(crate) const fn storage<E: Error + Send + Sync + 'static>(
        operation: &'static str,
    ) -> impl FnOnce(E) -> Self {
        move |source| Self::Storage {
            operation,
            source: Box::new(source),
        }
    }
}

pub(crate) fn validate_label(raw: &str) -> Result<String, ChannelError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 || trimmed.chars().any(char::is_control)
    {
        return Err(ChannelError::InvalidInput(
            "label",
            "Channel label must contain 1 to 120 printable characters.",
        ));
    }
    Ok(trimmed.to_owned())
}

pub(crate) type EventListResult = Result<Vec<String>, ChannelError>;

pub(crate) fn validate_events(raw: Vec<String>) -> EventListResult {
    let mut seen = BTreeSet::new();
    let mut normalized = Vec::with_capacity(raw.len());
    for category in raw {
        let trimmed = category.trim().to_ascii_lowercase();
        if !EVENT_CATEGORIES.contains(&trimmed.as_str()) {
            return Err(ChannelError::InvalidInput(
                "events",
                "Supported categories: tasks, comments, deadlines, team, reminders.",
            ));
        }
        if seen.insert(trimmed.clone()) {
            normalized.push(trimmed);
        }
    }
    Ok(normalized)
}

/// Maps any notification event kind to one of the 5 coarse channel event categories.
pub(crate) fn event_category(kind: &str) -> &'static str {
    match kind {
        "comment_created" | "comment_replied" | "comment_mentioned" | "comment_removed" => {
            "comments"
        }
        "deadline_changed" | "deadline_approaching" | "task_overdue" => "deadlines",
        "member_added" | "role_changed" | "access_revoked" | "space_deleted"
        | "project_deleted" | "project_archived" | "project_restored" => "team",
        "personal_reminder" => "reminders",
        _ => "tasks",
    }
}
