//! The actions on the desktop: look, click, type, press keys, scroll, drag, and work with
//! windows and the clipboard.
//!
//! What they have in common comes first: who is in control, which window is meant, what is
//! really under a point, and the picture that answers an action.

use super::aim::{arg_hwnd, changed_meanwhile, is_same_control, Aimed, At, Care, Spot};
use super::choose::Wants;
use super::*;

/// Whether window `hwnd` is `window`, a dialog of it, or something that floats above it and
/// belongs to it, such as an open menu.
fn is_part_of(hwnd: isize, window: isize) -> bool {
    is_hwnd_owned_by_or_same(hwnd, window)
        || floating_popups(window)
            .iter()
            .any(|(popup, _)| *popup == hwnd)
}

/// What a handler returns: the content of the answer, a line for the log, and the risk.
pub(super) type Done = (Vec<Value>, String, RiskLevel);

/// An action that may go ahead.
pub(super) struct Permit {
    pub risk: RiskLevel,
    /// The person was asked, so time has passed since the target was looked at.
    pub asked: bool,
}

/// A control that the person has allowed to be clicked.
#[derive(Debug, Clone)]
pub(super) struct Allowed {
    window: isize,
    name: String,
    kind: String,
    risk: RiskLevel,
}

impl Allowed {
    fn of(aimed: &Aimed) -> Option<Self> {
        let control = aimed.known.as_ref()?;
        Some(Self {
            window: get_root_window_hwnd(aimed.hwnd()?),
            name: control.label().into_owned(),
            kind: control.control_type.clone(),
            risk: RiskLevel::L1Low,
        })
    }

    fn is_the_same(&self, other: &Self) -> bool {
        (self.window, &self.name, &self.kind) == (other.window, &other.name, &other.kind)
    }
}

/// What the person has allowed in one call. They are not asked about it a second time.
#[derive(Debug, Default)]
pub(super) struct Allowances {
    /// Each with the step of the call that it is about: "Delete" in the menu "Delete" is
    /// another entry than that menu.
    controls: Vec<(usize, Allowed)>,
    /// The step that is done now.
    pub step: usize,
    /// What they were asked about last was gone when they had answered.
    pub gone: bool,
}

impl Allowances {
    /// The person was asked about this target before the first step.
    pub fn of(aimed: &Aimed, risk: RiskLevel) -> Self {
        let mut allowed = Self::default();
        allowed.add(Allowed::of(aimed), risk);
        allowed
    }

    pub fn len(&self) -> usize {
        self.controls.len()
    }

    fn risk_of(&self, control: Option<&Allowed>) -> Option<RiskLevel> {
        let control = control?;
        let mut known = self.controls.iter().filter(|(step, _)| *step == self.step);
        known
            .find(|(_, it)| it.is_the_same(control))
            .map(|(_, it)| it.risk)
    }

    fn add(&mut self, control: Option<Allowed>, risk: RiskLevel) {
        let step = self.step;
        let control = control.map(|it| (step, Allowed { risk, ..it }));
        self.controls.extend(control);
    }
}

/// A control in a message. Only one that a call has named by its number has one that means
/// something to whoever made the call.
fn called(control: &ElementNode) -> String {
    match control.element_id {
        0 => "The control that was found".to_string(),
        id => format!("SoM element #{id}"),
    }
}

/// A text argument that is not empty.
pub(super) fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// The control with the keyboard focus, `Err` when it cannot be told.
async fn focused_control() -> Result<Option<ElementNode>, String> {
    tokio::task::spawn_blocking(uia_focused_element_checked)
        .await
        .unwrap_or_else(|e| Err(format!("UIA focus probe task failed: {e}")))
}

fn arg_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(Value::as_u64)
}

pub(super) fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

/// What a click is asked about with: the control under it, by its name when it has one, and the
/// place. The console makes a sentence of it (`requestText` in approvals.js).
/// `known` is what the AI has seen, `live` what is there now. Usually they have one name. When
/// they do not, the person has to read the live one, if it says anything (`live_counts`).
fn click_summary(
    input: &ClickInput,
    known: Option<&ElementNode>,
    live: Option<&ElementNode>,
    live_counts: bool,
    point: Option<(i32, i32)>,
) -> String {
    let name = |control: Option<&ElementNode>| -> Option<String> {
        let name = control?.name.trim();
        (!name.is_empty()).then(|| name.to_string())
    };
    let mut text = format!("click {} x{}", input.button.as_str(), input.clicks);
    if !input.modifiers.is_empty() {
        text.push_str(&format!(" with {}", input.modifiers.join("+")));
    }
    text.push_str(&match (name(known), name(live)) {
        (Some(known), Some(live)) if live_counts && known != live => {
            format!(" on '{live}' (was '{known}')")
        }
        (Some(name), _) | (None, Some(name)) => format!(" on '{name}'"),
        (None, None) => String::new(),
    });
    if let Some((x, y)) = point {
        text.push_str(&format!(" at ({x}, {y})"));
    }
    text
}

/// The control in the words of a summary, for example ` on 'Delete'`.
fn named(how: &str, control: Option<&ElementNode>) -> String {
    let name = control.map(ElementNode::label).unwrap_or_default();
    match name.trim() {
        "" => String::new(),
        name => format!(" {how} '{name}'"),
    }
}

/// Notches of the wheel for one `scroll`.
fn notches_arg(args: &Value) -> i32 {
    const NOTCHES: i64 = 4;
    let amount = args.get("amount").and_then(Value::as_i64);
    amount.unwrap_or(NOTCHES) as i32
}

/// How long the effect of an action is waited for where nobody can see it.
pub(super) fn without_looking(patience: Patience) -> Duration {
    Duration::from_millis(match patience {
        Patience::BetweenSteps => 80,
        Patience::AfterClick | Patience::AfterInput => 180,
    })
}

/// The arguments of an action that brings its window to the front, whatever they say about the
/// background: a batch says it for all of its steps.
fn in_front(args: &Value) -> Value {
    let mut args = args.clone();
    args["background"] = json!(false);
    args
}

/// What the picture after an action shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct View {
    /// Only this window, else the whole monitor.
    window: Option<isize>,
    monitor: i32,
    grid: bool,
}

impl View {
    async fn look(self, driver: &dyn IsolationDriver) -> WinUseResult<ObservationResult> {
        driver
            .observe_fast_visual(self.window, self.monitor, self.grid)
            .await
    }
}

/// The monitor that shows the first of these windows, or else the window in front: a window
/// may have closed because of the action, and what it has opened is in front now.
fn monitor_that_shows(windows: impl IntoIterator<Item = Option<isize>>) -> i32 {
    let in_front = || get_foreground_window_info().and_then(|w| monitor_of_window(w.hwnd));
    let mut windows = windows.into_iter().flatten();
    windows
        .find_map(monitor_of_window)
        .or_else(in_front)
        .unwrap_or(0)
}

/// `modifiers`: keys that are held during a mouse action, as a list or as `ctrl+shift`.
fn modifiers_arg(args: &Value) -> WinUseResult<Vec<String>> {
    match args.get("modifiers") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(list)) if list.is_empty() => Ok(Vec::new()),
        some => parse_keys_arg(some),
    }
}

/// `via`: the points between the start and the end of a drag, as `[[x, y], ...]`.
fn via_arg(args: &Value) -> WinUseResult<Vec<(f64, f64)>> {
    const MOST: usize = 200;
    let points = match args.get("via") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(points)) if points.len() <= MOST => points,
        _ => {
            return Err(WinUseError::InvalidParams(format!(
                "'via' must be a list of at most {MOST} points like [[100, 200], [150, 220]]"
            )))
        }
    };
    points
        .iter()
        .map(|point| {
            let x = point.get(0).and_then(Value::as_f64);
            let y = point.get(1).and_then(Value::as_f64);
            x.zip(y).ok_or_else(|| {
                WinUseError::InvalidParams(format!("'via' has a point that is not [x, y]: {point}"))
            })
        })
        .collect()
}

/// How the screen reacted, for the model: whether anything changed, where (in pixels of the
/// picture), and whether it was still changing when the picture was taken.
pub(super) fn screen_report(settled: &Settled, obs: &ObservationResult) -> Value {
    let mut report = json!({
        "changed": settled.changed.is_some(),
        "waited_ms": settled.waited.as_millis() as u64
    });
    if !settled.at_rest {
        report["still_changing"] = json!(true);
    }
    let shown = |place: &Rect| place.intersection(obs.capture_rect).is_some();
    if settled.changed.is_some_and(|place| !shown(&place)) {
        report["note"] = json!("What changed is on another monitor than this picture.");
    }
    if let Some(place) = settled.changed.filter(shown) {
        let x = |v: i32| (f64::from(v - obs.capture_rect.left) / obs.scale_x).round() as i32;
        let y = |v: i32| (f64::from(v - obs.capture_rect.top) / obs.scale_y).round() as i32;
        let (w, h) = (obs.image_width as i32, obs.image_height as i32);
        report["area"] = json!([
            x(place.left).clamp(0, w),
            y(place.top).clamp(0, h),
            x(place.right).clamp(0, w),
            y(place.bottom).clamp(0, h)
        ]);
    }
    report
}

impl ToolRegistry {
    /// Wait for the person to take their hands off before the AI uses the mouse or the keyboard.
    ///
    /// A call often arrives right after they pressed Enter in the chat window. The rest of
    /// `human_yield_cooldown_ms` is waited for then. When they go on typing or moving the
    /// mouse, they are using the PC, and the call fails with `USER_CONTROL`.
    ///
    /// Whatever may take the front from the window they work in waits as well: the rest of a
    /// password would go to the other one.
    pub(super) async fn wait_for_the_person(&self) -> WinUseResult<()> {
        /// Longest wait for a pause in the person's input.
        const LONGEST: Duration = Duration::from_secs(4);
        /// A shorter pause does not mean that they have finished what another AI asked them to
        /// do, unless the person has said how long to wait (`resume_after_idle_sec`).
        const FINISHED: Duration = Duration::from_secs(10);
        self.runtime.ensure_can_act()?;
        let guard = &self.cfg.control_guard;
        if !guard.enable_human_yield || guard.human_yield_cooldown_ms == 0 {
            return Ok(());
        }
        let finished = self.runtime.resume_after_idle().unwrap_or(FINISHED);
        let pause = || match self.runtime.person_is_busy_elsewhere() {
            true => {
                let longer = finished.as_millis() as u64;
                (guard.human_yield_cooldown_ms.max(longer), true)
            }
            false => (guard.human_yield_cooldown_ms, false),
        };
        let until = Instant::now() + LONGEST.max(Duration::from_millis(pause().0 + 250));
        let _waiting = phase("person");
        // The guard sleeps while the AI does nothing. It knows when the last input was.
        if !self.runtime.wake_guards() {
            let awake = Instant::now() + Duration::from_millis(150);
            while !self.runtime.guards_are_awake() && Instant::now() < awake {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }
        loop {
            let (cooldown, elsewhere) = pause();
            let since = match self.runtime.millis_since_human_input() {
                Some(ms) if ms < cooldown => ms,
                _ => return Ok(()),
            };
            if Instant::now() >= until {
                let reason = match elsewhere {
                    true => "the person is doing something that another AI app has asked them for",
                    false => "the person is typing or moving the mouse",
                };
                return Err(WinUseError::UserControlYielded {
                    reason: reason.into(),
                });
            }
            tokio::time::sleep(Duration::from_millis((cooldown - since).min(60))).await;
            self.runtime.ensure_can_act()?;
        }
    }

    /// Every action begins with this: it shows what comes, after the person has taken their
    /// hands off. They can go on when it happens in the background.
    pub(super) async fn begin(&self, args: &Value, action: LiveAction) -> WinUseResult<Shown<'_>> {
        let behind = self.stays_behind(args);
        match behind {
            true => {
                *self.before.lock() = None;
                self.runtime.ensure_can_act()?;
                // They notice when the person goes to another window.
                self.runtime.wake_guards();
            }
            false => {
                self.wait_for_the_person().await?;
                self.takes_the_front();
            }
        }
        Ok(Shown::start_where(&self.runtime, action, behind))
    }

    /// Reject out-of-bounds physical coordinates (including dead gaps between heterogeneous
    /// monitors) on the host desktop via `MonitorFromPoint(MONITOR_DEFAULTTONULL)` so raw
    /// coordinates can never bypass `window_from_point` and be silently clamped onto taskbar/tray edges.
    pub(super) fn validate_host_screen_point(
        &self,
        screen_xy: (i32, i32),
        action_label: &str,
    ) -> WinUseResult<()> {
        if !self.is_host_desktop() {
            return Ok(());
        }
        if !is_point_on_any_monitor(screen_xy.0, screen_xy.1) {
            return Err(WinUseError::InvalidParams(format!(
                "Target coordinate ({},{}) for {action_label} does not lie on any active monitor; refusing clamped input.",
                screen_xy.0, screen_xy.1
            )));
        }
        Ok(())
    }

