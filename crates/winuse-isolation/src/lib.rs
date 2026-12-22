use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use winuse_common::{
    display_chord, AppConfig, ControlSessionGuard, ElementNode, IsolationMode, LiveCue,
    ObservationResult, RuntimeState, WinUseError, WinUseResult, WindowInfo,
};
use winuse_security::{is_loopback_http_url, PolicyEngine};
use winuse_win32::{
    clipboard_read_text, clipboard_write_text, control_window, focus_window,
    is_valid_child_of_root, is_window_busy, launch_app_with_options, list_windows, observe_desktop,
    observe_fast_visual, post_background_click, post_background_text, release_held_input,
    send_hotkey, send_mouse_click, send_mouse_drag, send_mouse_move, send_mouse_scroll,
    send_unicode_text, uia_focused_element_checked, uia_invoke_element, uia_scroll_element,
    uia_set_value, virtual_screen_rect, wait_until_settled, watch_from_now, ClickStyle, ControlAt,
    Fill, ObserveParams, Patience, UiaActionError,
};

mod input;
pub use input::*;

#[derive(Debug, Clone)]
pub struct ActionOutcome {
    pub method: String,
    pub detail: String,
    /// What the caller has to know about the effect.
    pub note: Option<&'static str>,
    pub spawned_pid: Option<u32>,
}

impl ActionOutcome {
    pub fn new(method: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            detail: detail.into(),
            note: None,
            spawned_pid: None,
        }
    }

    pub fn with_note(self, note: &'static str) -> Self {
        Self {
            note: Some(note),
            ..self
        }
    }
}

#[async_trait]
pub trait IsolationDriver: Send + Sync {
    fn mode(&self) -> IsolationMode;
    fn is_available(&self) -> bool;
    async fn list_windows(&self) -> WinUseResult<Vec<WindowInfo>>;
    async fn observe(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        include_som: bool,
        include_ocr: Option<bool>,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult>;
    async fn observe_fast_visual(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult>;
    async fn click(&self, input: &ClickInput) -> WinUseResult<ActionOutcome>;
    /// Move the pointer and leave it there.
    async fn move_pointer(&self, x: i32, y: i32) -> WinUseResult<ActionOutcome>;
    async fn type_text(&self, input: &TypeInput) -> WinUseResult<ActionOutcome>;
    async fn hotkey(&self, input: &KeysInput) -> WinUseResult<ActionOutcome>;
    async fn scroll(&self, input: &ScrollInput) -> WinUseResult<ActionOutcome>;
    async fn drag(&self, input: &DragInput) -> WinUseResult<ActionOutcome>;
    async fn window_control(
        &self,
        hwnd: isize,
        action: &str,
        x: Option<i32>,
        y: Option<i32>,
        width: Option<i32>,
        height: Option<i32>,
    ) -> WinUseResult<ActionOutcome>;
    async fn launch_app(
        &self,
        target: &str,
        args: &[String],
        trackable_interpreter: bool,
    ) -> WinUseResult<ActionOutcome>;
    async fn clipboard_read(&self) -> WinUseResult<String>;
    async fn clipboard_write(&self, text: &str) -> WinUseResult<()>;
}

/// A control in which Ctrl+End goes behind the last character. In the cell of a table it goes
/// somewhere else.
fn is_text_field(control: &ElementNode) -> bool {
    control.source != "ocr"
        && matches!(
            control.control_type.as_str(),
            "Edit" | "ComboBox" | "Document"
        )
}

/// After a click that puts the focus somewhere: is it where text may go? The label of a field
/// passes the focus on to it, so the control that was clicked says nothing about that. A
/// password field is refused, and so is a control nobody can tell anything about.
fn ensure_focus_takes_text(focused: Result<Option<ElementNode>, String>) -> WinUseResult<()> {
    match focused {
        Ok(Some(control)) if control.is_password => Err(WinUseError::PolicyDenied(
            "The click put the keyboard focus into a password field; nothing was typed. Let the person fill it in (request_human)."
                .into(),
        )),
        Ok(_) => Ok(()),
        Err(why) => Err(WinUseError::StaleElement(format!(
            "Could not check which control has the keyboard focus after the click ({why}); nothing was typed. Call observe again."
        ))),
    }
}

/// Send input away from the threads that serve requests, because it may have to wait for a
/// program. The control session goes along: see [`ControlSessionGuard::run`].
async fn blocking<T: Send + 'static>(
    session: ControlSessionGuard,
    work: impl FnOnce() -> WinUseResult<T> + Send + 'static,
) -> WinUseResult<T> {
    tokio::task::spawn_blocking(move || session.run(work))
        .await
        .unwrap_or_else(|e| {
            // It ended in the middle, perhaps with a key or a button down.
            release_held_input();
            Err(WinUseError::Internal(e.to_string()))
        })
}

/// Default host driver (acts on the interactive desktop; isolates nothing):
/// 1) Cursorless UIA Pattern -> 2) Background PostMessage -> 3) Fast SendInput with instant cursor restore.
pub struct HostDriver {
    cfg: AppConfig,
    runtime: Arc<RuntimeState>,
    policy: Arc<PolicyEngine>,
    mode: IsolationMode,
}

impl HostDriver {
    pub fn new(
        cfg: AppConfig,
        runtime: Arc<RuntimeState>,
        policy: Arc<PolicyEngine>,
        mode: IsolationMode,
    ) -> Self {
        Self {
            cfg,
            runtime,
            policy,
            mode,
        }
    }
}

#[async_trait]
impl IsolationDriver for HostDriver {
    fn mode(&self) -> IsolationMode {
        self.mode
    }

    fn is_available(&self) -> bool {
        true
    }

