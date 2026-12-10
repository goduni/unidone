use serde::{Deserialize, Deserializer};
#[derive(Clone, Copy, Default)]
pub(crate) enum Field<T> {
    #[default]
    Keep,
    Set(T),
}

impl<T> Field<T> {
    pub(crate) fn or_else(self, current: impl FnOnce() -> T) -> T {
        match self {
            Self::Keep => current(),
            Self::Set(next) => next,
        }
    }

    pub(crate) fn into_option(self) -> Option<T> {
        match self {
            Self::Keep => None,
            Self::Set(next) => Some(next),
        }
    }
}
#[expect(
    clippy::type_complexity,
    reason = "Serde supplies the deserializer error type for each PATCH field"
)]
pub(crate) fn specified<'de, D, T>(deserializer: D) -> Result<Field<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Field::Set)
}
