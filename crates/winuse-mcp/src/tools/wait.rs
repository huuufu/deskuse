//! Waits for something to happen instead of for a while.
//!
//! The screen says when it is worth looking again: a check follows the next change, and
//! without one it comes a few times per second.

use super::desktop::Done;
use super::find::Wanted;
use super::*;

/// Longest and shortest time to wait for something.
const TIMEOUT_MS: std::ops::RangeInclusive<u64> = 300..=30_000;
const TIMEOUT_DEFAULT_MS: u64 = 8_000;
/// Longest wait for a fixed time.
const SLEEP_MAX_MS: u64 = 15_000;
/// Without a change for this long, the screen is at rest.
const REST_MS: u64 = 600;
/// A check comes at least this often, also when no change was seen: a window behind others
/// changes unseen.
const LOOK_AGAIN: Duration = Duration::from_millis(400);

/// What a call waits for.
#[derive(Debug, Clone, PartialEq)]
enum Goal {
    Time(u64),
    /// A window with this in its title opens, or closes.
    Window {
        title: String,
        gone: bool,
    },
    /// A control or a text is there, or not there any more.
    Control {
        wanted: Wanted,
        gone: bool,
    },
    /// Something on the screen looks different.
    Change,
    /// Nothing on the screen has changed for this long.
    Rest(u64),
}

impl Goal {
    fn of(args: &Value) -> WinUseResult<Self> {
        let gone = args.get("gone").and_then(Value::as_bool).unwrap_or(false);
        let ms = args.get("ms").and_then(Value::as_u64);
        if let Some(wanted) = Wanted::of(args, "")? {
            return Ok(Self::Control { wanted, gone });
        }
        if let Some(title) = args.get("wait_for_window_title").and_then(Value::as_str) {
            if title.trim().is_empty() {
                return Err(WinUseError::InvalidParams(
                    "'wait_for_window_title' cannot be empty".into(),
                ));
            }
            return Ok(Self::Window {
                title: title.to_string(),
                gone,
            });
        }
        match args.get("until").and_then(Value::as_str) {
            None => Ok(Self::Time(ms.unwrap_or(800).clamp(50, SLEEP_MAX_MS))),
            Some("change") => Ok(Self::Change),
            Some("rest") => Ok(Self::Rest(ms.unwrap_or(REST_MS).clamp(100, 5_000))),
            Some(other) => Err(WinUseError::InvalidParams(format!(
                "unknown until '{}' (expected \"change\" or \"rest\"; for a text or a control use 'find')",
                truncate(other, 40)
            ))),
        }
    }

    /// For messages: what did not happen in time.
    fn missed(&self) -> String {
        match self {
            Self::Time(_) => "the time did not pass".into(),
            Self::Window { title, gone: false } => format!("no window with '{title}' in its title"),
            Self::Window { title, gone: true } => {
                format!("a window with '{title}' in its title is still open")
            }
            Self::Control {
                wanted,
                gone: false,
            } => format!("nothing says {}", wanted.describe()),
            Self::Control { wanted, gone: true } => format!("{} is still there", wanted.describe()),
            Self::Change => "nothing changed on the screen".into(),
            Self::Rest(ms) => format!("the screen was never still for {ms} ms"),
        }
    }
}

