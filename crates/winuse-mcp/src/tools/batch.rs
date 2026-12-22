//! Several actions in one call.
//!
//! A step often needs what the one before it has opened. So the screen is given a moment to
//! react between two steps, and no more than it needs.

use super::*;

/// Most steps of one batch.
pub(super) const STEPS_MAX: usize = 50;
/// How much of a step's text goes into the report.
const PREVIEW_CHARS: usize = 500;

/// Whether an action changes what is on the screen, so that the next step has to wait for it.
fn acts_on_the_screen(action: &str) -> bool {
    matches!(
        action,
        "click"
            | "move"
            | "type"
            | "hotkey"
            | "scroll"
            | "drag"
            | "focus_window"
            | "window_control"
            | "launch_app"
    )
}

/// Whether an action depends on what is on the screen now.
fn needs_the_screen(action: &str) -> bool {
    let looks = matches!(
        action,
        "observe" | "find" | "read" | "zoom" | "point" | "list_windows"
    );
    looks || acts_on_the_screen(action)
}

/// How long the effect of an action is waited for before `next`; `None`: not at all.
fn patience_before(next: &Value) -> Option<Patience> {
    let action = action_name("deskuse", next);
    if action == "clipboard" && !step_only_reads(next) {
        // The program may not have fetched yet what it was told to paste.
        return Some(Patience::AfterClick);
    }
    needs_the_screen(&action).then_some(Patience::BetweenSteps)
}

/// Where a step works, for the picture in the answer: the arguments of the batch do not tell. A
/// step can name a window of its own, and one that was to stay in the background can have needed
/// the front.
#[derive(Debug, Clone, Default, PartialEq)]
struct Place {
    /// In a window that stays where it is.
    behind: bool,
    hwnd: Option<isize>,
    /// The window by its name, where nobody had to look up which one it is.
    called: Option<String>,
    /// The step has got as far as its window.
    reached: bool,
    /// The step changes nothing, and takes no window to the front.
    only_looks: bool,
}

tokio::task_local! {
    /// What the step that runs now has said about its place.
    static NOTED: std::cell::RefCell<Option<Place>>;
}

fn note(place: Place) {
    // Outside of a batch nobody wants to know.
    let _ = NOTED.try_with(|noted| *noted.borrow_mut() = Some(place));
}

/// A tool is going to be used with these arguments.
pub(super) fn note_step(tool: &str, args: &Value, behind: bool) {
    let mut place = Place::named_in(args, behind);
    let action = tool.strip_prefix("desktop_").unwrap_or(tool);
    place.only_looks = match action {
        "find" | "read" | "zoom" | "point" | "wait" => true,
        // Without a window it is a look at the whole screen.
        "observe" => place.called.is_none() && place.hwnd.is_some(),
        _ => false,
    };
    let shows = match action {
        // Without a window of its own it waits for what the step before it has done.
        "wait" => place.hwnd.is_some() || place.called.is_some(),
        "list_windows" => false,
        action => needs_the_screen(action),
    };
    if shows {
        note(place);
    }
}

/// The action works with this window.
pub(super) fn note_place(behind: bool, hwnd: isize) {
    let step = NOTED.try_with(|noted| noted.borrow_mut().take());
    note(Place {
        behind,
        hwnd: Some(hwnd),
        reached: true,
        ..step.ok().flatten().unwrap_or_default()
    });
}

impl Place {
    fn named_in(args: &Value, behind: bool) -> Self {
        Self {
            behind,
            hwnd: arg_hwnd(args),
            called: text_arg(args, "target_window").map(str::to_string),
            ..Self::default()
        }
    }

    /// What counts after another step: its place, when it had one.
    fn then(self, step: Option<Self>, worked: bool) -> Self {
        match step {
            // Nothing is to be seen of it: there is no such window, or the person was typing.
            Some(step) if !worked && !step.reached => self,
            // Without a window of its own it has looked at the one in front, or at the last one.
            Some(step) if step.only_looks && step.hwnd.is_none() && step.called.is_none() => self,
            // To look at a window does not bring it out from behind the others.
            Some(step) if step.only_looks => Self {
                behind: step.behind || self.behind,
                ..step
            },
            step => step.unwrap_or(self),
        }
    }

