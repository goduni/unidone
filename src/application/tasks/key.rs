use crate::{application::projects::ProjectFailure, domain::project::validated_key};

pub(crate) struct TaskKey<'key> {
    pub project: &'key str,
    pub number: u64,
}

impl<'key> TaskKey<'key> {
    pub(crate) fn parse(input: &'key str, field: &'static str) -> Result<Self, ProjectFailure> {
        let invalid = || ProjectFailure::InvalidTaskKey(field);
        let (prefix, suffix) = input.trim().rsplit_once('-').ok_or_else(invalid)?;
        let project = validated_key(prefix).map_err(|_error| invalid())?;
        let number = suffix
            .parse::<u64>()
            .ok()
            .filter(|number| *number > 0)
            .ok_or_else(invalid)?;
        Ok(Self { project, number })
    }
}
