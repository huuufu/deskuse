//! The record of one action while it runs: its number, the batch it is a step of, and where
//! its time goes. The console draws it, and it is how a slow step is found.
//!
//! The record travels with the task of the call, so that the code deep inside an action can
//! say "this part was waiting for the focus" without everything in between passing it on.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use serde_json::Value;
use winuse_common::{ActionLogEntry, ActionPhase, RiskLevel, RuntimeState, UtcTimestamp};

use super::{map_unified_action_name, round2};

tokio::task_local! {
    static CURRENT: Arc<Trace>;
}

pub(super) struct Trace {
    runtime: Arc<RuntimeState>,
    /// The record is in the log.
    over: AtomicBool,
    id: u64,
    batch: Option<u64>,
    action: String,
    started: Instant,
    phases: Mutex<Vec<ActionPhase>>,
}

impl Trace {
    /// Give the action a number and announce it. Inside a batch it becomes a step of it.
    pub fn begin(runtime: &Arc<RuntimeState>, action: String) -> Arc<Self> {
        let batch = CURRENT.try_with(|outer| outer.id).ok();
        Arc::new(Self {
            runtime: Arc::clone(runtime),
            over: AtomicBool::new(false),
            id: runtime.begin_action(&action, batch),
            batch,
            action,
            started: Instant::now(),
            phases: Mutex::default(),
        })
    }

    /// Run the action. What it does is written down in this record.
    pub async fn run<T>(self: &Arc<Self>, action: impl Future<Output = T>) -> T {
        CURRENT.scope(Arc::clone(self), action).await
    }

    pub fn elapsed_ms(&self) -> f64 {
        round2(self.started.elapsed().as_secs_f64() * 1000.0)
    }

    /// The finished record, for the log.
    pub fn entry(
        &self,
        tool: impl Into<String>,
        summary: String,
        ok: bool,
        risk_level: Option<RiskLevel>,
        detail: Option<String>,
    ) -> ActionLogEntry {
        self.over.store(true, Ordering::Release);
        ActionLogEntry {
            timestamp: UtcTimestamp::now(),
            tool: tool.into(),
            summary,
            status: if ok { "ok" } else { "error" }.to_string(),
            elapsed_ms: self.elapsed_ms(),
            risk_level,
            detail,
            id: self.id,
            batch: self.batch,
            action: Some(self.action.clone()),
            phases: std::mem::take(&mut *self.phases.lock()),
        }
    }
}

/// A call that its client has taken back is dropped where it is. It began, so the log has to
/// say that it is over.
impl Drop for Trace {
    fn drop(&mut self) {
        if !self.over.load(Ordering::Acquire) {
            let name = self.action.clone();
            let entry = self.entry(name, "taken back by the client".into(), false, None, None);
            self.runtime.log_action(entry);
        }
    }
}

/// A part of the current action, from now until the guard is dropped. Parts with the same
/// name are added up. Outside of an action it does nothing.
#[must_use]
pub(super) struct Phase {
    name: &'static str,
    started: Instant,
}

pub(super) fn phase(name: &'static str) -> Phase {
    Phase {
        name,
        started: Instant::now(),
    }
}

impl Drop for Phase {
    fn drop(&mut self) {
        let ms = self.started.elapsed().as_secs_f64() * 1000.0;
        let _ = CURRENT.try_with(|trace| {
            let mut phases = trace.phases.lock();
            match phases.iter_mut().find(|p| p.name == self.name) {
                Some(known) => known.ms = round2(known.ms + ms),
                None => phases.push(ActionPhase {
                    name: self.name.to_string(),
                    ms: round2(ms),
                }),
            }
        });
    }
}

/// The name of what a call does, whichever way it was called: `click` for `desktop_click` and
/// for the unified tool with `action: "click"`.
pub(super) fn action_name(tool: &str, args: &Value) -> String {
    let unified = tool == "deskuse" || tool == "winuse";
    let asked = if unified {
        args.get("action").and_then(Value::as_str).unwrap_or(tool)
    } else {
        tool
    };
    let asked = asked.trim().to_ascii_lowercase();
    let known = map_unified_action_name(&asked);
    let name = known.strip_prefix("desktop_").unwrap_or(known);
    // The rest is text from the model: not a place for more than a name.
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if name.is_empty() || name.len() > 40 || !name.chars().all(plain) {
        return "unknown".to_string();
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use winuse_common::{IsolationMode, RuntimeEvent};

    #[test]
    fn an_action_has_one_name_however_it_is_called() {
        for (tool, args, name) in [
            ("desktop_click", json!({}), "click"),
            ("deskuse", json!({"action": "click"}), "click"),
            ("deskuse", json!({"action": " Screenshot "}), "observe"),
            ("deskuse", json!({"action": "batch"}), "batch"),
            ("deskuse", json!({"action": "run"}), "shell_start"),
            ("fs_read", json!({"action": "ignored"}), "fs_read"),
            ("deskuse", json!({}), "deskuse"),
            ("deskuse", json!({"action": "<b>x</b>"}), "unknown"),
            ("deskuse", json!({"action": "x".repeat(41)}), "unknown"),
        ] {
            assert_eq!(action_name(tool, &args), name, "{tool} {args}");
        }
    }

    #[tokio::test]
    async fn steps_know_their_batch_and_parts_are_added_up() {
        let runtime = RuntimeState::new(IsolationMode::Host);
        let mut events = runtime.subscribe();
        drop(phase("outside of an action"));

        let batch = Trace::begin(&runtime, "batch".into());
        let step = batch
            .run(async {
                let step = Trace::begin(&runtime, "click".into());
                step.run(async {
                    drop(phase("focus"));
                    drop(phase("settle"));
                    let again = phase("focus");
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    drop(again);
                })
                .await;
                step.entry("batch:click", "clicked".into(), true, None, None)
            })
            .await;
        let whole = batch.entry("deskuse", "2 steps".into(), false, None, None);

        assert_eq!((whole.id, whole.batch), (1, None));
        assert_eq!((step.id, step.batch), (2, Some(1)));
        assert_eq!(
            (step.status.as_str(), whole.status.as_str()),
            ("ok", "error")
        );
        let names: Vec<_> = step.phases.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["focus", "settle"]);
        assert!(step.phases[0].ms >= 4.0, "{:?}", step.phases);
        assert!(whole.phases.is_empty(), "a step's parts are its own");

        // Dropped in the middle: the log says so.
        drop(Trace::begin(&runtime, "drag".into()));
        let last = runtime.snapshot(1).recent_actions.pop().unwrap();
        assert_eq!((last.id, last.status.as_str()), (3, "error"));
        assert_eq!(last.summary, "taken back by the client");

        let started = |event| match event {
            RuntimeEvent::ActionStarted { id, batch, action } => (id, batch, action),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            started(events.try_recv().unwrap()),
            (1, None, "batch".into())
        );
        assert_eq!(
            started(events.try_recv().unwrap()),
            (2, Some(1), "click".into())
        );
    }
}
