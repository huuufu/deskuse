//! Calls that a client can take back while they run.

use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;

/// The switch of one call. The client turns it off when it no longer wants the answer: the
/// person pressed Esc there, or it took too long.
#[derive(Debug, Default)]
pub struct CallSwitch {
    off: AtomicBool,
    turned: Notify,
}

impl CallSwitch {
    pub fn call_off(&self) {
        self.off.store(true, Ordering::Release);
        self.turned.notify_waiters();
    }

    pub fn is_off(&self) -> bool {
        self.off.load(Ordering::Acquire)
    }

    /// Returns once the call has been called off.
    pub async fn called_off(&self) {
        // Made before the look at the switch, so that nothing is missed in between.
        let turned = self.turned.notified();
        if !self.is_off() {
            turned.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[tokio::test]
    async fn whoever_waits_for_the_switch_hears_of_it_before_and_after() {
        let switch = Arc::new(CallSwitch::default());
        let early = tokio::spawn({
            let switch = Arc::clone(&switch);
            async move { switch.called_off().await }
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(!early.is_finished() && !switch.is_off());
        switch.call_off();
        early.await.unwrap();
        switch.called_off().await;
        assert!(switch.is_off());
    }
}