    /// Block GUI input actions targeting GeminiWinUse's own process windows (approval dialogs,
    /// tray window, overlay) or browser tabs displaying the local control center / OAuth consent.
    pub(super) fn ensure_not_self_or_control_window(
        &self,
        win: &WindowInfo,
        action_label: &str,
    ) -> WinUseResult<()> {
        if !self.is_host_desktop() {
            return Ok(());
        }
        // The menu and the questions of every server on this desktop: the person has perhaps
        // stopped the AI of another one, and this one must not let it go on.
        if win.pid != 0 && (win.pid == std::process::id() || is_a_server(win.pid)) {
            return Err(WinUseError::PolicyDenied(format!(
                "Automated {action_label} targeting DeskUse's own window '{}' is forbidden.",
                self.safe_window_title(win)
            )));
        }
        if win.class_name.eq_ignore_ascii_case("DeskUseTrayWnd")
            || win.class_name.eq_ignore_ascii_case("GeminiWinUseTrayWnd")
        {
            return Err(WinUseError::PolicyDenied(format!(
                "Automated {action_label} targeting DeskUse tray window is forbidden."
            )));
        }
        if is_protected_control_window_title(&win.title) {
            return Err(WinUseError::PolicyDenied(format!(
                "Automated {action_label} targeting DeskUse control console or approval UI '{}' is forbidden.",
                self.safe_window_title(win)
            )));
        }
        Ok(())
    }

    /// `window_control` on a blocked or sensitive window (password manager, credential / UAC
    /// prompt, sensitive title). Such windows "must never be automated": clicks, typing,
    /// hotkeys, scrolling, drags and the `focus_window` action already refuse them, and
    /// `window_control` is the same kind of automation through another door. Every action
    /// that takes a window is refused, including `lock_target`, which would pin observation
    /// to the window.
    pub(super) fn ensure_window_control_allowed(
        &self,
        win: &WindowInfo,
        action: &str,
    ) -> WinUseResult<()> {
        if !self.is_host_desktop() {
            return Ok(());
        }
        if self.policy.is_sensitive_window(win) {
            return Err(WinUseError::PolicyDenied(format!(
                "window_control '{}' on blocked/sensitive window '{}' ({}) is forbidden.",
                truncate(action, 32),
                self.safe_window_title(win),
                win.process_name
            )));
        }
        Ok(())
    }

    /// Verify that a physical screen point `(sx, sy)` is NOT occluded by an unrelated window
    /// (such as an always-on-top Picture-in-Picture or sticky note) when targeting a known window.
    pub(super) fn verify_point_matches_target_window(
        &self,
        screen_xy: (i32, i32),
        point_win: Option<&WindowInfo>,
        expected_hwnd: Option<isize>,
        action_label: &str,
    ) -> WinUseResult<()> {
        if !self.is_host_desktop() {
            return Ok(());
        }
        let Some(exp) = expected_hwnd.filter(|&h| h != 0) else {
            return Ok(());
        };
        let Some(pw) = point_win else {
            return Err(WinUseError::StaleElement(format!(
                "No live window found at target coordinate ({},{}) for {action_label} (expected hwnd={exp}); call observe again.",
                screen_xy.0, screen_xy.1
            )));
        };
        if !is_part_of(pw.hwnd, exp) {
            return Err(WinUseError::StaleElement(format!(
                "Target coordinate ({},{}) for {action_label} is occluded by window '{}' ({}, hwnd={}) instead of expected target hwnd={exp}; dismiss/move the covering window or call observe again.",
                screen_xy.0, screen_xy.1, self.safe_window_title(pw), pw.process_name, pw.hwnd
            )));
        }
        Ok(())
    }

    /// Verify that a cached SoM element from `som_obs` is still fresh, belongs to the current
    /// isolation mode, has not been occluded/replaced by another window, and matches the live
    /// UIA element at its screen center (prevents TOCTOU click/type spoofing).
    /// Fails closed if the real-time UIA point probe times out.
    ///
    /// Without `som_obs` the element was looked up just now.
    pub(super) fn validate_element_freshness(
        &self,
        som_obs: Option<&ObservationResult>,
        target_el: &ElementNode,
        point_win: Option<&WindowInfo>,
        live_el_probe: &PointProbe,
    ) -> WinUseResult<()> {
        if let Some(som_obs) = som_obs {
            self.validate_element_age(som_obs, target_el)?;
        }
        // Everything below compares the cached element with the control that is under its
        // position NOW. If that position has meanwhile come to lie in a protected or
        // sensitive window (another tab of the same browser window showing the console, a
        // vault page), the answer of such a comparison would describe that window's
        // content. The window is judged first, and with one answer whatever it shows.
        if self.is_host_desktop() {
            if let Some(pw) = point_win {
                self.ensure_not_self_or_control_window(pw, "action on a cached element")?;
                if self.policy.is_sensitive_window(pw) {
                    return Err(WinUseError::PolicyDenied(format!(
                        "The cached element's position is now inside a blocked/sensitive window ({}); acting there is forbidden.",
                        pw.process_name
                    )));
                }
            }
        }
        self.validate_element_against_live_control(som_obs, target_el, point_win, live_el_probe)
    }

    /// The part of the freshness check that needs nothing from the live desktop: the
    /// observation belongs to the active mode and is not too old.
    pub(super) fn validate_element_age(
        &self,
        som_obs: &ObservationResult,
        target_el: &ElementNode,
    ) -> WinUseResult<()> {
        let cur_mode = self.runtime.isolation_mode();
        if som_obs.mode != cur_mode {
            return Err(WinUseError::StaleElement(format!(
                "{} was captured in mode '{}' but active mode is '{}'; call observe again.",
                called(target_el),
                som_obs.mode.as_str(),
                cur_mode.as_str()
            )));
        }
        let age_sec = UtcTimestamp::now().seconds_since(som_obs.timestamp);
        if age_sec > SOM_OBSERVATION_TTL_SEC {
            return Err(WinUseError::StaleElement(format!(
                "{} is stale ({}s old, max {}s); call observe again.",
                called(target_el),
                age_sec,
                SOM_OBSERVATION_TTL_SEC
            )));
        }
        Ok(())
    }

    /// The part of the freshness check that compares the cached element with the live
    /// control at its position. Only called for a window that may be acted on.
    pub(super) fn validate_element_against_live_control(
        &self,
        som_obs: Option<&ObservationResult>,
        target_el: &ElementNode,
        point_win: Option<&WindowInfo>,
        live_el_probe: &PointProbe,
    ) -> WinUseResult<()> {
        let live_el = match live_el_probe {
            Ok(opt) => opt.as_ref(),
            // Text that was read from the pixels of a program which UI Automation cannot see
            // into: that it still cannot is no news. The window is compared below.
            Err(ProbeError::Failed(_)) if target_el.source == "ocr" => None,
            Err(probe_err) => {
                if self.is_host_desktop() {
                    return Err(WinUseError::StaleElement(format!(
                        "Real-time UIA freshness probe failed for {} ({probe_err}); call observe again.",
                        called(target_el)
                    )));
                }
                None
            }
        };
        let expected_hwnd = if target_el.hwnd != 0 {
            target_el.hwnd
        } else {
            som_obs.and_then(|o| o.target_hwnd).unwrap_or(0)
        };
        if self.is_host_desktop() && expected_hwnd != 0 {
            let live_hwnd = point_win
                .map(|w| w.hwnd)
                .filter(|&h| h != 0)
                .or_else(|| live_el.map(|e| e.hwnd).filter(|&h| h != 0));
            match live_hwnd {
                Some(lh) if is_part_of(lh, expected_hwnd) => {}
                Some(lh) => {
                    return Err(WinUseError::StaleElement(format!(
                        "{} belongs to hwnd={} but live window at target coordinates is hwnd={}; call observe again.",
                        called(target_el), expected_hwnd, lh
                    )));
                }
                None => {
                    return Err(WinUseError::StaleElement(format!(
                        "{} belongs to hwnd={} but no live window was found at target coordinates; call observe again.",
                        called(target_el), expected_hwnd
                    )));
                }
            }
        }
        if let Some(live) = live_el {
            if live.is_password && !target_el.is_password {
                return Err(WinUseError::StaleElement(format!(
                    "{} is now a password input; refusing stale action.",
                    called(target_el)
                )));
            }
            // Text that was read from pixels says nothing about the control behind it: in a
            // program that draws everything itself, that is the whole window.
            if target_el.source == "ocr"
                && !(live.is_interactive && live.control_type != "Document")
            {
                return Ok(());
            }
            if !may_be_the_same(target_el, live) && som_obs.is_none() {
                // It was found just now, so it has not gone away.
                return Err(behind::ways::cannot_be_hit("done"));
            }
            if !may_be_the_same(target_el, live) {
                // No names here: the live control's name is text from the screen that the
                // model has not been shown through an observation.
                return Err(WinUseError::StaleElement(format!(
                    "{} no longer matches the control at its position; call observe again.",
                    called(target_el)
                )));
            }
        }
        Ok(())
    }

    pub(super) fn resolve_observation_for_element(
        &self,
        obs_id: Option<&str>,
    ) -> WinUseResult<Option<Arc<ObservationResult>>> {
        let cur_mode = self.runtime.isolation_mode();
        if let Some(id) = obs_id.map(str::trim).filter(|s| !s.is_empty()) {
            let obs = self.runtime.observation_by_id(id).ok_or_else(|| {
                WinUseError::StaleObservation(format!(
                    "observation_id='{id}' not found or expired from cache; call observe again."
                ))
            })?;
            if obs.mode != cur_mode {
                return Err(WinUseError::StaleObservation(format!(
                    "observation_id='{id}' belongs to mode '{}' instead of active mode '{}'; call observe again.",
                    obs.mode.as_str(),
                    cur_mode.as_str()
                )));
            }
            return Ok(Some(obs));
        }
        let latest = self
            .runtime
            .latest_som_observation()
            .or_else(|| self.runtime.latest_observation())
            .filter(|o| o.mode == cur_mode);
        Ok(latest)
    }

    pub(super) fn resolve_observation_for_coords(
        &self,
        obs_id: Option<&str>,
    ) -> WinUseResult<Option<Arc<ObservationResult>>> {
        let cur_mode = self.runtime.isolation_mode();
        if let Some(id) = obs_id.map(str::trim).filter(|s| !s.is_empty()) {
            let obs = self.runtime.observation_by_id(id).ok_or_else(|| {
                WinUseError::StaleObservation(format!(
                    "observation_id='{id}' not found or expired from cache; call observe again."
                ))
            })?;
            if obs.mode != cur_mode {
                return Err(WinUseError::StaleObservation(format!(
                    "observation_id='{id}' belongs to mode '{}' instead of active mode '{}'; call observe again.",
                    obs.mode.as_str(),
                    cur_mode.as_str()
                )));
            }
            return Ok(Some(obs));
        }
        Ok(self
            .runtime
            .latest_observation()
            .filter(|o| o.mode == cur_mode))
    }

    /// The one window that a call means. When the last action may be about to open it, it is
    /// waited for.
    pub(super) async fn resolve_target_window_unique(
        &self,
        query: &str,
    ) -> WinUseResult<WindowInfo> {
        let until = self.last_effects_until();
        let mut candidates = self.windows_called(query).await?;
        while candidates.is_empty() && self.is_host_desktop() && Instant::now() < until {
            self.runtime.ensure_can_act()?;
            tokio::time::sleep(Duration::from_millis(80)).await;
            candidates = self.windows_called(query).await?;
        }
        self.the_one_window(query.trim(), candidates)
    }

    /// The windows a call may mean with `query`.
    pub(super) async fn windows_called(&self, query: &str) -> WinUseResult<Vec<WindowInfo>> {
        let q = query.trim().to_string();
        if q.is_empty() {
            return Err(WinUseError::InvalidParams(
                "target_window cannot be empty".into(),
            ));
        }
        if self.is_host_desktop() {
            let q_clone = q.clone();
            // A blocked or sensitive window is found by its process name only. If its
            // title took part in the match, "matched" versus "no window matched" would
            // confirm a guess about a title that is masked everywhere else.
            let policy = Arc::clone(&self.policy);
            tokio::time::timeout(
                Duration::from_secs(3),
                tokio::task::spawn_blocking(move || {
                    find_window_candidates_hiding_titles(&q_clone, |w| {
                        policy.is_sensitive_window(w)
                    })
                }),
            )
            .await
            .map_err(|_| {
                WinUseError::FocusFailed(format!(
                    "Window lookup for '{q}' timed out (system UI may be unresponsive)"
                ))
            })?
            .map_err(|e| WinUseError::Internal(e.to_string()))
        } else {
            let wins = self.isolation.active().list_windows().await?;
            Ok(find_window_candidates_in_list(&q, &wins))
        }
    }

