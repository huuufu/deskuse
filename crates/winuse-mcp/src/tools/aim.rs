//! What an action is aimed at: from the arguments of a call to a point on the screen, with
//! everything known about what is really there now.
//!
//! Every action with the mouse goes through here. A cached control is never clicked where it
//! was once seen without looking: if something lies over its middle another place on it is
//! used, and if it has moved it is looked up again in its window.

use super::behind::ways;
use super::desktop::{focused_control_for_untargeted_typing, probe_point};
use super::find::Wanted;
use super::*;

/// Where a call points.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum At {
    Nothing,
    /// A numbered control of an observation.
    Element(u32),
    /// A control that is called by what it says.
    Named(Wanted),
    /// A control that was looked up for this call just now.
    Known(Box<ElementNode>),
    /// A place in the picture of an observation.
    Picture(f64, f64),
}

/// What a call says about its target.
#[derive(Debug, Clone)]
pub(super) struct Spot<'a> {
    pub window: Option<&'a str>,
    pub hwnd: Option<isize>,
    pub observation: Option<&'a str>,
    pub at: At,
    /// The window stays where it is (`background`).
    pub behind: bool,
}

impl<'a> Spot<'a> {
    /// The target of a call: `element_id`, `find`, or `x` and `y`, in this order.
    pub fn of(args: &'a Value) -> WinUseResult<Self> {
        Self::with_prefix(args, "")
    }

    /// A target whose arguments have a word in front, such as `end_x` of a drag.
    pub fn with_prefix(args: &'a Value, prefix: &str) -> WinUseResult<Self> {
        let place = |axis: &str| parse_coord_f64(args, &format!("{prefix}{axis}"));
        let id = args.get(format!("{prefix}element_id"));
        let at = if let Some(id) = id.and_then(Value::as_u64) {
            At::Element(id as u32)
        } else if let Some(wanted) = Wanted::of(args, prefix)? {
            At::Named(wanted)
        } else if let (Some(x), Some(y)) = (place("x"), place("y")) {
            At::Picture(x, y)
        } else {
            At::Nothing
        };
        Ok(Self {
            window: args.get("target_window").and_then(Value::as_str),
            hwnd: arg_hwnd(args),
            observation: args.get("observation_id").and_then(Value::as_str),
            at,
            behind: args.get("background").and_then(Value::as_bool) == Some(true),
        })
    }

    /// Text is going to be typed there.
    pub fn for_text(mut self) -> Self {
        if let At::Named(wanted) = self.at {
            self.at = At::Named(wanted.for_text());
        }
        self
    }
}

pub(super) fn arg_hwnd(args: &Value) -> Option<isize> {
    args.get("hwnd")
        .and_then(Value::as_i64)
        .map(|v| v as isize)
        .filter(|&h| h != 0)
}

/// What an action needs to know about its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Care {
    /// The mouse pointer: which window is at the point, and which control if it can be told.
    Pointer,
    /// Text: refused when it cannot be told whether the control takes a password. Without a
    /// point it goes to the control with the keyboard focus.
    Text,
    /// Keys: only the window in front matters.
    Keys,
}

/// A target after every check.
#[derive(Debug, Clone, Default)]
pub(super) struct Aimed {
    /// In screen pixels.
    pub point: Option<(i32, i32)>,
    /// The control the call named, as an observation knew it.
    pub known: Option<ElementNode>,
    /// The control that is at the point now, or that has the keyboard focus.
    pub live: Option<ElementNode>,
    /// The button, the entry or the tab that a text stands on: a click on the words does what it
    /// does. Looked up where that makes a difference.
    pub under: Option<ElementNode>,
    /// The window at the point, or the one in front. `None` in a guest mode.
    pub window: Option<WindowInfo>,
    /// The window the call asked for.
    pub asked: Option<WindowInfo>,
    /// Set when it had to be brought to the front.
    pub refocused: Option<WindowInfo>,
    /// The control had moved since it was observed.
    pub moved: bool,
    /// The window stays where it is: others may lie over the point.
    pub behind: bool,
}