    async fn list_windows(&self) -> WinUseResult<Vec<WindowInfo>> {
        tokio::task::spawn_blocking(list_windows)
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))
    }

    async fn observe(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        include_som: bool,
        include_ocr: Option<bool>,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult> {
        let capture_cfg = self.cfg.capture.clone();
        let policy = Arc::clone(&self.policy);
        let params = ObserveParams {
            behind: false,
            hwnd,
            monitor_index,
            include_som,
            include_ocr,
            draw_grid,
            mode: self.mode,
        };
        tokio::task::spawn_blocking(move || observe_desktop(&params, &capture_cfg, &policy))
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    async fn observe_fast_visual(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult> {
        let capture_cfg = self.cfg.capture.clone();
        let policy = Arc::clone(&self.policy);
        let mode = self.mode;
        tokio::task::spawn_blocking(move || {
            observe_fast_visual(hwnd, monitor_index, draw_grid, &capture_cfg, &policy, mode)
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    async fn click(&self, input: &ClickInput) -> WinUseResult<ActionOutcome> {
        let session = self.runtime.enter_control_session()?;
        let input = input.clone();
        let rt = Arc::clone(&self.runtime);
        let give_back = self.policy.restore_cursor_after_fallback();
        blocking(session, move || {
            let may_go_on = || rt.ensure_may_go_on().is_ok();
            // 1. Cursorless UIA Invoke/Toggle/Select for single left-click. Text that was read
            //    from the pixels is no control: at its place there is only the whole window.
            if input.prefer_cursorless && input.is_plain() {
                if let Some(el) = input.element.as_ref().filter(|el| el.source != "ocr") {
                    let control = ControlAt::new(el, input.screen_xy);
                    match uia_invoke_element(control, &el.name, &may_go_on) {
                        Ok(method) => {
                            return Ok(ActionOutcome::new(
                                method.to_string(),
                                format!("Cursorless {method} on '{}'", el.name),
                            ));
                        }
                        Err(UiaActionError::InFlightOrCommitted(msg)) => {
                            // Invoke() already started (e.g. opened a modal dialog); NEVER fall back
                            // to physical SendInput or we risk clicking the newly opened dialog!
                            return Err(WinUseError::Timeout(msg));
                        }
                        Err(UiaActionError::Stale(msg)) => {
                            return Err(WinUseError::StaleElement(msg));
                        }
                        Err(UiaActionError::FallbackAllowed(_) | UiaActionError::HasText) => {}
                    }
                }
            }

            let (sx, sy) = input.point().ok_or_else(|| {
                WinUseError::InvalidParams("click requires element_id or (x, y)".into())
            })?;

            // 2. If element exposes its own native Win32 child HWND (distinct from the top-level
            //    root window), try non-focusing background click for standard Win32 Button controls.
            //    NEVER post background messages to a top-level root window or windowless element.
            if input.prefer_cursorless && input.is_plain() {
                if let Some(ref el) = input.element {
                    if el.control_type == "Button"
                        && is_valid_child_of_root(el.native_hwnd, el.hwnd)
                        && post_background_click(&rt, el.native_hwnd, (sx, sy))?
                    {
                        return Ok(ActionOutcome::new(
                            "bg_postmessage",
                            format!(
                                "Background PostMessage click at ({sx}, {sy}) on native_hwnd={}",
                                el.native_hwnd
                            ),
                        ));
                    }
                }
            }

            // 3. The mouse. The pointer goes back to the person afterwards.
            let style = ClickStyle {
                button: input.button,
                clicks: input.clicks,
                modifiers: &input.modifiers,
                hold: Duration::from_millis(input.hold_ms.min(HOLD_MS_MAX)),
                give_back,
            };
            send_mouse_click(&rt, sx, sy, style)?;
            let with = if input.modifiers.is_empty() {
                String::new()
            } else {
                format!(" with {}", input.modifiers.join("+"))
            };
            let held = if input.hold_ms > 0 {
                format!(", held {} ms", input.hold_ms.min(HOLD_MS_MAX))
            } else {
                String::new()
            };
            Ok(ActionOutcome::new(
                "send_input",
                format!(
                    "Clicked {} x{} at ({sx}, {sy}){with}{held}",
                    input.button.as_str(),
                    input.clicks.max(1)
                ),
            ))
        })
        .await
    }

    async fn move_pointer(&self, x: i32, y: i32) -> WinUseResult<ActionOutcome> {
        let session = self.runtime.enter_control_session()?;
        let rt = Arc::clone(&self.runtime);
        blocking(session, move || {
            send_mouse_move(&rt, x, y)?;
            Ok(ActionOutcome::new(
                "send_input_move",
                format!("Moved the pointer to ({x}, {y})"),
            ))
        })
        .await
    }

    async fn type_text(&self, input: &TypeInput) -> WinUseResult<ActionOutcome> {
        let session = self.runtime.enter_control_session()?;
        let input = input.clone();
        let rt = Arc::clone(&self.runtime);
        let give_back = self.policy.restore_cursor_after_fallback();
        blocking(session, move || {
            let text = input.text.as_str();
            let may_go_on = || rt.ensure_may_go_on().is_ok();
            let mut has_text = false;
            if input.prefer_cursorless && !input.press_enter {
                if let Some(ref el) = input.element {
                    let control = ControlAt::new(el, input.screen_xy);
                    let into = match input.clear_first {
                        true => Fill::Replace,
                        false => Fill::OnlyIfEmpty,
                    };
                    match uia_set_value(control, text, into, &may_go_on) {
                        Ok(method) => {
                            return Ok(ActionOutcome::new(
                                method.to_string(),
                                format!("Cursorless UIA SetValue into '{}'", el.name),
                            ));
                        }
                        Err(UiaActionError::InFlightOrCommitted(msg)) => {
                            return Err(WinUseError::Timeout(msg));
                        }
                        Err(UiaActionError::Stale(msg)) => {
                            return Err(WinUseError::StaleElement(msg));
                        }
                        Err(UiaActionError::HasText) => has_text = true,
                        Err(UiaActionError::FallbackAllowed(_)) => {}
                    }
                    if !input.clear_first
                        && !has_text
                        && el.control_type == "Edit"
                        && is_valid_child_of_root(el.native_hwnd, el.hwnd)
                        && post_background_text(&rt, el.native_hwnd, text)?
                    {
                        return Ok(ActionOutcome::new(
                            "bg_wm_char",
                            format!("Background WM_CHAR into native_hwnd={}", el.native_hwnd),
                        ));
                    }
                }
            }

            if let Some((x, y)) = input.point() {
                rt.ensure_may_go_on()?;
                let hwnd = input.element.as_ref().map_or(0, |el| el.hwnd);
                if hwnd != 0 {
                    let _ = focus_window(hwnd);
                }
                let watched = watch_from_now();
                let style = ClickStyle {
                    clicks: 1,
                    give_back,
                    ..ClickStyle::default()
                };
                send_mouse_click(&rt, x, y, style)?;
                // The click may open the field that takes the text (a search box that unfolds).
                let settled = watched
                    .then(|| {
                        wait_until_settled(
                            virtual_screen_rect(),
                            Some(hwnd),
                            Patience::BetweenSteps,
                            || is_window_busy(hwnd),
                            || rt.ensure_may_go_on().is_ok(),
                            || {},
                        )
                    })
                    .flatten();
                if settled.is_none() {
                    std::thread::sleep(Duration::from_millis(55));
                }
                rt.ensure_may_go_on()?;
                ensure_focus_takes_text(uia_focused_element_checked())?;
            }
            let press = |keys: &[&str]| -> WinUseResult<()> {
                let keys: Vec<String> = keys.iter().map(|k| (*k).to_string()).collect();
                send_hotkey(&rt, &keys, 1, Duration::ZERO)?;
                std::thread::sleep(Duration::from_millis(20));
                Ok(())
            };
            if input.clear_first {
                press(&["ctrl", "a"])?;
                press(&["backspace"])?;
            } else if input.element.as_ref().is_some_and(is_text_field) {
                // The click put the cursor into the middle of what is there; text that is
                // added goes to the end of it. Without a control the place was chosen.
                press(&["ctrl", "end"])?;
            }
            send_unicode_text(&rt, text, input.press_enter)?;
            Ok(ActionOutcome::new(
                "send_input_unicode",
                format!(
                    "Typed {} chars (enter={})",
                    text.chars().count(),
                    input.press_enter
                ),
            ))
        })
        .await
    }

    async fn hotkey(&self, input: &KeysInput) -> WinUseResult<ActionOutcome> {
        let session = self.runtime.enter_control_session()?;
        let input = input.clone();
        let rt = Arc::clone(&self.runtime);
        blocking(session, move || {
            let repeat = input.repeat.clamp(1, REPEAT_MAX);
            let hold = Duration::from_millis(input.hold_ms.min(HOLD_MS_MAX));
            send_hotkey(&rt, &input.keys, repeat, hold)?;
            let keys = input.keys.join("+");
            Ok(ActionOutcome::new(
                "send_input_hotkey",
                if !hold.is_zero() {
                    format!("Held {keys} for {} ms", hold.as_millis())
                } else if repeat > 1 {
                    format!("Pressed hotkey {keys} {repeat} times")
                } else {
                    format!("Pressed hotkey {keys}")
                },
            ))
        })
        .await
    }

    async fn scroll(&self, input: &ScrollInput) -> WinUseResult<ActionOutcome> {
        let session = self.runtime.enter_control_session()?;
        let input = input.clone();
        let rt = Arc::clone(&self.runtime);
        let give_back = self.policy.restore_cursor_after_fallback();
        blocking(session, move || {
            let (dir, amount) = (input.direction.as_str(), input.amount);
            if let Some(el) = input
                .element
                .as_ref()
                .filter(|_| input.modifiers.is_empty())
            {
                let control = ControlAt::new(el, input.screen_xy);
                let may_go_on = || rt.ensure_may_go_on().is_ok();
                if let Ok(method) = uia_scroll_element(control, dir, amount, &may_go_on) {
                    return Ok(ActionOutcome::new(
                        method.to_string(),
                        format!("Cursorless UIA scroll {dir} x{amount}"),
                    ));
                }
            }
            let at = input.point();
            send_mouse_scroll(
                &rt,
                at.map(|p| p.0),
                at.map(|p| p.1),
                dir,
                amount,
                &input.modifiers,
                give_back,
            )?;
            Ok(ActionOutcome::new(
                "send_input_wheel",
                format!("Scrolled {dir} x{amount}"),
            ))
        })
        .await
    }

    async fn drag(&self, input: &DragInput) -> WinUseResult<ActionOutcome> {
        let session = self.runtime.enter_control_session()?;
        let input = input.clone();
        let rt = Arc::clone(&self.runtime);
        blocking(session, move || {
            send_mouse_drag(
                &rt,
                &input.path,
                input.button,
                input.duration_ms,
                &input.modifiers,
            )?;
            let stops: Vec<String> = input
                .path
                .iter()
                .map(|(x, y)| format!("({x},{y})"))
                .collect();
            Ok(ActionOutcome::new(
                "send_input_drag",
                format!("Dragged {}", stops.join(" -> ")),
            ))
        })
        .await
    }

    async fn window_control(
        &self,
        hwnd: isize,
        action: &str,
        x: Option<i32>,
        y: Option<i32>,
        width: Option<i32>,
        height: Option<i32>,
    ) -> WinUseResult<ActionOutcome> {
        let act = action.to_string();
        let ok =
            tokio::task::spawn_blocking(move || control_window(hwnd, &act, x, y, width, height))
                .await
                .map_err(|e| WinUseError::Internal(e.to_string()))?;
        if !ok {
            return Err(WinUseError::WindowNotFound(hwnd));
        }
        Ok(ActionOutcome::new(
            "win32_window_async",
            format!("Window hwnd={hwnd} action='{action}' succeeded"),
        ))
    }

    async fn launch_app(
        &self,
        target: &str,
        args: &[String],
        trackable_interpreter: bool,
    ) -> WinUseResult<ActionOutcome> {
        let t = target.to_string();
        let a = args.to_vec();
        let res = tokio::task::spawn_blocking(move || {
            launch_app_with_options(&t, &a, trackable_interpreter)
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))??;
        Ok(ActionOutcome {
            method: if trackable_interpreter {
                "tracked_interpreter_launch".into()
            } else {
                "smart_launch".into()
            },
            detail: res.detail,
            note: None,
            spawned_pid: res.pid,
        })
    }

    async fn clipboard_read(&self) -> WinUseResult<String> {
        tokio::task::spawn_blocking(clipboard_read_text)
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    async fn clipboard_write(&self, text: &str) -> WinUseResult<()> {
        let t = text.to_string();
        tokio::task::spawn_blocking(move || clipboard_write_text(&t))
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))?
    }
}

/// Remote Guest Agent driver for Hyper-V VM or Windows Sandbox true hardware-level isolation.
pub struct GuestAgentDriver {
    mode: IsolationMode,
    base_url: String,
    token: String,
    http: reqwest::Client,
    /// The [`INPUT_VERSION`] of the agent; 0 while it is not known.
    input_version: AtomicU64,
}

impl GuestAgentDriver {
    pub fn new(mode: IsolationMode, host: &str, port: u16, token: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default();
        Self {
            mode,
            base_url: format!("http://{host}:{port}"),
            token: token.to_string(),
            http,
            input_version: AtomicU64::new(0),
        }
    }

    /// Asked once, and again after the agent could not be reached: it may have been updated.
    async fn input_version(&self) -> WinUseResult<u64> {
        let known = self.input_version.load(Ordering::Acquire);
        if known != 0 {
            return Ok(known);
        }
        let answer = self.http.get(format!("{}/health", self.base_url)).send();
        let answer = answer.await.map_err(|e| self.unreachable(&e))?;
        let about = answer.json::<Value>().await.unwrap_or_default();
        let version = about["input"].as_u64().unwrap_or(1);
        self.input_version.store(version, Ordering::Release);
        Ok(version)
    }

    /// An agent of an older version would leave this out, do something else, and say that it
    /// is done.
    async fn needs(&self, version: u64, what: &str) -> WinUseResult<()> {
        if self.input_version().await? >= version {
            return Ok(());
        }
        Err(WinUseError::NotSupported(format!(
            "The guest agent is an older version that cannot do this ({what}). The person has to update DeskUse in the guest."
        )))
    }

    fn unreachable(&self, why: &reqwest::Error) -> WinUseError {
        self.input_version.store(0, Ordering::Release);
        WinUseError::Internal(format!(
            "Guest Agent ({}) unreachable at {}: {why}",
            self.mode.as_str(),
            self.base_url
        ))
    }

    /// An input action: what was asked for goes along as JSON, the answer says what was done.
    async fn act(&self, path: &str, input: &impl Serialize) -> WinUseResult<ActionOutcome> {
        let body = serde_json::to_value(input).map_err(|e| WinUseError::Internal(e.to_string()))?;
        let answer = self.post_rpc(path, body).await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            answer["detail"].as_str().unwrap_or("ok").to_string(),
        ))
    }

    async fn post_rpc(&self, path: &str, body: Value) -> WinUseResult<Value> {
        let url = format!("{}{path}", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .map_err(|e| self.unreachable(&e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(WinUseError::Internal(format!(
                "Guest Agent HTTP {status}: {text}"
            )));
        }
        resp.json::<Value>()
            .await
            .map_err(|e| WinUseError::Internal(format!("invalid Guest Agent response JSON: {e}")))
    }
}

#[async_trait]
impl IsolationDriver for GuestAgentDriver {
    fn mode(&self) -> IsolationMode {
        self.mode
    }

    fn is_available(&self) -> bool {
        !self.base_url.is_empty()
    }

    async fn list_windows(&self) -> WinUseResult<Vec<WindowInfo>> {
        let v = self.post_rpc("/api/list_windows", json!({})).await?;
        serde_json::from_value(v["windows"].clone())
            .map_err(|e| WinUseError::Internal(format!("invalid guest windows payload: {e}")))
    }

    async fn observe(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        include_som: bool,
        include_ocr: Option<bool>,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult> {
        let v = self
            .post_rpc(
                "/api/observe",
                json!({
                    "hwnd": hwnd,
                    "monitor_index": monitor_index,
                    "include_som": include_som,
                    "include_ocr": include_ocr,
                    "draw_grid": draw_grid
                }),
            )
            .await?;
        let mut obs: ObservationResult = serde_json::from_value(v["observation"].clone())
            .map_err(|e| WinUseError::Internal(format!("invalid guest observation: {e}")))?;
        if let Some(b64) = v["image_b64"].as_str() {
            obs.image_bytes = B64.decode(b64).unwrap_or_default();
        }
        obs.mode = self.mode;
        Ok(obs)
    }

    async fn observe_fast_visual(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult> {
        self.observe(hwnd, monitor_index, false, Some(false), draw_grid)
            .await
    }

    async fn click(&self, input: &ClickInput) -> WinUseResult<ActionOutcome> {
        if !input.modifiers.is_empty() || input.hold_ms > 0 {
            self.needs(2, "modifiers, hold_ms").await?;
        }
        self.act("/api/click", input).await
    }

    async fn move_pointer(&self, x: i32, y: i32) -> WinUseResult<ActionOutcome> {
        self.needs(2, "move").await?;
        self.act("/api/move", &json!({ "x": x, "y": y })).await
    }

    async fn type_text(&self, input: &TypeInput) -> WinUseResult<ActionOutcome> {
        let place = input.screen_xy.filter(|_| input.element.is_none());
        if place.is_some() && self.input_version().await? < 2 {
            // Such an agent types where the focus is and does not look at the place.
            let click = ClickInput {
                screen_xy: place,
                prefer_cursorless: false,
                ..ClickInput::default()
            };
            self.act("/api/click", &click).await?;
            tokio::time::sleep(Duration::from_millis(55)).await;
        }
        self.act("/api/type", input).await
    }

    async fn hotkey(&self, input: &KeysInput) -> WinUseResult<ActionOutcome> {
        if input.repeat > 1 || input.hold_ms > 0 {
            self.needs(2, "repeat, hold_ms").await?;
        }
        self.act("/api/hotkey", input).await
    }

    async fn scroll(&self, input: &ScrollInput) -> WinUseResult<ActionOutcome> {
        if !input.modifiers.is_empty() {
            self.needs(2, "modifiers").await?;
        }
        self.act("/api/scroll", input).await
    }

    async fn drag(&self, input: &DragInput) -> WinUseResult<ActionOutcome> {
        if input.path.len() > 2 || !input.modifiers.is_empty() {
            self.needs(2, "via, modifiers").await?;
        }
        let mut body = json!(input);
        // What an agent of version 1 reads instead of the path.
        if let (Some(from), Some(to)) = (input.path.first(), input.path.last()) {
            body["sx"] = json!(from.0);
            body["sy"] = json!(from.1);
            body["ex"] = json!(to.0);
            body["ey"] = json!(to.1);
        }
        self.act("/api/drag", &body).await
    }

    async fn window_control(
        &self,
        hwnd: isize,
        action: &str,
        x: Option<i32>,
        y: Option<i32>,
        width: Option<i32>,
        height: Option<i32>,
    ) -> WinUseResult<ActionOutcome> {
        let v = self
            .post_rpc(
                "/api/window_control",
                json!({ "hwnd": hwnd, "action": action, "x": x, "y": y, "width": width, "height": height }),
            )
            .await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            v["detail"].as_str().unwrap_or("ok").to_string(),
        ))
    }

    async fn launch_app(
        &self,
        target: &str,
        args: &[String],
        trackable_interpreter: bool,
    ) -> WinUseResult<ActionOutcome> {
        let v = self
            .post_rpc(
                "/api/launch_app",
                json!({
                    "target": target,
                    "args": args,
                    "trackable_interpreter": trackable_interpreter
                }),
            )
            .await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            v["detail"].as_str().unwrap_or("ok").to_string(),
        ))
    }

    async fn clipboard_read(&self) -> WinUseResult<String> {
        let v = self.post_rpc("/api/clipboard_read", json!({})).await?;
        Ok(v["text"].as_str().unwrap_or("").to_string())
    }

    async fn clipboard_write(&self, text: &str) -> WinUseResult<()> {
        self.post_rpc("/api/clipboard_write", json!({ "text": text }))
            .await?;
        Ok(())
    }
}

/// What `IsolationManager::active` hands out: the driver of the current mode, with every
/// input call (click, type, hotkey, scroll, drag) marked in the runtime while it runs
/// (`RuntimeState::enter_own_input`). The mark is set here, around the driver, so that it
/// covers every way a driver sends input (SendInput, UI Automation patterns, posted
/// messages, a guest agent) and cannot be forgotten in a new driver. For the same reason this
/// is where the input is shown to the person (`RuntimeState::cue`), at the moment it goes out,
/// and where nothing gets through while the AI may only look.
/// Everything else is passed through unchanged.
struct OwnInputMarking {
    inner: Arc<dyn IsolationDriver>,
    runtime: Arc<RuntimeState>,
}

#[async_trait]
impl IsolationDriver for OwnInputMarking {
    fn mode(&self) -> IsolationMode {
        self.inner.mode()
    }
    fn is_available(&self) -> bool {
        self.inner.is_available()
    }
    async fn list_windows(&self) -> WinUseResult<Vec<WindowInfo>> {
        self.inner.list_windows().await
    }
    async fn observe(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        include_som: bool,
        include_ocr: Option<bool>,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult> {
        self.inner
            .observe(hwnd, monitor_index, include_som, include_ocr, draw_grid)
            .await
    }
    async fn observe_fast_visual(
        &self,
        hwnd: Option<isize>,
        monitor_index: i32,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult> {
        self.inner
            .observe_fast_visual(hwnd, monitor_index, draw_grid)
            .await
    }
    async fn click(&self, input: &ClickInput) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        let _own_input = self.runtime.enter_own_input();
        if let Some(point) = input.point() {
            self.runtime.cue(LiveCue::Press {
                point,
                button: input.button,
                clicks: input.clicks,
            });
        }
        self.inner.click(input).await
    }
    async fn move_pointer(&self, x: i32, y: i32) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        let _own_input = self.runtime.enter_own_input();
        self.inner.move_pointer(x, y).await
    }
    async fn type_text(&self, input: &TypeInput) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        let _own_input = self.runtime.enter_own_input();
        self.runtime.cue(LiveCue::Typing {
            chars: input.text.chars().count(),
        });
        self.inner.type_text(input).await
    }
    async fn hotkey(&self, input: &KeysInput) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        let _own_input = self.runtime.enter_own_input();
        // A character that could be part of a text is not shown, and not kept in the log
        // either: a password can be typed one key press at a time.
        let chord = display_chord(&input.keys);
        let types_a_character = chord.is_none();
        self.runtime.cue(match chord {
            Some(chord) => LiveCue::Keys { chord },
            None => LiveCue::Typing { chars: 1 },
        });
        let mut done = self.inner.hotkey(input).await?;
        if types_a_character {
            done.detail = "Pressed a key that types a character".to_string();
        }
        Ok(done)
    }
    async fn scroll(&self, input: &ScrollInput) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        let _own_input = self.runtime.enter_own_input();
        let (dx, dy) = input.way();
        self.runtime.cue(LiveCue::Scroll {
            point: input.point(),
            dx,
            dy,
        });
        self.inner.scroll(input).await
    }
    async fn drag(&self, input: &DragInput) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        let _own_input = self.runtime.enter_own_input();
        self.runtime.cue(LiveCue::Drag {
            path: input.path.clone(),
            duration_ms: input.duration_ms,
        });
        self.inner.drag(input).await
    }
    async fn window_control(
        &self,
        hwnd: isize,
        action: &str,
        x: Option<i32>,
        y: Option<i32>,
        width: Option<i32>,
        height: Option<i32>,
    ) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        self.inner
            .window_control(hwnd, action, x, y, width, height)
            .await
    }
    async fn launch_app(
        &self,
        target: &str,
        args: &[String],
        trackable_interpreter: bool,
    ) -> WinUseResult<ActionOutcome> {
        self.runtime.ensure_may_touch()?;
        self.inner
            .launch_app(target, args, trackable_interpreter)
            .await
    }
    async fn clipboard_read(&self) -> WinUseResult<String> {
        self.inner.clipboard_read().await
    }
    async fn clipboard_write(&self, text: &str) -> WinUseResult<()> {
        self.runtime.ensure_may_touch()?;
        self.inner.clipboard_write(text).await
    }
}