    /// The arguments of a batch that has ended here.
    fn put_into(&self, args: &Value) -> Value {
        let mut args = args.clone();
        args["background"] = json!(self.behind);
        if let Some(called) = &self.called {
            args["target_window"] = json!(called);
        }
        args
    }
}

/// What to do when a step fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnFail {
    Stop,
    Continue,
}

impl OnFail {
    fn of(step: &Value) -> WinUseResult<Self> {
        match step.get("on_fail").and_then(Value::as_str) {
            None | Some("stop") => Ok(Self::Stop),
            Some("continue") => Ok(Self::Continue),
            Some(other) => Err(WinUseError::InvalidParams(format!(
                "unknown on_fail '{}' (expected \"stop\" or \"continue\")",
                truncate(other, 40)
            ))),
        }
    }
}

impl ToolRegistry {
    pub(super) async fn dispatch_batch(&self, args: &Value) -> WinUseResult<DispatchOutput> {
        let (args, keep) = self.batch_to_run(args)?;
        if keep.is_some() && self.runtime.is_look_only() {
            // It would take the place of one the person has.
            return Err(WinUseError::LookOnly);
        }
        let args = &args;
        let steps = &steps_to_run(args)?;
        // Every step finds out by itself; this is for a picture when none of them shows a place.
        let preferred = self.as_preferred("batch", args);
        let args = preferred.as_ref().unwrap_or(args);
        let mut place = Place::named_in(args, self.stays_behind(args));
        let mut desktop = self.desktop(steps.iter().any(step_needs_turn)).await?;
        self.runtime.ensure_can_act()?;
        // Stopping and resuming between two steps voids the rest: the person did not stop
        // the AI to have it go on where it was.
        let mut generation = self.runtime.stop_generation();

        let mut report: Vec<Value> = Vec::with_capacity(steps.len());
        let mut failures = 0usize;
        // Whether something was done that the screen may still react to.
        let mut acted = false;
        // What was on the clipboard before the first step that may put something there.
        let mut clipboard = None;

        for (index, step) in steps.iter().enumerate() {
            let number = index + 1;
            let asked = step.get("action").and_then(Value::as_str).unwrap_or("");
            let action = action_name("deskuse", step);

            let trace = Trace::begin(&self.runtime, "deskuse", step);
            let mut old_clipboard = false;
            if action == "clipboard" {
                let before = clipboard.take().filter(|_| step_only_reads(step));
                if let Some(before) = before {
                    old_clipboard = !self.wait_for_the_clipboard(before).await;
                }
            } else if clipboard.is_none() && acts_on_the_screen(&action) && self.is_host_desktop() {
                clipboard = Some(clipboard_number());
            }
            if action == "request_human" {
                // It may take the person ten minutes. The other servers go on meanwhile.
                desktop.turn = None;
            }
            let run = async {
                if desktop.turn.is_none() && step_needs_turn(step) {
                    desktop.turn = self.turn_among_servers().await?;
                }
                self.runtime.ensure_may_go_on()?;
                if self.runtime.stop_generation() != generation {
                    return Err(WinUseError::UserControlYielded {
                        reason: "the person stopped the AI during this batch".into(),
                    });
                }
                Box::pin(self.dispatch_unified(step, true)).await
            };
            let run = NOTED.scope(Default::default(), async {
                let outcome = run.await;
                (outcome, NOTED.with(|noted| noted.take()))
            });
            let (outcome, noted) = trace.run(run).await;
            place = place.then(noted, outcome.as_ref().is_ok_and(|out| !out.is_error));
            let tool = format!("batch:{asked}");
            let mut entry = json!({ "step": number, "action": asked });
            let failure = match outcome {
                Ok(out) if !out.is_error => {
                    if action == "request_human" && self.runtime.ensure_can_act().is_ok() {
                        // The person was in control because the AI had asked for it, and they
                        // have given control back.
                        generation = self.runtime.stop_generation();
                    }
                    acted |= !step_only_reads(step);
                    entry["ok"] = json!(true);
                    entry["summary"] = json!(out.summary);
                    if let Some(text) = extract_text_preview(&out.content, PREVIEW_CHARS) {
                        entry["output"] = json!(text);
                    }
                    if old_clipboard {
                        entry["note"] = json!("Nothing new came on the clipboard, so this was on it before the steps above.");
                    }
                    let done = trace.entry(tool, out.summary, true, Some(out.risk), None);
                    self.runtime.log_action(done);
                    None
                }
                Ok(out) => {
                    let why = out.error_detail.unwrap_or(out.summary);
                    let line = format!("step {number} failed: {}", truncate(&why, 120));
                    let done = trace.entry(tool, line, false, Some(out.risk), Some(why.clone()));
                    self.runtime.log_action(done);
                    Some((None, why))
                }
                Err(e) => {
                    let (code, why) = (e.code(), self.safe_error(&e));
                    if let Some(screen) = e.screen_text() {
                        entry["screen"] = json!(self.policy.redact_text(screen));
                    }
                    let line = error_summary(code, &why);
                    let done = trace.entry(tool, line, false, None, Some(why.clone()));
                    self.runtime.log_action(done);
                    Some((Some(code), why))
                }
            };

            if let Some((code, why)) = failure {
                entry["ok"] = json!(false);
                if let Some(code) = code {
                    entry["error_code"] = json!(code);
                }
                entry["error"] = json!(why);
                report.push(entry);
                failures += 1;
                // Whoever is in control now decides; no step may go on against that.
                let still_in_control = self.runtime.ensure_may_go_on().is_ok()
                    && self.runtime.stop_generation() == generation;
                if still_in_control && OnFail::of(step)? == OnFail::Continue {
                    continue;
                }
                let end = End {
                    shows: Shows::of(&steps[..number]),
                    place,
                    patience: patience_after(acted),
                };
                return Ok(self
                    .batch_stopped(args, number, asked, code, why, report, end)
                    .await);
            }
            report.push(entry);

            let Some(next) = steps.get(index + 1) else {
                continue;
            };
            let waits_itself = step.get("wait_after_ms").is_some();
            if let Some(patience) = patience_before(next).filter(|_| !waits_itself) {
                if !acts_on_the_screen(&action) {
                    // Nothing to wait for.
                } else if place.behind && self.worked_behind() {
                    self.settle_behind(patience).await;
                } else {
                    self.settle(place.hwnd, patience).await;
                }
            }
        }

        let count = report.len();
        let mut payload = json!({
            "ok": failures == 0,
            "completed_steps": count - failures,
            "steps": report
        });
        if failures > 0 {
            payload["failed_steps"] = json!(failures);
        }
        if let Some(recipe) = keep {
            if failures > 0 {
                payload["note"] = json!("Not kept as a recipe: not every step worked.");
            } else if let Err(e) = self.recipes().save(&recipe) {
                // The steps have been carried out. An error would have them done again.
                let why = self.safe_error(&e);
                payload["note"] = json!(format!("Not kept as a recipe: {why}"));
            } else {
                payload["saved_as"] = json!(recipe.name);
            }
        }
        let end = End {
            shows: Shows::of(steps),
            place,
            patience: patience_after(acted),
        };
        let content = self.batch_answer(args, payload, end).await;
        Ok(DispatchOutput::ok(
            content,
            match failures {
                0 => format!("batch executed {count} steps"),
                _ => format!("batch executed {count} steps, {failures} failed"),
            },
            RiskLevel::L2Medium,
        ))
    }

