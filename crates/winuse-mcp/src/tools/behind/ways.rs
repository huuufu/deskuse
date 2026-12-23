//! How a click and a text get to a control in a window that stays behind.
//!
//! They should do what those of a person do: the program hears the click, the field that was
//! left takes over what is in it, and nothing else in the window gets anything. Each kind of
//! program offers another way to that. Where messages arrive like input they are sent to the
//! place of the control, once it is known that it can be hit there. A control that listens to
//! no messages is asked through UI Automation.

use super::super::aim::{places_on, HIGHEST_BOX};
use super::*;

/// What draws the controls of a window, as far as it matters for how they are used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Made {
    /// A browser, or a program that is built on one.
    Page,
    Qt,
    /// By Windows Forms, in a window that is none of the controls of Windows.
    WindowsForms,
    /// A control of Windows itself, or one that was made from it.
    Classic,
    Wpf,
    Otherwise,
}

impl Made {
    /// What is at a point of a window.
    fn at(surface: isize, point: (i32, i32)) -> Self {
        let there = child_at(surface, point);
        if is_page(there) {
            Self::Page
        } else if is_qt(there) {
            Self::Qt
        } else if is_classic_control(there) {
            Self::Classic
        } else if is_windows_forms(there) {
            Self::WindowsForms
        } else if is_wpf(there) {
            Self::Wpf
        } else {
            Self::Otherwise
        }
    }
}

/// Where an action goes.
#[derive(Debug, Clone)]
pub(super) struct Target {
    /// The window that is meant.
    pub hwnd: isize,
    /// The one that has the point: it, or something that floats above it.
    pub surface: isize,
    pub point: (i32, i32),
    pub control: Option<ElementNode>,
    /// For a text, the button, the entry or the tab that it stands on.
    pub under: Option<ElementNode>,
    pub by: By,
}

/// Whether the controls at a point hear no messages about the mouse, so that they are asked to
/// act. A text is told by itself there, and not as the name of what it stands on.
pub(in super::super) fn asks_its_controls(surface: isize, point: (i32, i32)) -> bool {
    matches!(Made::at(surface, point), Made::Wpf | Made::Otherwise)
}

/// What a call has said about where an action goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    /// This control, wherever it can be hit.
    Control,
    /// A place, which gets it, and nothing beside it.
    Place,
    /// Words that were read from the pixels. They are a place, too.
    Words,
}

impl By {
    pub fn of(aimed: &Aimed) -> Self {
        match &aimed.known {
            None => Self::Place,
            Some(el) if el.source == "ocr" => Self::Words,
            Some(_) => Self::Control,
        }
    }
}

/// Said when nothing can be sent to a control where it is.
pub(in super::super) fn cannot_be_hit(what: &str) -> WinUseError {
    WinUseError::StaleElement(format!(
        "Another control of the window lies over this one, or it is scrolled out of sight, so nothing was {what}. observe shows what is there; scroll with 'find' brings it into view."
    ))
}

fn does_not_answer() -> WinUseError {
    WinUseError::Timeout(
        "The program does not answer in time, so nothing was done. Wait a moment and try again."
            .into(),
    )
}

impl Target {
    /// The control that was named, and none when only a place was given.
    fn named(&self) -> Option<&ElementNode> {
        self.control.as_ref().filter(|_| self.by == By::Control)
    }

    /// A point where the control can be hit.
    fn place(&self) -> Option<(i32, i32)> {
        let Some(el) = self.named() else {
            return Some(self.point);
        };
        let mut places = places_on(el);
        places.retain(|&place| can_be_hit(self.surface, el, place));
        let first = *places.first()?;
        let window = child_at(self.surface, first);
        if !is_qt(window) || self.is_in_open_list(el) {
            return Some(first);
        }
        // Qt draws all of its controls into one window, and tells which one is at a place.
        match find_in_page(window, el, places) {
            InPage::There { at, .. } => Some(at),
            InPage::NotTold | InPage::NoAnswer => Some(first),
            InPage::SomethingElse => None,
        }
    }