    pub(super) fn the_one_window(
        &self,
        q: &str,
        candidates: Vec<WindowInfo>,
    ) -> WinUseResult<WindowInfo> {
        match candidates.len() {
            0 => Err(WinUseError::FocusFailed(format!(
                "No visible window matched target_window='{q}'. Call list_windows to inspect available windows."
            ))),
            1 => Ok(candidates.into_iter().next().unwrap()),
            _ => {
                let listing: Vec<String> = candidates
                    .iter()
                    .take(6)
                    .map(|w| {
                        format!(
                            "hwnd={} '{}' ({})",
                            w.hwnd,
                            truncate(&self.safe_window_title(w), 60),
                            w.process_name
                        )
                    })
                    .collect();
                Err(WinUseError::Ambiguous(format!(
                    "Multiple windows matched target_window='{q}'; specify exact 'hwnd' or a more specific 'target_window'. Candidates: [{}]",
                    listing.join("; ")
                )))
            }
        }
    }

    pub(super) async fn focus_and_verify_host_window(
        &self,
        win: &WindowInfo,
    ) -> WinUseResult<bool> {
        let _focusing = phase("focus");
        let hwnd = win.hwnd;
        let pid = win.pid;
        let is_there = async || {
            let limit = Duration::from_secs(3);
            let look = move || is_window_same_app_foreground(hwnd, pid);
            tokio::time::timeout(limit, tokio::task::spawn_blocking(look))
                .await
                .map_err(|_| {
                    WinUseError::FocusFailed(format!("Foreground check timed out for hwnd={hwnd}"))
                })?
                .map_err(|e| WinUseError::Internal(e.to_string()))
        };
        if is_there().await? {
            // It may have come forward by itself, and has to stay now. Unless the person has got
            // the front back in this very moment.
            self.takes_the_front();
            if is_there().await? {
                batch::note_place(false, hwnd);
                return Ok(false);
            }
        }
        self.runtime.ensure_may_touch()?;
        self.wait_for_the_person().await?;
        // Not before: when they go on typing, the front stays theirs.
        self.takes_the_front();

        for _ in 0..2 {
            let limit = Duration::from_millis(160);
            let in_front = tokio::time::timeout(
                Duration::from_secs(3),
                tokio::task::spawn_blocking(move || bring_to_front(hwnd, pid, limit)),
            )
            .await
            .map_err(|_| {
                WinUseError::FocusFailed(format!(
                    "Focusing window '{}' ({}, hwnd={hwnd}) timed out (window may be hung).",
                    self.safe_window_title(win),
                    win.process_name
                ))
            })?
            .map_err(|e| WinUseError::Internal(e.to_string()))?;
            self.runtime.ensure_can_act()?;
            if in_front {
                batch::note_place(false, hwnd);
                return Ok(true);
            }
        }
        // A window that Windows shields from this program keeps the focus whatever is tried.
        ensure_input_arrives()?;

        Err(WinUseError::FocusFailed(format!(
            "Failed to bring target window '{}' ({}, hwnd={hwnd}) to foreground; refusing to send blind input.",
            self.safe_window_title(win),
            win.process_name
        )))
    }

    /// Guard against web browser permission popups (Chrome/Edge hosting Gemini) stealing focus
    /// right before a click/type/hotkey. Strictly verifies foreground ownership before allowing input,
    /// skips host Win32 calls in Guest isolation modes (Sandbox/Hyper-V), and refuses blind keyboard
    /// input into an AI host browser tab unless explicitly targeted.
    ///
    /// Returns `(resolved_target_window, refocused_window)` where `resolved_target_window` is
    /// populated whenever a target window was explicitly specified/locked/recovered (even if it was
    /// already foreground, so occlusion checks are NEVER skipped), while `refocused_window` is `Some`
    /// only when focus actually switched.
    pub(super) async fn ensure_target_window_foreground(
        &self,
        target_window: Option<&str>,
        explicit_hwnd: Option<isize>,
        reject_ai_host_if_no_target: bool,
        reject_sensitive_window: bool,
    ) -> WinUseResult<(Option<WindowInfo>, Option<WindowInfo>)> {
        self.runtime.ensure_can_act()?;
        if !self.is_host_desktop() {
            return Ok((None, None));
        }

        let tw_clean = target_window.map(str::trim).filter(|s| !s.is_empty());

        // 1. Explicit target_window query (with alias support and candidate disambiguation)
        if let Some(query) = tw_clean {
            let win = self.resolve_target_window_unique(query).await?;
            if reject_sensitive_window {
                self.ensure_not_self_or_control_window(&win, "focus_target")?;
                if self.policy.is_sensitive_window(&win) {
                    return Err(WinUseError::PolicyDenied(format!(
                        "Interacting with blocked/sensitive window '{}' ({}) is forbidden.",
                        self.safe_window_title(&win),
                        win.process_name
                    )));
                }
            }
            let switched = self.focus_and_verify_host_window(&win).await?;
            if !is_ai_host_browser_window(&win) {
                self.runtime.set_last_target_window(Some(win.clone()));
            }
            let refocused = if switched { Some(win.clone()) } else { None };
            return Ok((Some(win), refocused));
        }

        // 2. Explicit hwnd
        if let Some(h) = explicit_hwnd.filter(|&v| v != 0) {
            let win = tokio::time::timeout(
                Duration::from_secs(3),
                tokio::task::spawn_blocking(move || get_window_info(h)),
            )
            .await
            .map_err(|_| WinUseError::FocusFailed(format!("Window query timed out for hwnd={h}")))?
            .map_err(|e| WinUseError::Internal(e.to_string()))?
            .ok_or(WinUseError::WindowNotFound(h))?;

            if reject_sensitive_window {
                self.ensure_not_self_or_control_window(&win, "focus_target")?;
                if self.policy.is_sensitive_window(&win) {
                    return Err(WinUseError::PolicyDenied(format!(
                        "Interacting with blocked/sensitive window '{}' ({}) is forbidden.",
                        self.safe_window_title(&win),
                        win.process_name
                    )));
                }
            }
            let switched = self.focus_and_verify_host_window(&win).await?;
            if !is_ai_host_browser_window(&win) {
                self.runtime.set_last_target_window(Some(win.clone()));
            }
            let refocused = if switched { Some(win.clone()) } else { None };
            return Ok((Some(win), refocused));
        }

        // 3. No explicit target: if a locked_hwnd is active, enforce that locked window is
        // valid and brought to foreground before sending physical input (prevents PrintWindow
        // off-screen observation + physical click landing on an occluding window).
        if let Some(lh) = self.runtime.locked_hwnd() {
            let locked_win = tokio::time::timeout(
                Duration::from_secs(3),
                tokio::task::spawn_blocking(move || get_window_info(lh)),
            )
            .await
            .map_err(|_| {
                WinUseError::FocusFailed(format!("Window query timed out for locked hwnd={lh}"))
            })?
            .map_err(|e| WinUseError::Internal(e.to_string()))?;

            let Some(win) = locked_win else {
                self.runtime.set_locked_hwnd(None);
                return Err(WinUseError::WindowNotFound(lh));
            };
            if reject_sensitive_window {
                self.ensure_not_self_or_control_window(&win, "focus_target")?;
                if self.policy.is_sensitive_window(&win) {
                    return Err(WinUseError::PolicyDenied(format!(
                        "Interacting with blocked/sensitive locked window '{}' ({}) is forbidden.",
                        self.safe_window_title(&win),
                        win.process_name
                    )));
                }
            }
            let switched = self.focus_and_verify_host_window(&win).await?;
            if !is_ai_host_browser_window(&win) {
                self.runtime.set_last_target_window(Some(win.clone()));
            }
            let refocused = if switched { Some(win.clone()) } else { None };
            return Ok((Some(win), refocused));
        }

        // 4. Otherwise: auto anti-focus-steal if AI host browser jumped to foreground.
        let saved_target = self
            .runtime
            .last_target_window()
            .and_then(|w| get_window_info(w.hwnd));
        let last_obs_was_ai_browser = self
            .runtime
            .latest_observation()
            .and_then(|o| o.active_window.clone())
            .map(|w| is_ai_host_browser_window(&w))
            .unwrap_or(false);

        let cur_fg = tokio::time::timeout(
            Duration::from_secs(3),
            tokio::task::spawn_blocking(get_foreground_window_info),
        )
        .await
        .map_err(|_| WinUseError::FocusFailed("Foreground inspection timed out".into()))?
        .map_err(|e| WinUseError::Internal(e.to_string()))?;

        let mut refocused = None;
        if let Some(ref fg) = cur_fg {
            if is_ai_host_browser_window(fg) && !last_obs_was_ai_browser {
                if let Some(ref prev) = saved_target {
                    if prev.hwnd != fg.hwnd
                        && !is_ai_host_browser_window(prev)
                        && prev.is_visible
                        && (!reject_sensitive_window
                            || (!self.policy.is_sensitive_window(prev)
                                && self
                                    .ensure_not_self_or_control_window(prev, "focus_target")
                                    .is_ok()))
                    {
                        if let Ok(switched) = self.focus_and_verify_host_window(prev).await {
                            if switched {
                                refocused = Some(prev.clone());
                            }
                            self.runtime.set_last_target_window(Some(prev.clone()));
                        }
                    }
                }
            } else if !is_ai_host_browser_window(fg) {
                self.runtime.set_last_target_window(Some(fg.clone()));
            }
        }

        if reject_ai_host_if_no_target {
            let fg_after = tokio::time::timeout(
                Duration::from_secs(3),
                tokio::task::spawn_blocking(get_foreground_window_info),
            )
            .await
            .map_err(|_| WinUseError::FocusFailed("Foreground check timed out".into()))?
            .map_err(|e| WinUseError::Internal(e.to_string()))?;

            if let Some(ref fg) = fg_after {
                if is_ai_host_browser_window(fg) {
                    return Err(WinUseError::FocusFailed(format!(
                        "Refusing keyboard input into AI host browser '{}' ({}) without explicit target_window or hwnd. Pass target_window (e.g. 'Notepad', 'WeChat') or explicit hwnd.",
                        self.safe_window_title(fg),
                        fg.process_name
                    )));
                }
            }
        }

        Ok((refocused.clone(), refocused))
    }

    pub(super) fn refresh_last_target_from_foreground(&self) {
        if !self.is_host_desktop() {
            return;
        }
        if let Some(fg) = get_foreground_window_info() {
            if !is_ai_host_browser_window(&fg) {
                self.runtime.set_last_target_window(Some(fg));
            }
        }
    }

    /// Remember what the screen looks like now, so that only the effect of the action that
    /// follows counts as a change. False when changes cannot be watched, at least not yet.
    pub(super) async fn before_action(&self) -> bool {
        self.is_host_desktop()
            && tokio::task::spawn_blocking(watch_from_now)
                .await
                .unwrap_or(false)
    }

    /// The part of the screen in which the effect of an action on window `hwnd` shows.
    pub(super) fn region_of(&self, hwnd: Option<isize>) -> Rect {
        let pinned = self.runtime.locked_hwnd().and_then(get_window_info);
        if let Some(window) = pinned {
            return window.rect;
        }
        let monitor = monitor_that_shows([hwnd]) as usize;
        let monitors = list_monitors();
        monitors
            .get(monitor)
            .or_else(|| monitors.first())
            .map_or_else(virtual_screen_rect, |m| m.rect)
    }

    /// Wait until the screen has come to rest after an action. Where changes cannot be watched
    /// (in a guest, or before the connection to the screen is open), wait for a fixed time.
    pub(super) async fn settle(&self, hwnd: Option<isize>, patience: Patience) -> Option<Settled> {
        self.settle_saying(hwnd, patience, || {}).await
    }

