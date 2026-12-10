use crate::application::spaces::Deletion;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct DeleteOptions {
    delete_contents: bool,
}

impl DeleteOptions {
    pub(super) fn mode(self) -> Deletion {
        self.delete_contents.into()
    }
}
