mod ical;
mod model;

use crate::application::tasks::DeadlineScope;
use async_trait::async_trait;
pub(crate) use ical::render_ics;
pub(crate) use model::{CalendarFeedReminder, CalendarFeedSnapshot, CalendarFeedTask};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{error::Error, sync::Arc};
use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) const FEED_TOKEN_PREFIX: &str = "ics_";
const FEED_TOKEN_BYTES: usize = 32;
const FEED_TOKEN_LEN: usize = FEED_TOKEN_PREFIX.len() + FEED_TOKEN_BYTES * 2;
pub(crate) const MAX_FEED_ITEMS: i64 = 500;

/// Metadata for an active per-user iCalendar subscription token (never includes the secret).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct CalendarFeedStatus {
    pub id: Uuid,
    pub scope: DeadlineScope,
    pub include_reminders: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// Response returned once when creating or rotating a calendar feed token.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct IssuedCalendarFeed {
    pub feed: CalendarFeedStatus,
    pub token: String,
    pub path: String,
    pub url: Option<String>,
}

/// Request options for issuing or rotating a calendar feed token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct IssueCalendarFeed {
    pub scope: DeadlineScope,
    pub include_reminders: bool,
}

impl Default for IssueCalendarFeed {
    fn default() -> Self {
        Self {
            scope: DeadlineScope::Mine,
            include_reminders: true,
        }
    }
}

/// Partial update for an existing active calendar feed's settings without rotating the URL.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct UpdateCalendarFeed {
    pub scope: Option<DeadlineScope>,
    pub include_reminders: Option<bool>,
}

impl UpdateCalendarFeed {
    pub(crate) const fn is_empty(self) -> bool {
        self.scope.is_none() && self.include_reminders.is_none()
    }
}

