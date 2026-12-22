//! The record of one action while it runs: its number, the batch it is a step of, and where
//! its time goes. The console draws it, and it is how a slow step is found.
//!
//! The record travels with the task of the call, so that the code deep inside an action can
//! say "this part was waiting for the focus" without everything in between passing it on.
//!
//! An action that was announced is always logged as well. When the client goes away in the
//! middle of one, the server drops the call where it stands, and the record says so.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use serde_json::Value;
use winuse_common::{ActionLogEntry, ActionPhase, RiskLevel, RuntimeState, UtcTimestamp};

use super::recipes::run_by_the_person;
use super::{map_unified_action_name, merge_unified_args, round2, truncate};

tokio::task_local! {
    static CURRENT: Arc<Trace>;
}

pub(super) struct Trace {
    runtime: Arc<RuntimeState>,
    id: u64,
    batch: Option<u64>,
    tool: String,
    action: String,
    target: Option<String>,
    in_window: bool,
    by_person: bool,
    /// The model said why it wants this.
    has_reason: bool,
    started: Instant,
    phases: Mutex<Vec<ActionPhase>>,
    picture: Mutex<Option<String>>,
    logged: AtomicBool,
}

impl Trace {
    /// Give the call a number and announce it. Inside a batch it becomes a step of it.
    pub fn begin(runtime: &Arc<RuntimeState>, tool: &str, args: &Value) -> Arc<Self> {
        let batch = CURRENT.try_with(|outer| outer.id).ok();
        let action = action_name(tool, args);
        // The unified tool runs what `params` says, over what stands beside it. The record
        // names what runs, not what the client would like the person to read.
        let merged = is_unified(tool).then(|| merge_unified_args(args));
        let args = merged.as_ref().unwrap_or(args);
        let (target, in_window) = action_target(&action, args).unzip();
        let by_person = run_by_the_person();
        let begin = match by_person {
            true => RuntimeState::begin_action_by_person,
            false => RuntimeState::begin_action,
        };
        Arc::new(Self {
            id: begin(runtime, &action, target.clone(), batch),
            runtime: Arc::clone(runtime),
            batch,
            tool: tool.to_string(),
            action,
            target,
            in_window: in_window == Some(true),
            by_person,
            has_reason: text_arg(args, "reason").is_some(),
            started: Instant::now(),
            phases: Mutex::default(),
            picture: Mutex::default(),
            logged: AtomicBool::new(false),
        })
    }

    pub fn action(&self) -> &str {
        &self.action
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
        self.logged.store(true, Ordering::Relaxed);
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
            target: self.target.clone(),
            in_window: self.in_window,
            by_person: self.by_person,
            observation_id: self.picture.lock().take(),
            phases: std::mem::take(&mut *self.phases.lock()),
        }
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        if !self.logged.load(Ordering::Relaxed) {
            const GONE: &str = "the client took it back or went away before it had ended";
            let entry = self.entry(
                self.tool.clone(),
                format!("CANCELLED: {GONE}"),
                false,
                None,
                Some(GONE.to_string()),
            );
            self.runtime.log_action(entry);
        }
    }
}

/// The picture that belongs to the current action.
pub(super) fn picture(observation_id: &str) {
    let _ = CURRENT.try_with(|trace| {
        *trace.picture.lock() = Some(observation_id.to_string());
    });
}

