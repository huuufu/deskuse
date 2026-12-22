//! The actions on the desktop: look, click, type, press keys, scroll, drag, and work with
//! windows, programs and the clipboard.
//!
//! What they have in common comes first: who is in control, which window is meant, what is
//! really under a point, and the picture that answers an action.

use super::*;

/// What a handler returns: the content of the answer, a line for the log, and the risk.
type Done = (Vec<Value>, String, RiskLevel);

impl ToolRegistry {
    /// Gate GUI write operations against both runtime stop/takeover state and the configured
    /// `human_yield_cooldown_ms` after physical user mouse/keyboard input between AI turns.
    pub(super) fn check_human_yield_cooldown(&self) -> WinUseResult<()> {
        self.runtime.ensure_can_act()?;
        if self.cfg.control_guard.enable_human_yield
            && self.cfg.control_guard.human_yield_cooldown_ms > 0
        {
            if let Some(elapsed_ms) = self.runtime.millis_since_human_input() {
                if elapsed_ms < self.cfg.control_guard.human_yield_cooldown_ms {
                    return Err(WinUseError::UserControlYielded {
                        reason: format!(
                            "physical user input detected {}ms ago (cooldown {}ms)",
                            elapsed_ms, self.cfg.control_guard.human_yield_cooldown_ms
                        ),
                    });
                }
            }
        }
        Ok(())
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
        if win.pid != 0 && win.pid == std::process::id() {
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
        if !is_hwnd_owned_by_or_same(pw.hwnd, exp) {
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
    pub(super) fn validate_element_freshness(
        &self,
        som_obs: &ObservationResult,
        target_el: &ElementNode,
        point_win: Option<&WindowInfo>,
        live_el_probe: &PointProbe,
    ) -> WinUseResult<()> {
        self.validate_element_age(som_obs, target_el)?;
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
                "SoM element #{} was captured in mode '{}' but active mode is '{}'; call observe again.",
                target_el.element_id,
                som_obs.mode.as_str(),
                cur_mode.as_str()
            )));
        }
        let age_sec = UtcTimestamp::now().seconds_since(som_obs.timestamp);
        if age_sec > SOM_OBSERVATION_TTL_SEC {
            return Err(WinUseError::StaleElement(format!(
                "SoM element #{} is stale ({}s old, max {}s); call observe again.",
                target_el.element_id, age_sec, SOM_OBSERVATION_TTL_SEC
            )));
        }
        Ok(())
    }

    /// The part of the freshness check that compares the cached element with the live
    /// control at its position. Only called for a window that may be acted on.
    pub(super) fn validate_element_against_live_control(
        &self,
        som_obs: &ObservationResult,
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
                        "Real-time UIA freshness probe failed for SoM element #{} ({probe_err}); call observe again.",
                        target_el.element_id
                    )));
                }
                None
            }
        };
        let expected_hwnd = if target_el.hwnd != 0 {
            target_el.hwnd
        } else {
            som_obs.target_hwnd.unwrap_or(0)
        };
        if self.is_host_desktop() && expected_hwnd != 0 {
            let live_hwnd = point_win
                .map(|w| w.hwnd)
                .filter(|&h| h != 0)
                .or_else(|| live_el.map(|e| e.hwnd).filter(|&h| h != 0));
            match live_hwnd {
                Some(lh) if is_hwnd_owned_by_or_same(lh, expected_hwnd) => {}
                Some(lh) => {
                    return Err(WinUseError::StaleElement(format!(
                        "SoM element #{} belongs to hwnd={} but live window at target coordinates is hwnd={}; call observe again.",
                        target_el.element_id, expected_hwnd, lh
                    )));
                }
                None => {
                    return Err(WinUseError::StaleElement(format!(
                        "SoM element #{} belongs to hwnd={} but no live window was found at target coordinates; call observe again.",
                        target_el.element_id, expected_hwnd
                    )));
                }
            }
        }
        if let Some(live) = live_el {
            if live.is_password && !target_el.is_password {
                return Err(WinUseError::StaleElement(format!(
                    "SoM element #{} is now a password input; refusing stale action.",
                    target_el.element_id
                )));
            }
            let cached_name = target_el.name.trim().to_lowercase();
            let live_name = live.name.trim().to_lowercase();
            if !cached_name.is_empty()
                && !live_name.is_empty()
                && cached_name != live_name
                && !live_name.contains(&cached_name)
                && !cached_name.contains(&live_name)
            {
                // No names here: the live control's name is text from the screen that the
                // model has not been shown through an observation.
                return Err(WinUseError::StaleElement(format!(
                    "SoM element #{} no longer matches the control at its position; call observe again.",
                    target_el.element_id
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

    pub(super) async fn resolve_target_window_unique(
        &self,
        query: &str,
    ) -> WinUseResult<WindowInfo> {
        let q = query.trim().to_string();
        if q.is_empty() {
            return Err(WinUseError::InvalidParams(
                "target_window cannot be empty".into(),
            ));
        }
        let candidates = if self.is_host_desktop() {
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
            .map_err(|e| WinUseError::Internal(e.to_string()))?
        } else {
            let wins = self.isolation.active().list_windows().await?;
            find_window_candidates_in_list(&q, &wins)
        };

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
                Err(WinUseError::AmbiguousWindow(format!(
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
        let already_fg = tokio::time::timeout(
            Duration::from_secs(3),
            tokio::task::spawn_blocking(move || is_window_same_app_foreground(hwnd, pid)),
        )
        .await
        .map_err(|_| {
            WinUseError::FocusFailed(format!("Foreground check timed out for hwnd={hwnd}"))
        })?
        .map_err(|e| WinUseError::Internal(e.to_string()))?;

        if already_fg {
            return Ok(false);
        }

        for attempt in 0..2 {
            let focus_ok = tokio::time::timeout(
                Duration::from_secs(3),
                tokio::task::spawn_blocking(move || focus_window(hwnd)),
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

            tokio::time::sleep(Duration::from_millis(if attempt == 0 { 95 } else { 90 })).await;
            self.runtime.ensure_can_act()?;

            let verified = tokio::time::timeout(
                Duration::from_secs(3),
                tokio::task::spawn_blocking(move || is_window_same_app_foreground(hwnd, pid)),
            )
            .await
            .map_err(|_| {
                WinUseError::FocusFailed(format!(
                    "Foreground verification timed out for hwnd={hwnd}"
                ))
            })?
            .map_err(|e| WinUseError::Internal(e.to_string()))?;

            if verified {
                return Ok(true);
            }
            if !focus_ok && attempt == 1 {
                break;
            }
        }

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

    /// Capture a fast (~20ms) composited screenshot right after a GUI action while preserving
    /// `latest_som_observation`, honoring `locked_hwnd` privacy boundaries, and tracking the
    /// active monitor on multi-display setups.
    pub(super) async fn finalize_gui_result(
        &self,
        args: &Value,
        mut payload: Value,
        refocused: Option<WindowInfo>,
        target_hwnd_hint: Option<isize>,
        default_return_screenshot: bool,
    ) -> Vec<Value> {
        let can_capture = self.runtime.ensure_can_act().is_ok();
        let return_screenshot = can_capture
            && args
                .get("return_screenshot")
                .and_then(|v| v.as_bool())
                .unwrap_or(default_return_screenshot);
        let wait_after_ms = args
            .get("wait_after_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(180)
            .clamp(0, 3000);
        let draw_grid = args
            .get("draw_grid")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if return_screenshot && wait_after_ms > 0 {
            let _settling = phase("settle");
            tokio::time::sleep(Duration::from_millis(wait_after_ms)).await;
        }
        // Re-check after sleep so an emergency stop / human takeover arriving during wait_after_ms
        // still prevents capturing a screenshot.
        let return_screenshot = return_screenshot && self.runtime.ensure_can_act().is_ok();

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
                        &serde_json::to_string_pretty(&payload).unwrap_or_default(),
                    );
                    return vec![raw_text_content(wrapped)];
                }
            }
            let (cap_hwnd, mon_idx) = if let Some(lh) = locked {
                (Some(lh), 0)
            } else if self.is_host_desktop() {
                let ref_hwnd = target_hwnd_hint
                    .or_else(|| refocused.as_ref().map(|w| w.hwnd))
                    .or_else(|| fg_now.as_ref().map(|w| w.hwnd));
                let mon = ref_hwnd.map(monitor_index_for_hwnd).unwrap_or(0);
                (None, mon)
            } else {
                (target_hwnd_hint, 0)
            };

            let seeing = phase("screenshot");
            let seen = self
                .isolation
                .active()
                .observe_fast_visual(cap_hwnd, mon_idx, draw_grid)
                .await;
            drop(seeing);
            if let Ok(obs_raw) = seen {
                let obs = Arc::new(obs_raw);
                self.runtime.record_visual_observation(Arc::clone(&obs));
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
                    obj.insert("visual_ms".into(), json!(obs.timing_ms.total_ms));
                }
                let wrapped = wrap_untrusted_screen_text(
                    &serde_json::to_string_pretty(&payload).unwrap_or_default(),
                );
                return vec![
                    json!({ "type": "image", "data": b64, "mimeType": obs.mime_type }),
                    raw_text_content(wrapped),
                ];
            }
        }

        let wrapped =
            wrap_untrusted_screen_text(&serde_json::to_string_pretty(&payload).unwrap_or_default());
        vec![raw_text_content(wrapped)]
    }

    /// The picture of the screen or of a window, with its controls.
    pub(super) async fn observe(&self, args: &Value) -> WinUseResult<Done> {
        let shown = Shown::start(&self.runtime, LiveAction::Look);
        if let Some(tw) = args.get("target_window").and_then(|v| v.as_str()) {
            if !tw.trim().is_empty() {
                let _ = self
                    .ensure_target_window_foreground(Some(tw), None, false, true)
                    .await?;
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
        let obs_raw = match driver
            .observe(hwnd, monitor_index, include_som, include_ocr, draw_grid)
            .await
        {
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
        if let Some(ref aw) = obs.active_window {
            if !is_ai_host_browser_window(aw) {
                self.runtime.set_last_target_window(Some(aw.clone()));
            }
        }

        let elements_json: Vec<Value> = obs.elements.iter().map(|e| e.to_compact_json()).collect();
        let meta = json!({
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
        let wrapped =
            wrap_untrusted_screen_text(&serde_json::to_string_pretty(&meta).unwrap_or_default());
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

    /// Click a control or a point.
    pub(super) async fn click(&self, args: &Value) -> WinUseResult<Done> {
        self.check_human_yield_cooldown()?;
        let shown = Shown::start(&self.runtime, LiveAction::Click);
        let target_window = args.get("target_window").and_then(|v| v.as_str());
        let explicit_hwnd = args
            .get("hwnd")
            .and_then(|v| v.as_i64())
            .map(|v| v as isize);
        let obs_id = args.get("observation_id").and_then(|v| v.as_str());
        let element_id = args
            .get("element_id")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let x = parse_coord_f64(args, "x");
        let y = parse_coord_f64(args, "y");
        if element_id.is_none() && (x.is_none() || y.is_none()) {
            return Err(WinUseError::InvalidParams(
                "click requires 'element_id' or both '(x, y)' coordinates".into(),
            ));
        }
        let button = args
            .get("button")
            .and_then(|v| v.as_str())
            .unwrap_or("left");
        let clicks = args.get("clicks").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
        let prefer_cursorless = args
            .get("prefer_cursorless")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("UI click");

        let som_obs = self.resolve_observation_for_element(obs_id)?;
        let coord_obs = self.resolve_observation_for_coords(obs_id)?;
        let target_el = if let Some(eid) = element_id {
            let o = som_obs.as_ref().ok_or(WinUseError::ElementNotFound(eid))?;
            Some(
                o.find_element(eid)
                    .cloned()
                    .ok_or(WinUseError::ElementNotFound(eid))?,
            )
        } else {
            None
        };

        let (resolved_target, refocused) = self
            .ensure_target_window_foreground(target_window, explicit_hwnd, false, true)
            .await?;

        // When targeting a SoM element_id, always anchor screen_xy to the element's center
        // so freshness probes, occlusion checks, and the actual click target never diverge.
        let screen_xy = if let Some(ref el) = target_el {
            Some(el.rect.center())
        } else if let (Some(ix), Some(iy)) = (x, y) {
            if let Some(ref o) = coord_obs {
                Some(o.image_to_screen_f64(ix, iy))
            } else {
                Some((ix.round() as i32, iy.round() as i32))
            }
        } else {
            None
        };

        if self.is_host_desktop() {
            if let Some(xy) = screen_xy {
                self.validate_host_screen_point(xy, "desktop_click")?;
            }
        }
        shown.aim(screen_xy, target_el.as_ref());

        // Always probe the live window and UIA control at target screen coordinates on host
        // desktop (both for (x, y) coordinates and cached SoM element_id) to block occlusion
        // by always-on-top windows and TOCTOU spoofing.
        let (point_win, uia_probe) = if self.is_host_desktop() {
            let win = screen_xy.and_then(|(sx, sy)| window_from_point(sx, sy));
            let _checking = phase("check");
            let probe = match screen_xy {
                Some(point) => probe_point(point).await,
                None => Ok(None),
            };
            (win, probe)
        } else {
            (None, Ok(None))
        };

        let expected_hwnd = explicit_hwnd
            .or_else(|| resolved_target.as_ref().map(|w| w.hwnd))
            .or_else(|| self.runtime.locked_hwnd())
            .or_else(|| coord_obs.as_ref().and_then(|o| o.target_hwnd));
        if let Some(xy) = screen_xy {
            self.verify_point_matches_target_window(
                xy,
                point_win.as_ref(),
                expected_hwnd,
                "desktop_click",
            )?;
        }

        if let (Some(obs), Some(el)) = (som_obs.as_ref(), target_el.as_ref()) {
            self.validate_element_freshness(obs, el, point_win.as_ref(), &uia_probe)?;
        } else if self.is_host_desktop() && screen_xy.is_some() {
            // A program that does not answer in time hangs or is in the middle of
            // something. One that answers with an error has no usable support for UI
            // Automation, and can be clicked all the same.
            if let Err(ProbeError::TimedOut(ref probe_err)) = uia_probe {
                return Err(WinUseError::StaleElement(format!(
                    "Real-time UIA safety probe timed out at target coordinates ({probe_err}); call observe again."
                )));
            }
        }

        let point_el = uia_probe.ok().flatten();
        if target_el.is_none() {
            shown.aim(screen_xy, point_el.as_ref());
        }
        let target_win = if self.is_host_desktop() {
            let Some(pw) = point_win else {
                return Err(WinUseError::StaleElement(format!(
                    "No live window found at target coordinate {:?} for desktop_click; refusing blind click.",
                    screen_xy
                )));
            };
            self.ensure_not_self_or_control_window(&pw, "desktop_click")?;
            Some(pw)
        } else {
            None
        };

        let decision = match (point_el.as_ref(), target_el.as_ref()) {
            (Some(live), Some(cached)) => stricter_decision(
                self.policy.evaluate_click(target_win.as_ref(), Some(live)),
                self.policy
                    .evaluate_click(target_win.as_ref(), Some(cached)),
            ),
            (Some(live), None) => self.policy.evaluate_click(target_win.as_ref(), Some(live)),
            (None, Some(cached)) => self
                .policy
                .evaluate_click(target_win.as_ref(), Some(cached)),
            (None, None) => self.policy.evaluate_click(target_win.as_ref(), None),
        };
        let summary = format!(
            "click {button} x{clicks} on {}",
            target_el
                .as_ref()
                .map(|e| format!("#{} '{}'", e.element_id, e.name))
                .unwrap_or_else(|| format!("{screen_xy:?}"))
        );
        let risk = self
            .enforce_policy(
                decision,
                "desktop_click",
                &summary,
                reason,
                target_win.as_ref(),
            )
            .await?;

        let out = self
            .isolation
            .active()
            .click(
                target_el.as_ref(),
                screen_xy,
                button,
                clicks,
                prefer_cursorless,
            )
            .await?;
        let hint_hwnd = explicit_hwnd
            .or_else(|| resolved_target.as_ref().map(|w| w.hwnd))
            .or_else(|| target_win.as_ref().map(|w| w.hwnd));
        let content = self
            .finalize_gui_result(
                args,
                json!({ "ok": true, "method": out.method, "detail": out.detail }),
                refocused,
                hint_hwnd,
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Type text into a control, at a point, or where the keyboard focus is.
    pub(super) async fn type_text(&self, args: &Value) -> WinUseResult<Done> {
        self.check_human_yield_cooldown()?;
        let shown = Shown::start(&self.runtime, LiveAction::Type);
        let text = args
            .get("text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| WinUseError::InvalidParams("missing 'text'".into()))?;
        let target_window = args.get("target_window").and_then(|v| v.as_str());
        let explicit_hwnd = args
            .get("hwnd")
            .and_then(|v| v.as_i64())
            .map(|v| v as isize);
        let obs_id = args.get("observation_id").and_then(|v| v.as_str());
        let element_id = args
            .get("element_id")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let x = parse_coord_f64(args, "x");
        let y = parse_coord_f64(args, "y");
        let clear_first = args
            .get("clear_first")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let press_enter = args
            .get("press_enter")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let prefer_cursorless = args
            .get("prefer_cursorless")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("type text");

        let som_obs = self.resolve_observation_for_element(obs_id)?;
        let coord_obs = self.resolve_observation_for_coords(obs_id)?;
        let target_el = if let Some(eid) = element_id {
            let o = som_obs.as_ref().ok_or(WinUseError::ElementNotFound(eid))?;
            Some(
                o.find_element(eid)
                    .cloned()
                    .ok_or(WinUseError::ElementNotFound(eid))?,
            )
        } else {
            None
        };

        let (resolved_target, refocused) = self
            .ensure_target_window_foreground(target_window, explicit_hwnd, true, true)
            .await?;

        let click_screen_xy = if target_el.is_none() {
            if let (Some(ix), Some(iy)) = (x, y) {
                Some(
                    coord_obs
                        .as_ref()
                        .map(|o| o.image_to_screen_f64(ix, iy))
                        .unwrap_or((ix.round() as i32, iy.round() as i32)),
                )
            } else {
                None
            }
        } else {
            None
        };

        // Inspect live window & UIA element BEFORE performing any click or typing
        // (covers both explicit (x, y) click-to-focus AND cached SoM element_id targets).
        let probe_xy = click_screen_xy.or_else(|| target_el.as_ref().map(|e| e.rect.center()));
        if self.is_host_desktop() {
            if let Some(xy) = probe_xy {
                self.validate_host_screen_point(xy, "desktop_type")?;
            }
        }
        if probe_xy.is_some() {
            shown.aim(probe_xy, target_el.as_ref());
        }
        let (point_win, uia_probe) = if let Some((sx, sy)) = probe_xy {
            if self.is_host_desktop() {
                let _checking = phase("check");
                let win = window_from_point(sx, sy);
                let probe = probe_point((sx, sy)).await;
                (win, probe)
            } else {
                (None, Ok(None))
            }
        } else {
            (None, Ok(None))
        };

        let expected_hwnd = explicit_hwnd
            .or_else(|| resolved_target.as_ref().map(|w| w.hwnd))
            .or_else(|| self.runtime.locked_hwnd())
            .or_else(|| coord_obs.as_ref().and_then(|o| o.target_hwnd));
        if let Some(xy) = probe_xy {
            self.verify_point_matches_target_window(
                xy,
                point_win.as_ref(),
                expected_hwnd,
                "desktop_type",
            )?;
        }

        if let (Some(obs), Some(el)) = (som_obs.as_ref(), target_el.as_ref()) {
            self.validate_element_freshness(obs, el, point_win.as_ref(), &uia_probe)?;
        } else if self.is_host_desktop() && probe_xy.is_some() {
            // Any error: whether the field takes a password is not known then.
            if let Err(ref probe_err) = uia_probe {
                return Err(WinUseError::StaleElement(format!(
                    "The control at the target could not be checked before typing ({probe_err}); call observe again, or focus the field and type without a target."
                )));
            }
        }

        let click_point_el = uia_probe.ok().flatten();
        let target_win = if self.is_host_desktop() {
            let resolved_win = if probe_xy.is_some() {
                let Some(pw) = point_win else {
                    return Err(WinUseError::StaleElement(format!(
                        "No live window found at target coordinate {:?} for desktop_type; refusing blind input.",
                        probe_xy
                    )));
                };
                pw
            } else {
                get_foreground_window_info().ok_or_else(|| {
                    WinUseError::FocusFailed(
                        "No active foreground window available for desktop_type; focus a target window first."
                            .into(),
                    )
                })?
            };
            self.ensure_not_self_or_control_window(&resolved_win, "desktop_type")?;
            Some(resolved_win)
        } else {
            None
        };

        // A call with neither element_id nor (x, y) types into whatever control has the
        // keyboard focus. Look at that control now, so the password-field rule covers
        // this path like the targeted ones. A probe that cannot answer fails closed:
        // a timeout, no UI Automation, an error for the focused control or an
        // unreadable IsPassword all refuse the call. Only UI Automation's own answer
        // "no control has the focus" lets it through without a control to judge.
        let focused_el = if probe_xy.is_none() && self.is_host_desktop() {
            let _checking = phase("check");
            let probe = match tokio::task::spawn_blocking(uia_focused_element_checked).await {
                Ok(res) => res,
                Err(e) => Err(format!("UIA focus probe task failed: {e}")),
            };
            focused_control_for_untargeted_typing(probe)?
        } else {
            None
        };
        // The live control the text will go to: the one at the target point, or the
        // focused one when the call has no target.
        let live_el = click_point_el.as_ref().or(focused_el.as_ref());
        if target_el.is_none() {
            let place = probe_xy.or_else(|| focused_el.as_ref().map(|e| e.rect.center()));
            shown.aim(place, live_el);
        }

        if let Some((sx, sy)) = click_screen_xy {
            let click_dec = self
                .policy
                .evaluate_click(target_win.as_ref(), click_point_el.as_ref());
            self.enforce_policy(
                click_dec,
                "desktop_type",
                &format!("click-to-focus ({sx}, {sy}) before typing"),
                reason,
                target_win.as_ref(),
            )
            .await?;
        }

        let decision = match (live_el, target_el.as_ref()) {
            (Some(live), Some(cached)) => stricter_decision(
                self.policy
                    .evaluate_type(target_win.as_ref(), Some(live), text, press_enter),
                self.policy
                    .evaluate_type(target_win.as_ref(), Some(cached), text, press_enter),
            ),
            (Some(live), None) => {
                self.policy
                    .evaluate_type(target_win.as_ref(), Some(live), text, press_enter)
            }
            (None, Some(cached)) => {
                self.policy
                    .evaluate_type(target_win.as_ref(), Some(cached), text, press_enter)
            }
            (None, None) => self
                .policy
                .evaluate_type(target_win.as_ref(), None, text, press_enter),
        };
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
            [live_el, target_el.as_ref()],
        );
        let summary = format!("type {} chars (enter={press_enter})", text.chars().count());
        let risk = self
            .enforce_policy(
                decision,
                "desktop_type",
                &summary,
                reason,
                target_win.as_ref(),
            )
            .await?;

        // Only click-to-focus AFTER both click and type policies have passed, and propagate errors.
        if let Some(screen_xy) = click_screen_xy {
            self.isolation
                .active()
                .click(None, Some(screen_xy), "left", 1, false)
                .await?;
            tokio::time::sleep(Duration::from_millis(55)).await;
            self.runtime.ensure_can_act()?;
        }

        let out = self
            .isolation
            .active()
            .type_text(
                target_el.as_ref(),
                text,
                clear_first,
                press_enter,
                prefer_cursorless,
            )
            .await?;
        let hint_hwnd = explicit_hwnd
            .or_else(|| resolved_target.as_ref().map(|w| w.hwnd))
            .or_else(|| target_win.as_ref().map(|w| w.hwnd));
        let content = self
            .finalize_gui_result(
                args,
                json!({ "ok": true, "method": out.method, "detail": out.detail }),
                refocused,
                hint_hwnd,
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Press keys at the same time.
    pub(super) async fn hotkey(&self, args: &Value) -> WinUseResult<Done> {
        self.check_human_yield_cooldown()?;
        let shown = Shown::start(&self.runtime, LiveAction::Keys);
        let keys = parse_keys_arg(args.get("keys"))?;
        let target_window = args.get("target_window").and_then(|v| v.as_str());
        let explicit_hwnd = args
            .get("hwnd")
            .and_then(|v| v.as_i64())
            .map(|v| v as isize);
        let (resolved_target, refocused) = self
            .ensure_target_window_foreground(target_window, explicit_hwnd, true, true)
            .await?;

        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("hotkey");
        let fg = if self.is_host_desktop() {
            let win = get_foreground_window_info().ok_or_else(|| {
                WinUseError::FocusFailed(
                    "No active foreground window available for desktop_hotkey; focus a target window first."
                        .into(),
                )
            })?;
            self.ensure_not_self_or_control_window(&win, "desktop_hotkey")?;
            if self.policy.is_sensitive_window(&win) {
                return Err(WinUseError::PolicyDenied(format!(
                    "Sending hotkey to blocked/sensitive window '{}' ({}) is forbidden.",
                    self.safe_window_title(&win),
                    win.process_name
                )));
            }
            Some(win)
        } else {
            None
        };
        let mut decision = self.policy.evaluate_hotkey(fg.as_ref(), &keys);
        // Enter and Space activate the control that has the keyboard focus, like a
        // click on it, in whatever chord they are sent. With approval prompts on,
        // that control is looked up and rated by the risk keywords a click would be
        // rated by. (With prompts off nothing would be asked either way, so the
        // lookup is skipped.)
        if !self.cfg.autonomous_mode && self.is_host_desktop() {
            if let Some(key) = chord_activation(&keys) {
                let probe = match tokio::task::spawn_blocking(uia_focused_element_checked).await {
                    Ok(res) => res,
                    Err(e) => Err(format!("UIA focus probe task failed: {e}")),
                };
                decision =
                    stricter_decision(decision, activation_key_decision(&self.policy, key, probe));
            }
        }
        let summary = format!("hotkey {}", keys.join("+"));
        let risk = self
            .enforce_policy(decision, "desktop_hotkey", &summary, reason, fg.as_ref())
            .await?;
        let out = self.isolation.active().hotkey(&keys).await?;
        let hint_hwnd = explicit_hwnd
            .or_else(|| resolved_target.as_ref().map(|w| w.hwnd))
            .or_else(|| fg.as_ref().map(|w| w.hwnd));
        let content = self
            .finalize_gui_result(
                args,
                json!({ "ok": true, "method": out.method, "detail": out.detail }),
                refocused,
                hint_hwnd,
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Turn the mouse wheel.
    pub(super) async fn scroll(&self, args: &Value) -> WinUseResult<Done> {
        self.check_human_yield_cooldown()?;
        let shown = Shown::start(&self.runtime, LiveAction::Scroll);
        let target_window = args.get("target_window").and_then(|v| v.as_str());
        let explicit_hwnd = args
            .get("hwnd")
            .and_then(|v| v.as_i64())
            .map(|v| v as isize);
        let obs_id = args.get("observation_id").and_then(|v| v.as_str());
        let direction = args
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("down");
        let amount = args.get("amount").and_then(|v| v.as_i64()).unwrap_or(4) as i32;
        let element_id = args
            .get("element_id")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let x = parse_coord_f64(args, "x");
        let y = parse_coord_f64(args, "y");

        let som_obs = self.resolve_observation_for_element(obs_id)?;
        let coord_obs = self.resolve_observation_for_coords(obs_id)?;
        let target_el = if let Some(eid) = element_id {
            let o = som_obs.as_ref().ok_or(WinUseError::ElementNotFound(eid))?;
            Some(
                o.find_element(eid)
                    .cloned()
                    .ok_or(WinUseError::ElementNotFound(eid))?,
            )
        } else {
            None
        };

        let (resolved_target, refocused) = self
            .ensure_target_window_foreground(target_window, explicit_hwnd, false, true)
            .await?;

        let screen_xy = if let Some(ref el) = target_el {
            Some(el.rect.center())
        } else if let (Some(ix), Some(iy)) = (x, y) {
            Some(
                coord_obs
                    .as_ref()
                    .map(|o| o.image_to_screen_f64(ix, iy))
                    .unwrap_or((ix.round() as i32, iy.round() as i32)),
            )
        } else {
            None
        };

        if self.is_host_desktop() {
            if let Some(xy) = screen_xy {
                self.validate_host_screen_point(xy, "desktop_scroll")?;
                shown.aim(Some(xy), target_el.as_ref());
                let point_win = window_from_point(xy.0, xy.1);
                let expected_hwnd = explicit_hwnd
                    .or_else(|| resolved_target.as_ref().map(|w| w.hwnd))
                    .or_else(|| self.runtime.locked_hwnd())
                    .or_else(|| coord_obs.as_ref().and_then(|o| o.target_hwnd));
                self.verify_point_matches_target_window(
                    xy,
                    point_win.as_ref(),
                    expected_hwnd,
                    "desktop_scroll",
                )?;
                if let (Some(obs), Some(el)) = (som_obs.as_ref(), target_el.as_ref()) {
                    let uia_probe = probe_point(xy).await;
                    self.validate_element_freshness(obs, el, point_win.as_ref(), &uia_probe)?;
                }
                let Some(ref pw) = point_win else {
                    return Err(WinUseError::StaleElement(format!(
                        "No live window found at target coordinate ({},{}) for desktop_scroll; refusing blind scroll.",
                        xy.0, xy.1
                    )));
                };
                self.ensure_not_self_or_control_window(pw, "desktop_scroll")?;
                if self.policy.is_sensitive_window(pw) {
                    return Err(WinUseError::PolicyDenied(format!(
                        "Scrolling blocked/sensitive window '{}' ({}) is forbidden.",
                        self.safe_window_title(pw),
                        pw.process_name
                    )));
                }
            } else {
                let fg = get_foreground_window_info().ok_or_else(|| {
                    WinUseError::FocusFailed(
                        "No active foreground window available for desktop_scroll; focus a target window first."
                            .into(),
                    )
                })?;
                self.ensure_not_self_or_control_window(&fg, "desktop_scroll")?;
                if self.policy.is_sensitive_window(&fg) {
                    return Err(WinUseError::PolicyDenied(format!(
                        "Scrolling blocked/sensitive window '{}' ({}) is forbidden.",
                        self.safe_window_title(&fg),
                        fg.process_name
                    )));
                }
            }
        }

        let out = self
            .isolation
            .active()
            .scroll(target_el.as_ref(), screen_xy, direction, amount)
            .await?;
        let hint_hwnd = explicit_hwnd.or_else(|| resolved_target.as_ref().map(|w| w.hwnd));
        let content = self
            .finalize_gui_result(
                args,
                json!({ "ok": true, "method": out.method, "detail": out.detail }),
                refocused,
                hint_hwnd,
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, RiskLevel::L1Low))
    }

    /// Drag from one point to another.
    pub(super) async fn drag(&self, args: &Value) -> WinUseResult<Done> {
        self.check_human_yield_cooldown()?;
        let shown = Shown::start(&self.runtime, LiveAction::Drag);
        let target_window = args.get("target_window").and_then(|v| v.as_str());
        let explicit_hwnd = args
            .get("hwnd")
            .and_then(|v| v.as_i64())
            .map(|v| v as isize);
        let obs_id = args.get("observation_id").and_then(|v| v.as_str());

        let sx = parse_coord_f64(args, "start_x")
            .ok_or_else(|| WinUseError::InvalidParams("missing start_x".into()))?;
        let sy = parse_coord_f64(args, "start_y")
            .ok_or_else(|| WinUseError::InvalidParams("missing start_y".into()))?;
        let ex = parse_coord_f64(args, "end_x")
            .ok_or_else(|| WinUseError::InvalidParams("missing end_x".into()))?;
        let ey = parse_coord_f64(args, "end_y")
            .ok_or_else(|| WinUseError::InvalidParams("missing end_y".into()))?;
        let button = args
            .get("button")
            .and_then(|v| v.as_str())
            .unwrap_or("left");
        let duration_ms = clamp_drag_duration_ms(args.get("duration_ms").and_then(|v| v.as_u64()));
        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("drag");

        let obs = self.resolve_observation_for_coords(obs_id)?;

        let (resolved_target, refocused) = self
            .ensure_target_window_foreground(target_window, explicit_hwnd, false, true)
            .await?;

        let (psx, psy) = obs
            .as_ref()
            .map(|o| o.image_to_screen_f64(sx, sy))
            .unwrap_or((sx.round() as i32, sy.round() as i32));
        let (pex, pey) = obs
            .as_ref()
            .map(|o| o.image_to_screen_f64(ex, ey))
            .unwrap_or((ex.round() as i32, ey.round() as i32));
        let risk = if self.is_host_desktop() {
            self.validate_host_screen_point((psx, psy), "desktop_drag")?;
            self.validate_host_screen_point((pex, pey), "desktop_drag")?;
            shown.aim(Some((psx, psy)), None);
            let start_win = window_from_point(psx, psy);
            let end_win = window_from_point(pex, pey);
            let expected_hwnd = explicit_hwnd
                .or_else(|| resolved_target.as_ref().map(|w| w.hwnd))
                .or_else(|| self.runtime.locked_hwnd())
                .or_else(|| obs.as_ref().and_then(|o| o.target_hwnd));
            self.verify_point_matches_target_window(
                (psx, psy),
                start_win.as_ref(),
                expected_hwnd,
                "desktop_drag",
            )?;
            let Some(sw) = start_win else {
                return Err(WinUseError::StaleElement(format!(
                    "No live window found at drag start ({psx},{psy}); refusing blind drag."
                )));
            };
            let Some(ew) = end_win else {
                return Err(WinUseError::StaleElement(format!(
                    "No live window found at drag end ({pex},{pey}); refusing blind drag."
                )));
            };
            self.ensure_not_self_or_control_window(&sw, "desktop_drag")?;
            self.ensure_not_self_or_control_window(&ew, "desktop_drag")?;
            let dec = stricter_decision(
                self.policy.evaluate_click(Some(&sw), None),
                self.policy.evaluate_click(Some(&ew), None),
            );
            let r = self
                .enforce_policy(
                    dec,
                    "desktop_drag",
                    &format!("drag ({psx},{psy}) -> ({pex},{pey})"),
                    reason,
                    Some(&sw),
                )
                .await?;
            r.max(RiskLevel::L2Medium)
        } else {
            RiskLevel::L2Medium
        };
        let out = self
            .isolation
            .active()
            .drag(psx, psy, pex, pey, button, duration_ms)
            .await?;
        let hint_hwnd = explicit_hwnd.or_else(|| resolved_target.as_ref().map(|w| w.hwnd));
        let content = self
            .finalize_gui_result(
                args,
                json!({ "ok": true, "method": out.method, "detail": out.detail }),
                refocused,
                hint_hwnd,
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Focus, move, resize, close or pin a window.
    pub(super) async fn window_control(&self, args: &Value) -> WinUseResult<Done> {
        let action = args
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| WinUseError::InvalidParams("missing 'action'".into()))?;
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
        let out = self
            .isolation
            .active()
            .window_control(hwnd, action, x, y, width, height)
            .await?;
        if matches!(action, "focus" | "maximize" | "restore") {
            if let Some(ref w) = win {
                if !is_ai_host_browser_window(w) {
                    self.runtime.set_last_target_window(Some(w.clone()));
                }
            }
        }
        let content = self
            .finalize_gui_result(
                args,
                json!({ "ok": true, "detail": out.detail }),
                win.filter(|_| matches!(action, "focus" | "maximize" | "restore")),
                Some(hwnd),
                matches!(action, "focus" | "maximize" | "restore" | "move_resize"),
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Start a program or open a file or an address.
    pub(super) async fn launch_app(&self, args: &Value) -> WinUseResult<Done> {
        self.runtime.ensure_can_act()?;
        let target = args
            .get("target")
            .and_then(|v| v.as_str())
            .ok_or_else(|| WinUseError::InvalidParams("missing 'target'".into()))?;
        let cli_args: Vec<String> = args
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let shown =
            Shown::start_named(&self.runtime, LiveAction::Launch, Some(launch_name(target)));
        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("launch app");
        let decision = self.policy.evaluate_launch_app_with_args(target, &cli_args);
        let launch_summary = if cli_args.is_empty() {
            format!("launch '{target}'")
        } else {
            let redacted_args = self.policy.redact_text(&cli_args.join(" "));
            format!("launch '{}' {}", target, approval_text(&redacted_args).0)
        };
        let risk = self
            .enforce_policy(
                decision,
                "desktop_launch_app",
                &launch_summary,
                reason,
                None,
            )
            .await?;
        self.runtime.ensure_can_act()?;
        // Bind EVERY script interpreter, direct script/executable file, non-whitelisted
        // executable (e.g. `ffmpeg`/`curl`), or whitelisted launcher invoked with risky
        // executable/script/loopback arguments into a kill-on-close Job Object so BOTH
        // EmergencyStopped and HumanTakeover terminate them immediately. Only benign
        // whitelisted GUI apps (e.g. Notepad/Excel opening a document) and standard web
        // URLs stay outside Job tracking so user apps are never unexpectedly closed.
        let should_track_job = should_track_launch_in_job(&self.policy, target, &cli_args);
        let out = self
            .isolation
            .active()
            .launch_app(target, &cli_args, should_track_job)
            .await?;
        if should_track_job {
            if let Some(pid) = out.spawned_pid {
                let _ = self.shell.track_launched_pid(pid, &launch_summary);
                match self.runtime.state() {
                    EngineState::EmergencyStopped => {
                        self.shell.kill_all_sessions().await;
                        return Err(WinUseError::EmergencyStopped);
                    }
                    EngineState::HumanTakeover => {
                        self.shell.kill_all_sessions().await;
                        return Err(WinUseError::HumanTakeoverActive);
                    }
                    _ => {}
                }
            }
        }
        let content = self
            .finalize_gui_result(
                args,
                json!({ "ok": true, "method": out.method, "detail": out.detail }),
                None,
                None,
                args.get("return_screenshot")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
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
        if action == "write" {
            let text = args
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or_else(|| WinUseError::InvalidParams("missing 'text'".into()))?;
            let reason = args
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("clipboard write");
            let dec = self.policy.evaluate_clipboard_write(text);
            let risk = self
                .enforce_policy(dec, "desktop_clipboard", "write clipboard", reason, None)
                .await?;
            self.isolation.active().clipboard_write(text).await?;
            shown.done();
            Ok((
                vec![text_content(
                    json!({ "ok": true, "chars": text.chars().count() }),
                )],
                format!("wrote {} chars to clipboard", text.chars().count()),
                risk,
            ))
        } else {
            let text = self.isolation.active().clipboard_read().await?;
            let safe = wrap_untrusted_screen_text(&self.policy.redact_text(&text));
            shown.done();
            Ok((
                vec![raw_text_content(safe)],
                "read clipboard (PII redacted)".into(),
                RiskLevel::L0ReadOnly,
            ))
        }
    }

    /// Wait for a time or for a window.
    pub(super) async fn wait(&self, args: &Value) -> WinUseResult<Done> {
        let shown = Shown::start(&self.runtime, LiveAction::Wait);
        let ms = args
            .get("ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(800)
            .clamp(50, 15_000);
        if let Some(title_sub) = args.get("wait_for_window_title").and_then(|v| v.as_str()) {
            let needle = title_sub.to_ascii_lowercase();
            let timeout_ms = args
                .get("timeout_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(8000)
                .clamp(300, 30_000);
            let deadline = Instant::now() + Duration::from_millis(timeout_ms);
            while Instant::now() < deadline {
                self.runtime.ensure_can_act()?;
                let wins = self.isolation.active().list_windows().await?;
                // Matched against what the result shows: a sensitive window has no
                // title for this purpose, and other titles are matched after
                // scrubbing. Otherwise "matched: true" would confirm a guess about
                // a title that is masked everywhere else.
                if let Some(found) = wins
                    .into_iter()
                    .find(|w| self.wait_title_matches(w, &needle))
                {
                    shown.done();
                    let safe_title = self.safe_window_title(&found);
                    let wrapped = wrap_untrusted_screen_text(
                        &serde_json::to_string_pretty(&json!({
                            "matched": true,
                            "hwnd": found.hwnd,
                            "title": safe_title,
                            "process_name": found.process_name,
                            "is_responding": found.is_responding
                        }))
                        .unwrap_or_default(),
                    );
                    return Ok((
                        vec![raw_text_content(wrapped)],
                        format!("matched window '{safe_title}'"),
                        RiskLevel::L0ReadOnly,
                    ));
                }
                tokio::time::sleep(Duration::from_millis(180)).await;
            }
            return Ok((
                vec![text_content(
                    json!({ "matched": false, "timeout_ms": timeout_ms }),
                )],
                format!("wait_for_window_title '{title_sub}' timed out"),
                RiskLevel::L0ReadOnly,
            ));
        }
        let mut remaining = ms;
        while remaining > 0 {
            self.runtime.ensure_can_act()?;
            let step = remaining.min(100);
            tokio::time::sleep(Duration::from_millis(step)).await;
            remaining -= step;
        }
        self.runtime.ensure_can_act()?;
        let content = self
            .finalize_gui_result(args, json!({ "waited_ms": ms }), None, None, false)
            .await;
        shown.done();
        Ok((content, format!("waited {ms}ms"), RiskLevel::L0ReadOnly))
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
        .fold(decision, stricter_decision)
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

/// What the person sees of a launch target: the site of a web address, or the name of the
/// program or file without its folder and without `.exe`.
pub(super) fn launch_name(target: &str) -> &str {
    let target = target.trim().trim_matches('"');
    if let Some((_, rest)) = target.split_once("://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        return host.rsplit('@').next().unwrap_or(host);
    }
    let file = target.rsplit(['\\', '/']).next().unwrap_or(target);
    match file.len().checked_sub(4) {
        Some(stem)
            if stem > 0
                && file.is_char_boundary(stem)
                && file[stem..].eq_ignore_ascii_case(".exe") =>
        {
            &file[..stem]
        }
        _ => file,
    }
}