impl Aimed {
    /// The window whose screen the picture has to show.
    pub fn hwnd(&self) -> Option<isize> {
        let window = self.asked.as_ref().or(self.window.as_ref());
        window.map(|w| w.hwnd).filter(|&h| h != 0)
    }

    /// The control as the input goes to it: where it is now.
    pub fn element(&self) -> Option<ElementNode> {
        self.known.clone()
    }

    /// Where an action in the background goes.
    pub fn window_and_point(&self) -> WinUseResult<(isize, (i32, i32))> {
        let whole = self.hwnd().zip(self.point);
        whole.ok_or_else(|| WinUseError::InvalidParams("this action needs a point".into()))
    }

    /// The control that such an action can ask by itself. Words that were read from the pixels
    /// are only a place.
    pub fn control_behind(&self) -> Option<ElementNode> {
        let control = self.known.as_ref().or(self.live.as_ref());
        control.filter(|el| el.source != "ocr").cloned()
    }

    fn ensure_same_target(&self, now: &Self, label: &str) -> WinUseResult<()> {
        let window = |a: &Self| a.window.as_ref().map(|w| (w.hwnd, w.pid));
        let same_control = is_same_control(self.live.as_ref(), now.live.as_ref())
            && is_same_control(self.under.as_ref(), now.under.as_ref())
            // In the background the control itself is looked up again, not what is at its place.
            && (!self.behind || is_same_control(self.known.as_ref(), now.known.as_ref()));
        if window(self) != window(now) || !same_control {
            return Err(changed_meanwhile(label));
        }
        Ok(())
    }
}

/// What is at a point of the screen now.
struct Seen {
    window: Option<WindowInfo>,
    control: PointProbe,
}

/// A box to tick that is higher than this is a tile, or a group with a box in its title.
pub(super) const HIGHEST_BOX: i32 = 48;

/// Places on a control where it can be hit: the middle, then the middles of its left and right
/// part. Something that lies over the middle (a badge, a tooltip, another window) rarely
/// covers all of them.
pub(super) fn places_on(control: &ElementNode) -> Vec<(i32, i32)> {
    let rect = control.rect;
    let (x, y) = rect.center();
    let mut places = vec![(x, y)];
    let is_box = matches!(control.control_type.as_str(), "CheckBox" | "RadioButton");
    if is_box && rect.width() >= 24 && rect.height() <= HIGHEST_BOX {
        // Only the sign and the words react in some programs, not the empty place behind them.
        places.insert(0, (rect.left + 9, y));
    }
    if rect.width() >= 24 {
        let step = (rect.width() / 4).max(8);
        places.extend([(x - step, y), (x + step, y)]);
    }
    if rect.height() >= 48 {
        let step = rect.height() / 4;
        places.extend([(x, y - step), (x, y + step)]);
    }
    places
}

impl ToolRegistry {
    /// Find out where a call points, bring its window to the front, and check what is there.
    /// `label` names the action in messages.
    pub(super) async fn aim(
        &self,
        spot: &Spot<'_>,
        care: Care,
        label: &str,
        shown: &Shown<'_>,
    ) -> WinUseResult<Aimed> {
        let mut watched = self.watch(spot);
        let mut aimed = loop {
            let aimed = match spot.behind && self.is_host_desktop() {
                true => self.aim_behind(spot, care, shown).await?,
                false => self.aim_in_front(spot, care, label, shown).await?,
            };
            if care == Care::Keys || self.stands_still(&aimed, &mut watched).await {
                break aimed;
            }
        };
        if care != Care::Keys && !watched.is_page_asked {
            self.ask_page_early(&aimed);
        }
        if care != Care::Keys && self.is_host_desktop() {
            self.ensure_not_shut_off(&aimed).await?;
        }
        if care == Care::Pointer && self.is_host_desktop() {
            aimed.under = self.under_the_text(&aimed).await;
        }
        Ok(aimed)
    }