    /// Whether it is an entry of a list of Qt that floats above its window. Nothing lies over that,
    /// and Qt 5 names what the window under it has at the same place.
    fn is_in_open_list(&self, el: &ElementNode) -> bool {
        self.surface != self.hwnd
            && el.control_type == "ListItem"
            && get_window_info(self.surface)
                .is_some_and(|it| it.class_name.contains("QWindowPopup"))
    }

    /// Where the page has the control, and the control as it is then: it may have to be scrolled
    /// to where it can be hit.
    fn in_page(&self, el: &ElementNode) -> (InPage, ElementNode) {
        let page = page_at(self.surface, self.point).unwrap_or(self.surface);
        find_or_uncover(page, el, places_on)
    }

    /// The control that is asked by itself.
    fn asked(&self) -> Option<(&ElementNode, ControlAt)> {
        let el = self.control.as_ref()?;
        Some((el, ControlAt::behind(el)))
    }
}

/// Whether a box to tick is a whole group with the box in its title.
fn is_high(target: &Target) -> bool {
    let rect = target.control.as_ref().map(|el| el.rect);
    rect.is_some_and(|rect| rect.height() > HIGHEST_BOX)
}

/// A plain click with the left button, or two of them.
pub(super) fn click(
    runtime: &RuntimeState,
    target: &Target,
    clicks: u32,
) -> WinUseResult<ActionOutcome> {
    if is_held_by_a_dialog(target.surface) {
        return Err(held_by_a_dialog());
    }
    let kind = target.control.as_ref().map(|el| el.control_type.as_str());
    if kind == Some("MenuItem") && has_classic_menu(target.surface) {
        return Err(WinUseError::NotSupported(
            "This menu opens only in the window in front, so nothing was done. Name the entry with 'menu', for example menu='File > Save as': for that it need not be open. Or call it again with background=false to bring the window to the front."
                .into(),
        ));
    }
    let point = target.point;
    let on_it = target.under.as_ref().map(|under| Target {
        control: Some(under.clone()),
        ..target.clone()
    });
    let target = on_it
        .as_ref()
        .filter(|_| asks_its_controls(target.surface, point))
        .unwrap_or(target);
    match Made::at(target.surface, point) {
        Made::Page => click_in_page(runtime, target, clicks),
        Made::Classic => click_on_it(runtime, target, clicks),
        Made::Qt => match kind {
            // Its menus take a click now and then, see `uia_invoke_element`.
            Some("MenuItem" | "Group") => ask_or_click(runtime, target, clicks),
            Some("CheckBox") if target.by == By::Control && is_high(target) => {
                ask_or_click(runtime, target, clicks)
            }
            _ => click_on_it(runtime, target, clicks),
        },
        Made::WindowsForms => match kind {
            Some("Button" | "SplitButton" | "MenuItem" | "CheckBox" | "Link")
                if target.by == By::Control
                    && !is_pair_of_arrows(child_at(target.surface, point)) =>
            {
                ask_or_click(runtime, target, clicks)
            }
            _ => click_on_it(runtime, target, clicks),
        },
        Made::Wpf => click_in_wpf(runtime, target, clicks),
        Made::Otherwise => ask_or_click(runtime, target, clicks),
    }
}

/// WPF hears no click that is sent. Its controls are asked, and get the focus before that as
/// from the mouse: what was typed counts for the program only when its field is left.
fn click_in_wpf(
    runtime: &RuntimeState,
    target: &Target,
    clicks: u32,
) -> WinUseResult<ActionOutcome> {
    let Some((el, at)) = target.asked() else {
        return Err(needs_the_front("A click there"));
    };
    let kind = el.control_type.as_str();
    if clicks > 1 && kind != "TreeItem" {
        return Err(needs_the_front("A double click there"));
    }
    let has_focus = kind != "MenuItem" && uia_give_focus(at).ok_or_else(does_not_answer)?;
    if has_focus && matches!(kind, "Edit" | "Document") {
        // The mouse would do nothing else there.
        let what = format!("Put the cursor into '{}' in the background", el.label());
        return Ok(ActionOutcome::new("uia_focus", what));
    }
    // To be asked only sets these, and the program never hears of a click.
    let is_set = matches!(kind, "CheckBox" | "RadioButton")
        || kind == "Button" && el.patterns.iter().any(|p| p == "Toggle");
    if is_set && has_focus {
        let window = keyboard_focus_in(target.hwnd).unwrap_or(target.surface);
        if post_keys(runtime, window, &["space".to_string()], 1)? {
            let what = format!("Pressed '{}' with Space in the background", el.name);
            return Ok(ActionOutcome::new("bg_keys", what));
        }
    }
    ask(runtime, target, clicks)?.ok_or_else(|| needs_the_front("A click there"))
}