    /// Wait for what the last steps have copied. Programs take their time for it, and until
    /// then the clipboard has what was on it `before`. False when nothing new comes.
    async fn wait_for_the_clipboard(&self, before: u32) -> bool {
        const LONGEST: Duration = Duration::from_secs(1);
        let until = Instant::now() + LONGEST;
        while clipboard_number() == before {
            if Instant::now() >= until || self.runtime.ensure_may_go_on().is_err() {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        true
    }

    /// What a batch answers, with a picture of what its last step has led to.
    async fn batch_answer(&self, args: &Value, payload: Value, end: End<'_>) -> Vec<Value> {
        let wanted = args.get("return_screenshot").and_then(Value::as_bool);
        let tab = match end.shows {
            Shows::Page(tab) => tab,
            // Which window the person uses has nothing to do with files and commands.
            Shows::Nothing if wanted != Some(true) => return vec![self.chrome_wrapped(&payload)],
            _ => {
                let (args, patience) = (end.place.put_into(args), Some(end.patience));
                return self
                    .finalize_gui_result(&args, payload, None, end.place.hwnd, patience, true)
                    .await;
            }
        };
        let mut content = vec![self.chrome_wrapped(&payload)];
        if wanted != Some(false) && self.runtime.ensure_can_act().is_ok() {
            match self.chrome_picture_of(tab).await {
                Ok(mut picture) => content.append(&mut picture),
                Err(e) => content.push(text_content(json!({
                    "screenshot_error": self.safe_error(&e)
                }))),
            }
        }
        content
    }

    /// The answer when a batch ends before its last step.
    #[allow(clippy::too_many_arguments)]
    async fn batch_stopped(
        &self,
        args: &Value,
        number: usize,
        action: &str,
        code: Option<&'static str>,
        why: String,
        report: Vec<Value>,
        end: End<'_>,
    ) -> DispatchOutput {
        let done = report.iter().filter(|s| s["ok"] == true).count();
        let mut payload = json!({
            "ok": false,
            "completed_steps": done,
            "failed_step": number,
            "error": why,
            "steps": report
        });
        if let Some(code) = code {
            payload["error_code"] = json!(code);
        }
        // The person used the PC in the middle of it. When they stop, the call can still end
        // with a picture of where things stand now.
        if code == Some("USER_CONTROL") && self.wait_until_control_returns().await {
            payload["control"] = json!("returned");
            payload["hint"] = json!(CONTROL_RETURNED_HINT);
        }
        let content = self.batch_answer(args, payload, end).await;
        DispatchOutput::err_with_content(
            content,
            format!("batch stopped at step {number} ({action}): {why}"),
            RiskLevel::L2Medium,
            why,
        )
    }
}

/// Where the last step has led that shows anything at all.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shows<'a> {
    Screen,
    /// A tab in Chrome, by its number.
    Page(&'a Value),
    /// Only files, commands and the like.
    Nothing,
}

impl<'a> Shows<'a> {
    fn of(done: &'a [Value]) -> Self {
        let shows = |step: &'a Value| {
            let action = action_name("deskuse", step);
            if action.starts_with("chrome_") {
                return step.get("tab_id").map(Self::Page);
            }
            let screen =
                needs_the_screen(&action) || matches!(action.as_str(), "wait" | "clipboard");
            screen.then_some(Self::Screen)
        };
        done.iter().rev().find_map(shows).unwrap_or(Self::Nothing)
    }
}

/// What the answer of a batch needs to know about its end.
struct End<'a> {
    shows: Shows<'a>,
    place: Place,
    patience: Patience,
}

