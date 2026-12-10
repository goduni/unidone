use super::error::InvalidUser;

/// Profile information supplied when creating a user.
pub struct UserProfile {
    /// Display name shown to other users.
    pub name: String,
    /// Login chosen by the user.
    pub login: String,
    /// Optional link to the user's avatar.
    pub avatar_url: Option<String>,
    /// Optional contact email address.
    pub email: Option<String>,
}

impl UserProfile {
    pub(crate) fn validate(&self) -> Result<(), InvalidUser> {
        Self::validate_name(&self.name)?;
        Self::validate_login(&self.login)
    }

    pub(crate) fn validate_name(name: &str) -> Result<(), InvalidUser> {
        if name.trim().is_empty() {
            return Err(InvalidUser::Name);
        }
        Ok(())
    }

    pub(crate) fn canonical_login(login: &str) -> Result<String, InvalidUser> {
        Self::validate_login(login)?;
        Ok(login.to_ascii_lowercase())
    }

    fn validate_login(login: &str) -> Result<(), InvalidUser> {
        if login.is_empty()
            || !login
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
        {
            return Err(InvalidUser::Login);
        }
        Ok(())
    }
}
