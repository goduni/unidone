use super::error::{EmailVerificationError, InvalidUser};
use super::profile::UserProfile;
use std::time::SystemTime;
use uuid::Uuid;

/// A user account in Unidone.
pub struct User {
    id: Uuid,
    profile: UserProfile,
    password_hash: String,
    is_active: bool,
    email_verified_at: Option<SystemTime>,
    created_at: SystemTime,
    updated_at: SystemTime,
    last_seen_at: Option<SystemTime>,
}

impl User {
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        reason = "restoring an account requires all of its persisted state"
    )]
    pub(crate) const fn restore(
        id: Uuid,
        profile: UserProfile,
        password_hash: String,
        is_active: bool,
        created_at: SystemTime,
        updated_at: SystemTime,
        last_seen_at: Option<SystemTime>,
        email_verified_at: Option<SystemTime>,
    ) -> Self {
        Self {
            id,
            profile,
            password_hash,
            is_active,
            email_verified_at,
            created_at,
            updated_at,
            last_seen_at,
        }
    }

    /// Creates an account with a fresh UUID v4 and a precomputed password hash.
    ///
    /// # Errors
    ///
    /// Returns an error if a required field is blank or the login contains
    /// characters other than ASCII letters, digits, underscores, periods, and hyphens.
    pub fn new(
        mut profile: UserProfile,
        password_hash: String,
        created_at: SystemTime,
    ) -> Result<Self, InvalidUser> {
        UserProfile::validate_name(&profile.name)?;
        profile.login = UserProfile::canonical_login(&profile.login)?;
        profile.email = profile.email.filter(|email| !email.trim().is_empty());
        if password_hash.trim().is_empty() {
            return Err(InvalidUser::PasswordHash);
        }
        Ok(Self {
            id: Uuid::new_v4(),
            profile,
            password_hash,
            is_active: true,
            email_verified_at: None,
            created_at,
            updated_at: created_at,
            last_seen_at: None,
        })
    }

    /// The primary key generated when the account was created.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// The user's names and optional contact information.
    #[must_use]
    pub const fn profile(&self) -> &UserProfile {
        &self.profile
    }

    /// The precomputed password hash for credential verification.
    #[must_use]
    pub fn password_hash(&self) -> &str {
        &self.password_hash
    }

    /// When the account was created.
    #[must_use]
    pub const fn created_at(&self) -> SystemTime {
        self.created_at
    }

    /// When the account last changed, including recorded activity.
    #[must_use]
    pub const fn updated_at(&self) -> SystemTime {
        self.updated_at
    }

    /// The latest observed activity, or `None` until the first observation.
    #[must_use]
    pub const fn last_seen_at(&self) -> Option<SystemTime> {
        self.last_seen_at
    }

    /// Whether the user can participate on the platform.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.is_active
    }

    /// When ownership of the profile's current email was first confirmed.
    #[must_use]
    pub const fn email_verified_at(&self) -> Option<SystemTime> {
        self.email_verified_at
    }

    /// Deactivates the account across the platform while preserving its history.
    pub fn deactivate(&mut self, at: SystemTime) {
        if self.is_active {
            self.is_active = false;
            self.updated_at = self.updated_at.max(at);
        }
    }

    /// Records successful verification of the current email. Repeated confirmations
    /// preserve the original timestamp.
    ///
    /// # Errors
    ///
    /// Returns an error for inactive accounts, absent addresses, or observations
    /// predating account creation.
    pub fn mark_email_verified(&mut self, at: SystemTime) -> Result<(), EmailVerificationError> {
        if !self.is_active {
            return Err(EmailVerificationError::InactiveAccount);
        }
        if self
            .profile
            .email
            .as_deref()
            .is_none_or(|email| email.trim().is_empty())
        {
            return Err(EmailVerificationError::MissingEmail);
        }
        if at < self.created_at {
            return Err(EmailVerificationError::BeforeCreation);
        }
        if self.email_verified_at.is_none() {
            self.email_verified_at = Some(at);
            self.updated_at = self.updated_at.max(at);
        }
        Ok(())
    }

    /// Records the latest observation of activity during this account's lifetime.
    pub fn record_activity(&mut self, observed_at: SystemTime) {
        if self.is_active && observed_at >= self.created_at && self.last_seen_at < Some(observed_at)
        {
            self.last_seen_at = Some(observed_at);
            self.updated_at = self.updated_at.max(observed_at);
        }
    }
}