/// Manages seamless runtime switching between `host`, `vdesktop`, `sandbox`, and `hyperv`.
pub struct IsolationManager {
    runtime: Arc<RuntimeState>,
    host: Arc<HostDriver>,
    vdesktop: Arc<HostDriver>,
    sandbox: Arc<GuestAgentDriver>,
    hyperv: Arc<GuestAgentDriver>,
    guest_modes_configured: bool,
}

/// Whether the person who set up this PC configured a guest agent that the guest modes
/// (`sandbox`, `hyperv`) can go to: a guest mode is the configured start mode
/// (`isolation.default_mode`), or the agent's address in `config.json` names another machine.
///
/// With the built-in defaults neither is true: the address is this PC's own loopback port,
/// where no guest agent in a VM or in Windows Sandbox can be reached. Whatever listens there
/// runs on this desktop, and in a guest mode it would receive every GUI action without any of
/// the host-side window checks. The address is classified the way the HTTP client reads it
/// (so `127.1`, `localhost.` or `[::1]` are this PC too); one that cannot be read counts as
/// not configured.
pub fn guest_modes_configured_by_person(cfg: &AppConfig) -> bool {
    if cfg.isolation.default_mode.is_guest() {
        return true;
    }
    let host = cfg.isolation.guest_agent_host.trim();
    if host.is_empty() {
        return false;
    }
    let port = cfg.isolation.guest_agent_port;
    let endpoint = format!("http://{host}:{port}/");
    let Ok(parsed) = reqwest::Url::parse(&endpoint) else {
        return false;
    };
    // The value must be a plain host: nothing in it may turn into a path, a user name or
    // another port once it is put into the agent's URL.
    let is_plain_host = parsed.path() == "/"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && parsed.port_or_known_default() == Some(port);
    is_plain_host && !is_loopback_http_url(&endpoint)
}

