//! The same actions in a window that stays where it is, while the person goes on in their own:
//! `background: true`.
//!
//! What the policy says about an action, and whether the person is asked, is decided by the same
//! code as for a window in front. Three things are different: the target is looked up inside of
//! its window and not at a point of the screen, it is used without mouse and keyboard
//! (`winuse_win32::behind`), and the picture in the answer is one of that window.

use super::aim::{Aimed, At, Care, Spot};
use super::*;

pub(super) mod ways;
use ways::{By, Target, Typing};

/// How long a window takes to draw itself after it was minimized.
const DRAWS_ITSELF: Duration = Duration::from_millis(300);
/// A control that has moved by no more than this is where it was.
const SAME_PLACE: i32 = 4;

/// Said about the picture of a browser window of which nothing can be seen.
pub(super) const OLD_PICTURE: &str = "This window is covered completely. A browser, or a program built on one, does not draw then: its picture and its texts can be old, and what was done does not show in them. In Chrome use the chrome_* actions; elsewhere ask the person to leave a strip of the window visible, or call again with background=false.";

/// Said about an entry that was chosen without a click.
pub(super) const LEFT_OPEN: &str = "The entry was chosen, but its list is still open. Close it with esc (hotkey) before you go on, or the next click may choose another entry.";

/// For what only the real mouse and keyboard can do.
pub(super) fn needs_the_front(what: &str) -> WinUseError {
    WinUseError::NotSupported(format!(
        "{what} cannot be done in the background, so nothing was done. Call it again with background=false to bring the window to the front."
    ))
}

/// Refuses a window that nothing can be sent to.
pub(super) fn ensure_no_more_rights(window: &WindowInfo) -> WinUseResult<()> {
    if !has_more_rights(window.hwnd) {
        return Ok(());
    }
    Err(WinUseError::InputBlocked(format!(
        "'{}' runs with administrator rights, and Windows lets no program without them use its windows. Nothing was done. The person can do this step, or start DeskUse as administrator.",
        window.process_name
    )))
}

/// For a window that waits for the answer to one of its own dialogs.
pub(super) fn held_by_a_dialog() -> WinUseError {
    WinUseError::NotSupported(
        "A dialog of this window is open, and the window takes nothing until that is closed. Nothing was done. Call observe to see the dialog."
            .into(),
    )
}

fn is_entry(control: &ElementNode) -> bool {
    matches!(
        control.control_type.as_str(),
        "ListItem" | "DataItem" | "TreeItem"
    )
}

/// The control at a point of a window: the smallest one that can be used, else the smallest text.
fn innermost(controls: &[ElementNode], (x, y): (i32, i32)) -> Option<&ElementNode> {
    controls
        .iter()
        .filter(|el| el.rect.contains(x, y))
        .min_by_key(|el| (!el.is_interactive, el.rect.area()))
}

/// The window that an action on a control goes to: the one that the control is in. Something
/// else that floats above it, a tool window for example, is in nobody's way in the background.
/// For a mere point it is what the picture shows there.
fn surface_of(hwnd: isize, control: Option<&ElementNode>, point: (i32, i32)) -> isize {
    let told_by = control.map(|el| el.told_by).filter(|&window| window != 0);
    told_by.unwrap_or_else(|| surface_at(hwnd, point))
}

pub(super) fn stays(before: Rect, now: Rect) -> bool {
    let off = [
        before.left - now.left,
        before.top - now.top,
        before.right - now.right,
        before.bottom - now.bottom,
    ];
    off.into_iter().all(|by| by.abs() <= SAME_PLACE)
}

impl ToolRegistry {
    /// Whether a call leaves the screen to the person. In a guest nobody sits in front of it.
    pub(super) fn stays_behind(&self, args: &Value) -> bool {
        self.is_host_desktop() && args.get("background").and_then(Value::as_bool) == Some(true)
    }

    /// Refuses `background` for an action that is nothing but the real mouse.
    pub(super) fn ensure_not_behind(&self, args: &Value, what: &str) -> WinUseResult<()> {
        match self.stays_behind(args) {
            true => Err(needs_the_front(what)),
            false => Ok(()),
        }
    }

