use crate::SpaceError;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
#[expect(
    variant_size_differences,
    reason = "only storage failures carry an error source"
)]
pub(crate) enum SpaceFailure {
    #[error(transparent)]
    InvalidName(#[from] SpaceError),
    #[error("Choose a space role: observer, member, administrator or owner.")]
    InvalidRole,
    #[error("Choose a project role: observer, member or administrator.")]
    InvalidProjectRole,
    #[error("Select between 1 and 50 users to add at once.")]
    InvalidMemberSelection,
    #[error("Starter project unavailable. Choose an active project you administer in this space.")]
    StarterProjectUnavailable,
    #[error("Space unavailable. Choose a space you can access.")]
    NotFound,
    #[error("Managing this space requires the administrator or owner role.")]
    Forbidden,
    #[error("user already belongs to this space")]
    AlreadyMember,
    #[error("This operation requires the space owner role.")]
    OwnerRequired,
    #[error("Participant unavailable in this space. List its members to obtain a current user ID.")]
    MemberUnavailable,
    #[error("An active account with this login is unavailable. Check the login.")]
    AccountUnavailable,
    #[error("Review the projects in this space before deleting it with delete_contents=true.")]
    HasProjects,
    #[error("failed to {operation}")]
    Storage {
        operation: &'static str,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl SpaceFailure {
    pub(crate) const fn storage<E: Error + Send + Sync + 'static>(
        operation: &'static str,
    ) -> impl FnOnce(E) -> Self {
        move |error| Self::Storage {
            operation,
            source: Box::new(error),
        }
    }
}