/// A click at a point where the control can be hit.
fn click_on_it(
    runtime: &RuntimeState,
    target: &Target,
    clicks: u32,
) -> WinUseResult<ActionOutcome> {
    let at = target.place().ok_or_else(|| cannot_be_hit("done"))?;
    send_click(runtime, target, at, clicks)
}

fn send_click(
    runtime: &RuntimeState,
    target: &Target,
    at: (i32, i32),
    clicks: u32,
) -> WinUseResult<ActionOutcome> {
    if !post_click(runtime, target.surface, at, clicks)? {
        return Err(needs_the_front("A click there"));
    }
    let (x, y) = at;
    let out = ActionOutcome::new(
        "bg_postmessage",
        format!("Clicked in the background at ({x}, {y})"),
    );
    Ok(match is_deaf_when_covered(target.surface, at, clicks) {
        true => out.with_note("Something covers this place. Many controls of Windows Forms take no click then: a picture, a label or the double click on a row. If nothing has happened, call it again with background=false."),
        false => out,
    })
}

/// The control does what it is there for; a click when it offers nothing.
fn ask_or_click(
    runtime: &RuntimeState,
    target: &Target,
    clicks: u32,
) -> WinUseResult<ActionOutcome> {
    if let Some(done) = ask(runtime, target, clicks)? {
        return Ok(done);
    }
    click_on_it(runtime, target, clicks)
}

/// Ask the control to act. `None` when it offers nothing of the kind.
fn ask(
    runtime: &RuntimeState,
    target: &Target,
    clicks: u32,
) -> WinUseResult<Option<ActionOutcome>> {
    let Some((el, at)) = target.asked() else {
        return Ok(None);
    };
    let go_on = || runtime.ensure_may_go_on().is_ok();
    let asked = match clicks {
        2 if !is_entry(el) => return Ok(None),
        2 => uia_open_element(at, &el.name, &go_on),
        _ => uia_invoke_element(at, &el.name, &go_on),
    };
    match asked {
        Ok(method) => {
            let what = format!("Asked '{}' to act ({method})", el.name);
            Ok(Some(ActionOutcome::new(method, what)))
        }
        Err(UiaActionError::InFlightOrCommitted(why)) => Err(WinUseError::Timeout(why)),
        Err(UiaActionError::Stale(why)) => Err(WinUseError::StaleElement(why)),
        Err(UiaActionError::NoAnswer(_)) => Err(does_not_answer()),
        Err(UiaActionError::FallbackAllowed(_) | UiaActionError::HasText) => Ok(None),
    }
}

/// A page takes a click like one of a person, once it is known where. What lies over the control
/// there would get it instead.
fn click_in_page(
    runtime: &RuntimeState,
    target: &Target,
    clicks: u32,
) -> WinUseResult<ActionOutcome> {
    let Target {
        hwnd,
        surface,
        point,
        ..
    } = *target;
    // Its place is not where it is told to be.
    let option = target.named().filter(|el| can_be_an_option(hwnd, el));
    if let Some(el) = option {
        runtime.ensure_may_go_on()?;
        if uia_choose_option(ControlAt::behind(el))? {
            let what = format!("Chose '{}' in the background", el.name);
            return Ok(ActionOutcome::new("uia_select", what));
        }
    }
    // Nothing lies over what floats above the page, a calendar for example.
    let Some(el) = target.named().filter(|_| surface == hwnd) else {
        return send_click(runtime, target, point, clicks);
    };
    match target.in_page(el).0 {
        InPage::There { at, .. } => return send_click(runtime, target, at, clicks),
        InPage::NoAnswer => return Err(does_not_answer()),
        InPage::SomethingElse | InPage::NotTold => {}
    }
    // It can still be asked itself. A row that only listens to clicks says that it was, and
    // nothing happens.
    let acts = |pattern: &String| matches!(pattern.as_str(), "Invoke" | "Toggle" | "Select");
    let asked = match clicks == 1 && el.patterns.iter().any(acts) {
        true => ask(runtime, target, clicks)?,
        false => None,
    };
    asked.ok_or_else(covered_in_the_page)
}