    /// What is sent to a window can end in another one: a dialog of its program lies over that
    /// place, or has the cursor. One that the AI must not see gets nothing either.
    fn ensure_may_reach(&self, window: isize, gets_it: isize) -> WinUseResult<()> {
        let there = get_root_window_hwnd(gets_it);
        if there == window {
            return Ok(());
        }
        let there = get_window_info(there).ok_or(WinUseError::WindowNotFound(there))?;
        self.window_to_search(Some(&there)).map(drop)
    }

    /// The window a call wants to work with where it is. `home` is the one that its observation
    /// was made of.
    pub(super) async fn window_behind(
        &self,
        spot: &Spot<'_>,
        home: Option<isize>,
    ) -> WinUseResult<WindowInfo> {
        let called = spot.window.map(str::trim).filter(|s| !s.is_empty());
        let asked = match called {
            Some(called) => self.resolve_target_window_unique(called).await?,
            None => {
                let hwnd = spot.hwnd.or_else(|| self.runtime.locked_hwnd()).or(home);
                let hwnd = hwnd.filter(|&h| h != 0).ok_or_else(|| {
                    WinUseError::InvalidParams(
                        "In the background it has to be said which window is meant: pass 'target_window' or 'hwnd'."
                            .into(),
                    )
                })?;
                get_window_info(hwnd).ok_or(WinUseError::WindowNotFound(hwnd))?
            }
        };
        // Neither one of DeskUse's own nor one that must not be seen, and always the whole one.
        let mut window = self.window_to_search(Some(&asked))?;
        ensure_no_more_rights(&window)?;
        if window.is_minimized {
            self.runtime.ensure_may_touch()?;
            let hwnd = window.hwnd;
            let shown = tokio::task::spawn_blocking(move || show_behind(hwnd))
                .await
                .unwrap_or(false);
            tokio::time::sleep(DRAWS_ITSELF).await;
            window = get_window_info(hwnd)
                .filter(|w| shown && !w.is_minimized)
                .ok_or_else(|| {
                    needs_the_front("Using a window that does not come out of the taskbar")
                })?;
        }
        batch::note_place(true, window.hwnd);
        Ok(window)
    }

    /// Like [`Self::aim`], for a window that stays where it is.
    pub(super) async fn aim_behind(
        &self,
        spot: &Spot<'_>,
        care: Care,
        shown: &Shown<'_>,
    ) -> WinUseResult<Aimed> {
        self.runtime.ensure_can_act()?;
        self.runtime.ensure_may_touch()?;
        let aimed = self.target_behind(spot, true).await?;
        if care == Care::Text && spot.at == At::Nothing {
            let window = aimed.window.clone().unwrap_or_default();
            self.ensure_cursor_is_in_a_field(&window).await?;
        }
        shown.aim(aimed.point, aimed.known.as_ref().or(aimed.live.as_ref()));
        Ok(aimed)
    }

    /// Let a page begin to find out what is at the place of a control. That is needed in a moment,
    /// after the picture of the window.
    pub(super) fn ask_page_early(&self, aimed: &Aimed) {
        let control = aimed.known.as_ref().filter(|el| el.source != "ocr");
        if let Some(el) = control.filter(|_| aimed.behind) {
            let place = super::aim::places_on(el)[0];
            if let Some(page) = page_at(aimed.hwnd().unwrap_or(0), place) {
                ask_early(page, el, place);
            }
        }
    }

