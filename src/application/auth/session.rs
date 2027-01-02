use super::AccountSummary;
use std::{env, io};
use time::OffsetDateTime;
use uuid::Uuid;

/// Configured lifetime for browser web sessions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SessionTtl {
    days: u16,
}

impl SessionTtl {
    pub(crate) const DEFAULT_DAYS: u16 = 30;
    pub(crate) const MIN_DAYS: u16 = 1;
    pub(crate) const MAX_DAYS: u16 = 365;
    const SECONDS_PER_DAY: u32 = 86_400;
    const HALF_DAY_SECONDS: u32 = 43_200;

    pub(crate) const fn default_ttl() -> Self {
        Self {
            days: Self::DEFAULT_DAYS,
        }
    }

    pub(crate) fn from_days(days: u16) -> Option<Self> {
        (Self::MIN_DAYS..=Self::MAX_DAYS)
            .contains(&days)
            .then_some(Self { days })
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        raw.trim().parse::<u16>().ok().and_then(Self::from_days)
    }

    pub(crate) fn from_env() -> io::Result<Self> {
        let setting = match env::var("SESSION_TTL_DAYS") {
            Ok(setting) => Some(setting),
            Err(env::VarError::NotPresent) => None,
            Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidInput, error)),
        };
        Self::from_setting(setting.as_deref())
    }

    pub(crate) fn from_setting(setting: Option<&str>) -> io::Result<Self> {
        let Some(raw) = setting else {
            return Ok(Self::default_ttl());
        };
        Self::parse(raw).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "SESSION_TTL_DAYS must be an integer between 1 and 365",
            )
        })
    }

    pub(crate) fn seconds_u32(self) -> u32 {
        u32::from(self.days).saturating_mul(Self::SECONDS_PER_DAY)
    }

    pub(crate) fn half_seconds_u32(self) -> u32 {
        u32::from(self.days).saturating_mul(Self::HALF_DAY_SECONDS)
    }

    pub(crate) fn seconds(self) -> u64 {
        u64::from(self.seconds_u32())
    }
}

impl Default for SessionTtl {
    fn default() -> Self {
        Self::default_ttl()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SessionRefresh {
    Unchanged,
    Extended,
}

pub(crate) struct AuthenticatedSession {
    pub account: AccountSummary,
    pub refresh: SessionRefresh,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub(crate) struct ActiveSession {
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_seen_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub user_agent: Option<String>,
    pub is_current: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SessionRevocation {
    OtherOrMissing,
    Current,
}

const MAX_USER_AGENT_CHARS: usize = 200;

/// Sanitizes an HTTP `User-Agent` header into a compact printable label up to 200 characters.
pub(crate) fn normalize_user_agent(raw: Option<&str>) -> Option<String> {
    let collapsed = raw?
        .split(|ch: char| ch.is_control() || ch.is_whitespace())
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let truncated: String = collapsed.chars().take(MAX_USER_AGENT_CHARS).collect();
    let trimmed = truncated.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{SessionTtl, normalize_user_agent};
    use std::io::ErrorKind;

    #[test]
    fn default_ttl_is_thirty_days() {
        let ttl = SessionTtl::default();
        assert_eq!(ttl.seconds(), 30 * 86_400, "default TTL is 30 days");
        assert_eq!(ttl.half_seconds_u32(), 15 * 86_400, "half TTL is 15 days");
    }

    #[test]
    fn parses_valid_session_ttl_days_bounds() {
        let one_day = SessionTtl::parse("1").expect("lower bound accepted");
        assert_eq!(one_day.seconds(), 86_400, "1 day in seconds");
        assert_eq!(one_day.half_seconds_u32(), 43_200, "12 hours in seconds");

        let trimmed = SessionTtl::parse(" 14 ").expect("trimmed value accepted");
        assert_eq!(trimmed.seconds(), 14 * 86_400, "14 days in seconds");

        let max_days = SessionTtl::parse("365").expect("upper bound accepted");
        assert_eq!(max_days.seconds(), 365 * 86_400, "365 days in seconds");
        assert_eq!(
            max_days.half_seconds_u32().saturating_mul(2),
            max_days.seconds_u32(),
            "half TTL doubles to exact full TTL"
        );
    }

    #[test]
    fn rejects_invalid_session_ttl_days() {
        for invalid in ["", "  ", "0", "366", "-1", "30d", "99999", "abc"] {
            assert!(
                SessionTtl::parse(invalid).is_none(),
                "invalid setting {invalid:?} must be rejected"
            );
            let error = SessionTtl::from_setting(Some(invalid)).expect_err("invalid env setting");
            assert_eq!(
                error.kind(),
                ErrorKind::InvalidInput,
                "invalid setting returns InvalidInput"
            );
        }
        assert!(SessionTtl::from_days(0).is_none(), "zero days rejected");
        assert!(SessionTtl::from_days(366).is_none(), "366 days rejected");
        assert_eq!(
            SessionTtl::from_setting(None).expect("default when unset"),
            SessionTtl::default(),
            "missing env var falls back to 30 days"
        );
    }

    #[test]
    fn normalizes_and_truncates_user_agent() {
        assert_eq!(normalize_user_agent(None), None);
        assert_eq!(normalize_user_agent(Some("   \r\n\t  ")), None);
        assert_eq!(
            normalize_user_agent(Some("  Mozilla/5.0\t(X11;\nLinux)\x07  Chrome/130 ")),
            Some(String::from("Mozilla/5.0 (X11; Linux) Chrome/130"))
        );
        let long = "a".repeat(250);
        let normalized = normalize_user_agent(Some(&long)).expect("non-empty agent");
        assert_eq!(normalized.chars().count(), 200);
    }
}