impl IsolationManager {
    pub fn new(cfg: AppConfig, runtime: Arc<RuntimeState>, policy: Arc<PolicyEngine>) -> Arc<Self> {
        let guest_modes_configured = guest_modes_configured_by_person(&cfg);
        let host = Arc::new(HostDriver::new(
            cfg.clone(),
            Arc::clone(&runtime),
            Arc::clone(&policy),
            IsolationMode::Host,
        ));
        let vdesktop = Arc::new(HostDriver::new(
            cfg.clone(),
            Arc::clone(&runtime),
            Arc::clone(&policy),
            IsolationMode::VDesktop,
        ));
        let sandbox = Arc::new(GuestAgentDriver::new(
            IsolationMode::Sandbox,
            &cfg.isolation.guest_agent_host,
            cfg.isolation.guest_agent_port,
            &cfg.isolation.guest_agent_token,
        ));
        let hyperv = Arc::new(GuestAgentDriver::new(
            IsolationMode::HyperV,
            &cfg.isolation.guest_agent_host,
            cfg.isolation.guest_agent_port,
            &cfg.isolation.guest_agent_token,
        ));
        Arc::new(Self {
            runtime,
            host,
            vdesktop,
            sandbox,
            hyperv,
            guest_modes_configured,
        })
    }

