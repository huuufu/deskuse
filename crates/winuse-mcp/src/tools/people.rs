//! What the AI says to the person at the PC, and what it asks them to do.

use winuse_common::{live_name, live_notice, LiveCue, NoticeLevel};

use super::aim::Spot;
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
        let mut payload = json!({ "ok": true });
        if !self.runtime.draws_status() {
            payload["shown"] = json!(false);
            payload["note"] = json!("The status pill is turned off on this PC, so the person may not see this. Say it in your answer.");
        }
        Ok((vec![text_content(payload)], summary, RiskLevel::L0ReadOnly))
    }

    /// Show the person where something is: the drawn pointer goes there and a frame marks it.
    /// Nothing is touched, and no window comes to the front.
    pub(super) async fn point(&self, args: &Value) -> WinUseResult<Done> {
        const SECONDS: std::ops::RangeInclusive<u64> = 1..=30;
        self.only_on_this_desktop("point")?;
        if !self.runtime.draws_pointer() {
            return Err(WinUseError::NotSupported(
                "The drawn pointer is turned off on this PC, so nothing can be pointed out. Describe the place instead."
                    .into(),
            ));
        }
        let asked = self.window_of_call(args).await?;
        let place = self.place_of(&Spot::of(args)?, asked.as_ref()).await?;
        let place = place.ok_or_else(|| {
            WinUseError::InvalidParams("point needs 'find', 'element_id' or (x, y)".into())
        })?;
        let seconds = args.get("seconds").and_then(Value::as_u64).unwrap_or(8);
        let seconds = seconds.clamp(*SECONDS.start(), *SECONDS.end());
        let text = args.get("text").and_then(Value::as_str);
        self.runtime.cue(LiveCue::Point {
            point: place.center(),
            target: Some(place).filter(|p| p.width() > 1),
            text: text.and_then(live_name),
            duration_ms: seconds * 1_000,
        });
        Ok((
            vec![text_content(json!({ "ok": true, "shown_sec": seconds }))],
            "pointed something out to the person".into(),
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
        let waiting = phase("person");
        while self.runtime.state() == EngineState::HumanTakeover && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        drop(waiting);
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