impl ToolRegistry {
    /// Wait for a time, a window, a control, a text, a change, or for the screen to be still.
    pub(super) async fn wait(&self, args: &Value) -> WinUseResult<Done> {
        let shown = Shown::start(&self.runtime, LiveAction::Wait);
        let goal = Goal::of(args)?;
        let started = Instant::now();
        let timeout = args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(TIMEOUT_DEFAULT_MS)
            .clamp(*TIMEOUT_MS.start(), *TIMEOUT_MS.end());
        let until = started + Duration::from_millis(timeout);
        let window = match &goal {
            Goal::Time(_) | Goal::Window { .. } => None,
            _ => self.window_of_call(args).await?,
        };
        let hwnd = window.as_ref().map(|w| w.hwnd);

        // Whether it happened, and what the answer says about it.
        let (reached, about) = match &goal {
            Goal::Time(ms) => {
                self.sleep(*ms).await?;
                (true, json!({}))
            }
            Goal::Window { .. } | Goal::Control { .. } => {
                let found = self.check_until(&goal, window.as_ref(), until).await?;
                (found.is_some(), found.unwrap_or(Value::Null))
            }
            Goal::Change => {
                self.before_action().await;
                (self.next_look(window.as_ref(), until).await?, json!({}))
            }
            Goal::Rest(ms) => (
                self.wait_for_rest(window.as_ref(), *ms, until).await?,
                json!({}),
            ),
        };
        self.runtime.ensure_can_act()?;
        let waited_ms = started.elapsed().as_millis() as u64;
        if !reached {
            return Err(WinUseError::Timeout(format!(
                "Waited {:.1} s: {}. Call observe to see what is there instead.",
                waited_ms as f64 / 1_000.0,
                goal.missed()
            )));
        }
        let mut payload = json!({ "waited_ms": waited_ms });
        let for_something = !matches!(goal, Goal::Time(_));
        if for_something {
            payload["matched"] = json!(true);
        }
        if let (Some(payload), Value::Object(about)) = (payload.as_object_mut(), about) {
            payload.extend(about);
        }
        let content = self
            .finalize_gui_result(
                args,
                payload,
                None,
                hwnd,
                for_something.then_some(Patience::BetweenSteps),
                for_something,
            )
            .await;
        shown.done();
        let summary = match &goal {
            Goal::Time(_) => format!("waited {waited_ms}ms"),
            _ => format!("waited {waited_ms}ms until it happened"),
        };
        Ok((content, summary, RiskLevel::L0ReadOnly))
    }

    /// A fixed time, which a stop ends early.
    async fn sleep(&self, ms: u64) -> WinUseResult<()> {
        let until = Instant::now() + Duration::from_millis(ms);
        loop {
            self.runtime.ensure_can_act()?;
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            tokio::time::sleep(left.min(Duration::from_millis(100))).await;
        }
    }

    /// Wait for the next change on the screen, but not beyond `until`. False when none came.
    async fn next_look(&self, window: Option<&WindowInfo>, until: Instant) -> WinUseResult<bool> {
        let left = until.saturating_duration_since(Instant::now());
        let mut seen = None;
        if self.is_host_desktop() {
            let region = match window {
                Some(window) => get_window_info(window.hwnd).map_or(window.rect, |w| w.rect),
                None => self.region_of(None),
            };
            let runtime = Arc::clone(&self.runtime);
            seen = tokio::task::spawn_blocking(move || {
                wait_for_change(region, left, || runtime.ensure_can_act().is_ok())
            })
            .await
            .ok()
            .flatten();
        }
        self.runtime.ensure_can_act()?;
        match seen {
            Some(changed) => Ok(changed),
            // Changes cannot be watched here.
            None => {
                tokio::time::sleep(left.min(Duration::from_millis(150))).await;
                Ok(false)
            }
        }
    }

    /// Check until it is so: after every change on the screen, and now and then without one. A
    /// program is not kept busy with questions more than half of the time.
    async fn check_until(
        &self,
        goal: &Goal,
        window: Option<&WindowInfo>,
        until: Instant,
    ) -> WinUseResult<Option<Value>> {
        self.before_action().await;
        loop {
            let asked = Instant::now();
            let found = match goal {
                Goal::Window { title, gone } => self.window_is_there(title, *gone).await?,
                Goal::Control { wanted, gone } => {
                    self.control_is_there(window, wanted, *gone).await?
                }
                _ => None,
            };
            if found.is_some() || Instant::now() >= until {
                return Ok(found);
            }
            let pause = asked.elapsed().clamp(Duration::from_millis(30), LOOK_AGAIN);
            tokio::time::sleep(pause).await;
            let next = (Instant::now() + LOOK_AGAIN).min(until);
            self.next_look(window, next).await?;
        }
    }