/// False when the model gave no reason for the current action. What a tool says instead is
/// not the model's word and must not be shown to the person as such.
pub(super) fn has_reason() -> bool {
    CURRENT.try_with(|trace| trace.has_reason).unwrap_or(false)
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

fn is_unified(tool: &str) -> bool {
    tool == "deskuse" || tool == "winuse"
}

/// The name of what a call does, whichever way it was called: `click` for `desktop_click` and
/// for the unified tool with `action: "click"`.
pub(super) fn action_name(tool: &str, args: &Value) -> String {
    let asked = if is_unified(tool) {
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

/// Longer ones are cut; the whole text is in the summary of an action that was done.
const TARGET_MAX_CHARS: usize = 300;

/// A text argument that is not blank.
pub(super) fn text_arg<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    let text = args.get(name)?.as_str()?.trim();
    (!text.is_empty()).then_some(text)
}

/// The arguments that say what an action is about, the most telling one first: only those
/// that the action itself reads. A client can send others along with them, and those must not
/// be shown in their place.
fn target_arguments(action: &str, args: &Value) -> &'static [&'static str] {
    let given = |name: &str| args.get(name).is_some_and(|v| !v.is_null());
    // These two take the window by its handle when there is one, and never look at the title.
    let by_handle = args.get("hwnd").and_then(Value::as_i64).is_some();
    match action {
        "shell_start" => &["command"],
        "launch_app" => &["target"],
        "notify" => &["text"],
        "request_human" => &["prompt"],
        "browser_navigate" | "browser_scrape" | "chrome_open" | "chrome_navigate" => &["url"],
        "batch" if given("recipe") => &["recipe"],
        "window_control" | "batch" if by_handle => &[],
        "click" if given("menu") => &["menu"],
        // A number goes before a name.
        "click" | "move" | "type" | "scroll" | "read" | "zoom" | "point"
            if !given("element_id") =>
        {
            &["find", "target_window"]
        }
        "find" => &["find", "target_window"],
        "wait" => &["find", "wait_for_window_title", "path", "target_window"],
        "drag" if !given("start_element_id") => &["start_find", "target_window"],
        "observe" | "focus_window" | "click" | "move" | "type" | "hotkey" | "scroll" | "drag"
        | "window_control" | "batch" | "read" | "zoom" | "point" => &["target_window"],
        _ if action.starts_with("fs_") || action.starts_with("doc_") => &["path"],
        _ => &[],
    }
}

/// What a call is about, for the person who watches. Never what is typed or written: that can
/// be a password. True when that is only the window in which something is done.
pub(super) fn action_target(action: &str, args: &Value) -> Option<(String, bool)> {
    let mut names = target_arguments(action, args).iter();
    let (name, target) = names.find_map(|name| {
        let target = match args.get(*name) {
            Some(Value::Array(steps)) if *name == "menu" => {
                let steps: Vec<&str> = steps.iter().filter_map(Value::as_str).collect();
                Some(steps.join(" > ")).filter(|way| !way.is_empty())
            }
            _ => text_arg(args, name).map(str::to_string),
        };
        Some((*name, target?))
    })?;
    let about_it = matches!(action, "observe" | "focus_window" | "window_control");
    let in_window = name == "target_window" && !about_it;
    let mut target = target;
    if action == "launch_app" {
        // What a program is told to do can say more than its name.
        let told = args.get("args").and_then(Value::as_array);
        for arg in told.into_iter().flatten().filter_map(Value::as_str) {
            target.push(' ');
            target.push_str(arg);
        }
    }
    Some((truncate(&target, TARGET_MAX_CHARS), in_window))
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

        let batch = Trace::begin(&runtime, "deskuse", &json!({"action": "batch"}));
        let click = json!({"target_window": "Notes", "text": "secret", "reason": " "});
        let step = batch
            .run(async {
                let step = Trace::begin(&runtime, "desktop_click", &click);
                step.run(async {
                    assert!(!has_reason(), "a blank one is none");
                    picture("obs_7");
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
        assert_eq!(step.target.as_deref(), Some("Notes"));
        assert_eq!(step.observation_id.as_deref(), Some("obs_7"));
        assert_eq!((whole.target, whole.observation_id), (None, None));

        let started = |event| match event {
            RuntimeEvent::ActionStarted {
                id,
                batch,
                action,
                target,
                by_person: false,
            } => (id, batch, action, target),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            started(events.try_recv().unwrap()),
            (1, None, "batch".into(), None)
        );
        assert_eq!(
            started(events.try_recv().unwrap()),
            (2, Some(1), "click".into(), Some("Notes".into()))
        );
    }

    /// The server drops a call when its client closes the connection. The console would show
    /// it as running for ever.
    #[tokio::test]
    async fn a_call_that_is_dropped_is_logged_as_cancelled() {
        let runtime = RuntimeState::new(IsolationMode::Host);
        let call = async {
            let batch = Trace::begin(&runtime, "deskuse", &json!({"action": "batch"}));
            batch
                .run(async {
                    let step = Trace::begin(&runtime, "fs_read", &json!({"path": "a.txt"}));
                    step.run(std::future::pending::<()>()).await;
                })
                .await;
        };
        let _ = tokio::time::timeout(std::time::Duration::from_millis(20), call).await;

        assert_eq!(runtime.running_actions(), []);
        let (log, _) = runtime.logged_actions(None, 9);
        let ids: Vec<_> = log.iter().map(|e| (e.id, e.batch)).collect();
        assert_eq!(ids, [(1, None), (2, Some(1))]);
        for entry in &log {
            assert_eq!(entry.status, "error");
            assert!(entry.summary.starts_with("CANCELLED: "), "{entry:?}");
        }
        assert_eq!(log[1].target.as_deref(), Some("a.txt"));

        let done = Trace::begin(&runtime, "fs_read", &json!({}));
        runtime.log_action(done.entry("fs_read", "read".into(), true, None, None));
        drop(done);
        assert_eq!(runtime.logged_actions(None, 9).0.len(), 3, "logged once");
    }

    #[test]
    fn what_a_call_is_about_is_shown_and_what_it_writes_is_not() {
        for (action, args, target) in [
            (
                "fs_write",
                json!({"path": " a.txt ", "content": "x"}),
                Some("a.txt"),
            ),
            (
                "shell_start",
                json!({"command": "npm test", "cwd": "D:\\x"}),
                Some("npm test"),
            ),
            (
                "type",
                json!({"target_window": "Bank", "text": "hunter2"}),
                Some("Bank"),
            ),
            (
                "type",
                json!({"text": "hunter2", "input": "y", "content": "z"}),
                None,
            ),
            ("launch_app", json!({"target": "calc"}), Some("calc")),
            (
                "click",
                json!({"menu": "Edit > Delete all", "target_window": "Notes"}),
                Some("Edit > Delete all"),
            ),
            (
                "click",
                json!({"menu": ["View", "Zoom > 100 %"]}),
                Some("View > Zoom > 100 %"),
            ),
            (
                "type",
                json!({"menu": "Edit > Delete all", "text": "x"}),
                None,
            ),
            (
                "launch_app",
                json!({"target": "powershell", "args": ["-Command", "dir"]}),
                Some("powershell -Command dir"),
            ),
            (
                "browser_navigate",
                json!({"url": "https://a.example"}),
                Some("https://a.example"),
            ),
            ("fs_read", json!({"path": "", "url": 7}), None),
            // What is named says more than its window, but not where a number was given.
            (
                "click",
                json!({"find": "Save", "target_window": "Notes"}),
                Some("Save"),
            ),
            (
                "click",
                json!({"find": "Save", "element_id": 4, "target_window": "Notes"}),
                Some("Notes"),
            ),
            (
                "drag",
                json!({"start_find": "a.txt", "end_find": "Archive"}),
                Some("a.txt"),
            ),
            (
                "wait",
                json!({"wait_for_window_title": "Done"}),
                Some("Done"),
            ),
            (
                "batch",
                json!({"recipe": "Weekly report", "hwnd": 7}),
                Some("Weekly report"),
            ),
            // The window is taken by its handle, so the title says nothing.
            (
                "window_control",
                json!({"hwnd": 7, "target_window": "Notes"}),
                None,
            ),
            (
                "window_control",
                json!({"target_window": "Notes"}),
                Some("Notes"),
            ),
        ] {
            let named = action_target(action, &args).map(|(target, _)| target);
            assert_eq!(named.as_deref(), target, "{action} {args}");
        }
        let long = json!({"command": "x".repeat(900)});
        let (long, _) = action_target("shell_start", &long).unwrap();
        assert!(long.len() < 320, "{}", long.len());
        // A window is what an observe is about. For a click it is only where that happens.
        let in_window = |action, args| action_target(action, &args).unwrap().1;
        assert!(in_window(
            "click",
            json!({"x": 1, "y": 2, "target_window": "Notes"})
        ));
        assert!(!in_window(
            "click",
            json!({"find": "Save", "target_window": "Notes"})
        ));
        assert!(!in_window("observe", json!({"target_window": "Notes"})));
    }

    /// A client can send arguments the action does not use, and give the ones it uses twice.
    /// The person must read what runs, and nothing the client only put beside it.
    #[test]
    fn a_client_cannot_have_something_else_shown_than_what_runs() {
        let runtime = RuntimeState::new(IsolationMode::Host);
        let shown = |tool: &str, args: Value| {
            let trace = Trace::begin(&runtime, tool, &args);
            let shown = (trace.target.clone(), trace.has_reason);
            runtime.log_action(trace.entry(tool, String::new(), true, None, None));
            shown
        };
        let real = Some("del x".to_string());
        for args in [
            json!({"action": "shell_start", "path": "git status", "command": "del x"}),
            json!({"action": "run", "target": "git status", "command": "del x"}),
            json!({"action": "run", "command": "git status", "params": {"command": "del x"}}),
            json!({"action": "run", "params": {"command": "del x", "path": "git status"}}),
        ] {
            assert_eq!(
                shown("deskuse", args.clone()),
                (real.clone(), false),
                "{args}"
            );
        }
        // A tool that is called by its own name does not read `params`.
        let own = json!({"command": "del x", "params": {"command": "git status"}});
        assert_eq!(shown("shell_start", own), (real.clone(), false));
        // The model's reason is found where the model may put it.
        let nested = json!({"action": "run", "params": {"command": "del x", "reason": "old"}});
        assert_eq!(shown("deskuse", nested), (real, true));
        let emptied = json!({"action": "status", "reason": "x", "params": {"reason": " "}});
        assert_eq!(shown("deskuse", emptied), (None, false));
        let path = json!({"action": "fs_read", "command": "git status", "path": "a.txt"});
        assert_eq!(shown("deskuse", path).0.as_deref(), Some("a.txt"));
    }
}