/// Failures raised while managing or rendering calendar feed subscriptions.
#[derive(Debug, Error)]
pub(crate) enum CalendarFeedError {
    #[error("Calendar feed not found.")]
    NotFound,
    #[error("Provide at least one calendar feed setting to update.")]
    EmptyUpdate,
    #[error("failed to {operation}: {source}")]
    Storage {
        operation: &'static str,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl CalendarFeedError {
    pub(crate) fn storage<E>(operation: &'static str) -> impl FnOnce(E) -> Self
    where
        E: Error + Send + Sync + 'static,
    {
        move |source| Self::Storage {
            operation,
            source: Box::new(source),
        }
    }
}

/// Persistence port for revocable iCalendar feed tokens and feed snapshot queries.
#[async_trait]
pub(crate) trait CalendarFeedStore: Send + Sync {
    async fn active_status(
        &self,
        user_id: Uuid,
    ) -> Result<Option<CalendarFeedStatus>, CalendarFeedError>;

    async fn issue_token(
        &self,
        user_id: Uuid,
        token_hash: [u8; 32],
        options: IssueCalendarFeed,
    ) -> Result<CalendarFeedStatus, CalendarFeedError>;

    async fn update_settings(
        &self,
        user_id: Uuid,
        patch: UpdateCalendarFeed,
    ) -> Result<Option<CalendarFeedStatus>, CalendarFeedError>;

    async fn revoke_active(&self, user_id: Uuid) -> Result<(), CalendarFeedError>;

    async fn load_snapshot_by_hash(
        &self,
        token_hash: [u8; 32],
    ) -> Result<Option<CalendarFeedSnapshot>, CalendarFeedError>;
}

/// Application service coordinating revocable `.ics` feed subscriptions and rendering.
#[derive(Clone)]
pub(crate) struct CalendarFeedService {
    store: Arc<dyn CalendarFeedStore>,
    public_base_url: Option<String>,
}

impl CalendarFeedService {
    pub(crate) fn new(store: Arc<dyn CalendarFeedStore>, public_base_url: Option<String>) -> Self {
        Self {
            store,
            public_base_url,
        }
    }

    pub(crate) async fn status(
        &self,
        user_id: Uuid,
    ) -> Result<Option<CalendarFeedStatus>, CalendarFeedError> {
        self.store.active_status(user_id).await
    }

    pub(crate) async fn issue_or_rotate(
        &self,
        user_id: Uuid,
        options: IssueCalendarFeed,
    ) -> Result<IssuedCalendarFeed, CalendarFeedError> {
        let secret = generate_feed_token()?;
        let hash = hash_feed_token(&secret);
        let feed = self.store.issue_token(user_id, hash, options).await?;
        let path = format!("/api/calendar/{secret}.ics");
        let url = self
            .public_base_url
            .as_deref()
            .map(|base| format!("{}{path}", base.trim_end_matches('/')));
        Ok(IssuedCalendarFeed {
            feed,
            token: secret,
            path,
            url,
        })
    }

    pub(crate) async fn update(
        &self,
        user_id: Uuid,
        patch: UpdateCalendarFeed,
    ) -> Result<CalendarFeedStatus, CalendarFeedError> {
        if patch.is_empty() {
            return Err(CalendarFeedError::EmptyUpdate);
        }
        self.store
            .update_settings(user_id, patch)
            .await?
            .ok_or(CalendarFeedError::NotFound)
    }

    pub(crate) async fn revoke(&self, user_id: Uuid) -> Result<(), CalendarFeedError> {
        self.store.revoke_active(user_id).await
    }

    pub(crate) async fn render_by_token(&self, token: &str) -> Result<String, CalendarFeedError> {
        if !is_plausible_feed_token(token) {
            return Err(CalendarFeedError::NotFound);
        }
        let hash = hash_feed_token(token);
        let snapshot = self
            .store
            .load_snapshot_by_hash(hash)
            .await?
            .ok_or(CalendarFeedError::NotFound)?;
        let generated_at = OffsetDateTime::now_utc();
        Ok(render_ics(
            &snapshot,
            self.public_base_url.as_deref(),
            generated_at,
        ))
    }
}

pub(crate) fn generate_feed_token() -> Result<String, CalendarFeedError> {
    let mut entropy = [0_u8; FEED_TOKEN_BYTES];
    getrandom::fill(&mut entropy).map_err(CalendarFeedError::storage("generate calendar token"))?;
    Ok(format!("{FEED_TOKEN_PREFIX}{}", hex::encode(entropy)))
}

pub(crate) fn hash_feed_token(token: &str) -> [u8; 32] {
    let digest = Sha256::digest(token.as_bytes());
    let mut bytes = [0_u8; 32];
    bytes.copy_from_slice(digest.as_slice());
    bytes
}

pub(crate) fn is_plausible_feed_token(token: &str) -> bool {
    let Some(hex_part) = token.strip_prefix(FEED_TOKEN_PREFIX) else {
        return false;
    };
    token.len() == FEED_TOKEN_LEN
        && hex_part
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::{FEED_TOKEN_LEN, generate_feed_token, hash_feed_token, is_plausible_feed_token};

    #[test]
    fn generated_tokens_are_unique_hex_and_valid_shape() {
        let first = generate_feed_token().expect("generate first token");
        let second = generate_feed_token().expect("generate second token");
        assert_eq!(first.len(), FEED_TOKEN_LEN, "token length");
        assert_ne!(first, second, "tokens must be distinct");
        assert!(is_plausible_feed_token(&first), "first token valid");
        assert!(is_plausible_feed_token(&second), "second token valid");
        assert_ne!(
            hash_feed_token(&first),
            hash_feed_token(&second),
            "hashes must be distinct"
        );
    }

    #[test]
    fn rejects_malformed_feed_tokens() {
        for candidate in [
            "",
            "ics_",
            "ud_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "ics_0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
            "ics_0123456789abcdef",
            "ics_zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
        ] {
            assert!(
                !is_plausible_feed_token(candidate),
                "expected invalid token: {candidate:?}"
            );
        }
    }
}