/// The name of the tool that a step is for.
fn tool_of(step: &Value) -> String {
    let action = step.get("action").and_then(Value::as_str).unwrap_or("");
    map_unified_action_name(&action.trim().to_ascii_lowercase()).to_string()
}

fn step_needs_turn(step: &Value) -> bool {
    needs_turn(&tool_of(step), step)
}

fn step_only_reads(step: &Value) -> bool {
    let tool = tool_of(step);
    let args = as_the_tool_takes_them(&tool, merge_unified_args(step));
    args.is_ok_and(|args| only_reads(&tool, &args))
}

/// How long the screen is waited for at the end. After steps that only read, nothing is still
/// to come of them.
fn patience_after(acted: bool) -> Patience {
    match acted {
        true => Patience::AfterClick,
        false => Patience::BetweenSteps,
    }
}

/// The steps of a batch as they are carried out: with the window, the tab and the reason of the
/// batch where a step has none of its own.
fn steps_to_run(args: &Value) -> WinUseResult<Vec<Value>> {
    let hwnd = arg_hwnd(args);
    let window = text_arg(args, "target_window");
    let reason = text_arg(args, "reason");
    let background = args.get("background").filter(|v| v.is_boolean());
    let tab = args.get("tab_id").filter(|v| !v.is_null());
    let with_the_rest = |step: &Value| {
        let mut step = merge_unified_args(step);
        let own_window = arg_hwnd(&step).is_some() || text_arg(&step, "target_window").is_some();
        let own_reason = text_arg(&step, "reason").is_some();
        if let Some(map) = step.as_object_mut() {
            // One picture at the end is enough.
            map.entry("return_screenshot").or_insert(json!(false));
            if let Some(background) = background {
                map.entry("background").or_insert(background.clone());
            }
            if let Some(tab) = tab {
                map.entry("tab_id").or_insert(tab.clone());
            }
            match (hwnd, window) {
                _ if own_window => {}
                (Some(hwnd), _) => {
                    map.insert("hwnd".into(), json!(hwnd));
                }
                (None, Some(window)) => {
                    map.insert("target_window".into(), json!(window));
                }
                (None, None) => {}
            }
            if let (false, Some(reason)) = (own_reason, reason) {
                map.insert("reason".into(), json!(reason));
            }
        }
        step
    };
    Ok(check_steps(args)?.iter().map(with_the_rest).collect())
}

