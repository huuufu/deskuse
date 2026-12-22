//! Calls that a client can take back while they run.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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

thread_local! {
    static WORKING_FOR: RefCell<Option<Option<Arc<CallSwitch>>>> = const { RefCell::new(None) };
}

/// Do something for a call on the present thread, `None` when nobody can take it back. A call
/// that is taken back is dropped at once, but a thread that waits for a slow program goes on.
/// By then another call may have the desktop, so what the thread does has to be bound to the
/// call that asked for it.
pub(crate) fn working_for<T>(call: Option<Arc<CallSwitch>>, work: impl FnOnce() -> T) -> T {
    struct Before(Option<Option<Arc<CallSwitch>>>);
    impl Drop for Before {
        fn drop(&mut self) {
            WORKING_FOR.set(self.0.take());
        }
    }
    let _before = Before(WORKING_FOR.replace(Some(call)));
    work()
}

/// Whether the call that this thread works for was called off. `None` when it does not work
/// for one in particular.
pub(crate) fn work_was_called_off() -> Option<bool> {
    WORKING_FOR.with_borrow(|work| {
        let call = work.as_ref()?;
        Some(call.as_ref().is_some_and(|call| call.is_off()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_thread_asks_the_call_it_works_for() {
        let call = Arc::new(CallSwitch::default());
        assert_eq!(work_was_called_off(), None);
        working_for(Some(Arc::clone(&call)), || {
            assert_eq!(work_was_called_off(), Some(false));
            call.call_off();
            assert_eq!(work_was_called_off(), Some(true));
            working_for(None, || assert_eq!(work_was_called_off(), Some(false)));
            assert_eq!(work_was_called_off(), Some(true));
        });
        assert_eq!(work_was_called_off(), None);
    }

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