    /// Whether a window with this title is there (or, for `gone`, is not). With it, what the
    /// answer says about the window.
    async fn window_is_there(&self, title: &str, gone: bool) -> WinUseResult<Option<Value>> {
        let needle = title.to_ascii_lowercase();
        let windows = self.isolation.active().list_windows().await?;
        // Matched against what the result shows: a sensitive window has no title for this
        // purpose, and other titles are matched after scrubbing. Otherwise "matched: true"
        // would confirm a guess about a title that is masked everywhere else.
        let window = windows
            .into_iter()
            .find(|w| self.wait_title_matches(w, &needle));
        Ok(match (window, gone) {
            (Some(w), false) => Some(json!({
                "hwnd": w.hwnd,
                "title": self.safe_window_title(&w),
                "process_name": w.process_name,
                "is_responding": w.is_responding
            })),
            (None, true) => Some(json!({})),
            _ => None,
        })
    }

    /// The same for a control or a text.
    async fn control_is_there(
        &self,
        asked: Option<&WindowInfo>,
        wanted: &Wanted,
        gone: bool,
    ) -> WinUseResult<Option<Value>> {
        // Without a window in the call it is the one in front, which may be another one by
        // now: a dialog has opened.
        let window = self.window_to_search(asked)?;
        let in_front = get_foreground_window_info().is_some_and(|w| w.hwnd == window.hwnd);
        let fits = self.look_for(&window, wanted, in_front).await?;
        Ok(match (fits.all.into_iter().next(), gone) {
            (Some(el), false) => Some(json!({
                "hit": { "type": el.control_type, "name": truncate(&el.name, 80) }
            })),
            (None, true) => Some(json!({})),
            _ => None,
        })
    }

    /// Wait until nothing has changed for `ms`.
    async fn wait_for_rest(
        &self,
        window: Option<&WindowInfo>,
        ms: u64,
        until: Instant,
    ) -> WinUseResult<bool> {
        self.before_action().await;
        loop {
            let still = Instant::now() + Duration::from_millis(ms);
            if still > until {
                return Ok(false);
            }
            let started = Instant::now();
            if !self.next_look(window, still).await? {
                // Where changes cannot be watched, the time has to do.
                let left = Duration::from_millis(ms).saturating_sub(started.elapsed());
                tokio::time::sleep(left).await;
                return Ok(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_has_one_goal() {
        let goal = |args: Value| Goal::of(&args).unwrap();
        assert_eq!(goal(json!({})), Goal::Time(800));
        assert_eq!(goal(json!({"ms": 1})), Goal::Time(50));
        assert_eq!(goal(json!({"ms": 99_000})), Goal::Time(SLEEP_MAX_MS));
        assert_eq!(
            goal(json!({"wait_for_window_title": "Save As", "gone": true, "ms": 5})),
            Goal::Window {
                title: "Save As".into(),
                gone: true
            }
        );
        assert_eq!(goal(json!({"until": "change"})), Goal::Change);
        assert_eq!(goal(json!({"until": "rest"})), Goal::Rest(REST_MS));
        assert_eq!(
            goal(json!({"until": "rest", "ms": 1_500})),
            Goal::Rest(1_500)
        );
        let done = goal(json!({"find": "Done", "role": "button"}));
        assert!(matches!(&done, Goal::Control { gone: false, .. }));
        assert_eq!(done.missed(), "nothing says 'Done' (Button/SplitButton)");
        for odd in [
            json!({"until": "tomorrow"}),
            json!({"find": ""}),
            json!({"wait_for_window_title": " "}),
        ] {
            assert!(Goal::of(&odd).is_err(), "{odd}");
        }
    }
}
