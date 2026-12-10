//! User creation and activity through the public interface.

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};
    use unidone::{EmailVerificationError, InvalidUser, User, UserProfile};
    use uuid::{Variant, Version};

    const HASH: &str = "precomputed-test-hash";

    fn profile() -> UserProfile {
        UserProfile {
            name: String::from("Ada Lovelace"),
            login: String::from("ada"),
            avatar_url: None,
            email: None,
        }
    }

    fn account(email: Option<&str>, created: SystemTime) -> User {
        let supplied = UserProfile {
            email: email.map(str::to_owned),
            ..profile()
        };
        User::new(supplied, HASH.into(), created).expect("valid account fields")
    }

    #[test]
    fn email_confirmation_records_the_first_success() {
        let created = SystemTime::UNIX_EPOCH;
        let first = created + Duration::from_secs(1);
        let later = first + Duration::from_secs(1);
        let mut user = account(Some("ada@example.org"), created);
        assert!(user.is_active(), "a new account is active");
        assert_eq!(user.email_verified_at(), None);
        assert_eq!(user.mark_email_verified(first), Ok(()));
        assert_eq!(user.mark_email_verified(later), Ok(()));
        assert_eq!(user.email_verified_at(), Some(first));
        assert_eq!(user.updated_at(), first);
    }

    #[test]
    fn email_confirmation_requires_an_address_and_a_valid_timestamp() {
        let before = SystemTime::UNIX_EPOCH;
        let created = before + Duration::from_secs(1);
        for (email, at, expected) in [
            (None, created, EmailVerificationError::MissingEmail),
            (Some(" "), created, EmailVerificationError::MissingEmail),
            (
                Some("ada@example.org"),
                before,
                EmailVerificationError::BeforeCreation,
            ),
        ] {
            let mut user = account(email, created);
            assert_eq!(user.mark_email_verified(at), Err(expected));
            assert_eq!(user.email_verified_at(), None);
            assert_eq!(user.updated_at(), created);
        }
    }

    #[test]
    fn deactivation_preserves_the_account_and_freezes_its_history() {
        let seen = SystemTime::UNIX_EPOCH;
        let deactivated = seen + Duration::from_secs(1);
        let later = deactivated + Duration::from_secs(1);
        let mut user = account(Some("ada@example.org"), seen);
        let original_id = user.id();
        user.record_activity(seen);
        user.mark_email_verified(seen)
            .expect("active user with email");
        user.deactivate(deactivated);
        user.deactivate(later);
        user.record_activity(later);
        assert!(!user.is_active(), "the account stays inactive");
        assert_eq!(user.id(), original_id);
        assert_eq!(user.last_seen_at(), Some(seen));
        assert_eq!(user.email_verified_at(), Some(seen));
        assert_eq!(user.updated_at(), deactivated);
    }

    #[test]
    fn inactive_user_cannot_confirm_a_pending_email() {
        let now = SystemTime::now();
        let mut user = account(Some("ada@example.org"), now);
        user.deactivate(now);
        assert_eq!(
            user.mark_email_verified(now),
            Err(EmailVerificationError::InactiveAccount)
        );
        assert_eq!(user.email_verified_at(), None);
    }

    #[test]
    fn creation_assigns_identity_and_initial_timestamps() {
        let now = SystemTime::now();
        let user = User::new(profile(), HASH.into(), now).expect("valid account fields");
        let another = User::new(profile(), HASH.into(), now).expect("valid account fields");
        assert_eq!(user.id().get_version(), Some(Version::Random));
        assert_eq!(user.id().get_variant(), Variant::RFC4122);
        assert_ne!(user.id(), another.id());
        assert_eq!(user.created_at(), now);
        assert_eq!(user.updated_at(), now);
        assert_eq!(user.last_seen_at(), None);
        assert_eq!(user.profile().name, "Ada Lovelace");
        assert_eq!(user.profile().login, "ada");
        assert_eq!(user.profile().avatar_url, None);
        assert_eq!(user.profile().email, None);
        assert_eq!(user.password_hash(), HASH);
    }

    #[test]
    fn creation_stores_a_lowercase_ascii_login() {
        let supplied = UserProfile {
            login: "Dev.Ops-1_Test".into(),
            ..profile()
        };
        let user = User::new(supplied, HASH.into(), SystemTime::UNIX_EPOCH).expect("valid login");
        assert_eq!(user.profile().login, "dev.ops-1_test");
    }

    #[test]
    fn creation_rejects_unsupported_login_characters() {
        for login in ["two words", "dev@ops", "имя"] {
            let supplied = UserProfile {
                login: login.into(),
                ..profile()
            };
            assert_eq!(
                User::new(supplied, HASH.into(), SystemTime::UNIX_EPOCH).err(),
                Some(InvalidUser::Login)
            );
        }
    }

    #[test]
    fn creation_preserves_optional_contact_fields() {
        let supplied = UserProfile {
            avatar_url: Some("https://example.org/avatar.png".into()),
            email: Some("ada@example.org".into()),
            ..profile()
        };
        let user =
            User::new(supplied, HASH.into(), SystemTime::now()).expect("valid account fields");
        assert_eq!(user.profile().email.as_deref(), Some("ada@example.org"));
        assert_eq!(
            user.profile().avatar_url.as_deref(),
            Some("https://example.org/avatar.png")
        );
    }

    #[test]
    fn creation_rejects_blank_required_fields() {
        let now = SystemTime::now();
        let missing_name = UserProfile {
            name: " ".into(),
            ..profile()
        };
        let mut missing_login = profile();
        missing_login.login.clear();
        assert_eq!(
            User::new(missing_name, HASH.into(), now).err(),
            Some(InvalidUser::Name)
        );
        assert_eq!(
            User::new(missing_login, HASH.into(), now).err(),
            Some(InvalidUser::Login)
        );
        assert_eq!(
            User::new(profile(), " ".into(), now).err(),
            Some(InvalidUser::PasswordHash)
        );
    }

    #[test]
    fn activity_tracks_latest_observation() {
        let start = SystemTime::UNIX_EPOCH;
        let created = start + Duration::from_secs(1);
        let latest = created + Duration::from_secs(1);
        let mut user = User::new(profile(), HASH.into(), created).expect("valid account fields");
        user.record_activity(start);
        assert_eq!(user.last_seen_at(), None);
        user.record_activity(created);
        assert_eq!(user.last_seen_at(), Some(created));
        user.record_activity(latest);
        user.record_activity(created);
        assert_eq!(user.last_seen_at(), Some(latest));
        assert_eq!(user.updated_at(), latest);
        assert_eq!(user.created_at(), created);
    }
}