    /// The same. `calm` is called when the screen may have come to rest; see
    /// [`wait_until_settled`].
    async fn settle_saying(
        &self,
        hwnd: Option<isize>,
        patience: Patience,
        calm: impl Fn() + Send + 'static,
    ) -> Option<Settled> {
        let _settling = phase("settle");
        let mut settled = None;
        if self.is_host_desktop() {
            let hwnd = hwnd
                .or_else(|| get_foreground_window_info().map(|w| w.hwnd))
                .filter(|&h| h != 0);
            let region = self.region_of(hwnd);
            let runtime = Arc::clone(&self.runtime);
            settled = tokio::task::spawn_blocking(move || {
                wait_until_settled(
                    region,
                    hwnd,
                    patience,
                    || is_window_busy(hwnd.unwrap_or(0)),
                    || runtime.ensure_may_go_on().is_ok(),
                    calm,
                )
            })
            .await
            .ok()
            .flatten();
        }
        if settled.is_none() {
            tokio::time::sleep(without_looking(patience)).await;
        }
        self.note_rest(settled.as_ref(), None);
        settled
    }

    /// Wait like [`Self::settle`], and take the picture of what an action has led to. It is made
    /// while the time runs down in which nothing may change any more, and thrown away when
    /// something does. `None` for a picture that still has to be made.
    async fn settle_and_look(
        &self,
        hwnd: Option<isize>,
        patience: Patience,
        view: impl Fn() -> View,
    ) -> (Option<Settled>, Option<(View, ObservationResult)>) {
        if !self.is_host_desktop() {
            return (self.settle(hwnd, patience).await, None);
        }
        let (say, mut said) = tokio::sync::mpsc::unbounded_channel();
        let settling = self.settle_saying(hwnd, patience, move || {
            let _ = say.send(());
        });
        tokio::pin!(settling);
        let mut early: Option<(View, tokio::task::JoinHandle<_>)> = None;
        let settled = loop {
            tokio::select! {
                biased;
                settled = &mut settling => break settled,
                Some(()) = said.recv() => {
                    if let Some((_, outdated)) = early.take() {
                        let _ = outdated.await;
                    }
                    let (view, driver) = (view(), self.isolation.active());
                    let looking = tokio::spawn(async move { view.look(&*driver).await });
                    early = Some((view, looking));
                }
            }
        };
        let Some((view, looking)) = early else {
            return (settled, None);
        };
        let _seeing = phase("screenshot");
        // Also when it is of no use any more: each picture asks the program where its password
        // fields are, and only one such question can be on its way.
        let picture = looking.await.ok().and_then(Result::ok);
        let holds = settled.is_some_and(|settled| settled.as_it_was);
        (settled, picture.filter(|_| holds).map(|seen| (view, seen)))
    }

    /// Complete the answer to an action: wait for its effect, say which window is in front and
    /// what changed, and attach a picture unless the call does not want one.
    ///
    /// The observation that a later call refers to by element number stays as it is; the
    /// picture gets an observation id of its own. A pinned window is the only one shown.
    /// `patience` is what to wait for; with `wait_after_ms` in the call that exact time is
    /// waited instead, and with `None` nothing.
    pub(super) async fn finalize_gui_result(
        &self,
        args: &Value,
        mut payload: Value,
        refocused: Option<WindowInfo>,
        target_hwnd_hint: Option<isize>,
        patience: Option<Patience>,
        default_return_screenshot: bool,
    ) -> Vec<Value> {
        if matches!(patience, Some(Patience::AfterClick | Patience::AfterInput)) {
            *self.acted.lock() = Some(Instant::now());
        }
        if let Some(hwnd) = target_hwnd_hint {
            batch::note_place(self.stays_behind(args), hwnd);
        }
        let wants_picture = args
            .get("return_screenshot")
            .and_then(Value::as_bool)
            .unwrap_or(default_return_screenshot);
        if self.stays_behind(args) {
            return self
                .answer_from_behind(args, payload, target_hwnd_hint, patience, wants_picture)
                .await;
        }
        let asked_wait = args
            .get("wait_after_ms")
            .and_then(Value::as_u64)
            .map(|ms| ms.min(3_000));
        let grid = arg_bool(args, "draw_grid").unwrap_or(false);
        let shown_before = refocused.as_ref().map(|w| w.hwnd);
        let view = || match self.runtime.locked_hwnd() {
            Some(locked) => View {
                window: Some(locked),
                monitor: 0,
                grid,
            },
            None if self.is_host_desktop() => View {
                window: None,
                monitor: monitor_that_shows([target_hwnd_hint, shown_before]),
                grid,
            },
            None => View {
                window: target_hwnd_hint,
                monitor: 0,
                grid,
            },
        };
        let mut settled = None;
        let mut early = None;
        if self.runtime.ensure_can_act().is_ok() {
            match (asked_wait, patience) {
                (Some(ms), _) => {
                    let _settling = phase("settle");
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
                (None, Some(patience)) if wants_picture => {
                    let both = self.settle_and_look(target_hwnd_hint, patience, view);
                    (settled, early) = both.await;
                }
                _ => {}
            }
        }
        // Checked after the wait: a stop or a takeover that came meanwhile still prevents a
        // picture of what the person does now.
        let return_screenshot = wants_picture && self.runtime.ensure_may_go_on().is_ok();

        let fg_now = if self.is_host_desktop() {
            self.refresh_last_target_from_foreground();
            get_foreground_window_info()
        } else {
            None
        };

        if let Some(obj) = payload.as_object_mut() {
            if let Some(ref w) = fg_now {
                obj.insert(
                    "foreground_window".into(),
                    json!({
                        "hwnd": w.hwnd,
                        "title": self.safe_window_title(w),
                        "process_name": w.process_name
                    }),
                );
            }
            if let Some(ref rw) = refocused {
                obj.insert(
                    "refocused_target_window".into(),
                    json!({
                        "hwnd": rw.hwnd,
                        "title": self.safe_window_title(rw),
                        "process_name": rw.process_name
                    }),
                );
            }
        }

        if return_screenshot {
            let locked = self.runtime.locked_hwnd();
            if let Some(lh) = locked {
                if self.is_host_desktop() && get_window_info(lh).is_none() {
                    self.runtime.set_locked_hwnd(None);
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert("locked_window_closed".into(), json!(true));
                    }
                    let wrapped = wrap_untrusted_screen_text(
                        &serde_json::to_string(&payload).unwrap_or_default(),
                    );
                    return vec![raw_text_content(wrapped)];
                }
            }
            // One that was made early has to show what one would show that is made now.
            let view = view();
            let in_front = fg_now.as_ref().map(|w| w.hwnd);
            let early = early.filter(|(seen, picture)| {
                let window = picture.active_window.as_ref().map(|w| w.hwnd);
                *seen == view && (window == in_front || view.window.is_some())
            });
            let seen = match early {
                Some((_, picture)) => Ok(picture),
                None => {
                    let _seeing = phase("screenshot");
                    view.look(&*self.isolation.active()).await
                }
            };
            if let Ok(obs_raw) = seen {
                let obs = Arc::new(obs_raw);
                self.runtime.record_visual_observation(Arc::clone(&obs));
                trace::picture(&obs.observation_id);
                let b64 = B64.encode(&obs.image_bytes);
                if let Some(obj) = payload.as_object_mut() {
                    obj.insert("observation_id".into(), json!(obs.observation_id));
                    obj.insert(
                        "image_size".into(),
                        json!([obs.image_width, obs.image_height]),
                    );
                    obj.insert(
                        "capture_rect".into(),
                        json!([
                            obs.capture_rect.left,
                            obs.capture_rect.top,
                            obs.capture_rect.right,
                            obs.capture_rect.bottom
                        ]),
                    );
                    if let Some(settled) = settled {
                        obj.insert("screen".into(), screen_report(&settled, &obs));
                    }
                }
                let wrapped = wrap_untrusted_screen_text(
                    &serde_json::to_string(&payload).unwrap_or_default(),
                );
                return vec![
                    json!({ "type": "image", "data": b64, "mimeType": obs.mime_type }),
                    raw_text_content(wrapped),
                ];
            }
        }

        let wrapped =
            wrap_untrusted_screen_text(&serde_json::to_string(&payload).unwrap_or_default());
        vec![raw_text_content(wrapped)]
    }

    /// The picture of the screen or of a window, with its controls.
    pub(super) async fn observe(&self, args: &Value) -> WinUseResult<Done> {
        let mut behind = self.stays_behind(args);
        let shown = Shown::start_where(&self.runtime, LiveAction::Look, behind);
        if let Some(tw) = args.get("target_window").and_then(|v| v.as_str()) {
            if !tw.trim().is_empty() && !behind {
                let to_the_front =
                    self.ensure_target_window_foreground(Some(tw), None, false, true);
                match to_the_front.await {
                    // The person goes on in another window. Looking does not need the front.
                    Err(WinUseError::UserControlYielded { .. })
                        if self.runtime.ensure_can_act().is_ok() =>
                    {
                        behind = true;
                    }
                    other => drop(other?),
                }
            }
        }
        let mut explicit_hwnd = args
            .get("hwnd")
            .and_then(|v| v.as_i64())
            .map(|v| v as isize);
        if let Some(eh) = explicit_hwnd.filter(|&h| h != 0) {
            if self.is_host_desktop() {
                // Resolve GA_ROOT so passing a child HWND of a protected browser/control
                // window cannot bypass root-level control/sensitive checks or UIA filtering.
                let root_hwnd = get_root_window_hwnd(eh);
                for candidate in [eh, root_hwnd] {
                    if candidate != 0 {
                        if let Some(win) = get_window_info(candidate) {
                            self.ensure_not_self_or_control_window(&win, "desktop_observe")?;
                            if self.policy.is_sensitive_window(&win) {
                                return Err(WinUseError::PolicyDenied(format!(
                                    "Directly observing blocked/sensitive window '{}' ({}) is forbidden.",
                                    self.safe_window_title(&win),
                                    win.process_name
                                )));
                            }
                        }
                    }
                }
                if root_hwnd != 0 {
                    explicit_hwnd = Some(root_hwnd);
                }
            }
        }
        let locked_hwnd = self.runtime.locked_hwnd();
        let hwnd = observe_capture_hwnd(explicit_hwnd, locked_hwnd);
        if explicit_hwnd.is_none() {
            if let Some(lh) = locked_hwnd {
                if self.is_host_desktop() && get_window_info(lh).is_none() {
                    self.runtime.set_locked_hwnd(None);
                    return Err(WinUseError::WindowNotFound(lh));
                }
            }
        }
        let monitor_index = args
            .get("monitor_index")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32;
        let include_som = args
            .get("include_som")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let include_ocr = args.get("include_ocr").and_then(|v| v.as_bool());
        let draw_grid = args
            .get("draw_grid")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let driver = self.isolation.active();
        let seen = match behind {
            true => {
                self.observe_behind(args, include_som, include_ocr, draw_grid)
                    .await
            }
            false => {
                driver
                    .observe(hwnd, monitor_index, include_som, include_ocr, draw_grid)
                    .await
            }
        };
        let obs_raw = match seen {
            Ok(o) => o,
            Err(WinUseError::WindowNotFound(h)) => {
                if self.runtime.locked_hwnd() == Some(h) {
                    self.runtime.set_locked_hwnd(None);
                }
                return Err(WinUseError::WindowNotFound(h));
            }
            Err(e) => return Err(e),
        };
        let obs = Arc::new(obs_raw);
        self.runtime.record_som_observation(Arc::clone(&obs));
        trace::picture(&obs.observation_id);
        if let Some(ref aw) = obs.active_window {
            if !behind && !is_ai_host_browser_window(aw) {
                self.runtime.set_last_target_window(Some(aw.clone()));
            }
        }

        let elements_json: Vec<Value> = obs.elements.iter().map(|e| e.to_compact_json()).collect();
        let mut meta = json!({
            "observation_id": obs.observation_id,
            "mode": obs.mode.as_str(),
            "image_size": [obs.image_width, obs.image_height],
            "capture_rect": [obs.capture_rect.left, obs.capture_rect.top, obs.capture_rect.right, obs.capture_rect.bottom],
            "active_window": obs.active_window.as_ref().map(|w| json!({
                "hwnd": w.hwnd,
                "title": self.safe_window_title(w),
                "process_name": w.process_name,
                "is_responding": w.is_responding
            })),
            "redacted_regions": obs.redacted_regions,
            "ocr_used": obs.ocr_used,
            "visual_hint": "Trust the attached screenshot image over OCR text for exact Chinese/Japanese names, search dropdown popups, and chat titles. Pass observation_id when referencing coordinates or element_id from this frame.",
            "timing_ms": obs.timing_ms,
            "elements_count": elements_json.len(),
            "elements": elements_json
        });
        if behind {
            meta["background"] = json!(true);
            if let Some(note) = self.note_on(&obs).await {
                meta["note"] = json!(note);
            }
        }
        let wrapped = wrap_untrusted_screen_text(&serde_json::to_string(&meta).unwrap_or_default());
        let b64 = B64.encode(&obs.image_bytes);
        let summary = format!(
            "observed {}x{} ({} elements, {:.1}ms)",
            obs.image_width,
            obs.image_height,
            obs.elements.len(),
            obs.timing_ms.total_ms
        );
        shown.done();
        Ok((
            vec![
                json!({ "type": "image", "data": b64, "mimeType": obs.mime_type }),
                raw_text_content(wrapped),
            ],
            summary,
            RiskLevel::L0ReadOnly,
        ))
    }

