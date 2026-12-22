use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use winuse_common::{
    display_chord, AppConfig, ElementNode, IsolationMode, LiveCue, ObservationResult,
    PointerButton, RuntimeState, WinUseError, WinUseResult, WindowInfo,
};
use winuse_security::{is_loopback_http_url, PolicyEngine};
use winuse_win32::{
    clipboard_read_text, clipboard_write_text, control_window, focus_window,
    is_valid_child_of_root, launch_app_with_options, list_windows, observe_desktop,
    observe_fast_visual, post_background_click, post_background_text, send_hotkey,
    send_mouse_click, send_mouse_drag, send_mouse_scroll, send_unicode_text, uia_invoke_element,
    uia_scroll_element, uia_set_value, ObserveParams, UiaActionError,
};

#[derive(Debug, Clone)]
pub struct ActionOutcome {
    pub method: String,
    pub detail: String,
    pub spawned_pid: Option<u32>,
}

impl ActionOutcome {
    pub fn new(method: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            detail: detail.into(),
            spawned_pid: None,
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
    async fn click(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        button: &str,
        clicks: u32,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome>;
    async fn type_text(
        &self,
        element: Option<&ElementNode>,
        text: &str,
        clear_first: bool,
        press_enter: bool,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome>;
    async fn hotkey(&self, keys: &[String]) -> WinUseResult<ActionOutcome>;
    async fn scroll(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        direction: &str,
        amount: i32,
    ) -> WinUseResult<ActionOutcome>;
    async fn drag(
        &self,
        sx: i32,
        sy: i32,
        ex: i32,
        ey: i32,
        button: &str,
        duration_ms: u64,
    ) -> WinUseResult<ActionOutcome>;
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

    async fn click(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        button: &str,
        clicks: u32,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome> {
        let _session = self.runtime.enter_control_session()?;
        let el_opt = element.cloned();
        let btn = button.to_string();
        let rt = Arc::clone(&self.runtime);
        let restore_cursor = self.policy.restore_cursor_after_fallback();

        tokio::task::spawn_blocking(move || {
            // 1. Cursorless UIA Invoke/Toggle/Select for single left-click
            if prefer_cursorless && btn == "left" && clicks == 1 {
                if let Some(ref el) = el_opt {
                    match uia_invoke_element(el.hwnd, el.rect, &el.name) {
                        Ok(method) => {
                            return Ok(ActionOutcome::new(
                                method.to_string(),
                                format!(
                                    "Cursorless {method} on element #{} '{}'",
                                    el.element_id, el.name
                                ),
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
                        Err(UiaActionError::FallbackAllowed(_)) => {}
                    }
                }
            }

            let (sx, sy) = screen_xy
                .or_else(|| el_opt.as_ref().map(|e| e.rect.center()))
                .ok_or_else(|| {
                    WinUseError::InvalidParams("click requires element_id or (x, y)".into())
                })?;

            // 2. If element exposes its own native Win32 child HWND (distinct from the top-level
            //    root window), try non-focusing background click for standard Win32 Button controls.
            //    NEVER post background messages to a top-level root window or windowless element.
            if prefer_cursorless && clicks == 1 {
                if let Some(ref el) = el_opt {
                    if el.control_type == "Button"
                        && is_valid_child_of_root(el.native_hwnd, el.hwnd)
                        && post_background_click(el.native_hwnd, sx, sy, &btn)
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

            // 3. Fast Win32 SendInput with instant cursor restoration
            send_mouse_click(&rt, sx, sy, &btn, clicks, restore_cursor)?;
            Ok(ActionOutcome::new(
                "send_input",
                format!("Clicked {btn} x{clicks} at ({sx}, {sy})"),
            ))
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    async fn type_text(
        &self,
        element: Option<&ElementNode>,
        text: &str,
        clear_first: bool,
        press_enter: bool,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome> {
        let _session = self.runtime.enter_control_session()?;
        let el_opt = element.cloned();
        let text_owned = text.to_string();
        let rt = Arc::clone(&self.runtime);
        let restore_cursor = self.policy.restore_cursor_after_fallback();

        tokio::task::spawn_blocking(move || {
            if prefer_cursorless && !press_enter {
                if let Some(ref el) = el_opt {
                    match uia_set_value(el.hwnd, el.rect, &text_owned) {
                        Ok(method) => {
                            return Ok(ActionOutcome::new(
                                method.to_string(),
                                format!("Cursorless UIA SetValue into element #{}", el.element_id),
                            ));
                        }
                        Err(UiaActionError::InFlightOrCommitted(msg)) => {
                            return Err(WinUseError::Timeout(msg));
                        }
                        Err(UiaActionError::Stale(msg)) => {
                            return Err(WinUseError::StaleElement(msg));
                        }
                        Err(UiaActionError::FallbackAllowed(_)) => {}
                    }
                    if !clear_first
                        && el.control_type == "Edit"
                        && is_valid_child_of_root(el.native_hwnd, el.hwnd)
                        && post_background_text(el.native_hwnd, &text_owned)
                    {
                        return Ok(ActionOutcome::new(
                            "bg_wm_char",
                            format!("Background WM_CHAR into native_hwnd={}", el.native_hwnd),
                        ));
                    }
                }
            }

            if let Some(ref el) = el_opt {
                if el.hwnd != 0 {
                    let _ = focus_window(el.hwnd);
                }
                let (cx, cy) = el.rect.center();
                send_mouse_click(&rt, cx, cy, "left", 1, restore_cursor)?;
                std::thread::sleep(Duration::from_millis(35));
            }
            if clear_first {
                send_hotkey(&rt, &["ctrl".into(), "a".into()])?;
                std::thread::sleep(Duration::from_millis(20));
                send_hotkey(&rt, &["backspace".into()])?;
                std::thread::sleep(Duration::from_millis(20));
            }
            send_unicode_text(&rt, &text_owned, press_enter)?;
            Ok(ActionOutcome::new(
                "send_input_unicode",
                format!(
                    "Typed {} chars (enter={press_enter})",
                    text_owned.chars().count()
                ),
            ))
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    async fn hotkey(&self, keys: &[String]) -> WinUseResult<ActionOutcome> {
        let _session = self.runtime.enter_control_session()?;
        let keys_owned = keys.to_vec();
        let rt = Arc::clone(&self.runtime);
        tokio::task::spawn_blocking(move || {
            send_hotkey(&rt, &keys_owned)?;
            Ok(ActionOutcome::new(
                "send_input_hotkey",
                format!("Pressed hotkey {}", keys_owned.join("+")),
            ))
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    async fn scroll(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        direction: &str,
        amount: i32,
    ) -> WinUseResult<ActionOutcome> {
        let _session = self.runtime.enter_control_session()?;
        let el_opt = element.cloned();
        let dir = direction.to_string();
        let rt = Arc::clone(&self.runtime);
        let restore_cursor = self.policy.restore_cursor_after_fallback();

        tokio::task::spawn_blocking(move || {
            if let Some(ref el) = el_opt {
                if let Ok(method) = uia_scroll_element(el.hwnd, el.rect, &dir, amount) {
                    return Ok(ActionOutcome::new(
                        method.to_string(),
                        format!("Cursorless UIA scroll {dir} x{amount}"),
                    ));
                }
            }
            let xy = screen_xy.or_else(|| el_opt.as_ref().map(|e| e.rect.center()));
            send_mouse_scroll(
                &rt,
                xy.map(|p| p.0),
                xy.map(|p| p.1),
                &dir,
                amount,
                restore_cursor,
            )?;
            Ok(ActionOutcome::new(
                "send_input_wheel",
                format!("Scrolled {dir} x{amount}"),
            ))
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    async fn drag(
        &self,
        sx: i32,
        sy: i32,
        ex: i32,
        ey: i32,
        button: &str,
        duration_ms: u64,
    ) -> WinUseResult<ActionOutcome> {
        let _session = self.runtime.enter_control_session()?;
        let btn = button.to_string();
        let rt = Arc::clone(&self.runtime);
        tokio::task::spawn_blocking(move || {
            send_mouse_drag(&rt, &[(sx, sy), (ex, ey)], &btn, duration_ms)?;
            Ok(ActionOutcome::new(
                "send_input_drag",
                format!("Dragged ({sx},{sy}) -> ({ex},{ey})"),
            ))
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?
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
        }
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
            .map_err(|e| {
                WinUseError::Internal(format!(
                    "Guest Agent ({}) unreachable at {}: {e}",
                    self.mode.as_str(),
                    self.base_url
                ))
            })?;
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

    async fn click(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        button: &str,
        clicks: u32,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome> {
        let v = self
            .post_rpc(
                "/api/click",
                json!({
                    "element": element,
                    "screen_xy": screen_xy,
                    "button": button,
                    "clicks": clicks,
                    "prefer_cursorless": prefer_cursorless
                }),
            )
            .await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            v["detail"].as_str().unwrap_or("ok").to_string(),
        ))
    }

    async fn type_text(
        &self,
        element: Option<&ElementNode>,
        text: &str,
        clear_first: bool,
        press_enter: bool,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome> {
        let v = self
            .post_rpc(
                "/api/type",
                json!({
                    "element": element,
                    "text": text,
                    "clear_first": clear_first,
                    "press_enter": press_enter,
                    "prefer_cursorless": prefer_cursorless
                }),
            )
            .await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            v["detail"].as_str().unwrap_or("ok").to_string(),
        ))
    }

    async fn hotkey(&self, keys: &[String]) -> WinUseResult<ActionOutcome> {
        let v = self
            .post_rpc("/api/hotkey", json!({ "keys": keys }))
            .await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            v["detail"].as_str().unwrap_or("ok").to_string(),
        ))
    }

    async fn scroll(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        direction: &str,
        amount: i32,
    ) -> WinUseResult<ActionOutcome> {
        let v = self
            .post_rpc(
                "/api/scroll",
                json!({
                    "element": element,
                    "screen_xy": screen_xy,
                    "direction": direction,
                    "amount": amount
                }),
            )
            .await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            v["detail"].as_str().unwrap_or("ok").to_string(),
        ))
    }

    async fn drag(
        &self,
        sx: i32,
        sy: i32,
        ex: i32,
        ey: i32,
        button: &str,
        duration_ms: u64,
    ) -> WinUseResult<ActionOutcome> {
        let v = self
            .post_rpc(
                "/api/drag",
                json!({ "sx": sx, "sy": sy, "ex": ex, "ey": ey, "button": button, "duration_ms": duration_ms }),
            )
            .await?;
        Ok(ActionOutcome::new(
            format!("guest_{}", self.mode.as_str()),
            v["detail"].as_str().unwrap_or("ok").to_string(),
        ))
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
/// is where the input is shown to the person (`RuntimeState::cue`), at the moment it goes out.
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
    async fn click(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        button: &str,
        clicks: u32,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome> {
        let _own_input = self.runtime.enter_own_input();
        if let Some(point) = screen_xy.or_else(|| element.map(|e| e.rect.center())) {
            self.runtime.cue(LiveCue::Press {
                point,
                button: PointerButton::from_arg(button),
                clicks,
            });
        }
        self.inner
            .click(element, screen_xy, button, clicks, prefer_cursorless)
            .await
    }
    async fn type_text(
        &self,
        element: Option<&ElementNode>,
        text: &str,
        clear_first: bool,
        press_enter: bool,
        prefer_cursorless: bool,
    ) -> WinUseResult<ActionOutcome> {
        let _own_input = self.runtime.enter_own_input();
        self.runtime.cue(LiveCue::Typing {
            chars: text.chars().count(),
        });
        self.inner
            .type_text(element, text, clear_first, press_enter, prefer_cursorless)
            .await
    }
    async fn hotkey(&self, keys: &[String]) -> WinUseResult<ActionOutcome> {
        let _own_input = self.runtime.enter_own_input();
        self.runtime.cue(match display_chord(keys) {
            Some(chord) => LiveCue::Keys { chord },
            // A character that could be part of a text is not shown.
            None => LiveCue::Typing { chars: 1 },
        });
        self.inner.hotkey(keys).await
    }
    async fn scroll(
        &self,
        element: Option<&ElementNode>,
        screen_xy: Option<(i32, i32)>,
        direction: &str,
        amount: i32,
    ) -> WinUseResult<ActionOutcome> {
        let _own_input = self.runtime.enter_own_input();
        let (dx, dy) = match direction {
            "up" => (0, -amount),
            "left" => (-amount, 0),
            "right" => (amount, 0),
            _ => (0, amount),
        };
        self.runtime.cue(LiveCue::Scroll {
            point: screen_xy.or_else(|| element.map(|e| e.rect.center())),
            dx,
            dy,
        });
        self.inner
            .scroll(element, screen_xy, direction, amount)
            .await
    }
    async fn drag(
        &self,
        sx: i32,
        sy: i32,
        ex: i32,
        ey: i32,
        button: &str,
        duration_ms: u64,
    ) -> WinUseResult<ActionOutcome> {
        let _own_input = self.runtime.enter_own_input();
        self.runtime.cue(LiveCue::Drag {
            path: vec![(sx, sy), (ex, ey)],
            duration_ms,
        });
        self.inner.drag(sx, sy, ex, ey, button, duration_ms).await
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
        self.inner
            .launch_app(target, args, trackable_interpreter)
            .await
    }
    async fn clipboard_read(&self) -> WinUseResult<String> {
        self.inner.clipboard_read().await
    }
    async fn clipboard_write(&self, text: &str) -> WinUseResult<()> {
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
        async fn click(
            &self,
            _: Option<&ElementNode>,
            _: Option<(i32, i32)>,
            _: &str,
            _: u32,
            _: bool,
        ) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "click"))
        }
        async fn type_text(
            &self,
            _: Option<&ElementNode>,
            _: &str,
            _: bool,
            _: bool,
            _: bool,
        ) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "type"))
        }
        async fn hotkey(&self, _: &[String]) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "hotkey"))
        }
        async fn scroll(
            &self,
            _: Option<&ElementNode>,
            _: Option<(i32, i32)>,
            _: &str,
            _: i32,
        ) -> WinUseResult<ActionOutcome> {
            Ok(ActionOutcome::new("idle", "scroll"))
        }
        async fn drag(
            &self,
            _: i32,
            _: i32,
            _: i32,
            _: i32,
            _: &str,
            _: u64,
        ) -> WinUseResult<ActionOutcome> {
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
            driver.click(None, at, "right", 2, true).await.unwrap();
            driver
                .type_text(None, "hunter2 \u{65e5}", false, false, true)
                .await
                .unwrap();
            let chord = ["ctrl".to_string(), "s".to_string()];
            driver.hotkey(&chord).await.unwrap();
            // One letter could belong to a password that is sent key by key.
            driver.hotkey(&["h".to_string()]).await.unwrap();
            driver.scroll(None, at, "down", 3).await.unwrap();
            driver.scroll(None, None, "left", 2).await.unwrap();
            driver.drag(1, 2, 30, 40, "left", 300).await.unwrap();

            let mut cues = Vec::new();
            while let Ok(cue) = shown.try_recv() {
                cues.push(cue);
            }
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
                        path: vec![(1, 2), (30, 40)],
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