    /// What a call is about in a window that stays where it is. `to_use`: when it is scrolled
    /// out of sight, it is brought into view.
    pub(super) async fn target_behind(&self, spot: &Spot<'_>, to_use: bool) -> WinUseResult<Aimed> {
        let elements = self.resolve_observation_for_element(spot.observation)?;
        let picture = self.resolve_observation_for_coords(spot.observation)?;
        let observed = match &spot.at {
            At::Known(el) => Some((**el).clone()),
            &At::Element(id) => {
                let obs = elements.as_deref();
                let known = obs.and_then(|o| Some((o, o.find_element(id)?)));
                let (obs, el) = known.ok_or_else(|| WinUseError::no_element(id))?;
                self.validate_element_age(obs, el)?;
                Some(el.clone())
            }
            _ => None,
        };
        let home = match (&observed, &spot.at) {
            (Some(el), _) => Some(el.hwnd),
            (None, At::Picture(..)) => picture.as_ref().and_then(|o| o.target_hwnd),
            _ => None,
        };
        let window = self.window_behind(spot, home).await?;
        let mut aimed = Aimed {
            asked: Some(window.clone()),
            window: Some(window.clone()),
            behind: true,
            ..Aimed::default()
        };
        match (observed, &spot.at) {
            (Some(el), _) => {
                let only = (el.control_type == "MenuItem").then_some(Only::Entries);
                let seen = elements.as_deref().map_or(&[][..], |obs| &obs.elements);
                let effects = self.last_effects_until();
                let (now, complete) = loop {
                    let looked = Instant::now();
                    let found = self.controls_of(&window, only.clone()).await;
                    let now = self.now_in(&el, seen, found.all);
                    // What the last action has changed may not have come to rest.
                    if now.is_some() || looked >= effects {
                        break (now, found.complete);
                    }
                    self.next_look_at(Some(&window), looked, effects).await?;
                };
                let Some(now) = now else {
                    let what = match el.element_id {
                        0 => "The control that was found".to_string(),
                        id => format!("Element #{id}"),
                    };
                    return Err(match complete || self.answers(&window, find::ANSWERS_WITHIN).await {
                        true => WinUseError::StaleElement(format!(
                            "{what} is no longer in the window; call observe again."
                        )),
                        false => WinUseError::Timeout(format!(
                            "The program does not answer, so it is not known whether {what} is still there. Nothing was done. Wait a moment and try again."
                        )),
                    });
                };
                // Whoever made the call never saw where one was that it has found by itself.
                aimed.moved = el.element_id != 0 && !stays(el.rect, now.rect);
                aimed.known = Some(now);
            }
            (None, At::Named(wanted)) => {
                let (_, el) = self.find_one(Some(&window), wanted, to_use).await?;
                aimed.known = Some(el);
            }
            (None, &At::Picture(x, y)) => {
                let point = match &picture {
                    Some(o) => o.image_to_screen_f64(x, y),
                    None => (x.round() as i32, y.round() as i32),
                };
                // What the picture shows there, and not what lies under it. That can be something
                // that tells no control.
                let surface = surface_at(window.hwnd, point);
                self.ensure_may_reach(window.hwnd, surface)?;
                let mut all = self.controls_of(&window, None).await.all;
                all.retain(|el| el.told_by == surface);
                aimed.live = innermost(&all, point).cloned();
                let is_inside = surface != window.hwnd || window.rect.contains(point.0, point.1);
                if aimed.live.is_none() && !is_inside {
                    return Err(WinUseError::InvalidParams(format!(
                        "({x}, {y}) is not in this window. x and y count in the last picture; take one of the window with observe and 'background' first."
                    )));
                }
                aimed.point = Some(point);
            }
            (None, _) => {}
        }
        if let Some(el) = &aimed.known {
            aimed.point = Some(el.rect.center());
        }
        Ok(aimed)
    }

    /// The control that an observation has seen, as it is now: at the same place, or the only one
    /// that it can be. `seen` is what else the observation shows.
    fn now_in(
        &self,
        el: &ElementNode,
        seen: &[ElementNode],
        all: Vec<ElementNode>,
    ) -> Option<ElementNode> {
        if el.source != "ocr" && twins::has_twins(el, seen) {
            let all = self.shown_names(all);
            let now = twins::find_again(el, seen, &all)?;
            return Some(ElementNode {
                element_id: el.element_id,
                ..now.clone()
            });
        }
        let same = |c: &&ElementNode| {
            c.control_type == el.control_type
                && c.is_password == el.is_password
                && stays(el.rect, c.rect)
                && (el.is_password || self.policy.redact_text(&c.name) == el.name)
        };
        if let Some(now) = all.iter().find(same) {
            return Some(ElementNode {
                element_id: el.element_id,
                name: el.name.clone(),
                ..now.clone()
            });
        }
        if el.source == "ocr" {
            // Words that were read from the pixels are no control, only a place.
            return Some(el.clone());
        }
        self.only_match(el, all)
    }