/// Whether a control may be an option of a drop-down list that the browser itself has opened. Such
/// a list is a window of its own, and its options are told by the page.
fn can_be_an_option(hwnd: isize, el: &ElementNode) -> bool {
    let mut above = floating_popups(hwnd).into_iter();
    el.control_type == "ListItem" && el.told_by == hwnd && above.any(|(window, _)| is_page(window))
}

/// Text for a control, or for where the cursor is.
#[derive(Debug, Clone)]
pub(super) struct Typing {
    /// `None` when the text goes to where the cursor is.
    pub target: Option<Target>,
    pub hwnd: isize,
    /// The field, when it is a window of its own.
    pub own: Option<isize>,
    pub text: String,
    pub clear_first: bool,
    pub press_enter: bool,
}

/// The mouse and the keyboard as messages to a window.
struct ByMessage<'a> {
    runtime: &'a RuntimeState,
    surface: isize,
    /// The innermost one, which gets the keys.
    window: isize,
}

impl ByMessage<'_> {
    fn taken(is_taken: bool) -> WinUseResult<()> {
        match is_taken {
            true => Ok(()),
            false => Err(needs_the_front("Typing there")),
        }
    }
}

impl Hands for ByMessage<'_> {
    fn click(&self, at: (i32, i32)) -> WinUseResult<()> {
        Self::taken(post_click(self.runtime, self.surface, at, 1)?)?;
        wait_until_read(self.window);
        Ok(())
    }

    fn write(&self, text: &str) -> WinUseResult<()> {
        Self::taken(post_text(self.runtime, self.window, text)?)
    }

    fn press(&self, keys: &[&str]) -> WinUseResult<()> {
        let keys: Vec<String> = keys.iter().map(|key| (*key).to_string()).collect();
        Self::taken(post_keys(self.runtime, self.window, &keys, 1)?)
    }
}

impl Typing {
    pub fn carry_out(&self, runtime: &RuntimeState) -> WinUseResult<ActionOutcome> {
        let surface = self.target.as_ref().map_or(self.hwnd, |it| it.surface);
        if is_held_by_a_dialog(surface) {
            return Err(held_by_a_dialog());
        }
        let control = self.target.as_ref().and_then(|it| it.control.as_ref());
        let kind = control.map_or("", |el| el.control_type.as_str());
        if let Some(target) = &self.target {
            let window = child_at(surface, target.point);
            if let Some(field) = MomentField::of(control, window, &self.text) {
                return self.for_moment(runtime, target, window, field);
            }
            if kind == "Slider" {
                // The keys would move it to its end, and mean nothing after that.
                return self.as_a_whole(runtime, target);
            }
        }
        let there = || {
            let there = child_at(surface, self.target.as_ref()?.point);
            Some(there).filter(|&there| field_kind(there) != FieldKind::Other)
        };
        if let Some(field) = self.own.and_then(field_in).or_else(there) {
            return self.for_window(runtime, field);
        }
        let Some(target) = &self.target else {
            return match is_page(self.hwnd) {
                true => self.with_keys(runtime, self.hwnd, None, None),
                false => Err(needs_the_front(
                    "Typing without saying where, with 'find' or 'element_id',",
                )),
            };
        };
        match Made::at(surface, target.point) {
            Made::Page => self.for_page(runtime, target),
            Made::Qt => {
                self.ensure_can_change(target)?;
                let at = target.place().ok_or_else(|| cannot_be_hit("typed"))?;
                self.with_keys(runtime, surface, Some(at), control)
            }
            // To anything else a letter can be one of the keys that press a button.
            Made::Wpf if is_field(kind) => self.for_wpf(runtime, target),
            Made::Wpf => self.for_cell_of_wpf(runtime, target),
            // A table that draws its cells itself, and may not tell of them.
            Made::WindowsForms if is_field(kind) || is_cell(kind) => self.for_cell(runtime, target),
            _ => self.as_a_whole(runtime, target),
        }
    }

