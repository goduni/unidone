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
pub(crate) const DEFAULT_WEBHOOK_TIMEOUT_SECS: u64 = 10;
pub(crate) const MIN_WEBHOOK_TIMEOUT_SECS: u64 = 1;
pub(crate) const MAX_WEBHOOK_TIMEOUT_SECS: u64 = 15;
pub(crate) const MAX_WEBHOOKS_PER_SCOPE: i64 = 10;

const fn default_webhook_timeout_secs() -> u64 {
    DEFAULT_WEBHOOK_TIMEOUT_SECS
}

/// Supported external notification channel providers.
///
/// New providers (e.g. Email digest) can be added as variants here and
/// registered in `ChannelRegistry` without changing event emission, outbox
/// storage, or retry logic.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ChannelKind {
    Telegram,
    Webhook,
    Email,
}

impl ChannelKind {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Telegram => "telegram",
            Self::Webhook => "webhook",
            Self::Email => "email",
        }
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "telegram" => Some(Self::Telegram),
            "webhook" => Some(Self::Webhook),
            "email" => Some(Self::Email),
            _ => None,
        }
    }

    pub(crate) const fn setup_mode(self) -> ProviderSetupMode {
        match self {
            Self::Telegram => ProviderSetupMode::Link,
            Self::Webhook | Self::Email => ProviderSetupMode::Direct,
        }
    }
}

/// How a provider creates new notification channels.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProviderSetupMode {
    Link,
    Direct,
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
    Webhook {
        url: String,
        secret: String,
        #[serde(default = "default_webhook_timeout_secs")]
        timeout_secs: u64,
    },
    Email {
        email: String,
    },
}

impl ChannelConfig {
    pub(crate) fn into_metadata(self) -> ChannelMetadata {
        match self {
            Self::Telegram {
                chat_type,
                chat_title,
                chat_username,
                message_thread_id,
                ..
            } => ChannelMetadata::Telegram {
                chat_type,
                chat_title,
                chat_username,
                message_thread_id,
            },
            Self::Webhook {
                url,
                secret,
                timeout_secs,
            } => webhook_metadata(url, &secret, timeout_secs),
            Self::Email { email } => ChannelMetadata::Email { email },
        }
    }
}

fn webhook_metadata(url: String, secret: &str, timeout_secs: u64) -> ChannelMetadata {
    ChannelMetadata::Webhook {
        url,
        secret_hint: mask_signing_secret(secret),
        timeout_secs,
    }
}

/// Public, secret-free provider metadata exposed on `ChannelView`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "provider", rename_all = "snake_case")]
pub(crate) enum ChannelMetadata {
    Telegram {
        chat_type: String,
        chat_title: Option<String>,
        chat_username: Option<String>,
        message_thread_id: Option<i64>,
    },
    Webhook {
        url: String,
        secret_hint: String,
        timeout_secs: u64,
    },
    Email {
        email: String,
    },
}

/// Provider-specific status metadata exposed on `GET /api/channels/providers`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "provider", rename_all = "snake_case")]
pub(crate) enum ProviderDetails {
    Telegram {
        bot_username: Option<String>,
        bot_name: Option<String>,
    },
    Webhook {
        allow_http: bool,
    },
    Email {
        from_address: Option<String>,
    },
}

/// Outgoing notification message delivered to any `ChannelSender`.
#[derive(Clone, Debug)]
pub(crate) struct ChannelMessage {
    pub delivery_id: Uuid,
    pub event_kind: String,
    pub summary: String,
    pub details: Value,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub public_base_url: Option<String>,
    pub locale: Locale,
}

/// Resource kind for a deep link built from a `ChannelMessage`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MessageLinkKind {
    Comment,
    Task,
    Project,
    Space,
}

pub(crate) type MessageLink = (String, MessageLinkKind);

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
    pub setup_mode: ProviderSetupMode,
    pub details: ProviderDetails,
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
    pub metadata: ChannelMetadata,
    pub last_error: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_delivered_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ChannelWithSecret {
    #[serde(flatten)]
    pub channel: ChannelView,
    pub signing_secret: Option<String>,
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

pub(crate) enum DirectChannelTarget {
    Webhook {
        url: String,
        timeout_secs: Option<u64>,
    },
    Email {
        email: String,
    },
}

pub(crate) struct CreateChannel {
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub label: String,
    pub events: Vec<String>,
    pub target: DirectChannelTarget,
}

pub(crate) struct UpdateChannel {
    pub label: Option<String>,
    pub enabled: Option<bool>,
    pub events: Option<Vec<String>>,
    pub url: Option<String>,
    pub timeout_secs: Option<u64>,
    pub rotate_secret: Option<bool>,
    pub email: Option<String>,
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
    #[error("A notification channel for this destination already exists in this scope.")]
    Conflict,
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

pub(crate) const fn validate_webhook_timeout(secs: u64) -> Result<u64, ChannelError> {
    if secs < MIN_WEBHOOK_TIMEOUT_SECS || secs > MAX_WEBHOOK_TIMEOUT_SECS {
        return Err(ChannelError::InvalidInput(
            "timeout_secs",
            "Webhook timeout must be between 1 and 15 seconds.",
        ));
    }
    Ok(secs)
}

pub(crate) fn mask_signing_secret(secret: &str) -> String {
    let suffix: String = secret
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if suffix.is_empty() {
        String::from("whsec_••••")
    } else {
        format!("whsec_…{suffix}")
    }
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

/// Builds a deep link URL and target kind for a notification message when `public_base_url` is set.
pub(crate) fn build_message_link(message: &ChannelMessage) -> Option<MessageLink> {
    let base = message.public_base_url.as_deref()?.trim_end_matches('/');
    let space_id = message.space_id?;
    if let Some(project_id) = message.project_id {
        let project_url = format!("{base}/spaces/{space_id}/projects/{project_id}");
        if let Some(task_id) = non_empty_detail(&message.details, "task_id") {
            return Some(build_task_link(
                &project_url,
                task_id,
                non_empty_detail(&message.details, "comment_id"),
            ));
        }
        return Some((project_url, MessageLinkKind::Project));
    }
    Some((format!("{base}/spaces/{space_id}"), MessageLinkKind::Space))
}

fn build_task_link(project_url: &str, task_id: &str, comment_id: Option<&str>) -> MessageLink {
    let task_url = format!("{project_url}/tasks/{task_id}");
    comment_id.map_or_else(
        || (task_url.clone(), MessageLinkKind::Task),
        |comment| {
            (
                format!("{task_url}?comment={comment}"),
                MessageLinkKind::Comment,
            )
        },
    )
}

fn non_empty_detail<'json>(details: &'json Value, key: &str) -> Option<&'json str> {
    details
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{ChannelError, validate_webhook_timeout};

    #[test]
    fn webhook_timeout_enforces_one_to_fifteen_seconds() {
        assert_eq!(validate_webhook_timeout(1).expect("min timeout"), 1);
        assert_eq!(validate_webhook_timeout(15).expect("max timeout"), 15);
        for invalid in [0, 16, 30] {
            match validate_webhook_timeout(invalid) {
                Err(ChannelError::InvalidInput("timeout_secs", msg)) => {
                    assert_eq!(msg, "Webhook timeout must be between 1 and 15 seconds.");
                }
                other => panic!("expected timeout validation error for {invalid}, got {other:?}"),
            }
        }
    }
}