    /// See [`guest_modes_configured_by_person`]. `switch_mode` refuses a guest mode when
    /// this is false.
    pub fn guest_modes_configured(&self) -> bool {
        self.guest_modes_configured
    }

    pub fn active(&self) -> Arc<dyn IsolationDriver> {
        let driver: Arc<dyn IsolationDriver> = match self.runtime.isolation_mode() {
            IsolationMode::Host => self.host.clone(),
            IsolationMode::VDesktop => self.vdesktop.clone(),
            IsolationMode::Sandbox => self.sandbox.clone(),
            IsolationMode::HyperV => self.hyperv.clone(),
        };
        Arc::new(OwnInputMarking {
            inner: driver,
            runtime: Arc::clone(&self.runtime),
        })
    }

    pub fn switch_mode(&self, mode: IsolationMode) -> IsolationMode {
        self.runtime.set_isolation_mode(mode);
        mode
    }

    pub fn backend_summary(&self) -> Value {
        json!({
            "active_mode": self.runtime.isolation_mode().as_str(),
            "backends": {
                "host": { "available": true, "description": "Acts on the interactive desktop through UI Automation and real mouse and keyboard input" },
                "vdesktop": { "available": true, "description": "Same as host: acts on the interactive desktop, no separate desktop and no isolation" },
                "sandbox": { "available": self.guest_modes_configured && self.sandbox.is_available(), "description": "Windows Sandbox Guest Agent bridge (needs a guest agent on another machine, configured by the person in config.json)" },
                "hyperv": { "available": self.guest_modes_configured && self.hyperv.is_available(), "description": "Hyper-V VM Guest Agent bridge (needs a guest agent on another machine, configured by the person in config.json)" }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::PointerButton;

    /// Clicking the label "Password" of a web form puts the focus into the password field. The
    /// label itself is harmless, so the text went there.
    #[test]
    fn a_label_does_not_lead_text_into_a_password_field() {
        let control = |is_password: bool| ElementNode {
            is_password,
            ..Default::default()
        };
        let code = |focused| ensure_focus_takes_text(focused).map_err(|e| e.code());
        assert_eq!(code(Ok(Some(control(true)))), Err("POLICY_DENIED"));
        assert_eq!(code(Err("no answer".into())), Err("STALE_ELEMENT"));
        assert_eq!(code(Ok(Some(control(false)))), Ok(()));
        assert_eq!(code(Ok(None)), Ok(()));
    }

    /// Something that answers like a guest agent, and notes what it was asked.
    async fn guest(
        health: Value,
    ) -> (
        GuestAgentDriver,
        Arc<std::sync::Mutex<Vec<(String, Value)>>>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let notes = Arc::clone(&asked);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = Vec::new();
                let (head, body) = loop {
                    let mut part = [0u8; 4096];
                    let n = stream.read(&mut part).await.unwrap();
                    request.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length: usize = head
                        .lines()
                        .filter_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")?
                                .trim()
                                .parse()
                                .ok()
                        })
                        .next()
                        .unwrap_or(0);
                    if body.len() >= length {
                        break (head.to_string(), body.to_string());
                    }
                };
                let path = head.split(' ').nth(1).unwrap_or("").to_string();
                let answer = if path == "/health" {
                    health.to_string()
                } else {
                    let body = serde_json::from_str(&body).unwrap_or(Value::Null);
                    notes.lock().unwrap().push((path, body));
                    json!({ "ok": true, "detail": "done" }).to_string()
                };
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                    answer.len()
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        let driver = GuestAgentDriver::new(IsolationMode::HyperV, "127.0.0.1", port, "t");
        (driver, asked)
    }

    /// The agent in the guest is often not updated together with the server. One of version
    /// 2.1 does not know the place of a text: it cleared and filled in the field that happened
    /// to have the focus. And a click with ctrl became a click without, reported as done.
    #[tokio::test]
    async fn an_older_guest_agent_is_not_asked_for_what_it_does_not_know() {
        let typing = TypeInput {
            screen_xy: Some((30, 40)),
            text: "hello".into(),
            clear_first: true,
            ..Default::default()
        };
        let add_to_selection = ClickInput {
            screen_xy: Some((5, 6)),
            modifiers: vec!["ctrl".into()],
            ..Default::default()
        };
        let paths = |asked: &std::sync::Mutex<Vec<(String, Value)>>| -> Vec<String> {
            let asked = asked.lock().unwrap();
            asked.iter().map(|(path, _)| path.clone()).collect()
        };

        let (old, asked) = guest(json!({ "ok": true, "role": "guest_agent" })).await;
        old.type_text(&typing).await.unwrap();
        assert_eq!(paths(&asked), ["/api/click", "/api/type"]);
        assert_eq!(asked.lock().unwrap()[0].1["screen_xy"], json!([30, 40]));
        let why = old.click(&add_to_selection).await.unwrap_err();
        assert_eq!(why.code(), "NOT_SUPPORTED");
        assert!(old.move_pointer(1, 2).await.is_err());
        let ten_times = KeysInput {
            keys: vec!["down".into()],
            repeat: 10,
            ..Default::default()
        };
        assert!(old.hotkey(&ten_times).await.is_err());
        assert_eq!(paths(&asked).len(), 2, "nothing else was asked for");

        let health = json!({ "ok": true, "input": INPUT_VERSION });
        let (new, asked) = guest(health).await;
        new.type_text(&typing).await.unwrap();
        new.click(&add_to_selection).await.unwrap();
        assert_eq!(paths(&asked), ["/api/type", "/api/click"]);
    }

    /// A driver that does nothing and says so.
    struct Idle(IsolationMode);

    #[async_trait]
    impl IsolationDriver for Idle {
        fn mode(&self) -> IsolationMode {
            self.0
        }
        fn is_available(&self) -> bool {
            true
        }
        async fn list_windows(&self) -> WinUseResult<Vec<WindowInfo>> {
            Ok(Vec::new())
        }
        async fn observe(
            &self,
            _: Option<isize>,
            _: i32,
            _: bool,
            _: Option<bool>,
            _: bool,
        ) -> WinUseResult<ObservationResult> {
            Err(WinUseError::NotSupported("test".into()))
        }
        async fn observe_fast_visual(
            &self,
            _: Option<isize>,
            _: i32,
            _: bool,
        ) -> WinUseResult<ObservationResult> {
            Err(WinUseError::NotSupported("test".into()))
        }
        async fn click(&self, _: &ClickInput) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "click"))
        }
        async fn move_pointer(&self, _: i32, _: i32) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "move"))
        }
        async fn type_text(&self, _: &TypeInput) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "type"))
        }
        async fn hotkey(&self, _: &KeysInput) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "hotkey"))
        }
        async fn scroll(&self, _: &ScrollInput) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "scroll"))
        }
        async fn drag(&self, _: &DragInput) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "drag"))
        }
        async fn window_control(
            &self,
            _: isize,
            _: &str,
            _: Option<i32>,
            _: Option<i32>,
            _: Option<i32>,
            _: Option<i32>,
        ) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "window"))
        }
        async fn launch_app(&self, _: &str, _: &[String], _: bool) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "launch"))
        }
        async fn clipboard_read(&self) -> WinUseResult<String> {
            Ok(String::new())
        }
        async fn clipboard_write(&self, _: &str) -> WinUseResult<()> {
            Ok(())
        }
    }

    /// Everything that sends input is shown to the person when it goes out: where, which
    /// button, which way. What is typed is not: a cue has the number of characters and
    /// nothing else. In a guest mode the input goes to another desktop, so nothing is shown.
    #[tokio::test]
    async fn input_is_shown_when_it_goes_out_and_typed_text_never_is() {
        for mode in [IsolationMode::Host, IsolationMode::HyperV] {
            let runtime = RuntimeState::new(mode);
            let mut shown = runtime.subscribe_live();
            let driver = OwnInputMarking {
                inner: Arc::new(Idle(mode)),
                runtime: Arc::clone(&runtime),
            };
            let at = Some((40, 50));
            let click = ClickInput {
                screen_xy: at,
                button: PointerButton::Right,
                clicks: 2,
                ..Default::default()
            };
            driver.click(&click).await.unwrap();
            let typing = TypeInput {
                text: "hunter2 \u{65e5}".into(),
                ..Default::default()
            };
            driver.type_text(&typing).await.unwrap();
            // One letter could belong to a password that is sent key by key.
            let mut logged = Vec::new();
            for keys in [&["ctrl", "s"][..], &["h"]] {
                let keys = KeysInput {
                    keys: keys.iter().map(|k| (*k).to_string()).collect(),
                    ..Default::default()
                };
                // The log keeps what the driver says of an action.
                logged.push(driver.hotkey(&keys).await.unwrap().detail);
            }
            assert_eq!(logged[1], "Pressed a key that types a character");
            assert_ne!(logged[0], logged[1]);
            for (screen_xy, direction, amount) in [(at, "down", 3), (None, "left", 2)] {
                let scroll = ScrollInput {
                    screen_xy,
                    direction: direction.into(),
                    amount,
                    ..Default::default()
                };
                driver.scroll(&scroll).await.unwrap();
            }
            let drag = DragInput {
                path: vec![(1, 2), (90, 2), (30, 40)],
                duration_ms: 300,
                ..Default::default()
            };
            driver.drag(&drag).await.unwrap();

            let mut cues = Vec::new();
            while let Ok(cue) = shown.try_recv() {
                cues.push(cue);
            }
            // While the AI may only look, nothing reaches the driver, and nothing is shown.
            runtime.set_look_only(true);
            let told = shown.try_recv();
            assert!(matches!(told, Ok(LiveCue::State { .. })), "{told:?}");
            let refused = [
                driver.click(&click).await,
                driver.move_pointer(1, 2).await,
                driver.type_text(&typing).await,
                driver.hotkey(&KeysInput::default()).await,
                driver.scroll(&ScrollInput::default()).await,
                driver.drag(&drag).await,
                driver
                    .window_control(1, "close", None, None, None, None)
                    .await,
                driver.launch_app("notepad", &[], false).await,
                driver
                    .clipboard_write("x")
                    .await
                    .map(|()| ActionOutcome::new("", "")),
            ];
            for outcome in refused {
                assert_eq!(outcome.unwrap_err().code(), "LOOK_ONLY");
            }
            assert!(shown.try_recv().is_err());

            if mode.is_guest() {
                assert!(cues.is_empty(), "{cues:?}");
                continue;
            }
            assert_eq!(
                cues,
                [
                    LiveCue::Press {
                        point: (40, 50),
                        button: PointerButton::Right,
                        clicks: 2,
                    },
                    LiveCue::Typing { chars: 9 },
                    LiveCue::Keys {
                        chord: "Ctrl + S".into(),
                    },
                    LiveCue::Typing { chars: 1 },
                    LiveCue::Scroll {
                        point: at,
                        dx: 0,
                        dy: 3,
                    },
                    LiveCue::Scroll {
                        point: None,
                        dx: -2,
                        dy: 0,
                    },
                    LiveCue::Drag {
                        path: vec![(1, 2), (90, 2), (30, 40)],
                        duration_ms: 300,
                    },
                ]
            );
        }
    }

    /// `switch_mode` may enter a guest mode only when the person configured a guest: an agent
    /// address on another machine, or a guest mode as the start mode. The built-in address is
    /// this PC's own loopback port in every spelling the HTTP client accepts.
    #[test]
    fn guest_modes_count_as_configured_only_for_another_machine_or_a_guest_start_mode() {
        let with_host = |host: &str| {
            let mut cfg = AppConfig::default();
            cfg.isolation.guest_agent_host = host.to_string();
            cfg
        };
        assert_eq!(AppConfig::default().isolation.guest_agent_host, "127.0.0.1");
        assert!(!guest_modes_configured_by_person(&AppConfig::default()));
        for this_pc in [
            "127.0.0.1",
            "127.0.0.2",
            "127.1",
            "2130706433",
            "0x7f.0.0.1",
            "0.0.0.0",
            "0",
            "localhost",
            "LocalHost",
            "localhost.",
            "foo.localhost",
            "[::1]",
            "[::]",
            "[::ffff:127.0.0.1]",
            "",
            "   ",
            // Not an address the HTTP client can use at all: not configured either.
            "::1",
            "bad host",
            "http://127.0.0.1",
        ] {
            assert!(
                !guest_modes_configured_by_person(&with_host(this_pc)),
                "'{this_pc}' must count as this PC / not configured"
            );
        }
        for other_machine in [
            "192.168.56.101",
            "172.20.144.7",
            "192.0.2.10",
            "sandbox-vm",
            "vm01.example.internal",
            "[fe80::1]",
        ] {
            assert!(
                guest_modes_configured_by_person(&with_host(other_machine)),
                "'{other_machine}' is another machine"
            );
        }
        // A guest mode as the configured start mode is the person's decision too, whatever
        // the address is.
        for mode in [IsolationMode::Sandbox, IsolationMode::HyperV] {
            let mut cfg = AppConfig::default();
            cfg.isolation.default_mode = mode;
            assert!(guest_modes_configured_by_person(&cfg));
        }
        let mut vdesktop = AppConfig::default();
        vdesktop.isolation.default_mode = IsolationMode::VDesktop;
        assert!(!guest_modes_configured_by_person(&vdesktop));
    }
}
