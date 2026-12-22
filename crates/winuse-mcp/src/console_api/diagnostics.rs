//! `GET /api/local/diagnostics`: what is worth knowing when something does not work, or is
//! slower than it should be.
//!
//! The report is made to be pasted into a public issue. It holds no window titles, no texts of
//! errors (they quote what was on the screen), no addresses, no paths and no word that a client
//! made up.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{json, Value};
use winuse_common::{ActionLogEntry, UtcTimestamp};

use crate::http_server::{last_mcp_request_sec, HttpAppState};
use crate::tools::is_known_action;

/// The newest errors in the report.
const RECENT_ERRORS: usize = 20;
/// A batch is the sum of its steps, which are in the log themselves.
const BATCH: &str = "batch";
/// Takes as long as the AI asked for.
const WAIT: &str = "wait";
/// Parts of an action in which it waited for the person, or for another server on the desktop.
const NOT_ITS_OWN: [&str; 3] = ["approval", "person", "turn"];

pub(super) fn report(st: &HttpAppState) -> Value {
    let rt = &st.runtime;
    let status = rt.guard_status();
    let guards = st.console.settings.running_guards();
    let overlay = &guards.overlay;
    let tunnel = rt.tunnel_detail();
    let (log, _) = rt.logged_actions(None, usize::MAX);
    let monitors: Vec<Value> = winuse_win32::list_monitors()
        .iter()
        .map(|m| {
            json!({
                "index": m.index,
                "rect": [m.rect.left, m.rect.top, m.rect.right, m.rect.bottom],
                "scale": m.scale_factor,
                "primary": m.is_primary
            })
        })
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "windows": {
            "build": winuse_win32::windows_build(),
            "remote_session": winuse_win32::is_remote_session()
        },
        "monitors": monitors,
        "guards": {
            "enabled": status.guards_enabled,
            "human_yield": status.guards_enabled && guards.enable_human_yield,
            "human_yield_cooldown_ms": guards.human_yield_cooldown_ms,
            "resume_after_idle_sec": guards.resume_after_idle_sec
        },
        // Whether the keys stop the AI; null while the guards are still starting.
        "hotkeys": {
            "ctrl_alt_f12": status.hotkey_registered,
            "ctrl_alt_pause": status.pause_hotkey_registered
        },
        "engine": { "state": rt.state(), "mode": rt.isolation_mode() },
        "overlay": {
            "enabled": status.guards_enabled,
            "pointer": overlay.pointer,
            "edges": guards.enable_amber_border,
            "status": overlay.status,
            "linger_sec": overlay.linger_sec,
            "motion": overlay.motion,
            "show_in_recordings": overlay.show_in_recordings
        },
        "clients": { "last_mcp_request_sec": last_mcp_request_sec(st) },
        "tunnel": { "provider": tunnel.provider, "phase": tunnel.phase },
        "latency": latency(&log),
        "recent_errors": recent_errors(&log)
    })
}

#[derive(Debug, PartialEq, Serialize)]
struct Latency {
    #[serde(flatten)]
    all: Percentiles,
    /// The most frequent action first.
    by_action: Vec<ActionLatency>,
}

#[derive(Debug, PartialEq, Serialize)]
struct ActionLatency {
    action: String,
    #[serde(flatten)]
    times: Percentiles,
}

#[derive(Debug, PartialEq, Serialize)]
struct Percentiles {
    count: usize,
    p50_ms: Option<f64>,
    p95_ms: Option<f64>,
}

impl Percentiles {
    fn of(mut ms: Vec<f64>) -> Self {
        ms.sort_by(f64::total_cmp);
        Self {
            count: ms.len(),
            p50_ms: nearest_rank(&ms, 50),
            p95_ms: nearest_rank(&ms, 95),
        }
    }
}

/// The smallest of the values that at least `percent` of them do not exceed. It is always a
/// time that was really measured, also when there are few.
fn nearest_rank(sorted: &[f64], percent: usize) -> Option<f64> {
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted.get(rank - 1).copied()
}

/// How long the actions of the log took that did what they were asked. One that is refused
/// returns at once and would make the rest look fast. The time in which an action waited for the
/// person or for another server is left out.
fn latency(log: &[ActionLogEntry]) -> Latency {
    let mut by_action: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for entry in log.iter().filter(|e| e.status == "ok") {
        let Some(action) = entry.action.as_deref() else {
            continue;
        };
        if [BATCH, WAIT].contains(&action) {
            continue;
        }
        let parts = entry.phases.iter();
        let waiting = parts.filter(|p| NOT_ITS_OWN.contains(&p.name.as_str()));
        let ms = entry.elapsed_ms - waiting.map(|p| p.ms).sum::<f64>();
        let ms = (ms.max(0.0) * 100.0).round() / 100.0;
        by_action.entry(action).or_default().push(ms);
    }
    let all = Percentiles::of(by_action.values().flatten().copied().collect());
    let mut by_action: Vec<ActionLatency> = by_action
        .into_iter()
        .map(|(action, ms)| ActionLatency {
            action: action.to_string(),
            times: Percentiles::of(ms),
        })
        .collect();
    by_action.sort_by_key(|a| std::cmp::Reverse(a.times.count));
    Latency { all, by_action }
}

#[derive(Debug, PartialEq, Serialize)]
struct RecentError {
    at: UtcTimestamp,
    action: String,
    code: String,
}