/// The steps of a batch, checked before the first one runs.
pub(super) fn check_steps(args: &Value) -> WinUseResult<&Vec<Value>> {
    let invalid = |why: String| Err(WinUseError::InvalidParams(why));
    let Some(steps) = args.get("steps").and_then(Value::as_array) else {
        return invalid("batch action requires 'steps' array".into());
    };
    if steps.is_empty() {
        return invalid("batch 'steps' cannot be empty".into());
    }
    if steps.len() > STEPS_MAX {
        return invalid(format!("batch supports at most {STEPS_MAX} steps per call"));
    }
    for (index, step) in steps.iter().enumerate() {
        let number = index + 1;
        if !step.is_object() {
            return invalid(format!("step {number} is not an object"));
        }
        if action_name("deskuse", step) == "batch" {
            return invalid(format!("step {number} cannot be nested 'batch'"));
        }
        OnFail::of(step)?;
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_is_checked_before_its_first_step_runs() {
        let why = |args: Value| check_steps(&args).unwrap_err().to_string();
        assert!(why(json!({})).contains("requires 'steps'"));
        assert!(why(json!({"steps": []})).contains("cannot be empty"));
        let step = json!({"action": "status"});
        let many = vec![step.clone(); STEPS_MAX + 1];
        assert!(why(json!({ "steps": many })).contains("at most 50"));
        assert!(why(json!({"steps": [step, "click"]})).contains("step 2 is not an object"));
        let nested = json!({"steps": [step, {"action": "Batch", "steps": []}]});
        assert!(why(nested).contains("step 2 cannot be nested 'batch'"));
        let odd = json!({"steps": [{"action": "click", "on_fail": "retry"}]});
        assert!(why(odd).contains("unknown on_fail 'retry'"));
        assert_eq!(check_steps(&json!({"steps": [step]})).unwrap().len(), 1);
    }

    /// The other servers on the desktop wait for a batch that touches it, whatever the step is
    /// called and wherever its window is named.
    #[test]
    fn a_step_has_what_the_batch_says_and_waits_for_the_others() {
        let turn = |batch: Value| steps_to_run(&batch).unwrap().iter().any(step_needs_turn);
        assert!(turn(json!({"steps": [{"action": "Focus", "hwnd": 5}]})));
        assert!(turn(
            json!({"steps": [{"action": "clipboard", "text": "x"}]})
        ));
        assert!(!turn(
            json!({"steps": [{"action": "observe"}, {"action": "find"}]})
        ));
        // An observe that brings a window to the front.
        let inside =
            json!({"steps": [{"action": "observe", "params": {"target_window": "Notes"}}]});
        assert!(turn(inside));
        let batch = |own: Value| {
            let batch = json!({"target_window": "Notes", "reason": "to save it", "steps": [own]});
            steps_to_run(&batch).unwrap().remove(0)
        };
        assert!(step_needs_turn(&batch(json!({"action": "observe"}))));
        let step = batch(json!({"action": "click", "reason": " "}));
        assert_eq!(step["target_window"], "Notes");
        assert_eq!(step["reason"], "to save it");
        assert_eq!(step["return_screenshot"], false);
        let own = batch(json!({"action": "click", "params": {"hwnd": 7, "reason": "mine"}}));
        assert_eq!((&own["hwnd"], &own["reason"]), (&json!(7), &json!("mine")));
        assert!(own.get("target_window").is_none());
    }

    /// A form in a page was filled in with one call, and a picture of the whole desktop came
    /// with the answer. So it did after steps that only read files.
    #[test]
    fn the_picture_shows_what_the_last_step_has_led_to() {
        let steps = |steps: Value| steps_to_run(&json!({ "tab_id": 7, "steps": steps })).unwrap();
        let form = steps(json!([
            {"action": "chrome_form_input", "ref": "e4", "value": "Ada"},
            {"action": "chrome_click", "ref": "e9", "tab_id": 8},
            {"action": "fs_list", "path": "C:\\"},
        ]));
        assert_eq!(form[0]["tab_id"], 7);
        assert_eq!(Shows::of(&form[..1]), Shows::Page(&json!(7)));
        assert_eq!(Shows::of(&form), Shows::Page(&json!(8)));
        let files = steps(json!([{"action": "fs_list", "path": "C:\\"}, {"action": "status"}]));
        assert_eq!(Shows::of(&files), Shows::Nothing);
        for action in ["click", "observe", "wait", "clipboard"] {
            let step = steps(json!([{ "action": action }]));
            assert_eq!(Shows::of(&step), Shows::Screen, "{action}");
        }
    }

    /// The picture came from the arguments of the batch. It showed what the person was doing when
    /// only the steps said that they work behind their window, and which one.
    #[test]
    fn the_picture_is_of_the_place_where_the_last_step_has_worked() {
        let batch = json!({"action": "batch", "background": true, "target_window": "Ledger"});
        let start = || Place::named_in(&batch, true);
        // What a step says about its place while it runs.
        let noted = |says: &dyn Fn()| {
            NOTED.sync_scope(Default::default(), || {
                says();
                NOTED.with(|noted| noted.take())
            })
        };
        let of = |behind: bool, hwnd: isize| Place {
            behind,
            hwnd: Some(hwnd),
            reached: true,
            ..Place::default()
        };
        // In the background there, whatever the batch says.
        let found = noted(&|| note_place(true, 7));
        let place = Place::default().then(found, true);
        assert_eq!(place, of(true, 7));
        assert_eq!(place.put_into(&json!({}))["background"], true);
        // It had to use the mouse in the end.
        let click = json!({"target_window": "Ledger", "find": "Save"});
        let fell_back = noted(&|| {
            note_step("desktop_click", &click, true);
            note_place(true, 7);
            note_step("desktop_click", &click, false);
            note_place(false, 7);
        });
        let place = start().then(fell_back, true);
        assert_eq!((place.behind, place.hwnd), (false, Some(7)));
        let args = place.put_into(&json!({}));
        assert_eq!(args["background"], false);
        // In case the step has closed it, and another one of this name has come.
        assert_eq!(args["target_window"], "Ledger");
        // These show nothing themselves: the action before them counts.
        let nothing = noted(&|| {
            note_step("desktop_wait", &json!({"ms": 300}), false);
            note_step("desktop_clipboard", &json!({"action": "read"}), false);
            note_step("desktop_list_windows", &json!({}), false);
            note_step("fs_read", &json!({"path": "a"}), false);
        });
        assert_eq!(of(true, 7).then(nothing, true), of(true, 7));
        // This one looks at a window, and nobody has told its number.
        let wait = json!({"find": "Saved", "target_window": "Notes"});
        let looked = noted(&|| note_step("desktop_wait", &wait, true));
        let args = start().then(looked.clone(), true).put_into(&batch);
        assert_eq!(args["target_window"], "Notes");
        // To look at a window does not bring it to the front. The step need not say so.
        for (tool, looks) in [
            (
                "desktop_find",
                json!({"find": "Saved", "target_window": "Ledger"}),
            ),
            ("desktop_read", json!({"hwnd": 8})),
            (
                "desktop_wait",
                json!({"find": "Saved", "target_window": "Ledger"}),
            ),
            ("desktop_observe", json!({"hwnd": 8})),
        ] {
            let looked = noted(&|| {
                note_step(tool, &looks, false);
                note_place(false, 8);
            });
            let place = of(true, 7).then(looked.clone(), true);
            assert_eq!((place.behind, place.hwnd), (true, Some(8)), "{tool}");
            assert!(!of(false, 7).then(looked, true).behind, "{tool}");
        }
        // One that names no window has none to show. But a look at the whole screen shows that.
        for tool in [
            "desktop_find",
            "desktop_read",
            "desktop_zoom",
            "desktop_point",
        ] {
            let looked = noted(&|| note_step(tool, &json!({"find": "Saved"}), false));
            assert_eq!(of(true, 7).then(looked, true), of(true, 7), "{tool}");
        }
        let screen = noted(&|| note_step("desktop_observe", &json!({}), false));
        let place = of(true, 7).then(screen, true);
        assert_eq!((place.behind, place.hwnd), (false, None));
        let comes = json!({"target_window": "Ledger"});
        let comes = noted(&|| note_step("desktop_observe", &comes, false));
        assert!(!of(true, 7).then(comes, true).behind);
        // When it was not found, there is nothing to show of it. Nor of a step that was to use
        // the keyboard while the person did.
        assert_eq!(of(true, 7).then(looked, false), of(true, 7));
        let keys = noted(&|| note_step("desktop_hotkey", &json!({"hwnd": 7}), false));
        assert_eq!(of(true, 7).then(keys, false), of(true, 7));
        // Outside of a batch nobody listens.
        note_place(true, 9);
    }

    #[test]
    fn the_screen_is_waited_for_only_where_it_matters() {
        assert!(acts_on_the_screen("click") && needs_the_screen("observe"));
        // They looked at once and told what was there before the click.
        for looks in ["find", "read", "zoom", "point", "list_windows"] {
            assert!(needs_the_screen(looks), "{looks}");
        }
        assert!(step_only_reads(&json!({"action": "Status"})));
        assert!(!step_only_reads(&json!({"action": "shell_start"})));
        assert!(step_only_reads(&json!({"action": "clipboard"})));
        assert!(!step_only_reads(
            &json!({"action": "clipboard", "text": "x"})
        ));
        // A wait or a file action after a click needs no extra moment, and nothing on the
        // screen moves because of a file action.
        assert!(!needs_the_screen("wait") && !needs_the_screen("fs_read"));
        assert!(!acts_on_the_screen("fs_write") && !acts_on_the_screen("wait"));
        let before = |step: Value| patience_before(&step);
        assert_eq!(
            before(json!({"action": "click"})),
            Some(Patience::BetweenSteps)
        );
        assert_eq!(before(json!({"action": "fs_read", "path": "C:\\a"})), None);
        // What was to be pasted was replaced before the program had fetched it.
        let write = json!({"action": "clipboard", "clipboard_action": "write", "text": "B"});
        assert_eq!(before(write), Some(Patience::AfterClick));
        // What is copied is waited for in another way: nothing on the screen changes.
        let read = json!({"action": "clipboard", "clipboard_action": "read"});
        assert_eq!(before(read), None);
    }
}