    /// Refuse words of a page that are read behind an open dialog: a click there goes to the
    /// dialog, and can close it.
    async fn ensure_not_shut_off(&self, aimed: &Aimed) -> WinUseResult<()> {
        let words = aimed.known.as_ref().filter(|el| el.source == "ocr");
        let Some((window, point)) = words.map(|el| el.hwnd).zip(aimed.point) else {
            return Ok(());
        };
        let is_shut_off =
            move || page_at(window, point).is_some() && uia_is_shut_off(window, point);
        match tokio::task::spawn_blocking(is_shut_off).await {
            Ok(true) => Err(behind::covered_in_the_page()),
            _ => Ok(()),
        }
    }

    /// What a text stands on. The person is asked about the button and not about the words on it,
    /// and where nobody hears a click it is the button that is asked to act.
    async fn under_the_text(&self, aimed: &Aimed) -> Option<ElementNode> {
        let text = aimed.known.as_ref().or(aimed.live.as_ref())?;
        let point = aimed.point?;
        let is_asked = aimed.behind && ways::asks_its_controls(text.hwnd, point);
        if text.control_type != "Text" || (self.cfg.autonomous_mode && !is_asked) {
            return None;
        }
        let at = match aimed.behind {
            true => ControlAt::behind(text),
            false => ControlAt::new(text, Some(point)),
        };
        let under = tokio::task::spawn_blocking(move || uia_control_under(at));
        under.await.ok().flatten()
    }