    /// Rate an action, and ask the person when the policy says so.
    pub(super) async fn permit(
        &self,
        decision: PolicyDecision,
        label: &str,
        summary: &str,
        reason: &str,
        window: Option<&WindowInfo>,
    ) -> WinUseResult<Permit> {
        // Nobody is asked about something that cannot happen anyway.
        self.runtime.ensure_may_touch()?;
        let asked = decision.action == PolicyAction::Approve && !self.cfg.autonomous_mode;
        let risk = self
            .enforce_policy(decision, label, summary, reason, window)
            .await?;
        Ok(Permit { risk, asked })
    }

    /// What an action did can name the control that it was done with, and that is text from the
    /// screen. It goes into the answer and into the log.
    fn without_secrets(&self, out: ActionOutcome) -> ActionOutcome {
        ActionOutcome {
            detail: self.policy.redact_text(&out.detail),
            ..out
        }
    }

    /// What an action did, in the words of the answer: how it was done, what was hit, and
    /// which window. The names of controls are text from the screen.
    pub(super) fn outcome(&self, out: &ActionOutcome, aimed: &Aimed) -> Value {
        let mut payload = json!({ "ok": true, "method": out.method, "detail": out.detail });
        let (known, live) = (aimed.known.as_ref(), aimed.live.as_ref());
        // What is asked for at a point does not tell the words in it. A row of WPF has only the
        // name of a class without them.
        let is_it =
            |known: &&ElementNode| live.is_none_or(|live| is_same_control(Some(known), Some(live)));
        let hit = aimed.under.as_ref().or(known.filter(is_it)).or(live);
        if let Some(hit) = hit {
            let mut target = json!({ "type": hit.control_type });
            let name = hit.label();
            if !name.is_empty() && !hit.is_password {
                target["name"] = json!(truncate(&self.policy.redact_text(&name), 80));
            }
            if !live.unwrap_or(hit).is_enabled {
                target["enabled"] = json!(false);
            }
            payload["hit"] = target;
        }
        let is_gray = payload["hit"]["enabled"] == json!(false);
        let note = match out.note {
            Some(note) => Some(note),
            None if is_gray => Some("This control is disabled, so it takes no input."),
            None if aimed.moved => {
                Some("The control had moved since the observation; it was found at its new place.")
            }
            None => None,
        };
        if let Some(note) = note {
            payload["note"] = json!(note);
        }
        payload
    }

    /// Click a control or a point.
    pub(super) async fn click(&self, args: &Value) -> WinUseResult<Done> {
        match menus::way_of(args)? {
            Some(way) => self.click_menu(args, &way).await,
            None => {
                let mut allowed = Allowances::default();
                self.click_allowed(args, Spot::of(args)?, &mut allowed)
                    .await
            }
        }
    }

