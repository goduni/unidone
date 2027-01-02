use crate::application::channels::{ChannelKind, ChannelProviderStatus, ChannelSender};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) type SharedSender = Arc<dyn ChannelSender>;

/// Registry of pluggable external notification channel transports.
#[derive(Clone, Default)]
pub(crate) struct ChannelRegistry {
    providers: BTreeMap<ChannelKind, SharedSender>,
}

impl ChannelRegistry {
    pub(crate) const fn new() -> Self {
        Self {
            providers: BTreeMap::new(),
        }
    }

    pub(crate) fn register(&mut self, sender: SharedSender) {
        let _ = self.providers.insert(sender.kind(), sender);
    }

    pub(crate) fn get(&self, kind: ChannelKind) -> Option<SharedSender> {
        self.providers.get(&kind).cloned()
    }

    pub(crate) fn has_configured_provider(&self) -> bool {
        self.providers
            .values()
            .any(|provider| provider.is_configured())
    }

    pub(crate) fn configured_kinds(&self) -> Vec<&'static str> {
        self.providers
            .iter()
            .filter(|(_, provider)| provider.is_configured())
            .map(|(kind, _)| kind.as_str())
            .collect()
    }

    pub(crate) async fn statuses(&self) -> Vec<ChannelProviderStatus> {
        let mut statuses = Vec::with_capacity(self.providers.len());
        for provider in self.providers.values() {
            statuses.push(provider.status().await);
        }
        statuses
    }
}
