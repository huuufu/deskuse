//! Threads that the program cannot do without.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::thread::{Builder, JoinHandle};

/// Start a thread that the program cannot do without: the one that hears the emergency stop, the
/// one that shows what the AI does, the one that talks to UI Automation.
///
/// A panic in a tool call costs the answer to that call. In such a thread it ends the program:
/// without the thread it would go on blind, or without its brakes. The client starts it again.
pub fn spawn_vital(
    name: &str,
    work: impl FnOnce() + Send + 'static,
) -> std::io::Result<JoinHandle<()>> {
    let thread = name.to_string();
    Builder::new().name(name.into()).spawn(move || {
        if catch_unwind(AssertUnwindSafe(work)).is_err() {
            tracing::error!("the thread '{thread}' has failed; DeskUse ends");
            std::process::abort();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const INSIDE: &str = "DESKUSE_TEST_VITAL_THREAD";

    #[test]
    fn the_program_ends_with_a_vital_thread_and_not_with_another() {
        if let Ok(kind) = std::env::var(INSIDE) {
            let fail = || panic!("on purpose");
            let ended = match kind.as_str() {
                "vital" => spawn_vital("vital", fail).unwrap().join(),
                _ => Builder::new().spawn(fail).unwrap().join(),
            };
            assert!(ended.is_err());
            return;
        }
        let survives = |kind: &str| {
            let me = std::env::current_exe().unwrap();
            let name = "threads::tests::the_program_ends_with_a_vital_thread_and_not_with_another";
            let done = Command::new(me)
                .args([name, "--exact"])
                .env(INSIDE, kind)
                .output()
                .unwrap();
            done.status.success()
        };
        assert!(survives("ordinary"));
        assert!(!survives("vital"));
    }
}