    /// Text without a target goes to where the cursor is. In a window without the focus only a
    /// field of Windows itself tells that, and whether it takes a password.
    async fn ensure_cursor_is_in_a_field(&self, window: &WindowInfo) -> WinUseResult<()> {
        let field = keyboard_focus_in(window.hwnd);
        if let Some(field) = field {
            self.ensure_may_reach(window.hwnd, field)?;
        }
        match field.map(field_kind) {
            Some(FieldKind::Text) => Ok(()),
            Some(FieldKind::Password) => Err(WinUseError::PolicyDenied(
                "The cursor is in a password field; nothing was typed. Let the person fill it in (request_human)."
                    .into(),
            )),
            // A page is asked right before.
            _ if is_page(window.hwnd) => Ok(()),
            _ => Err(needs_the_front(
                "Typing without saying where, with 'find' or 'element_id',",
            )),
        }
    }

    /// Carry out something in window `hwnd` without input. What the window looks like before is
    /// kept, to find out afterwards whether it had an effect, and the front stays the person's
    /// ([`KeepsFront`]).
    pub(super) async fn act_behind<T: Send + 'static>(
        &self,
        hwnd: isize,
        act: impl FnOnce(&RuntimeState) -> WinUseResult<T> + Send + 'static,
    ) -> WinUseResult<T> {
        self.work_behind(hwnd, false, act).await
    }

    /// The same for something that sends keys or text.
    async fn write_behind(
        &self,
        hwnd: isize,
        act: impl FnOnce(&RuntimeState) -> WinUseResult<ActionOutcome> + Send + 'static,
    ) -> WinUseResult<ActionOutcome> {
        self.work_behind(hwnd, true, act).await
    }

    async fn work_behind<T: Send + 'static>(
        &self,
        hwnd: isize,
        sends_keys: bool,
        act: impl FnOnce(&RuntimeState) -> WinUseResult<T> + Send + 'static,
    ) -> WinUseResult<T> {
        self.runtime.ensure_may_touch()?;
        let (runtime, front) = (Arc::clone(&self.runtime), self.front.clone());
        let seen = self.seen_just_now(hwnd);
        let (before, done) = tokio::task::spawn_blocking(move || {
            let works = front.work_behind(&runtime, hwnd);
            let before = seen.unwrap_or_else(|| Look::at(hwnd));
            let _keys = sends_keys.then(|| works.keys_come());
            (before, act(&runtime))
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?;
        *self.before.lock() = Some(before);
        done
    }

    /// An action is going to bring a window to the front, or to use the one that is there. What
    /// the actions in the background before it have left behind ends here: nobody may take the
    /// front away from this one.
    pub(super) fn takes_the_front(&self) {
        self.front.let_go();
        *self.before.lock() = None;
    }

    /// Whether the last action was one in the background, and its effect was not waited for yet.
    pub(super) fn worked_behind(&self) -> bool {
        self.before.lock().is_some()
    }

    /// Wait for the effect of the last action in the background.
    pub(super) async fn settle_behind(&self, patience: Patience) -> Option<Settled> {
        let _settling = phase("settle");
        let before = self.before.lock().take()?;
        let runtime = Arc::clone(&self.runtime);
        let settled = tokio::task::spawn_blocking(move || {
            let carry_on = || runtime.ensure_may_go_on().is_ok();
            let (settled, look) = wait_until_at_rest(&before, patience, carry_on)?;
            let sketch = look.sketch();
            Some((settled, (look, sketch)))
        });
        let (settled, last) = settled.await.ok().flatten().unzip();
        let (look, sketch) = last.unzip();
        if settled.is_none() {
            // It had no picture yet, or has none at all.
            tokio::time::sleep(desktop::without_looking(patience)).await;
        }
        self.note_rest(settled.as_ref(), sketch.flatten());
        *self.seen.lock() = look.map(|look| (Instant::now(), look));
        settled
    }

    /// Wait until a window that is covered looks different, or stays as it is for `rest` ms.
    pub(super) async fn wait_behind(
        &self,
        hwnd: isize,
        rest: Option<u64>,
        until: Instant,
    ) -> Option<bool> {
        let runtime = Arc::clone(&self.runtime);
        let rest = rest.map(Duration::from_millis);
        tokio::task::spawn_blocking(move || {
            wait_for_looks(hwnd, rest, until, || runtime.ensure_can_act().is_ok())
        })
        .await
        .ok()
        .flatten()
    }

    /// A click in a window that stays behind.
    pub(super) async fn click_behind(
        &self,
        input: &ClickInput,
        aimed: &Aimed,
    ) -> WinUseResult<ActionOutcome> {
        let plain = input.button == PointerButton::Left
            && input.modifiers.is_empty()
            && input.hold_ms == 0
            && input.clicks <= 2;
        if !plain {
            return Err(needs_the_front(
                "A click with another button, with keys held or a long one",
            ));
        }
        let (hwnd, point) = aimed.window_and_point()?;
        let clicks = input.clicks.max(1);
        let control = aimed.control_behind();
        let target = Target {
            hwnd,
            surface: surface_of(hwnd, control.as_ref(), point),
            point,
            control,
            under: aimed.under.clone(),
            by: By::of(aimed),
        };
        self.ensure_may_reach(hwnd, target.surface)?;
        self.runtime.cue(LiveCue::Press {
            point,
            button: input.button,
            clicks: input.clicks,
        });
        self.act_behind(hwnd, move |runtime| {
            let done = ways::click(runtime, &target, clicks)?;
            let entry = target.control.filter(|el| el.control_type == "ListItem");
            let was_asked = done.method == "uia_select" && is_page(hwnd);
            let is_closed = match entry.filter(|_| was_asked) {
                // Whatever goes wrong with that, it is chosen.
                Some(entry) => uia_close_list_of(runtime, &entry).unwrap_or(false),
                None => true,
            };
            Ok(match is_closed {
                true => done,
                false => done.with_note(LEFT_OPEN),
            })
        })
        .await
    }

    /// Text for a window that stays behind.
    pub(super) async fn type_behind(
        &self,
        input: &TypeInput,
        aimed: &Aimed,
    ) -> WinUseResult<ActionOutcome> {
        let hwnd = aimed.hwnd().unwrap_or(0);
        let target = aimed.point.map(|point| {
            let control = aimed.control_behind();
            Target {
                hwnd,
                surface: surface_of(hwnd, control.as_ref(), point),
                point,
                control,
                under: None,
                by: By::of(aimed),
            }
        });
        // A field of Windows itself is a window of its own.
        let own = match &target {
            Some(target) => {
                let control = target.control.as_ref().map(|el| el.native_hwnd);
                control.filter(|&h| h != 0 && h != target.surface)
            }
            None => keyboard_focus_in(hwnd),
        };
        let surface = target.as_ref().map(|target| target.surface);
        for gets_it in own.into_iter().chain(surface) {
            self.ensure_may_reach(hwnd, gets_it)?;
        }
        let typing = Typing {
            target,
            hwnd,
            own,
            text: input.text.clone(),
            clear_first: input.clear_first,
            press_enter: input.press_enter,
        };
        self.runtime.cue(LiveCue::Typing {
            chars: input.text.chars().count(),
        });
        self.write_behind(hwnd, move |runtime| typing.carry_out(runtime))
            .await
    }

    /// Keys for a window that stays behind.
    pub(super) async fn keys_behind(
        &self,
        input: &KeysInput,
        aimed: &Aimed,
    ) -> WinUseResult<ActionOutcome> {
        let hwnd = aimed.hwnd().unwrap_or(0);
        if input.hold_ms > 0 {
            return Err(needs_the_front("Holding keys"));
        }
        let chord = display_chord(&input.keys);
        let (keys, repeat) = (input.keys.clone(), input.repeat);
        let there = keyboard_focus_in(hwnd).unwrap_or(hwnd);
        self.ensure_may_reach(hwnd, there)?;
        // As in front: which character a key types is not said.
        let what = match &chord {
            Some(_) => format!("Sent {} in the background", keys.join("+")),
            None => "Sent a key that types a character".to_string(),
        };
        self.runtime.cue(match chord {
            Some(chord) => LiveCue::Keys { chord },
            None => LiveCue::Typing { chars: 1 },
        });
        self.write_behind(hwnd, move |runtime| {
            if there == hwnd && is_held_by_a_dialog(hwnd) {
                return Err(held_by_a_dialog());
            }
            let_it_take_keys(there);
            match post_keys(runtime, there, &keys, repeat)? {
                true => Ok(ActionOutcome::new("bg_keys", what)),
                false => Err(needs_the_front("Pressing these keys")),
            }
        })
        .await
    }

    /// The mouse wheel for a window that stays behind.
    pub(super) async fn scroll_behind(
        &self,
        input: &ScrollInput,
        aimed: &Aimed,
    ) -> WinUseResult<ActionOutcome> {
        if !input.modifiers.is_empty() {
            return Err(needs_the_front("Turning the wheel with keys held"));
        }
        let window = aimed.window.clone().unwrap_or_default();
        let (hwnd, middle) = (window.hwnd, window.rect.center());
        let point = aimed.point.unwrap_or(middle);
        let control = aimed.control_behind();
        let surface = surface_of(hwnd, control.as_ref(), point);
        self.ensure_may_reach(hwnd, surface)?;
        let (direction, amount) = (input.direction.clone(), input.amount);
        let (dx, dy) = input.way();
        self.runtime.cue(LiveCue::Scroll {
            point: Some(point),
            dx,
            dy,
        });
        self.act_behind(hwnd, move |runtime| {
            let what = format!("Scrolled {direction} x{amount} in the background");
            if is_held_by_a_dialog(surface) {
                return Err(held_by_a_dialog());
            }
            if !is_wpf(surface) && post_wheel(runtime, surface, point, &direction, amount)? {
                return Ok(ActionOutcome::new("bg_wheel", what));
            }
            let go_on = || runtime.ensure_may_go_on().is_ok();
            let at = match &control {
                Some(el) => ControlAt::behind(el),
                None => ControlAt::whole(surface, point),
            };
            match uia_scroll_element(at, &direction, amount, &go_on) {
                Ok(method) => Ok(ActionOutcome::new(method, what)),
                Err(_) => Err(needs_the_front("Scrolling there")),
            }
        })
        .await
    }

    /// The picture of a window where it is, with its controls.
    pub(super) async fn observe_behind(
        &self,
        args: &Value,
        include_som: bool,
        include_ocr: Option<bool>,
        draw_grid: bool,
    ) -> WinUseResult<ObservationResult> {
        self.runtime.ensure_can_act()?;
        let window = self.window_behind(&Spot::of(args)?, None).await?;
        let params = ObserveParams {
            hwnd: Some(window.hwnd),
            behind: true,
            include_som,
            include_ocr,
            draw_grid,
            mode: self.runtime.isolation_mode(),
            ..ObserveParams::default()
        };
        let (cfg, policy) = (self.cfg.capture.clone(), Arc::clone(&self.policy));
        tokio::task::spawn_blocking(move || observe_desktop(&params, &cfg, &policy))
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    /// A picture of a window where it is, or of a part of it enlarged.
    pub(super) async fn picture_behind(
        &self,
        window: WindowInfo,
        place: Option<Rect>,
    ) -> WinUseResult<ObservationResult> {
        let (cfg, policy) = (self.cfg.capture.clone(), Arc::clone(&self.policy));
        let mode = self.runtime.isolation_mode();
        tokio::task::spawn_blocking(move || {
            observe_place_behind(&window, place, &cfg, &policy, mode)
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    /// Like [`Self::finalize_gui_result`], for an action in the background: the picture shows
    /// the window it was about, and nothing is said about the one that the person uses.
    pub(super) async fn answer_from_behind(
        &self,
        args: &Value,
        mut payload: Value,
        hwnd: Option<isize>,
        patience: Option<Patience>,
        wants_picture: bool,
    ) -> Vec<Value> {
        let asked_wait = args.get("wait_after_ms").and_then(Value::as_u64);
        let mut settled = None;
        if self.runtime.ensure_can_act().is_ok() {
            match (asked_wait, patience) {
                (Some(ms), _) => {
                    let _settling = phase("settle");
                    let _effects = self.front.wait_for_effects();
                    tokio::time::sleep(Duration::from_millis(ms.min(3_000))).await;
                    *self.before.lock() = None;
                }
                (None, Some(patience)) if wants_picture => {
                    settled = self.settle_behind(patience).await;
                }
                _ => {}
            }
        }
        let hwnd = match hwnd {
            Some(hwnd) => Some(hwnd),
            None => self
                .window_of_call(args)
                .await
                .ok()
                .flatten()
                .map(|w| w.hwnd),
        };
        let mut window = hwnd.map(get_root_window_hwnd).and_then(get_window_info);
        payload["background"] = json!(true);
        let named = args
            .get("target_window")
            .is_some_and(|name| !name.is_null());
        if window.is_none() && hwnd.is_some() && named {
            // "Sign in" closes the small window, and the real one of the program opens.
            window = self.window_of_call(args).await.ok().flatten();
            if window.is_some() {
                payload["note"] = json!(
                    "The window that this was done in has closed. This is another one that fits 'target_window'."
                );
            }
        }
        match &window {
            Some(window) => {
                payload["window"] = json!({
                    "hwnd": window.hwnd,
                    "title": self.safe_window_title(window),
                    "process_name": window.process_name
                });
            }
            None if hwnd.is_some() => payload["window"] = json!("closed"),
            None => {}
        }
        if self.is_drawn_no_more(window.as_ref()).await {
            // What the action itself has to say comes first. A text that the field shows can be as
            // old as the picture.
            let own = payload["note"].as_str();
            let own = own.filter(|_| payload["shows"].is_null());
            let note = own.map_or(OLD_PICTURE.into(), |own| format!("{own} {OLD_PICTURE}"));
            payload["note"] = json!(note);
        } else if settled.is_some_and(|s| s.changed.is_none()) && payload["note"].is_null() {
            payload["note"] = json!(
                "The window looks the same as before. If this should have changed something, look at it once more, or call it again with background=false: some programs take only real input."
            );
        }
        let mut content = Vec::new();
        if let Some(window) = window.filter(|_| wants_picture) {
            if self.runtime.ensure_may_go_on().is_ok() {
                let seeing = phase("screenshot");
                // It can be one that nobody has asked the policy about: of a program that has
                // just been started, or one that has come in the place of another.
                let seen = match self.window_to_search(Some(&window)) {
                    Ok(whole) => self.picture_behind(whole, None).await,
                    Err(why) => Err(why),
                };
                drop(seeing);
                if let Ok(obs) = seen {
                    let obs = Arc::new(obs);
                    self.runtime.record_visual_observation(Arc::clone(&obs));
                    trace::picture(&obs.observation_id);
                    let place = obs.capture_rect;
                    payload["observation_id"] = json!(obs.observation_id);
                    payload["image_size"] = json!([obs.image_width, obs.image_height]);
                    payload["capture_rect"] =
                        json!([place.left, place.top, place.right, place.bottom]);
                    if let Some(settled) = settled {
                        payload["screen"] = desktop::screen_report(&settled, &obs);
                    }
                    let picture = B64.encode(&obs.image_bytes);
                    content.push(
                        json!({ "type": "image", "data": picture, "mimeType": obs.mime_type }),
                    );
                }
            }
        }
        let payload = serde_json::to_string(&payload).unwrap_or_default();
        content.push(raw_text_content(wrap_untrusted_screen_text(&payload)));
        content
    }

    /// Whether a window belongs to a browser that has stopped to draw it.
    pub(super) async fn is_drawn_no_more(&self, window: Option<&WindowInfo>) -> bool {
        let Some(hwnd) = window.map(|w| w.hwnd) else {
            return false;
        };
        tokio::task::spawn_blocking(move || has_stopped_drawing(hwnd))
            .await
            .unwrap_or(false)
    }

    /// What an observation in the background has to say besides what it shows.
    pub(super) async fn note_on(&self, obs: &ObservationResult) -> Option<&'static str> {
        let window = obs.active_window.as_ref();
        self.is_drawn_no_more(window).await.then_some(OLD_PICTURE)
    }

    /// After a program was started in the background: its window goes behind the one the person
    /// uses, and the focus goes back there when the program has taken it. Nothing is in the
    /// window yet, so what it looks like now is kept as after an action.
    pub(super) async fn put_behind(&self, window: &WindowInfo, works: WorksBehind) {
        let hwnd = window.hwnd;
        let look = tokio::task::spawn_blocking(move || {
            works.with(hwnd);
            put_behind(hwnd);
            Look::at(hwnd)
        });
        *self.before.lock() = look.await.ok();
    }
}

/// Said when a click would go to something else.
pub(super) fn covered_in_the_page() -> WinUseError {
    WinUseError::StaleElement(
        "Something else in the page lies over this control, for example a dialog, a banner or an open list, so nothing was done. Close that first, or scroll. observe shows it."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(name: &str, kind: &str, rect: Rect) -> ElementNode {
        ElementNode {
            name: name.into(),
            control_type: kind.into(),
            is_interactive: kind != "Text",
            is_enabled: true,
            rect,
            source: "uia".into(),
            ..ElementNode::default()
        }
    }

    /// A click had been done behind the person's window, a later step brought the window to the
    /// front, and it was pushed back: the text of the next step went to the person's.
    #[tokio::test]
    async fn a_step_in_front_ends_what_one_in_the_background_has_left_behind() {
        let (reg, rt) = super::super::tests::make_registry();
        // No window has this number, so nothing on the desktop changes.
        const NO_WINDOW: isize = 1;
        let works_behind = || {
            drop(reg.front.work_behind(&rt, NO_WINDOW));
            *reg.before.lock() = Some(Look::at(NO_WINDOW));
            reg.front.is_kept()
        };
        if !works_behind() {
            // The person is choosing a window at this moment.
            return;
        }
        let wait = json!({"action": "wait", "ms": 1, "return_screenshot": false});
        assert_eq!(reg.call("deskuse", wait).await["isError"], false);
        assert!(reg.front.is_kept() && reg.worked_behind());

        let args = json!({ "hwnd": NO_WINDOW });
        drop(reg.begin(&args, LiveAction::Keys).await.unwrap());
        assert!(!reg.front.is_kept() && !reg.worked_behind());

        // `focus_window`, or `observe` with a window, that does not get to bring it to the
        // front: this server has its hands off, as while somebody types. It stays the person's.
        works_behind();
        let window = WindowInfo {
            hwnd: NO_WINDOW,
            ..WindowInfo::default()
        };
        assert!(reg.focus_and_verify_host_window(&window).await.is_err());
        assert!(reg.front.is_kept() && reg.worked_behind());
    }

    /// A button contains its caption, and a page contains everything.
    #[test]
    fn a_point_means_the_smallest_control_that_can_be_used() {
        let all = [
            control("Page", "Document", Rect::new(0, 0, 800, 600)),
            control("Send", "Button", Rect::new(100, 100, 200, 130)),
            control("Send", "Text", Rect::new(130, 105, 170, 125)),
            control("Total", "Text", Rect::new(300, 300, 360, 320)),
        ];
        let at =
            |x, y| innermost(&all, (x, y)).map(|el| (el.name.as_str(), el.control_type.as_str()));
        assert_eq!(at(150, 115), Some(("Send", "Button")));
        assert_eq!(at(310, 310), Some(("Page", "Document")));
        assert_eq!(
            innermost(&all[3..], (310, 310)).map(|el| &*el.name),
            Some("Total")
        );
        assert_eq!(at(900, 10), None);
    }

    #[test]
    fn a_pixel_or_two_is_the_same_place() {
        let place = Rect::new(10, 10, 60, 30);
        assert!(stays(place, Rect::new(11, 9, 62, 30)));
        assert!(!stays(place, Rect::new(10, 34, 60, 54)));
    }
}