    /// WPF takes keys once the field has the focus.
    fn for_wpf(&self, runtime: &RuntimeState, target: &Target) -> WinUseResult<ActionOutcome> {
        self.ensure_can_change(target)?;
        let has_focus = match target.asked() {
            Some((_, at)) => uia_give_focus(at).ok_or_else(does_not_answer)?,
            None => false,
        };
        match keyboard_focus_in(self.hwnd).filter(|_| has_focus) {
            Some(window) => self.with_keys(runtime, window, None, None),
            None => self.as_a_whole(runtime, target),
        }
    }

    /// The cell of a table of WPF: it gets the focus, and F2 opens its field.
    fn for_cell_of_wpf(
        &self,
        runtime: &RuntimeState,
        target: &Target,
    ) -> WinUseResult<ActionOutcome> {
        const OPENS_WITHIN: Duration = Duration::from_millis(500);
        let cell = target.asked().and_then(|(_, at)| uia_cell_around(at));
        let Some(cell) = cell.map(|cell| ControlAt::behind(&cell)) else {
            return self.as_a_whole(runtime, target);
        };
        let has_focus = uia_give_focus(cell).ok_or_else(does_not_answer)?;
        let window = keyboard_focus_in(self.hwnd).filter(|_| has_focus);
        let Some(window) = window else {
            return self.as_a_whole(runtime, target);
        };
        post_keys(runtime, window, &["f2".to_string()], 1)?;
        let asked = Instant::now();
        while !matches!(uia_for_text(cell), ForText::In(_)) {
            if asked.elapsed() >= OPENS_WITHIN {
                return Err(WinUseError::NotSupported(
                    "This cell does not open for text, so nothing was typed.".into(),
                ));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        self.with_keys(runtime, window, None, None)
    }

    /// The cell of a table of Windows Forms: a click, and then F2 opens the field of the cell. A
    /// new line only comes into being in this way.
    fn for_cell(&self, runtime: &RuntimeState, target: &Target) -> WinUseResult<ActionOutcome> {
        const OPENS_WITHIN: Duration = Duration::from_millis(300);
        self.ensure_can_change(target)?;
        let at = target.place().ok_or_else(|| cannot_be_hit("typed"))?;
        let table = child_at(target.surface, at);
        if !post_click(runtime, target.surface, at, 1)? {
            return self.as_a_whole(runtime, target);
        }
        wait_until_read(table);
        let cell = target.control.as_ref().map(|el| el.rect);
        let field = || {
            let there = keyboard_focus_in(self.hwnd)?;
            let is_its = field_kind(there) == FieldKind::Text && is_opened_at(there, at, cell);
            is_its.then_some(there)
        };
        let mut opened = field();
        if opened.is_none() {
            post_keys(runtime, table, &["f2".to_string()], 1)?;
            let asked = Instant::now();
            while opened.is_none() && asked.elapsed() < OPENS_WITHIN {
                std::thread::sleep(Duration::from_millis(15));
                opened = field();
            }
        }
        let Some(field) = opened else {
            return self.as_a_whole(runtime, target);
        };
        let into = match self.clear_first {
            true => Into::Everything,
            false => Into::TheEnd,
        };
        type_into(runtime, field, None, &self.text, into, self.press_enter)?;
        self.done("bg_text")
    }

    fn done(&self, method: &str) -> WinUseResult<ActionOutcome> {
        let (chars, enter) = (self.text.chars().count(), self.press_enter);
        let what = format!("Typed {chars} chars in the background (enter={enter})");
        Ok(ActionOutcome::new(method, what))
    }

    /// A field that is a window of its own.
    fn for_window(&self, runtime: &RuntimeState, field: isize) -> WinUseResult<ActionOutcome> {
        if field_kind(field) == FieldKind::Password {
            return Err(password_field());
        }
        ensure_takes(field, &self.text)?;
        let at = match &self.target {
            Some(target) if target.by != By::Control => Some(target.point),
            Some(target) => Some(place_on_window(target.surface, field).ok_or_else(|| {
                WinUseError::StaleElement(
                    "Another control of the window lies over this field, or it is scrolled out of sight, so nothing was typed. observe shows what is there."
                        .into(),
                )
            })?),
            None => None,
        };
        let into = match (self.clear_first, &self.target) {
            (true, _) => Into::Everything,
            (false, Some(target)) if target.by == By::Control => Into::TheEnd,
            (false, _) => Into::TheCursor,
        };
        type_into(runtime, field, at, &self.text, into, self.press_enter)?;
        self.done("bg_text")
    }

    /// A field for a date or a time.
    fn for_moment(
        &self,
        runtime: &RuntimeState,
        target: &Target,
        window: isize,
        field: MomentField,
    ) -> WinUseResult<ActionOutcome> {
        let control = target.control.as_ref();
        if let Some(el) = control.filter(|_| field.can_be_covered()) {
            if find_in_page(window, el, places_on(el)) == InPage::SomethingElse {
                return Err(covered_in_the_page());
            }
        }
        let_it_take_keys(window);
        self.fill_in(runtime, target.surface, window, field)
    }

    fn fill_in(
        &self,
        runtime: &RuntimeState,
        surface: isize,
        window: isize,
        field: MomentField,
    ) -> WinUseResult<ActionOutcome> {
        let by_message = ByMessage {
            runtime,
            surface,
            window,
        };
        field.fill_in(&self.text, &by_message)?;
        if self.press_enter {
            by_message.press(&["enter"])?;
        }
        self.done("bg_wm_char")
    }

    /// The page tells where the field is, and whether it has the cursor then.
    fn for_page(&self, runtime: &RuntimeState, target: &Target) -> WinUseResult<ActionOutcome> {
        let (surface, middle) = (target.surface, target.point);
        let Some(el) = target.named() else {
            return self.with_keys(runtime, surface, Some(middle), target.control.as_ref());
        };
        if el.control_type == "Document" {
            // The page as a whole, and not an editor: a click hits what is in its middle.
            self.ensure_can_change(target)?;
        }
        let (found, now) = target.in_page(el);
        let at = match found {
            InPage::There {
                is_password: true, ..
            } => return Err(password_field()),
            InPage::There { at, .. } => at,
            InPage::SomethingElse => return Err(covered_in_the_page()),
            InPage::NoAnswer => return Err(does_not_answer()),
            InPage::NotTold => middle,
        };
        let done = self.with_keys(runtime, surface, Some(at), Some(&now))?;
        Ok(ActionOutcome {
            now_at: Some(now.rect).filter(|&rect| rect != el.rect),
            ..done
        })
    }

    /// A click for the cursor, and then the text as from the keyboard. `meant` is the control at
    /// this point.
    fn with_keys(
        &self,
        runtime: &RuntimeState,
        surface: isize,
        at: Option<(i32, i32)>,
        meant: Option<&ElementNode>,
    ) -> WinUseResult<ActionOutcome> {
        let window = at.map_or(surface, |at| child_at(surface, at));
        let_it_take_keys(window);
        let press = |keys: &[&str]| {
            let keys: Vec<String> = keys.iter().map(|k| (*k).to_string()).collect();
            post_keys(runtime, window, &keys, 1)
        };
        // These tell which of their controls has the cursor. Others are a field of their own.
        let tells = is_page(window) || is_qt(window);
        let before = (tells && at.is_some()).then(|| cursor_of(window));
        if let Some(at) = at {
            if !post_click(runtime, surface, at, 1)? {
                return Err(needs_the_front("Typing there"));
            }
            wait_until_read(window);
        }
        let mut is_new_cell = false;
        if tells {
            let clicked = at.zip(before).map(|(at, before)| Clicked {
                at,
                control: meant,
                before,
            });
            let open_cell = || {
                press(&["f2"])?;
                wait_until_read(window);
                Ok(())
            };
            is_new_cell = ensure_cursor_in_a_field(window, clicked.as_ref(), open_cell)?;
        }
        if let Some(field) = at.and_then(|_| MomentField::with_the_cursor(window, &self.text)) {
            return self.fill_in(runtime, surface, window, field);
        }
        match (self.clear_first, &self.target) {
            (true, _) => press(&["ctrl", "a"])?,
            // Its field does not know Ctrl+End, and passes it on to the table.
            (false, _) if is_new_cell => press(&["end"])?,
            (false, Some(target)) if target.by == By::Control => {
                // A field of Qt with one line does not know Ctrl+End.
                press(&["ctrl", "end"])? && (!is_qt(window) || press(&["end"])?)
            }
            // The text goes to where the cursor is.
            (false, _) => true,
        };
        if self.clear_first && self.text.is_empty() {
            press(&["delete"])?;
        }
        if !post_text(runtime, window, &self.text)? {
            return Err(needs_the_front("Typing there"));
        }
        if self.press_enter {
            press(&["enter"])?;
        }
        self.done("bg_wm_char")
    }

    /// The control gets its new text through UI Automation.
    fn as_a_whole(&self, runtime: &RuntimeState, target: &Target) -> WinUseResult<ActionOutcome> {
        let Some((el, control)) = target.asked() else {
            return Err(needs_the_front("Typing there"));
        };
        if self.press_enter {
            return Err(needs_the_front("Pressing Enter in this field"));
        }
        self.ensure_can_change(target)?;
        if let Ok(position) = self.text.trim().parse() {
            let slider = child_at(target.surface, target.point);
            if move_slider(runtime, slider, position)? {
                return self.done("bg_text");
            }
        }
        let is_slider = el.control_type == "Slider";
        let how = match self.clear_first || is_slider {
            true => Fill::Replace,
            false => Fill::Append,
        };
        let go_on = || runtime.ensure_may_go_on().is_ok();
        match uia_set_value(control, &self.text, how, &go_on) {
            Ok(method) => return self.done(method),
            Err(UiaActionError::InFlightOrCommitted(why)) => {
                return Err(WinUseError::Timeout(why));
            }
            Err(UiaActionError::Stale(why)) => return Err(WinUseError::StaleElement(why)),
            Err(UiaActionError::NoAnswer(_)) => return Err(does_not_answer()),
            Err(_) if is_slider => {
                return Err(WinUseError::NotSupported(
                    "This slider takes no value, so nothing was done. Click it and use the arrow keys (hotkey)."
                        .into(),
                ));
            }
            Err(UiaActionError::FallbackAllowed(_) | UiaActionError::HasText) => {}
        }
        // An editor with a window of its own, for example in an office program.
        let editor = child_at(target.surface, target.point);
        let writes = editor != target.surface && !is_classic_control(editor);
        if !writes || !matches!(el.control_type.as_str(), "Edit" | "Document") {
            return Err(WinUseError::NotSupported(
                "This control takes no text in the background, so nothing was typed. Name the field itself, with role='field' when a label has the same name, or say where it is with 'x' and 'y'. Or call it again with background=false."
                    .into(),
            ));
        }
        self.with_keys(runtime, target.surface, Some(target.point), None)
    }

    /// Refuse a field that nobody can change.
    fn ensure_can_change(&self, target: &Target) -> WinUseResult<()> {
        let Some((_, control)) = target.asked() else {
            return Ok(());
        };
        match uia_for_text(control) {
            ForText::ReadOnly => Err(WinUseError::NotSupported(
                "This field is read-only, so nothing was typed.".into(),
            )),
            _ => Ok(()),
        }
    }
}

/// Whether a control of this kind is written into.
fn is_field(kind: &str) -> bool {
    matches!(kind, "Edit" | "Document" | "ComboBox" | "Spinner")
}

/// Whether it can be a cell of a table, or something that nobody knows anything of.
fn is_cell(kind: &str) -> bool {
    matches!(kind, "DataItem" | "ListItem" | "Control" | "")
}

fn password_field() -> WinUseError {
    WinUseError::PolicyDenied(
        "This is a password field; nothing was typed. Let the person fill it in (request_human)."
            .into(),
    )
}