    async fn aim_in_front(
        &self,
        spot: &Spot<'_>,
        care: Care,
        label: &str,
        shown: &Shown<'_>,
    ) -> WinUseResult<Aimed> {
        // What the call refers to is looked up first: a wrong number fails before any window
        // is touched.
        let elements = self.resolve_observation_for_element(spot.observation)?;
        let picture = self.resolve_observation_for_coords(spot.observation)?;
        let mut known = match &spot.at {
            At::Known(el) => Some((**el).clone()),
            &At::Element(id) => Some(
                elements
                    .as_ref()
                    .and_then(|o| o.find_element(id))
                    .cloned()
                    .ok_or_else(|| WinUseError::no_element(id))?,
            ),
            _ => None,
        };
        let to_the_keyboard = care != Care::Pointer;
        let (asked, refocused) = self
            .ensure_target_window_foreground(spot.window, spot.hwnd, to_the_keyboard, true)
            .await?;
        let mut expected = spot.hwnd.or_else(|| asked.as_ref().map(|w| w.hwnd));
        // Any other control was seen just now, not in an observation.
        let observed = elements.filter(|_| matches!(spot.at, At::Element(_)));
        if let At::Named(wanted) = &spot.at {
            let (window, el) = self.find_one(asked.as_ref(), wanted, true).await?;
            known = Some(el);
            expected = expected.or(Some(window.hwnd).filter(|&h| h != 0));
        }
        let mut moved = false;
        if let (Some(obs), Some(el)) = (&observed, &mut known) {
            let seen = el.rect;
            *el = self.among_its_twins(el, &obs.elements).await?;
            moved = !behind::stays(seen, el.rect);
        }
        let point = match (&known, &spot.at) {
            (Some(el), _) => Some(el.rect.center()),
            (None, At::Picture(x, y)) => Some(match &picture {
                Some(o) => o.image_to_screen_f64(*x, *y),
                None => (x.round() as i32, y.round() as i32),
            }),
            _ => None,
        };
        if let Some(point) = point {
            shown.aim(Some(point), known.as_ref());
        }
        let mut aimed = Aimed {
            point,
            known,
            asked,
            refocused,
            moved,
            ..Aimed::default()
        };
        if !self.is_host_desktop() {
            // In a guest the agent there looks at its own desktop.
            if let (Some(obs), Some(el)) = (&observed, &aimed.known) {
                self.validate_element_age(obs, el)?;
            }
            return Ok(aimed);
        }

        let _checking = phase("check");
        let expected = expected
            .or_else(|| self.runtime.locked_hwnd())
            .or_else(|| picture.as_ref().and_then(|o| o.target_hwnd));
        match (aimed.known.take(), point) {
            (Some(el), _) => {
                self.aim_at_control(observed.as_deref(), el, expected, label, &mut aimed)
                    .await?;
                shown.aim(aimed.point, aimed.known.as_ref());
            }
            (None, Some(point)) => {
                self.validate_host_screen_point(point, label)?;
                let seen = look_at(point).await;
                self.verify_point_matches_target_window(
                    point,
                    seen.window.as_ref(),
                    expected,
                    label,
                )?;
                aimed.live = match (seen.control, care) {
                    (Ok(control), _) => control,
                    // A program that does not answer in time hangs or is in the middle of
                    // something. One that answers with an error has no usable support for UI
                    // Automation, and can be clicked all the same.
                    (Err(ProbeError::Failed(_)), Care::Pointer) => None,
                    (Err(why), Care::Pointer) => {
                        return Err(WinUseError::StaleElement(format!(
                            "The program at the target does not answer ({why}); wait a moment and call observe again."
                        )));
                    }
                    (Err(why), _) => {
                        return Err(WinUseError::StaleElement(format!(
                            "The control at the target could not be checked before typing ({why}); call observe again, or focus the field and type without a target."
                        )));
                    }
                };
                aimed.window = Some(self.window_to_act_on(seen.window, Some(point), label)?);
                shown.aim(Some(point), aimed.live.as_ref());
            }
            _ => {
                let front = self.window_to_act_on(get_foreground_window_info(), None, label)?;
                aimed.window = Some(front);
                if care == Care::Text {
                    // The text goes to whatever control has the keyboard focus. Look at that
                    // control now, so the password-field rule covers this path like the
                    // targeted ones. A probe that cannot answer fails closed.
                    let probe = tokio::task::spawn_blocking(uia_focused_element_checked)
                        .await
                        .unwrap_or_else(|e| Err(format!("UIA focus probe task failed: {e}")));
                    aimed.live = focused_control_for_untargeted_typing(probe)?;
                    // A cell that is far away from what can be seen of its table has no place.
                    let place = aimed.live.as_ref().filter(|e| e.rect.width() > 0);
                    shown.aim(place.map(|e| e.rect.center()), aimed.live.as_ref());
                }
            }
        }
        Ok(aimed)
    }

    /// Like [`Self::aim`], for a place that may lie in any window: the end of a drag.
    pub(super) async fn aim_anywhere(
        &self,
        spot: &Spot<'_>,
        label: &str,
        shown: &Shown<'_>,
    ) -> WinUseResult<Aimed> {
        if let (true, &At::Picture(x, y)) = (self.is_host_desktop(), &spot.at) {
            let picture = self.resolve_observation_for_coords(spot.observation)?;
            let point = match &picture {
                Some(o) => o.image_to_screen_f64(x, y),
                None => (x.round() as i32, y.round() as i32),
            };
            self.validate_host_screen_point(point, label)?;
            let window = window_from_point(point.0, point.1);
            return Ok(Aimed {
                point: Some(point),
                window: Some(self.window_to_act_on(window, Some(point), label)?),
                ..Aimed::default()
            });
        }
        self.aim(spot, Care::Pointer, label, shown).await
    }

    /// The window an action is about to touch: it exists, and it is not one of DeskUse's own.
    fn window_to_act_on(
        &self,
        window: Option<WindowInfo>,
        point: Option<(i32, i32)>,
        label: &str,
    ) -> WinUseResult<WindowInfo> {
        let window = window.ok_or_else(|| match point {
            Some((x, y)) => WinUseError::StaleElement(format!(
                "No live window found at target coordinate ({x},{y}) for {label}; refusing blind input."
            )),
            None => WinUseError::FocusFailed(format!(
                "No active foreground window available for {label}; focus a target window first."
            )),
        })?;
        self.ensure_not_self_or_control_window(&window, label)?;
        Ok(window)
    }

