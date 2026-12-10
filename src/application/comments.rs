mod permissions;
use super::{
    attachments::{Attachment, TaskAccess},
    field::Field,
    projects::ProjectFailure,
};
use async_trait::async_trait;
pub(crate) use permissions::{CollectionPermissions, CommentPermissions};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) type SharedComments = Arc<dyn Comments>;

#[async_trait]
pub(crate) trait Comments: Send + Sync {
    async fn get(&self, scope: TaskAccess, id: Uuid) -> Result<Comment, ProjectFailure>;
    async fn list(
        &self,
        scope: TaskAccess,
        page: PageRequest,
    ) -> Result<CommentPage, ProjectFailure>;
    async fn create(&self, scope: TaskAccess, draft: NewComment)
    -> Result<Comment, ProjectFailure>;
    async fn update(
        &self,
        scope: TaskAccess,
        id: Uuid,
        changes: CommentChanges,
    ) -> Result<Comment, ProjectFailure>;
    async fn delete(&self, scope: TaskAccess, id: Uuid) -> Result<(), ProjectFailure>;
    async fn toggle_reaction(
        &self,
        scope: TaskAccess,
        id: Uuid,
        emoji: ReactionEmoji,
    ) -> Result<Vec<CommentReaction>, ProjectFailure>;
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewComment {
    pub reply_to_id: Option<Uuid>,
    pub body: Option<String>,
    #[serde(default)]
    pub upload_ids: Vec<Uuid>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommentChanges {
    #[serde(default, deserialize_with = "super::field::specified")]
    #[schemars(with = "Option<String>")]
    pub body: Field<Option<String>>,
    #[serde(default)]
    pub add_upload_ids: Vec<Uuid>,
    #[serde(default)]
    pub remove_attachment_ids: Vec<Uuid>,
}

pub(crate) type TimelineKey = (OffsetDateTime, Uuid);

pub(crate) fn parse_timeline_cursor(cursor: &str) -> Option<TimelineKey> {
    let (stamp, key) = cursor.split_once('_')?;
    let nanos = stamp.parse().ok()?;
    let at = OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()?;
    Some((at, key.parse().ok()?))
}

pub(crate) fn format_timeline_cursor(at: OffsetDateTime, id: Uuid) -> String {
    format!("{}_{id}", at.unix_timestamp_nanos())
}
type CommentResult<T> = Result<T, ProjectFailure>;
pub(crate) fn body(input: Option<String>) -> CommentResult<Option<String>> {
    let Some(text) = input.filter(|body| !body.trim().is_empty()) else {
        return Ok(None);
    };
    if text.contains('\0') {
        return Err(ProjectFailure::BodyInvalid);
    }
    if text.chars().count() > 4000 {
        return Err(ProjectFailure::BodyTooLong);
    }
    Ok(Some(text))
}

pub(crate) const fn require_content(
    text: Option<&str>,
    file_count: usize,
) -> Result<(), ProjectFailure> {
    if text.is_none() && file_count == 0 {
        return Err(ProjectFailure::EmptyComment);
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ReactionEmoji(String);

impl ReactionEmoji {
    pub(crate) fn parse(input: &str) -> CommentResult<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty()
            || trimmed.chars().count() > 32
            || trimmed
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control())
        {
            return Err(ProjectFailure::InvalidReaction);
        }
        Ok(Self(trimmed.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct CommentReaction {
    pub emoji: String,
    pub count: u64,
    pub reacted: bool,
    pub user_ids: Vec<Uuid>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Comment {
    pub id: Uuid,
    pub reply_to_id: Option<Uuid>,
    pub mention_ids: Vec<Uuid>,
    pub author: Author,
    pub body: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>")]
    pub edited_at: Option<OffsetDateTime>,
    pub attachments: Vec<Attachment>,
    pub reactions: Vec<CommentReaction>,
    pub permissions: CommentPermissions,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Author {
    pub user_id: Uuid,
    pub login: String,
    pub name: String,
    pub is_bot: bool,
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct PageRequest {
    pub cursor: Option<String>,
    pub limit: Option<u8>,
}
impl PageRequest {
    pub(crate) fn limit(&self) -> Result<u8, ProjectFailure> {
        let limit = self.limit.unwrap_or(20);
        if !(1..=50).contains(&limit) {
            return Err(ProjectFailure::PageLimit);
        }
        Ok(limit)
    }

    pub(crate) fn start(&self) -> CommentResult<Option<TimelineKey>> {
        let Some(cursor) = &self.cursor else {
            return Ok(None);
        };
        parse_timeline_cursor(cursor)
            .map(Some)
            .ok_or(ProjectFailure::CommentCursor)
    }
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct CommentPage {
    pub comments: Vec<Comment>,
    pub next_cursor: Option<String>,
    pub permissions: CollectionPermissions,
}

#[cfg(test)]
mod tests {
    use super::ReactionEmoji;

    #[test]
    fn reaction_emoji_trims_and_rejects_invalid_input() {
        assert_eq!(ReactionEmoji::parse(" 👍 ").unwrap().as_str(), "👍");
        assert_eq!(ReactionEmoji::parse("🚀").unwrap().as_str(), "🚀");
        assert!(ReactionEmoji::parse("").is_err());
        assert!(ReactionEmoji::parse("   ").is_err());
        assert!(ReactionEmoji::parse("👍 👀").is_err());
        assert_eq!(ReactionEmoji::parse("👍\n").unwrap().as_str(), "👍");
        assert!(ReactionEmoji::parse("\u{0}👍").is_err());
        assert!(ReactionEmoji::parse(&"a".repeat(33)).is_err());
    }
}
