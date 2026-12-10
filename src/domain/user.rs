//! The user account and the rules for creating and updating it.

mod entity;
mod error;
mod profile;

pub use entity::User;
pub use error::{EmailVerificationError, InvalidUser};
pub use profile::UserProfile;
