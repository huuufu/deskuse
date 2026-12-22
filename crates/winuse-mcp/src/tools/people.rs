//! What the AI says to the person at the PC, and what it asks them to do.

use winuse_common::{live_notice, LiveCue, NoticeLevel};

use super::desktop::Done;
use super::*;

/// Longest time a request waits for the person to give control back.
const ANSWER_MAX: Duration = Duration::from_secs(600);

impl ToolRegistry {
    /// Show a line in the status pill, for example how far a longer task is.
    pub(super) fn notify(&self, args: &Value) -> WinUseResult<Done> {
        let text = args.get("text").and_then(Value::as_str);
        let text = text.and_then(live_notice).ok_or_else(|| {
            WinUseError::InvalidParams("notify needs 'text': one short line for the person".into())
        })?;
        let level = match args.get("level").and_then(Value::as_str) {
            None | Some("info") => NoticeLevel::Info,
            Some("success") => NoticeLevel::Success,
            Some("attention") => NoticeLevel::Attention,
            Some(other) => {
                return Err(WinUseError::InvalidParams(format!(
                    "unknown level '{}' (expected \"info\", \"success\" or \"attention\")",
                    truncate(other, 40)
                )))
            }
        };
        let summary = format!("told the person: {text}");
        self.runtime.cue(LiveCue::Notice { level, text });
        Ok((
            vec![text_content(json!({ "ok": true }))],
            summary,
            RiskLevel::L0ReadOnly,
        ))
    }

    /// Hand control to the person. With `timeout_ms`, wait for them to give it back.
    pub(super) async fn request_human(&self, args: &Value) -> WinUseResult<Done> {
        // `prompt` is optional: asking for a human must never fail on a missing text.
        let prompt = args
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .unwrap_or(DEFAULT_HUMAN_PROMPT);
        let patience = args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .map_or(Duration::ZERO, Duration::from_millis)
            .min(ANSWER_MAX);
        self.runtime.hand_over(prompt);
        let until = Instant::now() + patience;
        while self.runtime.state() == EngineState::HumanTakeover && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let asked = format!("requested human intervention: {}", truncate(prompt, 80));
        match self.runtime.state() {
            EngineState::HumanTakeover => Ok((
                vec![text_content(json!({
                    "status": "WAITING_FOR_HUMAN",
                    "prompt": prompt,
                    "instruction": "Human takeover enabled. Tell the user clearly what they need to do, and wait for their reply before calling desktop tools again."
                }))],
                asked,
                RiskLevel::L0ReadOnly,
            )),
            EngineState::EmergencyStopped => Err(WinUseError::EmergencyStopped),
            _ => Ok((
                vec![text_content(json!({
                    "status": "RESUMED",
                    "prompt": prompt,
                    "instruction": "The person has given control back. The screen has changed: call observe, check that what you asked for is done, then go on."
                }))],
                format!("{asked}; control is back"),
                RiskLevel::L0ReadOnly,
            )),
        }
    }
}