    /// Find a place where a control can be hit now. `obs` is the observation it is from, if
    /// it was not looked up just now.
    async fn aim_at_control(
        &self,
        obs: Option<&ObservationResult>,
        el: ElementNode,
        expected: Option<isize>,
        label: &str,
        aimed: &mut Aimed,
    ) -> WinUseResult<()> {
        let first = self.check_control(obs, &el, expected, label).await;
        let (el, seen, point) = match first {
            Ok(checked) => checked.or(el),
            Err(WinUseError::StaleElement(why)) => {
                // One that was looked up just now is where it is; something covers it.
                let Some(obs) = obs else {
                    return Err(WinUseError::StaleElement(why));
                };
                let home = expected.or(Some(el.hwnd).filter(|&h| h != 0));
                let Some(found) = self.find_again(&el, home.or(obs.target_hwnd)).await else {
                    return Err(WinUseError::StaleElement(why));
                };
                let checked = self
                    .check_control(Some(obs), &found, expected, label)
                    .await
                    .map_err(|_| WinUseError::StaleElement(why))?;
                aimed.moved = true;
                checked.or(found)
            }
            Err(other) => return Err(other),
        };
        aimed.window = Some(self.window_to_act_on(seen.window, Some(point), label)?);
        aimed.live = seen.control.ok().flatten();
        aimed.point = Some(point);
        aimed.known = Some(el);
        Ok(())
    }

    /// Look at the places of a control until one shows the control itself.
    async fn check_control(
        &self,
        obs: Option<&ObservationResult>,
        el: &ElementNode,
        expected: Option<isize>,
        label: &str,
    ) -> WinUseResult<Checked> {
        if el.source == OUT_OF_SIGHT {
            return self.check_option(el, expected, label);
        }
        if let Some(checked) = self.check_in_page(obs, el, expected, label).await {
            return checked;
        }
        let mut first_error = None;
        for point in places_on(el) {
            let checked = async {
                self.validate_host_screen_point(point, label)?;
                let seen = look_at(point).await;
                self.verify_point_matches_target_window(
                    point,
                    seen.window.as_ref(),
                    expected,
                    label,
                )?;
                self.validate_element_freshness(obs, el, seen.window.as_ref(), &seen.control)?;
                Ok(seen)
            };
            match checked.await {
                Ok(seen) => {
                    return Ok(Checked {
                        point,
                        seen,
                        moved: None,
                    });
                }
                // Something else lies over this place, or the control is not there: that can
                // be different a few pixels away. Any other answer is final.
                Err(e @ WinUseError::StaleElement(_)) => {
                    first_error.get_or_insert(e);
                }
                Err(e) => return Err(e),
            }
        }
        Err(first_error.unwrap_or_else(|| WinUseError::StaleElement(label.to_string())))
    }

    /// The same for an option of an open list, see [`OUT_OF_SIGHT`]. It is chosen by itself, and the
    /// person is shown the middle of the list.
    fn check_option(
        &self,
        el: &ElementNode,
        expected: Option<isize>,
        label: &str,
    ) -> WinUseResult<Checked> {
        let mut lists = floating_popups(el.hwnd).into_iter();
        let list = lists.find(|(list, _)| is_page(*list));
        let (_, list) = list.ok_or_else(|| {
            WinUseError::StaleElement("The list has closed. Open it again, then choose.".into())
        })?;
        let point = list.center();
        let window = window_from_point(point.0, point.1);
        self.validate_host_screen_point(point, label)?;
        self.verify_point_matches_target_window(point, window.as_ref(), expected, label)?;
        let seen = Seen {
            window,
            control: Ok(Some(el.clone())),
        };
        Ok(Checked {
            point,
            seen,
            moved: None,
        })
    }

