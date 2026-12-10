use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Urgency level assigned to a task.
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    /// No explicit priority set.
    #[default]
    None,
    /// Low priority.
    Low,
    /// Medium priority.
    Medium,
    /// High priority.
    High,
    /// Urgent priority requiring immediate attention.
    Urgent,
}

impl TaskPriority {
    /// Canonical lowercase storage representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }

    /// Parses a stored priority name.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "urgent" => Some(Self::Urgent),
            _ => None,
        }
    }
}

impl TryFrom<String> for TaskPriority {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw).ok_or("unknown task priority")
    }
}

/// Palette color for a project label.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelColor {
    /// Neutral gray badge.
    #[default]
    Gray,
    /// Blue badge.
    Blue,
    /// Green badge.
    Green,
    /// Yellow badge.
    Yellow,
    /// Orange badge.
    Orange,
    /// Red badge.
    Red,
    /// Purple badge.
    Purple,
    /// Pink badge.
    Pink,
}

impl LabelColor {
    /// Canonical lowercase storage representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gray => "gray",
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Yellow => "yellow",
            Self::Orange => "orange",
            Self::Red => "red",
            Self::Purple => "purple",
            Self::Pink => "pink",
        }
    }

    /// Parses a stored color token.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gray" => Some(Self::Gray),
            "blue" => Some(Self::Blue),
            "green" => Some(Self::Green),
            "yellow" => Some(Self::Yellow),
            "orange" => Some(Self::Orange),
            "red" => Some(Self::Red),
            "purple" => Some(Self::Purple),
            "pink" => Some(Self::Pink),
            _ => None,
        }
    }
}

impl TryFrom<String> for LabelColor {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw).ok_or("unknown label color")
    }
}

/// Reusable tag scoped to a single project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, JsonSchema, sqlx::FromRow)]
pub struct ProjectLabel {
    /// UUID v4 identifier.
    pub id: Uuid,
    /// Project owning this label.
    pub project_id: Uuid,
    /// Display name unique per project (case-insensitive).
    pub name: String,
    /// Palette color token.
    #[sqlx(try_from = "String")]
    pub color: LabelColor,
}

impl ProjectLabel {
    /// Validates and trims a label name (1..=40 printable characters).
    #[must_use]
    pub fn normalize_name(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        let len = trimmed.chars().count();
        ((1..=40).contains(&len) && !trimmed.chars().any(char::is_control))
            .then(|| trimmed.to_owned())
    }
}
