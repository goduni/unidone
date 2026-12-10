//! Space and membership records through the public domain interface.
#[cfg(test)]
mod tests {
    use std::time::SystemTime;
    use unidone::{Space, SpaceError, SpaceMember, SpaceRole};
    use uuid::{Uuid, Version};

    const AT: SystemTime = SystemTime::UNIX_EPOCH;

    #[test]
    fn space_creation_sets_its_identity_name_and_timestamps() {
        let space = Space::new("Product".into(), AT).expect("valid space");
        assert_eq!(space.id().get_version(), Some(Version::Random));
        assert_eq!(space.name(), "Product");
        assert_eq!(space.created_at(), AT);
        assert_eq!(space.updated_at(), AT);
        assert_eq!(
            Space::new(" ".into(), AT).err(),
            Some(SpaceError::BlankName)
        );
    }

    #[test]
    fn each_membership_has_its_own_identity_role_and_join_time() {
        let space = Space::new("Product".into(), AT).expect("valid space");
        let user_id = Uuid::new_v4();
        let first = SpaceMember::new(space.id(), user_id, SpaceRole::Owner, AT);
        let rejoined = SpaceMember::new(space.id(), user_id, SpaceRole::Member, AT);
        assert_eq!(first.id().get_version(), Some(Version::Random));
        assert_ne!(first.id(), rejoined.id());
        assert_eq!(first.space_id(), space.id());
        assert_eq!(first.user_id(), user_id);
        assert_eq!(first.role(), SpaceRole::Owner);
        assert_eq!(first.joined_at(), AT);
        assert_eq!(rejoined.role(), SpaceRole::Member);
    }
}