    /// The same for a control of a page: the page itself tells where it can be hit, and scrolls
    /// it to where it can be. `None` when it is not in one, or the page does not say.
    async fn check_in_page(
        &self,
        obs: Option<&ObservationResult>,
        el: &ElementNode,
        expected: Option<isize>,
        label: &str,
    ) -> Option<WinUseResult<Checked>> {
        if el.source == "ocr" {
            return None;
        }
        // Another window can lie over a part of it.
        let shown = |el: &ElementNode| {
            let mut places = places_on(el);
            places.retain(|&(x, y)| window_from_point(x, y).is_some_and(|w| w.hwnd == el.hwnd));
            places
        };
        let page = page_at(el.hwnd, *shown(el).first()?)?;
        let control = el.clone();
        let found = tokio::task::spawn_blocking(move || find_or_uncover(page, &control, shown));
        let (found, now) = found.await.ok()?;
        let moved = Some(now).filter(|now| now.rect != el.rect);
        let el = moved.as_ref().unwrap_or(el);
        let (point, is_password) = match found {
            InPage::There { at, is_password } => (at, is_password),
            InPage::SomethingElse => return Some(Err(behind::covered_in_the_page())),
            InPage::NoAnswer => {
                return Some(Err(WinUseError::Timeout(
                    "The program at the target does not answer, so nothing was done. Wait a moment and try again."
                        .into(),
                )));
            }
            // What is told of the place then is a guess. It is there when it was found just now,
            // or is found there again.
            InPage::NotTold => {
                let again = match obs {
                    Some(_) => self.find_again(el, Some(el.hwnd)).await,
                    None => Some(el.clone()),
                };
                let again = again.filter(|now| behind::stays(el.rect, now.rect))?;
                (el.rect.center(), again.is_password)
            }
        };
        let live = ElementNode {
            is_password,
            source: "uia_point".into(),
            ..el.clone()
        };
        let seen = Seen {
            window: window_from_point(point.0, point.1),
            control: Ok(Some(live)),
        };
        let window = seen.window.as_ref();
        let checked = self
            .validate_host_screen_point(point, label)
            .and_then(|_| self.verify_point_matches_target_window(point, window, expected, label))
            .and_then(|()| self.validate_element_freshness(obs, el, window, &seen.control));
        Some(checked.map(|()| Checked { point, seen, moved }))
    }

    /// A control is not where it was observed: the page was scrolled, the window was moved.
    /// Look for it once more in its window. Only a control that cannot be mistaken for
    /// another one is taken: same kind, same name, same id, and the only one of these.
    async fn find_again(&self, el: &ElementNode, hwnd: Option<isize>) -> Option<ElementNode> {
        let hwnd = hwnd.filter(|&h| h != 0)?;
        let named = !el.name.is_empty() || !el.automation_id.is_empty();
        if el.source != "uia" || !named || el.is_password {
            return None;
        }
        let window = get_window_info(hwnd)?;
        if self.policy.is_sensitive_window(&window) {
            return None;
        }
        let controls = self.controls_of(&window, None).await.all;
        self.only_match(el, controls)
    }