/// The newest errors by their code; `log` is newest first.
fn recent_errors(log: &[ActionLogEntry]) -> Vec<RecentError> {
    let failed = log.iter().filter(|e| e.status == "error");
    failed
        .filter_map(|entry| {
            let action = entry.action.clone()?;
            let code = match error_code(&entry.summary) {
                Some(code) => code.to_string(),
                // The step that failed says more, and it is in the log too.
                None if action == BATCH => return None,
                None => "FAILED".to_string(),
            };
            Some(RecentError {
                at: entry.timestamp,
                action: if is_known_action(&action) {
                    action
                } else {
                    "unknown".to_string()
                },
                code,
            })
        })
        .take(RECENT_ERRORS)
        .collect()
}

/// `POLICY_DENIED` of "POLICY_DENIED: ..."; the text after it stays here.
fn error_code(summary: &str) -> Option<&str> {
    let (code, _) = summary.split_once(':')?;
    let plain = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    (code.len() > 2 && code.len() <= 40 && code.chars().all(plain)).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::{ActionPhase, RiskLevel};

    fn entry(action: &str, ms: f64, status: &str, summary: &str) -> ActionLogEntry {
        ActionLogEntry {
            action: Some(action.to_string()),
            elapsed_ms: ms,
            status: status.to_string(),
            ..ActionLogEntry::event("deskuse", summary, RiskLevel::L1Low)
        }
    }

    /// The worked example of the nearest-rank method: five values, and the ranks 2, 3, 5.
    #[test]
    fn a_percentile_is_the_value_at_the_nearest_rank() {
        let five = [15.0, 20.0, 35.0, 40.0, 50.0];
        assert_eq!(nearest_rank(&five, 30), Some(20.0));
        assert_eq!(nearest_rank(&five, 40), Some(20.0));
        assert_eq!(nearest_rank(&five, 50), Some(35.0));
        assert_eq!(nearest_rank(&five, 100), Some(50.0));
        assert_eq!(nearest_rank(&[7.0], 50), Some(7.0));
        assert_eq!(nearest_rank(&[7.0], 95), Some(7.0));
        assert_eq!(nearest_rank(&[], 50), None);
        let hundred: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(nearest_rank(&hundred, 50), Some(50.0));
        assert_eq!(nearest_rank(&hundred, 95), Some(95.0));
        let twenty: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(nearest_rank(&twenty, 95), Some(19.0));
    }

    #[test]
    fn the_times_are_those_of_actions_that_were_done() {
        let mut asked = entry("shell_start", 30_100.0, "ok", "ran");
        asked.phases = [("approval", 29_000.0), ("turn", 1_000.0), ("focus", 5.0)]
            .map(|(name, ms)| ActionPhase {
                name: name.into(),
                ms,
            })
            .into();
        let log = [
            entry("click", 30.0, "ok", "clicked"),
            entry("click", 10.0, "ok", "clicked"),
            entry("click", 20.0, "ok", "clicked"),
            asked,
            // Not measured: a refusal, a wait, the sum of the steps, and an event.
            entry("click", 0.1, "error", "POLICY_DENIED: no"),
            entry("wait", 2_000.0, "ok", "waited"),
            entry("batch", 60.0, "ok", "3 steps"),
            ActionLogEntry::event("oauth_authorize", "signed in", RiskLevel::L2Medium),
        ];
        let times = latency(&log);
        assert_eq!(
            serde_json::to_value(&times).unwrap(),
            json!({
                "count": 4, "p50_ms": 20.0, "p95_ms": 100.0,
                "by_action": [
                    { "action": "click", "count": 3, "p50_ms": 20.0, "p95_ms": 30.0 },
                    { "action": "shell_start", "count": 1, "p50_ms": 100.0, "p95_ms": 100.0 }
                ]
            })
        );
        assert_eq!(
            serde_json::to_value(latency(&[])).unwrap(),
            json!({ "count": 0, "p50_ms": null, "p95_ms": null, "by_action": [] })
        );
    }

    #[test]
    fn an_error_is_reported_by_its_code_alone() {
        let secret = "C:\\Users\\Alice\\letter to Bob.docx";
        let log = [
            entry("fs_read", 1.0, "error", &format!("IO_ERROR: {secret}")),
            entry("batch", 9.0, "error", &format!("batch stopped at {secret}")),
            entry("click", 1.0, "error", &format!("step 2 failed: {secret}")),
            entry("batch", 1.0, "error", "INVALID_PARAMS: no steps"),
            entry("click", 1.0, "ok", "clicked"),
            // The client asked for an action of this name.
            entry("bob_smith_salary", 0.1, "error", "INVALID_PARAMS: no"),
        ];
        let errors = recent_errors(&log);
        let short: Vec<_> = errors
            .iter()
            .map(|e| (e.action.as_str(), e.code.as_str()))
            .collect();
        assert_eq!(
            short,
            [
                ("fs_read", "IO_ERROR"),
                ("click", "FAILED"),
                ("batch", "INVALID_PARAMS"),
                ("unknown", "INVALID_PARAMS")
            ]
        );
        for name in ["click", "focus_window", "shell_start", "chrome_javascript"] {
            assert!(is_known_action(name), "{name}");
        }
        let many = vec![entry("click", 1.0, "error", "TIMEOUT: x"); 30];
        assert_eq!(recent_errors(&many).len(), RECENT_ERRORS);
        for text in ["Alice: x", "A: x", ": x", "no code", "MY SECRET: x"] {
            assert_eq!(error_code(text), None, "{text}");
        }
    }
}
