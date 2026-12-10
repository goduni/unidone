use std::{future, time::Duration};
use tokio::{sync::watch, time::sleep};

/// Cooperative shutdown signal shared by background workers and long-lived streams.
#[derive(Clone)]
pub(crate) struct Shutdown {
    receiver: Option<watch::Receiver<bool>>,
}

impl Shutdown {
    pub(crate) const fn from_receiver(receiver: watch::Receiver<bool>) -> Self {
        Self {
            receiver: Some(receiver),
        }
    }

    pub(crate) const fn never() -> Self {
        Self { receiver: None }
    }

    pub(crate) fn is_triggered(&self) -> bool {
        self.receiver
            .as_ref()
            .is_some_and(|signal| *signal.borrow())
    }

    pub(crate) async fn wait(&mut self) {
        let Some(signal) = self.receiver.as_mut() else {
            future::pending::<()>().await;
            return;
        };
        if *signal.borrow() {
            return;
        }
        let _ = signal.wait_for(|stopped| *stopped).await;
    }

    pub(crate) async fn sleep(&mut self, duration: Duration) -> bool {
        tokio::select! {
            () = sleep(duration) => false,
            () = self.wait() => true,
        }
    }
}