    /// A control of an observation as it is now, when others there have the same name. Any other
    /// one is what it was: it is looked up where it is used.
    async fn among_its_twins(
        &self,
        el: &ElementNode,
        seen: &[ElementNode],
    ) -> WinUseResult<ElementNode> {
        let is_told = el.source == "uia" && !el.is_password && self.is_host_desktop();
        let window = (is_told && twins::has_twins(el, seen))
            .then(|| get_window_info(el.hwnd))
            .flatten();
        let Some(window) = window else {
            return Ok(el.clone());
        };
        let window = self.window_to_search(Some(&window))?;
        let effects = self.last_effects_until();
        loop {
            let looked = Instant::now();
            let found = self.controls_of(&window, None).await;
            let all = self.shown_names(found.all);
            if let Some(now) = twins::find_again(el, seen, &all) {
                return Ok(ElementNode {
                    element_id: el.element_id,
                    image_rect: el.image_rect,
                    ..now.clone()
                });
            }
            // What the last action has changed may not have come to rest.
            if looked >= effects {
                return match found.complete {
                    false => Ok(el.clone()),
                    true => Err(WinUseError::StaleElement(format!(
                        "Several controls have the name of element #{}, and what stood beside it is not beside any of them now. Nothing was done. Call observe again.",
                        el.element_id
                    ))),
                };
            }
            self.next_look_at(Some(&window), looked, effects).await?;
        }
    }

    /// The one control among `candidates` that `el` can only be. Names are compared the way
    /// an observation shows them, with secrets removed.
    pub(super) fn only_match(
        &self,
        el: &ElementNode,
        candidates: Vec<ElementNode>,
    ) -> Option<ElementNode> {
        let mut same = candidates.into_iter().filter(|c| {
            c.control_type == el.control_type
                && c.automation_id == el.automation_id
                && !c.is_password
                && self.policy.redact_text(&c.name) == el.name
        });
        let one = same.next()?;
        same.next().is_none().then(|| ElementNode {
            element_id: el.element_id,
            name: el.name.clone(),
            image_rect: el.image_rect,
            ..one
        })
    }

    /// Look again after the person was asked for their approval. That took them a while: the
    /// window may be behind the console now, and another control may be at the same place. The
    /// action goes on only when it would hit what they approved.
    pub(super) async fn aim_again(
        &self,
        before: &Aimed,
        spot: &Spot<'_>,
        care: Care,
        label: &str,
        shown: &Shown<'_>,
    ) -> WinUseResult<Aimed> {
        // Back to the window it was about, also when the call did not name one.
        let spot = Spot {
            window: None,
            hwnd: before.hwnd(),
            ..spot.clone()
        };
        let now = self.aim(&spot, care, label, shown).await?;
        before.ensure_same_target(&now, label)?;
        Ok(now)
    }

    /// The same for a place that was found with [`Self::aim_anywhere`].
    pub(super) async fn aim_anywhere_again(
        &self,
        before: &Aimed,
        spot: &Spot<'_>,
        label: &str,
        shown: &Shown<'_>,
    ) -> WinUseResult<Aimed> {
        let now = self.aim_anywhere(spot, label, shown).await?;
        before.ensure_same_target(&now, label)?;
        Ok(now)
    }
}

/// The error when something else is there after the person was asked.
pub(super) fn changed_meanwhile(label: &str) -> WinUseError {
    WinUseError::StaleElement(format!(
        "What {label} was aimed at changed while the person was asked for approval; nothing was done. Call observe again."
    ))
}

/// Whether two looks at a place saw the same control. The two fields of a sign-in form often
/// have no name, and differ only in that one of them takes a password.
pub(super) fn is_same_control(a: Option<&ElementNode>, b: Option<&ElementNode>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let about = |e: &ElementNode| (e.is_password, e.native_hwnd);
            a.control_type == b.control_type
                && a.name == b.name
                && a.automation_id == b.automation_id
                && about(a) == about(b)
        }
        (None, None) => true,
        _ => false,
    }
}

/// A place where a control can be hit.
struct Checked {
    point: (i32, i32),
    seen: Seen,
    /// The control, when it had to be scrolled there.
    moved: Option<ElementNode>,
}

impl Checked {
    /// The control as it is now, what is there, and where to hit it.
    fn or(self, el: ElementNode) -> (ElementNode, Seen, (i32, i32)) {
        (self.moved.unwrap_or(el), self.seen, self.point)
    }
}