    /// The same, at `spot`. What the person allows now goes into `allowed`, and about what is
    /// there already they are not asked again.
    pub(super) async fn click_allowed(
        &self,
        args: &Value,
        spot: Spot<'_>,
        allowed: &mut Allowances,
    ) -> WinUseResult<Done> {
        const LABEL: &str = "desktop_click";
        let shown = self.begin(args, LiveAction::Click).await?;
        if spot.at == At::Nothing {
            return Err(WinUseError::InvalidParams(
                "click requires 'find', 'element_id', 'menu' or both '(x, y)' coordinates".into(),
            ));
        }
        let mut input = ClickInput {
            button: PointerButton::from_arg(arg_str(args, "button").unwrap_or("left")),
            clicks: arg_u64(args, "clicks").unwrap_or(1) as u32,
            prefer_cursorless: arg_bool(args, "prefer_cursorless").unwrap_or(true),
            modifiers: modifiers_arg(args)?,
            hold_ms: arg_u64(args, "hold_ms").unwrap_or(0).min(HOLD_MS_MAX),
            ..ClickInput::default()
        };
        let mut aimed = self.aim(&spot, Care::Pointer, LABEL, &shown).await?;
        let window = aimed.window.as_ref();
        // Windows keeps the mouse away from it. In the background each way looks for itself.
        if !aimed.behind && window.is_some_and(|there| is_held_by_a_dialog(there.hwnd)) {
            return Err(behind::held_by_a_dialog());
        }
        let there = aimed.live.iter().chain(&aimed.known).chain(&aimed.under);
        let decision = self.policy.evaluate_click(window, there);
        let (known, live) = (
            aimed.known.as_ref(),
            aimed.under.as_ref().or(aimed.live.as_ref()),
        );
        // Text read from pixels has the whole window behind it, whose name says nothing. It is
        // only shown when it is what makes the policy ask.
        let harmless = self.policy.rate_click(window, known).action == PolicyAction::Allow;
        let asked_for_live = decision.action == PolicyAction::Approve && harmless;
        let live_counts = asked_for_live || known.is_some_and(|el| el.source != "ocr");
        let summary = click_summary(&input, known, live, live_counts, aimed.point);
        let reason = arg_str(args, "reason").unwrap_or("UI click");
        let this = Allowed::of(&aimed);
        let asks = decision.action == PolicyAction::Approve;
        let known_risk = allowed.risk_of(this.as_ref()).filter(|_| asks);
        let permit = match known_risk {
            Some(risk) => Permit { risk, asked: false },
            None => {
                self.permit(decision, LABEL, &summary, reason, window)
                    .await?
            }
        };
        if permit.asked {
            allowed.add(this, permit.risk);
            let again = self.aim_again(&aimed, &spot, Care::Pointer, LABEL, &shown);
            aimed = again.await.inspect_err(|_| allowed.gone = true)?;
        }

        input.element = aimed.element();
        input.screen_xy = aimed.point;
        self.wait_for_the_list(&aimed).await;
        self.keep_apart_from_the_last_click(&aimed).await;
        let out = if aimed.behind {
            let may_slide = Instant::now() < self.last_effects_until();
            let mut done = self.click_behind(&input, &aimed).await;
            // Nothing was done then. A menu can have begun to slide after the last look at it.
            if may_slide && matches!(done, Err(WinUseError::StaleElement(_))) {
                if let Some(now) = self.where_it_went(&aimed, &spot, LABEL, &shown).await {
                    aimed = now;
                    input.element = aimed.element();
                    input.screen_xy = aimed.point;
                    done = self.click_behind(&input, &aimed).await;
                }
            }
            done?
        } else {
            self.before_action().await;
            self.isolation.active().click(&input).await?
        };
        let out = self.without_secrets(out);
        let content = self
            .finalize_gui_result(
                args,
                self.outcome(&out, &aimed),
                aimed.refocused.clone(),
                aimed.hwnd(),
                Some(Patience::AfterClick),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, permit.risk))
    }

    /// Qt takes no click in a list that a click has opened less than the time of a double click
    /// ago, and says nothing about it.
    async fn wait_for_the_list(&self, aimed: &Aimed) {
        let entry = aimed.known.as_ref().or(aimed.live.as_ref());
        let window = aimed.window.as_ref().map_or(0, |window| window.hwnd);
        if entry.is_none_or(|el| el.control_type != "ListItem") || !is_qt(window) {
            return;
        }
        let acted = *self.acted.lock();
        let opens = acted.map(|at| at + double_click_time() + Duration::from_millis(30));
        if let Some(left) = opens.and_then(|at| at.checked_duration_since(Instant::now())) {
            tokio::time::sleep(left).await;
        }
    }

    /// A click that was asked for by itself is not the second half of a double click: that opens the
    /// entry of a list, and selects a word that the next text replaces. A button takes each click.
    async fn keep_apart_from_the_last_click(&self, aimed: &Aimed) {
        const TAKES_EACH: [&str; 8] = [
            "Button",
            "CheckBox",
            "Link",
            "MenuItem",
            "RadioButton",
            "ScrollBar",
            "Slider",
            "SplitButton",
        ];
        /// The arrows at the side of a field for a number are not wider than this.
        const ARROWS: i32 = 24;
        let mut there = aimed.known.iter().chain(&aimed.live).chain(&aimed.under);
        let Some(point) = aimed.point.filter(|_| self.is_host_desktop()) else {
            return;
        };
        // A click that is sent there is one half of a double click only when it says so.
        let counts = |window: isize| is_page(window) || is_qt(window);
        if aimed.behind && !aimed.window.as_ref().is_some_and(|w| counts(w.hwnd)) {
            return;
        }
        let is_on_arrows =
            |el: &ElementNode| el.control_type == "Spinner" && el.rect.right - point.0 < ARROWS;
        let takes_each =
            |el: &ElementNode| TAKES_EACH.contains(&el.control_type.as_str()) || is_on_arrows(el);
        if !there.any(takes_each) {
            tokio::time::sleep(rest_of_a_double_click(point)).await;
        }
    }

    /// Move the mouse pointer onto something and leave it there.
    pub(super) async fn move_pointer(&self, args: &Value) -> WinUseResult<Done> {
        const LABEL: &str = "desktop_move";
        self.ensure_not_behind(args, "Moving the pointer")?;
        let shown = self.begin(args, LiveAction::Hover).await?;
        let spot = Spot::of(args)?;
        if spot.at == At::Nothing {
            return Err(WinUseError::InvalidParams(
                "move requires 'find', 'element_id' or both '(x, y)' coordinates".into(),
            ));
        }
        let aimed = self.aim(&spot, Care::Pointer, LABEL, &shown).await?;
        self.refuse_sensitive(aimed.window.as_ref(), "Moving the pointer over")?;
        let (x, y) = aimed
            .point
            .ok_or_else(|| WinUseError::InvalidParams("move needs a point".into()))?;
        self.before_action().await;
        let out = self.isolation.active().move_pointer(x, y).await?;
        let content = self
            .finalize_gui_result(
                args,
                self.outcome(&out, &aimed),
                aimed.refocused.clone(),
                aimed.hwnd(),
                Some(Patience::AfterClick),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, RiskLevel::L1Low))
    }

    /// Type text into a control, at a point, or where the keyboard focus is.
    pub(super) async fn type_text(&self, args: &Value) -> WinUseResult<Done> {
        const LABEL: &str = "desktop_type";
        let shown = self.begin(args, LiveAction::Type).await?;
        let text = args
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| WinUseError::InvalidParams("missing 'text'".into()))?;
        let press_enter = arg_bool(args, "press_enter").unwrap_or(false);
        let reason = arg_str(args, "reason").unwrap_or("type text");
        let spot = Spot::of(args)?.for_text();
        let mut aimed = self.aim(&spot, Care::Text, LABEL, &shown).await?;
        if aimed
            .known
            .iter()
            .chain(&aimed.live)
            .any(|el| !el.is_enabled)
        {
            // Everything in a window is while a dialog of it is open.
            if aimed.hwnd().is_some_and(is_held_by_a_dialog) {
                return Err(behind::held_by_a_dialog());
            }
            // The keys would go to whatever has the cursor.
            return Err(WinUseError::NotSupported(
                "This field is disabled, so nothing was typed.".into(),
            ));
        }

        // A place that is clicked to focus it is rated like a click there.
        let clicks_first = aimed.known.is_none().then_some(aimed.point).flatten();
        let mut asked = false;
        if let Some((x, y)) = clicks_first {
            let decision = self
                .policy
                .rate_click(aimed.window.as_ref(), aimed.live.as_ref());
            let summary = format!("click-to-focus ({x}, {y}) before typing");
            asked = self
                .permit(decision, LABEL, &summary, reason, aimed.window.as_ref())
                .await?
                .asked;
        }
        let window = aimed.window.as_ref();
        let target = aimed.live.iter().chain(&aimed.known);
        let decision = self.policy.evaluate_type(window, target, text, press_enter);
        // A `type` call can activate a control in two more ways than by its text.
        // It can press Enter (`press_enter`, or a line break in `text`, which is sent
        // as the Enter key), and when it cannot set the text of its target directly
        // it clicks the target to focus it. Both are rated like the Enter hotkey and
        // like a click: by the risk keywords in the name or id of the control (the
        // live one and the cached one), so a field called "Send a message" asks like
        // its Send button does, and a "Delete" button given as the target of `type`
        // asks like a click on it.
        let decision = with_activation_rating(
            &self.policy,
            decision,
            text_presses_enter(text, press_enter),
            [aimed.live.as_ref(), aimed.known.as_ref()],
        );
        let summary = format!(
            "type {} chars (enter={press_enter}){}",
            text.chars().count(),
            named("into", aimed.live.as_ref().or(aimed.known.as_ref()))
        );
        let permit = self
            .permit(decision, LABEL, &summary, reason, window)
            .await?;
        if permit.asked || asked {
            aimed = self
                .aim_again(&aimed, &spot, Care::Text, LABEL, &shown)
                .await?;
        }
        if let Wants::Entry(list) = self.what_takes_text(&mut aimed, text).await? {
            shown.done();
            let known = Aimed {
                known: Some((*list).clone()),
                ..aimed.clone()
            };
            let allowed = match permit.asked {
                true => Allowances::of(&known, permit.risk),
                false => Allowances::default(),
            };
            return self.choose_entry(args, &aimed, *list, text, allowed).await;
        }

        let input = TypeInput {
            element: aimed.element(),
            screen_xy: aimed.point,
            text: text.to_string(),
            clear_first: arg_bool(args, "clear_first").unwrap_or(false),
            press_enter,
            prefer_cursorless: arg_bool(args, "prefer_cursorless").unwrap_or(true),
        };
        // The text goes to where the cursor is then.
        if aimed.known.is_none() && !input.clear_first {
            self.keep_apart_from_the_last_click(&aimed).await;
        }
        let out = if aimed.behind {
            self.type_behind(&input, &aimed).await?
        } else {
            self.before_action().await;
            self.isolation.active().type_text(&input).await?
        };
        let out = self.without_secrets(out);
        let mut outcome = self.outcome(&out, &aimed);
        if let (Some(el), Some(rect)) = (&mut aimed.known, out.now_at) {
            el.rect = rect;
        }
        // Whoever has looked at the field already says more than its text.
        let now = match out.note {
            Some(_) => None,
            None => self.what_it_shows(&aimed, &input).await,
        };
        if let Some(now) = now {
            outcome["note"] = json!(match now.is_empty() {
                true => "The field is empty now. It may have refused the text, or its program has taken it. A field for a number can still show a text that is none.",
                false => "The field shows something else than the text that was typed, see 'shows'. It may have changed it, or not have taken all of it.",
            });
            outcome["shows"] = json!(now);
        }
        // Enter starts something, text alone only shows itself.
        let patience = if text_presses_enter(text, press_enter) {
            Patience::AfterClick
        } else {
            Patience::AfterInput
        };
        let content = self
            .finalize_gui_result(
                args,
                outcome,
                aimed.refocused.clone(),
                aimed.hwnd(),
                Some(patience),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, permit.risk))
    }

    /// Press keys at the same time, several times in a row, or for a while.
    pub(super) async fn hotkey(&self, args: &Value) -> WinUseResult<Done> {
        const LABEL: &str = "desktop_hotkey";
        let shown = self.begin(args, LiveAction::Keys).await?;
        let input = KeysInput {
            keys: parse_keys_arg(args.get("keys"))?,
            repeat: arg_u64(args, "repeat")
                .unwrap_or(1)
                .clamp(1, u64::from(REPEAT_MAX)) as u32,
            hold_ms: arg_u64(args, "hold_ms").unwrap_or(0).min(HOLD_MS_MAX),
        };
        let spot = Spot {
            at: At::Nothing,
            ..Spot::of(args)?
        };
        let mut aimed = self.aim(&spot, Care::Keys, LABEL, &shown).await?;
        self.refuse_sensitive(aimed.window.as_ref(), "Sending keys to")?;
        let mut decision = self
            .policy
            .evaluate_hotkey(aimed.window.as_ref(), &input.keys);
        if decision.rule == "high_risk_hotkey" && input.repeat > 1 {
            // Each press goes to the window that is in front by then.
            return Err(WinUseError::InvalidParams(format!(
                "'{}' can close or start something, so it is pressed only once per call",
                input.keys.join("+")
            )));
        }
        // Enter and Space activate the control that has the keyboard focus, like a
        // click on it, in whatever chord they are sent. With approval prompts on,
        // that control is looked up and rated by the risk keywords a click would be
        // rated by. (With prompts off nothing would be asked either way, so the
        // lookup is skipped.)
        let mut activates = None;
        if !self.cfg.autonomous_mode && self.is_host_desktop() {
            if let Some(key) = chord_activation(&input.keys) {
                // Which control has the focus in a window behind others nobody can tell for
                // certain, so the person is asked.
                let probe = match aimed.behind {
                    true => Err("the window is behind others".into()),
                    false => focused_control().await,
                };
                // Unknown is what the person is asked about then.
                activates = probe.clone().ok();
                decision = decision.stricter(activation_key_decision(&self.policy, key, probe));
            }
        }
        let times = match input.repeat {
            1 => String::new(),
            n => format!(" x{n}"),
        };
        let pressed = activates.as_ref().and_then(Option::as_ref);
        let summary = format!(
            "hotkey {}{times}{}",
            input.keys.join("+"),
            named("on", pressed)
        );
        let reason = arg_str(args, "reason").unwrap_or("hotkey");
        let permit = self
            .permit(decision, LABEL, &summary, reason, aimed.window.as_ref())
            .await?;
        if permit.asked {
            aimed = self
                .aim_again(&aimed, &spot, Care::Keys, LABEL, &shown)
                .await?;
            if let Some(before) = &activates {
                // The focus may have gone to a button that the person was not asked about.
                let now = focused_control()
                    .await
                    .map_err(|_| changed_meanwhile(LABEL))?;
                if !is_same_control(before.as_ref(), now.as_ref()) {
                    return Err(changed_meanwhile(LABEL));
                }
            }
        }
        let out = if aimed.behind {
            self.keys_behind(&input, &aimed).await?
        } else {
            self.before_action().await;
            self.isolation.active().hotkey(&input).await?
        };
        let content = self
            .finalize_gui_result(
                args,
                self.outcome(&out, &aimed),
                aimed.refocused.clone(),
                aimed.hwnd(),
                Some(Patience::AfterClick),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, permit.risk))
    }

    /// Turn the mouse wheel.
    pub(super) async fn scroll(&self, args: &Value) -> WinUseResult<Done> {
        const LABEL: &str = "desktop_scroll";
        let shown = self.begin(args, LiveAction::Scroll).await?;
        let spot = Spot::of(args)?;
        if let At::Named(wanted) = &spot.at {
            return self.scroll_to(args, wanted, shown).await;
        }
        let mut aimed = self.aim(&spot, Care::Pointer, LABEL, &shown).await?;
        self.refuse_sensitive(aimed.window.as_ref(), "Scrolling")?;
        if aimed.point.is_none() && !aimed.behind {
            let window = aimed.asked.as_ref().or(aimed.window.as_ref());
            aimed.point = self.place_to_scroll(window, LABEL)?;
        }
        let input = ScrollInput {
            element: aimed.element(),
            screen_xy: aimed.point,
            direction: arg_str(args, "direction").unwrap_or("down").to_string(),
            amount: notches_arg(args),
            modifiers: modifiers_arg(args)?,
        };
        let out = if aimed.behind {
            self.scroll_behind(&input, &aimed).await?
        } else {
            self.before_action().await;
            self.isolation.active().scroll(&input).await?
        };
        let content = self
            .finalize_gui_result(
                args,
                self.outcome(&out, &aimed),
                aimed.refocused.clone(),
                aimed.hwnd(),
                Some(Patience::AfterInput),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, RiskLevel::L1Low))
    }

    /// Where the wheel turns when a call names no place: under the pointer if that is over
    /// `window`, else in the middle of it. Windows gives the wheel to the program under the
    /// pointer, which goes back to where the person had it after every click.
    pub(super) fn place_to_scroll(
        &self,
        window: Option<&WindowInfo>,
        label: &str,
    ) -> WinUseResult<Option<(i32, i32)>> {
        let Some(window) = window.filter(|w| self.is_host_desktop() && w.rect.is_valid()) else {
            return Ok(None);
        };
        let belongs = |at: (i32, i32)| {
            let there = window_from_point(at.0, at.1);
            self.verify_point_matches_target_window(at, there.as_ref(), Some(window.hwnd), label)
        };
        if let Some(pointer) = pointer_position().filter(|&at| belongs(at).is_ok()) {
            return Ok(Some(pointer));
        }
        let middle = window.rect.center();
        belongs(middle)?;
        Ok(Some(middle))
    }

    /// Drag from one point to another, straight or along a path.
    pub(super) async fn drag(&self, args: &Value) -> WinUseResult<Done> {
        const LABEL: &str = "desktop_drag";
        self.ensure_not_behind(args, "Dragging")?;
        let shown = self.begin(args, LiveAction::Drag).await?;
        let start = Spot::with_prefix(args, "start_")?;
        let end = Spot {
            // The window is in front once the start was looked at.
            window: None,
            hwnd: None,
            ..Spot::with_prefix(args, "end_")?
        };
        let through = via_arg(args)?;
        for (spot, name) in [(&start, "start"), (&end, "end")] {
            if spot.at == At::Nothing {
                return Err(WinUseError::InvalidParams(format!(
                    "missing {name}_x and {name}_y (or {name}_find, or {name}_element_id)"
                )));
            }
        }
        let mut from = self.aim(&start, Care::Pointer, LABEL, &shown).await?;
        let mut to = self.aim_anywhere(&end, LABEL, &shown).await?;
        let (Some(first), Some(last)) = (from.point, to.point) else {
            return Err(WinUseError::InvalidParams(
                "a drag needs a start and an end".into(),
            ));
        };
        let picture = self.resolve_observation_for_coords(start.observation)?;
        let mut path = vec![first];
        for (x, y) in through {
            let point = match &picture {
                Some(o) => o.image_to_screen_f64(x, y),
                None => (x.round() as i32, y.round() as i32),
            };
            self.validate_host_screen_point(point, LABEL)?;
            path.push(point);
        }
        path.push(last);

        let mut risk = RiskLevel::L2Medium;
        if self.is_host_desktop() {
            let decision = self
                .policy
                .evaluate_click(from.window.as_ref(), None)
                .stricter(self.policy.rate_click(to.window.as_ref(), None));
            let summary = format!("drag ({},{}) -> ({},{})", first.0, first.1, last.0, last.1);
            let reason = arg_str(args, "reason").unwrap_or("drag");
            let permit = self
                .permit(decision, LABEL, &summary, reason, from.window.as_ref())
                .await?;
            if permit.asked {
                // Both ends may have moved, and something else may lie over them.
                from = self
                    .aim_again(&from, &start, Care::Pointer, LABEL, &shown)
                    .await?;
                to = self.aim_anywhere_again(&to, &end, LABEL, &shown).await?;
                let ends = (from.point, to.point);
                if path.len() > 2 && ends != (Some(first), Some(last)) {
                    return Err(changed_meanwhile(LABEL));
                }
                if let ((Some(first), Some(last)), [a, .., b]) = (ends, path.as_mut_slice()) {
                    (*a, *b) = (first, last);
                }
            }
            risk = permit.risk.max(risk);
        }
        let input = DragInput {
            path,
            button: PointerButton::from_arg(arg_str(args, "button").unwrap_or("left")),
            duration_ms: clamp_drag_duration_ms(arg_u64(args, "duration_ms")),
            modifiers: modifiers_arg(args)?,
        };
        self.before_action().await;
        let out = self.isolation.active().drag(&input).await?;
        let content = self
            .finalize_gui_result(
                args,
                self.outcome(&out, &from),
                from.refocused.clone(),
                from.hwnd(),
                Some(Patience::AfterInput),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Keys, wheel turns and pointer movements never go to a password manager, a credential
    /// prompt or another window the policy keeps out of reach.
    pub(super) fn refuse_sensitive(
        &self,
        window: Option<&WindowInfo>,
        doing: &str,
    ) -> WinUseResult<()> {
        match window {
            Some(w) if self.policy.is_sensitive_window(w) => {
                Err(WinUseError::PolicyDenied(format!(
                    "{doing} a blocked/sensitive window '{}' ({}) is forbidden.",
                    self.safe_window_title(w),
                    w.process_name
                )))
            }
            _ => Ok(()),
        }
    }

    /// Bring a window to the front.
    pub(super) async fn focus_window_action(&self, args: &Value) -> WinUseResult<Done> {
        self.runtime.ensure_may_touch()?;
        self.runtime.ensure_can_act()?;
        let window = if let Some(query) = arg_str(args, "target_window") {
            self.resolve_target_window_unique(query).await?
        } else if let Some(hwnd) = arg_hwnd(args) {
            if self.is_host_desktop() {
                get_window_info(hwnd)
            } else {
                let windows = self.isolation.active().list_windows().await?;
                windows.into_iter().find(|w| w.hwnd == hwnd)
            }
            .ok_or(WinUseError::WindowNotFound(hwnd))?
        } else {
            return Err(WinUseError::InvalidParams(
                "focus_window requires 'target_window' (title/process) or 'hwnd'".into(),
            ));
        };
        let hwnd = window.hwnd;
        let title = self.safe_window_title(&window);
        let shown = Shown::start_named(&self.runtime, LiveAction::Window, Some(&title));
        self.before_action().await;
        if self.is_host_desktop() {
            self.ensure_not_self_or_control_window(&window, "focus_window")?;
            if self.policy.is_sensitive_window(&window) {
                return Err(WinUseError::PolicyDenied(format!(
                    "Focusing blocked/sensitive window '{title}' ({}) is forbidden.",
                    window.process_name
                )));
            }
            self.focus_and_verify_host_window(&window).await?;
        } else {
            self.isolation
                .active()
                .window_control(hwnd, "focus", None, None, None, None)
                .await?;
        }
        if !is_ai_host_browser_window(&window) {
            self.runtime.set_last_target_window(Some(window.clone()));
        }
        let detail = format!("Focused '{title}' ({}, hwnd={hwnd})", window.process_name);
        let content = self
            .finalize_gui_result(
                &in_front(args),
                json!({ "ok": true, "method": "focus_window", "detail": detail }),
                Some(window),
                Some(hwnd),
                Some(Patience::AfterClick),
                true,
            )
            .await;
        shown.done();
        Ok((content, detail, RiskLevel::L1Low))
    }

    /// Focus, move, resize, close or pin a window.
    pub(super) async fn window_control(&self, args: &Value) -> WinUseResult<Done> {
        let action = args
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| WinUseError::InvalidParams("missing 'action'".into()))?;
        if !window_actions().contains(&action) {
            return Err(WinUseError::InvalidParams(format!(
                "unknown window action '{}' (one of: {})",
                truncate(action, 40),
                window_actions().join(", ")
            )));
        }
        if action == "unlock_target" {
            self.runtime.set_locked_hwnd(None);
            return Ok((
                vec![text_content(json!({ "ok": true, "locked_hwnd": null }))],
                "unlocked target window".into(),
                RiskLevel::L1Low,
            ));
        }
        let hwnd = if let Some(h) = args.get("hwnd").and_then(|v| v.as_i64()) {
            h as isize
        } else if let Some(q) = args.get("target_window").and_then(|v| v.as_str()) {
            self.resolve_target_window_unique(q).await?.hwnd
        } else {
            return Err(WinUseError::InvalidParams(
                "missing 'hwnd' or 'target_window'".into(),
            ));
        };
        let win = if self.is_host_desktop() {
            // The rules are about whole windows: a child handle of a protected or
            // sensitive window, or a dialog it owns, is that window for this purpose.
            // A handle that cannot be described is refused, never acted on unchecked.
            let subjects = window_control_subjects(
                hwnd,
                get_root_window_hwnd(hwnd),
                get_root_owner_window_hwnd(hwnd),
                get_window_info,
            )?;
            for info in &subjects {
                self.ensure_not_self_or_control_window(info, "desktop_window_control")?;
                self.ensure_window_control_allowed(info, action)?;
            }
            subjects.into_iter().next()
        } else {
            None
        };
        if action == "lock_target" {
            self.runtime.set_locked_hwnd(Some(hwnd));
            if let Some(w) = win {
                if !is_ai_host_browser_window(&w) {
                    self.runtime.set_last_target_window(Some(w));
                }
            }
            return Ok((
                vec![text_content(json!({ "ok": true, "locked_hwnd": hwnd }))],
                format!("locked observation target to hwnd={hwnd}"),
                RiskLevel::L1Low,
            ));
        }
        // Nobody is asked about something that cannot happen anyway.
        self.runtime.ensure_may_touch()?;
        let takes_the_front = matches!(action, "focus" | "maximize" | "restore")
            || win
                .as_ref()
                .is_some_and(|w| is_window_same_app_foreground(w.hwnd, w.pid));
        if takes_the_front && self.is_host_desktop() {
            self.wait_for_the_person().await?;
            self.takes_the_front();
        }
        let title = win.as_ref().map(|w| self.safe_window_title(w));
        let shown = Shown::start_named(&self.runtime, LiveAction::Window, title.as_deref());
        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("window control");
        let risk = if action == "close" {
            let dec = self.policy.evaluate_window_close(win.as_ref());
            self.enforce_policy(
                dec,
                "desktop_window_control",
                &format!("close hwnd={hwnd}"),
                reason,
                win.as_ref(),
            )
            .await?
        } else {
            RiskLevel::L1Low
        };
        let x = parse_coord_f64(args, "x").map(|v| v.round() as i32);
        let y = parse_coord_f64(args, "y").map(|v| v.round() as i32);
        let width = parse_coord_f64(args, "width").map(|v| v.round() as i32);
        let height = parse_coord_f64(args, "height").map(|v| v.round() as i32);
        let brings_it_to_the_front = matches!(action, "focus" | "maximize" | "restore");
        // It may ask back in front of the person ("Save changes?"), and closes a moment later.
        let behind = !brings_it_to_the_front && self.stays_behind(args);
        let works = behind.then(|| self.front.work_behind(&self.runtime, hwnd));
        if behind {
            let before = tokio::task::spawn_blocking(move || Look::at(hwnd));
            *self.before.lock() = before.await.ok();
        }
        let out = self
            .isolation
            .active()
            .window_control(hwnd, action, x, y, width, height)
            .await?;
        drop(works);
        let now_in_front = brings_it_to_the_front.then(|| in_front(args));
        if brings_it_to_the_front {
            if let Some(ref w) = win {
                if !is_ai_host_browser_window(w) {
                    self.runtime.set_last_target_window(Some(w.clone()));
                }
            }
        }
        let content = self
            .finalize_gui_result(
                now_in_front.as_ref().unwrap_or(args),
                json!({ "ok": true, "detail": out.detail }),
                win.filter(|_| brings_it_to_the_front),
                Some(hwnd),
                Some(Patience::AfterClick),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Read or write the clipboard.
    pub(super) async fn clipboard(&self, args: &Value) -> WinUseResult<Done> {
        // The schema requires `action` and allows only "read" and "write". A missing
        // or unknown value is an error: it must never fall through to a clipboard read.
        let action = args.get("action").and_then(|v| v.as_str()).ok_or_else(|| {
            WinUseError::InvalidParams(
                "missing 'action' for clipboard (expected \"read\" or \"write\")".into(),
            )
        })?;
        if !matches!(action, "read" | "write") {
            return Err(WinUseError::InvalidParams(format!(
                "unknown clipboard action '{}' (expected \"read\" or \"write\")",
                truncate(action, 40)
            )));
        }
        let shown = Shown::start(&self.runtime, LiveAction::Clipboard);
        let done = if action == "write" {
            self.clipboard_write(args).await?
        } else {
            self.clipboard_read().await?
        };
        shown.done();
        Ok(done)
    }

    /// Put text or files on the clipboard.
    async fn clipboard_write(&self, args: &Value) -> WinUseResult<Done> {
        self.runtime.ensure_may_touch()?;
        let reason = arg_str(args, "reason").unwrap_or("clipboard write");
        if let Some(paths) = args.get("paths").filter(|v| !v.is_null()) {
            return self.clipboard_write_files(paths, reason).await;
        }
        let text = args.get("text").and_then(Value::as_str).ok_or_else(|| {
            WinUseError::InvalidParams("missing 'text' (or 'paths' of files)".into())
        })?;
        let decision = self.policy.evaluate_clipboard_write(text);
        let risk = self
            .enforce_policy(
                decision,
                "desktop_clipboard",
                "write clipboard",
                reason,
                None,
            )
            .await?;
        self.isolation.active().clipboard_write(text).await?;
        let chars = text.chars().count();
        Ok((
            vec![text_content(json!({ "ok": true, "chars": chars }))],
            format!("wrote {chars} chars to clipboard"),
            risk,
        ))
    }

    /// Files on the clipboard go wherever they are pasted, so each of them is checked like a
    /// file that is read.
    async fn clipboard_write_files(&self, paths: &Value, reason: &str) -> WinUseResult<Done> {
        const MOST: usize = 50;
        ensure_enabled(self.cfg.system_tools.enable_filesystem, "filesystem")?;
        if !self.is_host_desktop() {
            return Err(WinUseError::NotSupported(
                "files can only be put on the clipboard of this PC".into(),
            ));
        }
        let paths: Vec<PathBuf> = paths
            .as_array()
            .map(|all| {
                all.iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default();
        if paths.is_empty() || paths.len() > MOST {
            return Err(WinUseError::InvalidParams(format!(
                "'paths' needs one to {MOST} absolute paths"
            )));
        }
        for path in &paths {
            if !path.is_absolute() {
                return Err(WinUseError::InvalidParams(format!(
                    "'{}' is not an absolute path",
                    path.display()
                )));
            }
            let what = format!("copy file '{}'", path.display());
            let decision = self.policy.evaluate_fs_read(path);
            self.enforce_policy(decision, "desktop_clipboard", &what, reason, None)
                .await?;
            if !path.exists() {
                return Err(WinUseError::InvalidParams(format!(
                    "there is no file '{}'",
                    path.display()
                )));
            }
            if path.is_dir() {
                let (policy, folder) = (Arc::clone(&self.policy), path.clone());
                tokio::task::spawn_blocking(move || ensure_folder_may_be_read(&policy, &folder))
                    .await
                    .map_err(|e| WinUseError::Internal(e.to_string()))??;
            }
        }
        self.runtime.ensure_may_touch()?;
        self.runtime.ensure_can_act()?;
        let count = paths.len();
        tokio::task::spawn_blocking(move || clipboard_write_files(&paths))
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))??;
        Ok((
            vec![text_content(json!({
                "ok": true,
                "files": count,
                "hint": "Paste them with the hotkey ctrl+v."
            }))],
            format!("put {count} file(s) on the clipboard"),
            RiskLevel::L1Low,
        ))
    }

    /// The text on the clipboard, the names of copied files, or a copied picture.
    async fn clipboard_read(&self) -> WinUseResult<Done> {
        let content = if self.is_host_desktop() {
            tokio::task::spawn_blocking(clipboard_read)
                .await
                .map_err(|e| WinUseError::Internal(e.to_string()))??
        } else {
            Clipboard::Text(self.isolation.active().clipboard_read().await?)
        };
        let wrapped = |text: &str| {
            raw_text_content(wrap_untrusted_screen_text(&self.policy.redact_text(text)))
        };
        let (answer, summary) = match content {
            Clipboard::Text(text) => (vec![wrapped(&text)], "read clipboard (PII redacted)"),
            Clipboard::Files(paths) => {
                let paths: Vec<_> = paths.iter().map(|p| p.display().to_string()).collect();
                let list = json!({ "files": paths }).to_string();
                (vec![wrapped(&list)], "read the files on the clipboard")
            }
            Clipboard::Picture(picture) => {
                let cfg = self.cfg.capture.clone();
                let (bytes, mime) = tokio::task::spawn_blocking(move || {
                    encode_image(&fit(picture, cfg.max_image_edge), &cfg)
                })
                .await
                .map_err(|e| WinUseError::Internal(e.to_string()))??;
                let picture = json!({
                    "type": "image", "data": B64.encode(&bytes), "mimeType": mime
                });
                (vec![picture], "read the picture on the clipboard")
            }
            Clipboard::Other => (
                vec![text_content(json!({
                    "empty": true,
                    "note": "The clipboard has no text, no files and no picture."
                }))],
                "the clipboard is empty",
            ),
        };
        Ok((answer, summary.into(), RiskLevel::L0ReadOnly))
    }
}

/// A control that takes text: Space and letters typed there are text, not an activation.
pub(super) fn is_text_field(el: &ElementNode) -> bool {
    matches!(el.control_type.as_str(), "Edit" | "Document")
}

/// Whether a `type` call presses the Enter key: `press_enter`, or a line break in the text
/// (the input layer sends `\n` as Enter; `\r` counts too, a message posted to a control
/// carries it as the Enter character).
pub(super) fn text_presses_enter(text: &str, press_enter: bool) -> bool {
    press_enter || text.contains(['\n', '\r'])
}

/// How Enter or Space is rated given what the focus probe said (strict approvals only).
///
/// * A focused control whose name or id matches a risk keyword: approval, as for a click on
///   it. Space in a text field types a space and activates nothing, so it is not rated
///   there; Enter in a text field can submit, so it is.
/// * No focused control, or one without a risk keyword: nothing to add.
/// * The probe could not answer: approval. Strict mode asks when it cannot tell what a key
///   press will activate.
pub(super) fn activation_key_decision(
    policy: &PolicyEngine,
    key: ChordActivation,
    probe: Result<Option<ElementNode>, String>,
) -> PolicyDecision {
    let nothing_to_add = || {
        PolicyDecision::allow(
            RiskLevel::L1Low,
            "standard_hotkey",
            "Standard hotkey allowed.",
        )
    };
    match probe {
        Ok(None) => nothing_to_add(),
        Ok(Some(focused)) => {
            if key == ChordActivation::Space && is_text_field(&focused) {
                return nothing_to_add();
            }
            policy
                .evaluate_activation_key(&focused)
                .unwrap_or_else(nothing_to_add)
        }
        Err(reason) => PolicyDecision::approve(
            "activation_key_unverified",
            format!("Could not determine which control Enter or Space would activate ({reason})."),
            None,
        ),
    }
}

/// The rating of a `type` call: `decision` (the rating of the typing), made stricter by
/// the rating of what else the call does to each control it knows about (the live one and
/// the cached target). A text field is rated only when the call presses Enter there. Any
/// other control is always rated: typing "into" a button means that the driver clicks it
/// to focus it, and a space or Enter typed at a focused button presses it.
pub(super) fn with_activation_rating(
    policy: &PolicyEngine,
    decision: PolicyDecision,
    presses_enter: bool,
    controls: [Option<&ElementNode>; 2],
) -> PolicyDecision {
    controls
        .into_iter()
        .flatten()
        .filter(|el| presses_enter || !is_text_field(el))
        .filter_map(|el| policy.evaluate_activation_key(el))
        .fold(decision, PolicyDecision::stricter)
}

/// Whether a control can still be the one that was seen, as far as the names tell. One without a
/// name can.
fn may_be_the_same(seen: &ElementNode, now: &ElementNode) -> bool {
    let (was, is) = (
        seen.name.trim().to_lowercase(),
        now.name.trim().to_lowercase(),
    );
    // The middle of a row can lie on another one of its columns, and on a text that is not in its
    // name.
    let mut columns = seen.cells.iter().map(|cell| cell.text.to_lowercase());
    let is_column = |text: String| match text.strip_suffix('\u{2026}') {
        Some(beginning) => is.starts_with(beginning),
        None => text == is,
    };
    let is_word = seen.words.iter().any(|word| word.to_lowercase() == is);
    // A cell that somebody writes in has a small field over it, with a name of its own.
    let is_open_cell = matches!(seen.control_type.as_str(), "Edit" | "DataItem")
        && (seen.native_hwnd == 0 && now.native_hwnd != 0 && is_text_field(now))
        && now.rect.intersection(seen.rect) == Some(now.rect);
    is_open_cell
        || was.is_empty()
        || is.is_empty()
        || is.contains(&was)
        || was.contains(&is)
        || is_word
        || columns.any(is_column)
}

/// Ask UI Automation what is at a point of the screen.
pub(super) async fn probe_point((x, y): (i32, i32)) -> PointProbe {
    tokio::task::spawn_blocking(move || uia_element_at_point_checked(x, y))
        .await
        .unwrap_or_else(|e| {
            Err(ProbeError::Failed(format!(
                "UIA point probe task failed: {e}"
            )))
        })
}

/// Outcome of the focus probe that precedes a `type` call without a target. The focused
/// control (if any) goes to the policy, where a password field is denied. When the probe
/// could not answer (`Err`: a timeout, UI Automation unavailable, an error for the focused
/// control, an unreadable `IsPassword`), the call is refused: "unknown" must not be read as
/// "not a password field".
///
/// `Ok(None)` is different: UI Automation answered, and its answer is that no control has
/// the keyboard focus. There is then no control to apply the password rule to, and the call
/// goes on as it always did. Refusing here as well would make untargeted typing fail in
/// every window that reports no focused control, without telling a password field from
/// anything else; a control that UI Automation cannot see cannot be judged by this rule on
/// any path.
pub(super) fn focused_control_for_untargeted_typing(
    probe: Result<Option<ElementNode>, String>,
) -> WinUseResult<Option<ElementNode>> {
    probe.map_err(|probe_err| {
        WinUseError::StaleElement(format!(
            "Could not check which control has the keyboard focus before typing ({probe_err}); refusing to type into an unverified control. Call observe again, or target the field with element_id or (x, y)."
        ))
    })
}

/// The windows whose identity decides whether `window_control` may act on `hwnd`: the window
/// itself, its root window (`GA_ROOT`: the top-level window a child control belongs to) and
/// the root's owner (`GA_ROOTOWNER`: the window that owns a dialog or popup). The window
/// itself comes first. If any of them cannot be described, the call fails closed with
/// WINDOW_NOT_FOUND: a window nobody can look at is not checked, so it is not touched.
pub(super) fn window_control_subjects(
    hwnd: isize,
    root_hwnd: isize,
    root_owner_hwnd: isize,
    describe: impl Fn(isize) -> Option<WindowInfo>,
) -> WinUseResult<Vec<WindowInfo>> {
    let mut subjects: Vec<WindowInfo> = Vec::with_capacity(3);
    for candidate in [hwnd, root_hwnd, root_owner_hwnd] {
        if candidate == 0 || subjects.iter().any(|w| w.hwnd == candidate) {
            continue;
        }
        subjects.push(describe(candidate).ok_or(WinUseError::WindowNotFound(hwnd))?);
    }
    if subjects.is_empty() {
        return Err(WinUseError::WindowNotFound(hwnd));
    }
    Ok(subjects)
}

/// A folder is pasted with everything in it, and in its new place no rule protects a file any
/// more: DeskUse's own secrets would be ordinary files there. So everything in it is checked.
fn ensure_folder_may_be_read(policy: &PolicyEngine, folder: &Path) -> WinUseResult<()> {
    const MOST: usize = 5_000;
    let refuse = |path: &Path, why: &str| {
        Err(WinUseError::PolicyDenied(format!(
            "The folder '{}' cannot be copied: '{}' {why}. Copy single files instead.",
            folder.display(),
            path.display()
        )))
    };
    let mut folders = vec![folder.to_path_buf()];
    let mut seen = 0;
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(&next)? {
            let entry = entry?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            seen += 1;
            if seen > MOST {
                return Err(WinUseError::InvalidParams(format!(
                    "The folder '{}' contains more than {MOST} files, too many to check. Copy single files, or pack them into one first.",
                    folder.display()
                )));
            }
            if kind.is_symlink() {
                return refuse(&path, "is a link to another place");
            }
            if policy.evaluate_fs_read(&path).action != PolicyAction::Allow {
                return refuse(&path, "must not be read");
            }
            if kind.is_dir() {
                folders.push(path);
            }
        }
    }
    Ok(())
}

/// Which window `observe` captures: an explicit `hwnd`, else the window pinned with
/// `lock_target`, else none, which means the whole monitor selected by `monitor_index`.
/// `target_window` is deliberately not an input: it only brings a window to the foreground.
/// The tool descriptions state this rule; keep them in step with this function.
pub(super) fn observe_capture_hwnd(
    explicit_hwnd: Option<isize>,
    locked_hwnd: Option<isize>,
) -> Option<isize> {
    explicit_hwnd.or(locked_hwnd)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page had changed "Continue" into "Continue and pay 499 EUR", and the person was asked
    /// about "Continue".
    #[test]
    fn a_click_is_named_by_what_the_person_has_to_know() {
        let control = |name: &str| ElementNode {
            name: name.into(),
            ..ElementNode::default()
        };
        let input = ClickInput {
            clicks: 1,
            ..ClickInput::default()
        };
        let (seen, now) = (control("Continue"), control("Continue and pay 499 EUR"));
        let (shop, blank) = (control("Shop"), control(" "));
        let say = |known, live, asked_for_live| {
            click_summary(&input, known, live, asked_for_live, Some((6, 8)))
        };
        assert_eq!(
            say(Some(&seen), Some(&now), true),
            "click left x1 on 'Continue and pay 499 EUR' (was 'Continue') at (6, 8)"
        );
        // Text that was read from pixels, with the whole window behind it.
        let text = "click left x1 on 'Continue' at (6, 8)";
        assert_eq!(say(Some(&seen), Some(&shop), false), text);
        assert_eq!(say(Some(&seen), None, true), text);
        assert_eq!(say(None, Some(&seen), false), text);
        assert_eq!(say(None, Some(&blank), false), "click left x1 at (6, 8)");
        let held = ClickInput {
            clicks: 2,
            modifiers: vec!["ctrl".into(), "shift".into()],
            ..ClickInput::default()
        };
        assert_eq!(
            click_summary(&held, Some(&seen), None, false, None),
            "click left x2 with ctrl+shift on 'Continue'"
        );
    }

    /// A row was refused as another control, because its middle lay on the column "Client".
    #[test]
    fn a_row_is_known_by_its_other_columns_too() {
        let control = |name: &str, kind: &str, value: Option<&str>| ElementNode {
            name: name.into(),
            control_type: kind.into(),
            value: value.map(str::to_string),
            ..ElementNode::default()
        };
        let mut row = control("Order 101", "ListItem", None);
        row.cells = [("Client", "Miller"), ("Sum", "37")]
            .map(|(head, text)| winuse_common::RowCell {
                head: head.into(),
                text: text.into(),
            })
            .to_vec();
        let cell = |name: &str| control(name, "Text", None);
        for name in ["Order 101", "order 101 (new)", "Miller", "37", ""] {
            assert!(may_be_the_same(&row, &cell(name)), "{name}");
        }
        for name in ["Order 102", "3", "Client"] {
            assert!(!may_be_the_same(&row, &cell(name)), "{name}");
        }
        row.cells[0].text = "A very long\u{2026}".into();
        assert!(may_be_the_same(&row, &cell("A very long name")));
        let mut plain = control("Shop.Plain", "DataItem", None);
        assert!(!may_be_the_same(&plain, &cell("File 3")));
        plain.words = vec!["File 3".into()];
        assert!(may_be_the_same(&plain, &cell("File 3")));
        // What is typed into a field does not make another control the same.
        let field = control("Name", "Edit", Some("Miller"));
        assert!(!may_be_the_same(&field, &cell("Miller")));
        let stock = ElementNode {
            name: "Part row 2".into(),
            control_type: "Edit".into(),
            rect: Rect::new(100, 40, 200, 60),
            ..Default::default()
        };
        let editor = |left: i32| ElementNode {
            name: "Editing control".into(),
            native_hwnd: 7,
            rect: Rect::new(left, 43, left + 90, 57),
            ..stock.clone()
        };
        assert!(may_be_the_same(&stock, &editor(103)), "the cell is open");
        assert!(!may_be_the_same(&stock, &editor(150)), "of the next one");
    }

    /// DeskUse's own secrets cannot be read. Their folder could be put on the clipboard and
    /// pasted somewhere else, where they were files like any other.
    #[test]
    fn a_folder_is_only_copied_when_everything_in_it_may_be_read() {
        let name = format!("deskuse-copy-test-{}", std::process::id());
        let around = std::env::temp_dir().join(name);
        let (own, photos) = (around.join("own"), around.join("photos"));
        std::fs::create_dir_all(own.join("logs")).unwrap();
        std::fs::create_dir_all(photos.join("2026")).unwrap();
        std::fs::write(photos.join("2026").join("a.jpg"), "a").unwrap();
        let policy = PolicyEngine::from_default();
        policy.set_own_data_dir(&own);
        let may = |folder: &Path| ensure_folder_may_be_read(&policy, folder);
        assert!(may(&around).is_ok(), "no secret yet");
        std::fs::write(own.join("config.json"), "{}").unwrap();
        for folder in [&own, &around] {
            let why = may(folder).unwrap_err();
            assert_eq!(why.code(), "POLICY_DENIED");
            assert!(why.to_string().contains("config.json"), "{why}");
        }
        assert!(may(&photos).is_ok());
        assert!(may(&photos.join("nothing")).is_err());
        std::fs::remove_dir_all(&around).unwrap();
    }
}
