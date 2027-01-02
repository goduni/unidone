use crate::{application::projects::ProjectFailure, domain::project::validated_key};
use std::collections::BTreeSet;

pub(crate) const MAX_TASK_REFERENCES: usize = 50;

pub(crate) struct TaskKey<'key> {
    pub project: &'key str,
    pub number: u64,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct OwnedTaskKey {
    pub project: String,
    pub number: u64,
}

pub(crate) type OwnedTaskKeys = Vec<OwnedTaskKey>;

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

impl OwnedTaskKey {
    pub(crate) fn parse_list(
        input: &str,
        field: &'static str,
    ) -> Result<OwnedTaskKeys, ProjectFailure> {
        let mut unique = BTreeSet::new();
        let mut seen = 0_usize;
        for raw in input.split(',') {
            seen = seen.saturating_add(1);
            if seen > MAX_TASK_REFERENCES {
                return Err(ProjectFailure::InvalidTaskKey(field));
            }
            let parsed = TaskKey::parse(raw, field)?;
            let _ = unique.insert(Self {
                project: parsed.project.to_ascii_uppercase(),
                number: parsed.number,
            });
        }
        if unique.is_empty() {
            return Err(ProjectFailure::InvalidTaskKey(field));
        }
        Ok(unique.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_TASK_REFERENCES, OwnedTaskKey};

    #[test]
    fn parse_list_normalizes_and_deduplicates_keys() {
        let keys = OwnedTaskKey::parse_list("web-2, WEB-1, web-2", "keys")
            .expect("valid key list should parse");
        assert_eq!(
            keys,
            vec![
                OwnedTaskKey {
                    project: String::from("WEB"),
                    number: 1,
                },
                OwnedTaskKey {
                    project: String::from("WEB"),
                    number: 2,
                },
            ]
        );
    }

    #[test]
    fn parse_list_rejects_empty_malformed_and_oversized_batches() {
        assert!(OwnedTaskKey::parse_list("", "keys").is_err());
        assert!(OwnedTaskKey::parse_list("WEB-1,", "keys").is_err());
        assert!(OwnedTaskKey::parse_list("WEB-0", "keys").is_err());
        assert!(OwnedTaskKey::parse_list("bad", "keys").is_err());
        let oversized = (1..=MAX_TASK_REFERENCES.saturating_add(1))
            .map(|num| format!("WEB-{num}"))
            .collect::<Vec<_>>()
            .join(",");
        assert!(OwnedTaskKey::parse_list(&oversized, "keys").is_err());
    }
}