/// Look at a point: its window at once, its control through UI Automation.
async fn look_at(point: (i32, i32)) -> Seen {
    Seen {
        window: window_from_point(point.0, point.1),
        control: probe_point(point).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::Rect;

    #[test]
    fn a_target_is_read_from_the_arguments() {
        let args = json!({
            "target_window": "Notepad", "hwnd": 0, "x": 10, "y": 20.5,
            "end_element_id": 7, "end_find": "Done", "end_x": 1, "end_y": 2
        });
        let spot = Spot::of(&args).unwrap();
        assert_eq!(spot.at, At::Picture(10.0, 20.5));
        assert_eq!((spot.window, spot.hwnd), (Some("Notepad"), None));
        // A number wins over a name, and a name over a place.
        let end = Spot::with_prefix(&args, "end_").unwrap();
        assert_eq!(end.at, At::Element(7));
        let named = json!({"find": "Save", "x": 1, "y": 2});
        assert!(matches!(Spot::of(&named).unwrap().at, At::Named(w) if w.text == "Save"));
        for nothing in [json!({"x": 5}), json!({"x": "5", "y": 5}), json!({})] {
            assert_eq!(Spot::of(&nothing).unwrap().at, At::Nothing);
        }
        assert!(Spot::of(&json!({"find": ""})).is_err());
        // What tells twins apart belongs to one end of a drag. Without a prefix it is meant
        // for the start: "nth" for a file chose the second-best folder to drop it in.
        let args = json!({
            "start_find": "report", "nth": 2, "role": "item",
            "end_find": "Archive", "end_near": "Files"
        });
        let named = |prefix: &str| match Spot::with_prefix(&args, prefix).unwrap().at {
            At::Named(wanted) => wanted,
            other => panic!("{other:?}"),
        };
        let bare = json!({"find": "report", "nth": 2, "role": "item"});
        let start = Wanted::of(&bare, "").unwrap().unwrap();
        assert_eq!(named("start_").describe(), start.describe());
        assert_eq!(named("end_").describe(), "'Archive' near 'Files'");
    }

    #[test]
    fn the_password_field_next_to_a_field_is_not_the_same() {
        let field = |is_password: bool, native_hwnd: isize| ElementNode {
            control_type: "Edit".into(),
            is_password,
            native_hwnd,
            ..Default::default()
        };
        let (user, password) = (field(false, 1), field(true, 2));
        assert!(is_same_control(Some(&user), Some(&user)));
        assert!(!is_same_control(Some(&user), Some(&password)));
        assert!(!is_same_control(Some(&user), Some(&field(false, 3))));
        assert!(!is_same_control(Some(&user), None));
        assert!(is_same_control(None, None));
    }

    #[test]
    fn every_place_on_a_control_is_inside_of_it_and_the_middle_comes_first() {
        let on = |kind: &str, rect: Rect| {
            places_on(&ElementNode {
                control_type: kind.into(),
                rect,
                ..Default::default()
            })
        };
        for rect in [
            Rect::new(0, 0, 6, 6),
            Rect::new(100, 100, 124, 116),
            Rect::new(-500, 20, -100, 60),
            Rect::new(10, 10, 400, 300),
        ] {
            assert_eq!(on("Button", rect)[0], rect.center());
            for (x, y) in on("Button", rect).into_iter().chain(on("CheckBox", rect)) {
                assert!(rect.contains(x, y), "{rect:?} {x} {y}");
            }
        }
        assert_eq!(on("Button", Rect::new(0, 0, 16, 16)).len(), 1);
        assert_eq!(on("Button", Rect::new(0, 0, 80, 24)).len(), 3);
        assert_eq!(on("Button", Rect::new(0, 0, 80, 60)).len(), 5);
        // The sign of a box is at its beginning. A tile can be hit everywhere.
        assert_eq!(on("CheckBox", Rect::new(0, 0, 300, 20))[0], (9, 10));
        assert_eq!(on("CheckBox", Rect::new(0, 0, 300, 100))[0], (150, 50));
    }
}
