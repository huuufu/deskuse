//! Typing into a control of the window in front, as a person does it: a click for the cursor, a
//! look where it went, and then the keys. The program hears all of that, so it can look
//! something up, fill in a mask or refuse a sign, and it knows when the field was left.

use std::sync::Arc;
use std::time::{Duration, Instant};

use winuse_common::{ElementNode, Rect, RuntimeState, WinUseError, WinUseResult};
use winuse_win32::{
    child_at, cursor_of, ensure_cursor_in_a_field, ensure_takes, field_kind, focus_window,
    has_lines, is_empty, is_hwnd_owned_by_or_same, is_qt, is_windows_forms, is_wpf, move_slider,
    page_at, place_cursor, post_text, put_text_in, send_hotkey, send_key_up, send_mouse_click,
    send_unicode_text, uia_element_at_point_checked, uia_focused_element_checked, uia_for_text,
    uia_set_value, wait_for_cursor, window_from_point, ClickStyle, Clicked, ControlAt, FieldKind,
    Fill, FocusProbe, ForText, Hands, Into, Moment, MomentField, UiaActionError, CELL_OF_WPF,
};

use crate::{ActionOutcome, TypeInput};

/// Where a field takes it, a longer text goes in as a whole.
const LONG: usize = 500;
/// A page takes its characters faster in another way than the keyboard of Windows sends them.
const LONG_FOR_A_PAGE: usize = 200;
/// So long after a click the cursor may come.
const CURSOR_COMES_WITHIN: Duration = Duration::from_millis(400);
/// So long what is told of it can be from before the click.
const FROM_BEFORE: Duration = Duration::from_millis(120);

/// Type the text of a call. The pointer goes back to the person after the click (`give_back`).
pub(crate) fn type_text(
    rt: &Arc<RuntimeState>,
    input: &TypeInput,
    give_back: bool,
) -> WinUseResult<ActionOutcome> {
    let done = |method: &str| {
        let (chars, enter) = (input.text.chars().count(), input.press_enter);
        ActionOutcome::new(method, format!("Typed {chars} chars (enter={enter})"))
    };
    let Some(point) = input.point() else {
        // The cursor is where the text goes.
        send_unicode_text(rt, &input.text, input.press_enter)?;
        return Ok(done("send_input_unicode"));
    };
    let field = Field::of(input, point);
    // A place in a field for a date says as much as the field.
    let there = match input.element.is_none() && Moment::parse(&input.text).is_some() {
        true => uia_element_at_point_checked(point.0, point.1)
            .ok()
            .flatten(),
        false => None,
    };
    let control = input.element.as_ref().or(there.as_ref());
    let by_hand = field.by_hand(rt, give_back);
    let fill_in = |moment: MomentField| {
        let note = moment.fill_in(&input.text, input.press_enter, &by_hand)?;
        Ok(ActionOutcome {
            note,
            ..done("send_input_unicode")
        })
    };
    if let Some(moment) = MomentField::of(control, field.window, &input.text) {
        by_hand.go_to(control);
        return fill_in(moment);
    }
    field.ensure_takes(&input.text)?;
    if field.takes_it_as_a_whole(rt, input)? {
        return Ok(done("uia_value"));
    }
    let cursor = field.click(rt, give_back)?;
    let made_anew = |page| {
        let (x, y) = point;
        let clicked = Rect::new(x, y, x + 1, y + 1);
        let clicked = input.element.as_ref().map_or(clicked, |el| el.rect);
        MomentField::with_the_cursor(page, &input.text, clicked)
    };
    if let Some(moment) = field.page.and_then(made_anew) {
        return fill_in(moment);
    }
    let own = field.choose_what_goes(rt, input, cursor)?;
    let is_long =
        |more_than: usize| input.prefer_cursorless && input.text.chars().count() > more_than;
    let lines = input.text.contains('\n');
    match (field.page, own) {
        (Some(page), _) if is_long(LONG_FOR_A_PAGE) => {
            post_text(rt, page, &input.text)?;
        }
        (_, Some(own)) if has_lines(own) && (lines || is_long(LONG)) => {
            put_text_in(rt, own, &input.text)?;
        }
        _ => {
            send_unicode_text(rt, &input.text, input.press_enter)?;
            if field.in_wpf {
                send_key_up(rt)?;
            }
            return Ok(done("send_input_unicode"));
        }
    }
    if input.press_enter {
        press(rt, &["enter"])?;
    }
    Ok(done("text_message"))
}

fn press(rt: &Arc<RuntimeState>, keys: &[&str]) -> WinUseResult<()> {
    let keys: Vec<String> = keys.iter().map(|k| (*k).to_string()).collect();
    send_hotkey(rt, &keys, 1, Duration::ZERO)?;
    // For programs that look at the keyboard themselves instead of at their messages.
    std::thread::sleep(Duration::from_millis(20));
    Ok(())
}

/// The real mouse and the keyboard.
struct ByHand<'a> {
    rt: &'a Arc<RuntimeState>,
    give_back: bool,
    /// What is clicked is in this window.
    window: isize,
}

impl ByHand<'_> {
    /// Bring the window of a control to the front.
    fn go_to(&self, element: Option<&ElementNode>) {
        let window = element.map_or(0, |el| el.hwnd);
        if window != 0 {
            let _ = focus_window(window);
        }
    }
}

impl Hands for ByHand<'_> {
    fn click(&self, (x, y): (i32, i32)) -> WinUseResult<()> {
        let style = ClickStyle {
            clicks: 1,
            give_back: self.give_back,
            ..ClickStyle::default()
        };
        self.rt.ensure_may_go_on()?;
        // The middle of a field, or one of its parts, can lie under another window although the
        // place that was checked before does not.
        let there = window_from_point(x, y).map_or(0, |window| window.hwnd);
        if self.window != 0 && !is_hwnd_owned_by_or_same(there, self.window) {
            return Err(WinUseError::StaleElement(
                "Another window lies over this field, so it was not clicked. Call observe to see what is there."
                    .into(),
            ));
        }
        send_mouse_click(self.rt, x, y, style)
    }

    fn write(&self, text: &str) -> WinUseResult<()> {
        send_unicode_text(self.rt, text, false)
    }

    fn press(&self, keys: &[&str]) -> WinUseResult<()> {
        press(self.rt, keys)
    }
}

/// Where the cursor went after the click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cursor {
    /// In a field, with its window when it is one of the fields of Windows.
    InText(Option<isize>),
    /// On a cell that has to be opened first, or a key replaces what is in it.
    OnCell,
    /// In a cell that has just been opened. All of its text is selected.
    InCell,
}

struct Field<'a> {
    element: Option<&'a ElementNode>,
    point: (i32, i32),
    /// The innermost window at this point.
    window: isize,
    /// The page that it is in.
    page: Option<isize>,
    /// Its own window, when it is one of the fields of Windows.
    own: Option<isize>,
    in_windows_forms: bool,
    in_wpf: bool,
    in_qt: bool,
}

impl<'a> Field<'a> {
    fn of(input: &'a TypeInput, point: (i32, i32)) -> Self {
        let element = input.element.as_ref();
        let window = window_from_point(point.0, point.1).map_or(0, |window| window.hwnd);
        let native = element.map_or(0, |el| el.native_hwnd);
        let own = match native {
            0 => child_at(window, point),
            native => native,
        };
        Self {
            element,
            point,
            window: own,
            page: page_at(window, point),
            own: field_of_windows(own),
            in_windows_forms: is_windows_forms(own),
            in_wpf: is_wpf(window) || is_wpf(own),
            in_qt: is_qt(window) || is_qt(own),
        }
    }

    fn by_hand<'b>(&self, rt: &'b Arc<RuntimeState>, give_back: bool) -> ByHand<'b> {
        let window = self.element.map_or(0, |el| el.hwnd);
        ByHand {
            rt,
            give_back,
            window: match window {
                0 => self.window,
                window => window,
            },
        }
    }

    fn is(&self, kind: &str) -> bool {
        self.element.is_some_and(|el| el.control_type == kind)
    }

    /// Refuse a field that nobody can change. The keys would do something else then.
    fn ensure_takes(&self, text: &str) -> WinUseResult<()> {
        if let Some(own) = self.own {
            return ensure_takes(own, text);
        }
        let Some(el) = self.element.filter(|el| el.source != "ocr") else {
            return Ok(());
        };
        // A page is asked after the click. As a whole it is no field, and the click would hit what
        // is in its middle.
        let is_asked = match el.control_type.as_str() {
            "Edit" | "Spinner" => self.page.is_none(),
            "Document" => true,
            _ => false,
        };
        let control = ControlAt::new(el, Some(self.point));
        if is_asked && uia_for_text(control) == ForText::ReadOnly {
            return Err(WinUseError::NotSupported(
                "This field is read-only, so nothing was typed.".into(),
            ));
        }
        Ok(())
    }

    /// Long texts go into some fields as a whole, and a slider takes only a value.
    fn takes_it_as_a_whole(&self, rt: &RuntimeState, input: &TypeInput) -> WinUseResult<bool> {
        let slider = self.is("Slider");
        let is_long = input.prefer_cursorless
            && input.text.chars().count() > LONG
            && !input.press_enter
            && self.page.is_none()
            && self.own.is_none();
        let Some(el) = self
            .element
            .filter(|el| el.source != "ocr" && (slider || is_long))
        else {
            return Ok(false);
        };
        if let Some(position) = input.text.trim().parse().ok().filter(|_| slider) {
            if move_slider(rt, self.window, position)? {
                return Ok(true);
            }
        }
        let into = match slider || input.clear_first {
            true => Fill::Replace,
            false => Fill::OnlyIfEmpty,
        };
        let go_on = || rt.ensure_may_go_on().is_ok();
        match uia_set_value(ControlAt::new(el, Some(self.point)), &input.text, into, &go_on) {
            Ok(_) => Ok(true),
            Err(UiaActionError::InFlightOrCommitted(why)) => Err(WinUseError::Timeout(why)),
            Err(UiaActionError::Stale(why)) => Err(WinUseError::StaleElement(why)),
            Err(_) if slider => Err(WinUseError::NotSupported(
                "This slider takes no value, so nothing was done. Click it and use the arrow keys (hotkey)."
                    .into(),
            )),
            Err(
                UiaActionError::FallbackAllowed(_)
                | UiaActionError::NoAnswer(_)
                | UiaActionError::HasText,
            ) => Ok(false),
        }
    }

    /// Click the field, and make sure that the cursor is in it.
    fn click(&self, rt: &Arc<RuntimeState>, give_back: bool) -> WinUseResult<Cursor> {
        rt.ensure_may_go_on()?;
        let by_hand = self.by_hand(rt, give_back);
        by_hand.go_to(self.element);
        if let Some(page) = self.page {
            let clicked = Clicked {
                at: self.point,
                control: self.element,
                before: cursor_of(page),
            };
            by_hand.click(self.point)?;
            let has_opened = ensure_cursor_in_a_field(page, Some(&clicked), || press(rt, &["f2"]))?;
            return Ok(match has_opened {
                true => Cursor::InCell,
                false => Cursor::InText(None),
            });
        }
        let before = self.own.is_none().then(uia_focused_element_checked);
        by_hand.click(self.point)?;
        match self.own {
            Some(own) if wait_for_cursor(own, CURSOR_COMES_WITHIN) => Ok(Cursor::InText(Some(own))),
            Some(_) => Err(not_in_a_field()),
            None => self.wait_for_focus(rt, before.and_then(Result::ok).flatten()),
        }
    }

    /// UI Automation says where the cursor is. `before` had it before the click.
    fn wait_for_focus(
        &self,
        rt: &Arc<RuntimeState>,
        before: Option<ElementNode>,
    ) -> WinUseResult<Cursor> {
        let clicked = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(15));
            rt.ensure_may_go_on()?;
            let waited = clicked.elapsed();
            let focused = uia_focused_element_checked();
            if let Some(cursor) = self.judge(focused, before.as_ref(), waited)? {
                return Ok(cursor);
            }
        }
    }

    /// What a look at the focus means for the text, so long after the click. `None`: look again.
    fn judge(
        &self,
        focused: FocusProbe,
        before: Option<&ElementNode>,
        waited: Duration,
    ) -> WinUseResult<Option<Cursor>> {
        let is_over = waited >= CURSOR_COMES_WITHIN;
        let is_of_now = waited >= FROM_BEFORE;
        match focused {
            Ok(Some(now)) if now.is_password && is_of_now => Err(WinUseError::PolicyDenied(
                "The click put the keyboard focus into a password field; nothing was typed. Let the person fill it in (request_human)."
                    .into(),
            )),
            Ok(now) => {
                let known = now.as_ref().filter(|now| !now.is_password);
                let cursor = known.and_then(|now| self.cursor_in(now, before));
                match cursor.or_else(|| self.where_nobody_tells(now.as_ref()).filter(|_| is_of_now)) {
                    None if is_over => Err(not_in_a_field()),
                    cursor => Ok(cursor),
                }
            }
            Err(why) if is_over => Err(WinUseError::StaleElement(format!(
                "Could not check which control has the keyboard focus after the click ({why}); nothing was typed. Call observe again."
            ))),
            Err(_) => Ok(None),
        }
    }

    /// Where the cursor is as far as anybody can know, when the program tells no more than which
    /// window has the focus. It was put there by the click when that was on a field, or on a
    /// place that the call has chosen. A letter for a label could press a button.
    fn where_nobody_tells(&self, focused: Option<&ElementNode>) -> Option<Cursor> {
        if focused.is_some_and(|now| !tells_nothing(now)) {
            return None;
        }
        // WPF always tells it.
        if self.in_wpf && focused.is_none_or(|now| now.control_type == "Window") {
            return None;
        }
        match self.element.filter(|el| el.source != "ocr") {
            None => Some(Cursor::InText(None)),
            Some(el) if is_text_kind(&el.control_type) => Some(Cursor::InText(None)),
            Some(el) if is_cell(el) => Some(Cursor::OnCell),
            Some(_) => None,
        }
    }

    /// Whether the text goes to the right place when `now` has the focus.
    fn cursor_in(&self, now: &ElementNode, before: Option<&ElementNode>) -> Option<Cursor> {
        let is_it = match self.element.filter(|el| el.source != "ocr") {
            Some(el) => lies_in(now.rect, el.rect) || lies_in(el.rect, now.rect),
            None => now.rect.contains(self.point.0, self.point.1),
        };
        let is_field = is_text_kind(&now.control_type);
        let passes_on = !self
            .element
            .is_some_and(|el| is_text_kind(&el.control_type));
        let has_come = before.is_none_or(|before| {
            (before.rect, &before.control_type) != (now.rect, &now.control_type)
        });
        let in_text = Cursor::InText(field_of_windows(now.native_hwnd));
        match (is_it, is_field) {
            // In WPF the cell gets the focus, whatever in it was clicked.
            (true, _) if now.class_name == CELL_OF_WPF => Some(Cursor::OnCell),
            (true, true) if self.is_closed(now) => Some(Cursor::OnCell),
            (true, true) => Some(in_text),
            // A table that has the focus while one of its cells is meant.
            (true, false) if !tells_nothing(now) => {
                self.element.is_some_and(is_cell).then_some(Cursor::OnCell)
            }
            // A label passes the focus on, and "Search" can open a field.
            (false, true) if has_come && passes_on => Some(in_text),
            _ => None,
        }
    }

    /// In Windows Forms the cell of a table is told as a field, also while keys still go to the
    /// table. When it is open, a small window over it has the focus.
    fn is_closed(&self, focused: &ElementNode) -> bool {
        self.in_windows_forms && focused.native_hwnd == 0
    }

    /// Select what the text replaces, or put the cursor behind what is there. Returns the window
    /// of the field when it is one of the fields of Windows.
    fn choose_what_goes(
        &self,
        rt: &Arc<RuntimeState>,
        input: &TypeInput,
        cursor: Cursor,
    ) -> WinUseResult<Option<isize>> {
        let cursor = match cursor {
            Cursor::OnCell => self.open_cell(rt)?,
            in_text => in_text,
        };
        let own = match cursor {
            Cursor::InText(own) => own,
            Cursor::InCell => None,
            // The first key replaces what is in it.
            Cursor::OnCell if input.clear_first && !input.text.is_empty() && !self.in_wpf => {
                return Ok(None);
            }
            Cursor::OnCell => {
                return Err(WinUseError::NotSupported(
                    "Text cannot be added to this cell. Give the whole new content with 'clear_first'. Nothing was typed."
                        .into(),
                ));
            }
        };
        if let Some(own) = own.filter(|_| self.own.is_none()) {
            ensure_takes(own, &input.text)?;
        }
        let place_was_chosen = self.element.is_none_or(|el| el.source == "ocr");
        match (own, input.clear_first) {
            (Some(own), true) => place_cursor(own, Into::Everything),
            (None, true) => press(rt, &["ctrl", "a"])?,
            // The field of a cell may not know Ctrl+End, and pass it on to the table.
            (None, false) if cursor == Cursor::InCell => press(rt, &["end"])?,
            (_, false) if place_was_chosen => {}
            (Some(own), false) => place_cursor(own, Into::TheEnd),
            (None, false) => {
                press(rt, &["ctrl", "end"])?;
                // A field of Qt with one line does not know that.
                if self.in_qt {
                    press(rt, &["end"])?;
                }
            }
        }
        if input.clear_first && input.text.is_empty() && !own.is_some_and(is_empty) {
            press(rt, &["delete"])?;
        }
        Ok(own)
    }

    /// Open a cell for editing. The cursor is still on it when that does not work.
    fn open_cell(&self, rt: &Arc<RuntimeState>) -> WinUseResult<Cursor> {
        press(rt, &["f2"])?;
        let pressed = Instant::now();
        while pressed.elapsed() < CURSOR_COMES_WITHIN {
            if let Ok(Some(now)) = uia_focused_element_checked() {
                if now.is_password {
                    return Err(not_in_a_field());
                }
                if is_text_kind(&now.control_type) && !self.is_closed(&now) {
                    return Ok(match field_of_windows(now.native_hwnd) {
                        None => Cursor::InCell,
                        own => Cursor::InText(own),
                    });
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(Cursor::OnCell)
    }
}

/// A window, when it is one of the fields of Windows.
fn field_of_windows(hwnd: isize) -> Option<isize> {
    Some(hwnd).filter(|&hwnd| hwnd != 0 && field_kind(hwnd) != FieldKind::Other)
}

fn not_in_a_field() -> WinUseError {
    WinUseError::NotSupported(
        "The click did not put the cursor into this control, so nothing was typed. It may be a label and not the field itself, be disabled, or take no text. Name the field, for example by its number in observe."
            .into(),
    )
}

fn lies_in(inner: Rect, outer: Rect) -> bool {
    let (x, y) = inner.center();
    outer.contains(x, y) && inner.area() <= outer.area()
}

fn is_text_kind(kind: &str) -> bool {
    matches!(kind, "Edit" | "Document" | "ComboBox" | "Spinner")
}

fn is_cell(control: &ElementNode) -> bool {
    matches!(
        control.control_type.as_str(),
        "Edit" | "DataItem" | "ListItem"
    )
}

/// A program that draws everything itself says no more than which window has the focus.
fn tells_nothing(focused: &ElementNode) -> bool {
    matches!(
        focused.control_type.as_str(),
        "Window" | "Pane" | "Custom" | "Group" | "Control" | ""
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(kind: &str, rect: (i32, i32, i32, i32)) -> ElementNode {
        ElementNode {
            control_type: kind.into(),
            rect: Rect::new(rect.0, rect.1, rect.2, rect.3),
            source: "uia".into(),
            ..ElementNode::default()
        }
    }

    fn field(element: Option<&ElementNode>) -> Field<'_> {
        Field {
            element,
            point: element.map_or((5, 5), |el| el.rect.center()),
            window: 0,
            page: None,
            own: None,
            in_windows_forms: false,
            in_wpf: false,
            in_qt: false,
        }
    }

    #[test]
    fn text_goes_only_where_it_is_meant_to_go() {
        let (name, city) = (
            control("Edit", (100, 10, 200, 30)),
            control("Edit", (100, 50, 200, 70)),
        );
        let label = control("Text", (10, 10, 80, 30));
        // The field itself, and one that a label has passed the focus on to.
        assert_eq!(
            field(Some(&name)).cursor_in(&name, Some(&city)),
            Some(Cursor::InText(None))
        );
        assert_eq!(
            field(Some(&label)).cursor_in(&name, Some(&city)),
            Some(Cursor::InText(None))
        );
        // Another field has got it in place of the one that was meant.
        let street = control("Edit", (100, 90, 200, 110));
        assert_eq!(field(Some(&name)).cursor_in(&street, Some(&city)), None);
        // The cursor has stayed in another field.
        assert_eq!(field(Some(&label)).cursor_in(&city, Some(&city)), None);
        assert_eq!(field(Some(&name)).cursor_in(&city, Some(&city)), None);
        // A button took the focus.
        let button = control("Button", (10, 100, 80, 130));
        assert_eq!(field(Some(&button)).cursor_in(&button, Some(&city)), None);
    }

    /// A program that draws everything itself has only its window to tell of. In WPF a letter
    /// that no field takes presses the button with this letter.
    #[test]
    fn where_nobody_tells_the_cursor_only_a_field_or_a_place_gets_text() {
        let window = control("Window", (0, 0, 800, 600));
        let at = |field: Field<'_>, waited| {
            let judged = field.judge(Ok(Some(window.clone())), Some(&window), waited);
            judged.map_err(|e| e.code())
        };
        let (name, label) = (
            control("Edit", (100, 10, 200, 30)),
            control("Text", (10, 10, 80, 30)),
        );
        let in_text = Ok(Some(Cursor::InText(None)));
        assert_eq!(
            at(field(Some(&name)), Duration::ZERO),
            Ok(None),
            "too early"
        );
        assert_eq!(at(field(Some(&name)), FROM_BEFORE), in_text);
        assert_eq!(at(field(None), FROM_BEFORE), in_text);
        assert_eq!(at(field(Some(&label)), FROM_BEFORE), Ok(None));
        assert_eq!(
            at(field(Some(&label)), CURSOR_COMES_WITHIN),
            Err("NOT_SUPPORTED")
        );
        let cell = control("DataItem", (100, 40, 200, 60));
        assert_eq!(
            at(field(Some(&cell)), FROM_BEFORE),
            Ok(Some(Cursor::OnCell))
        );
        let in_wpf = |element| Field {
            in_wpf: true,
            ..field(element)
        };
        assert_eq!(
            at(in_wpf(Some(&name)), CURSOR_COMES_WITHIN),
            Err("NOT_SUPPORTED")
        );
        assert_eq!(at(in_wpf(None), CURSOR_COMES_WITHIN), Err("NOT_SUPPORTED"));
    }

    /// Clicking the label "Password" of a form puts the focus into the password field. The label
    /// itself is harmless, so the text went there.
    #[test]
    fn a_label_does_not_lead_text_into_a_password_field() {
        let label = control("Text", (10, 10, 80, 30));
        let code = |focused| {
            let judged = field(Some(&label)).judge(focused, None, CURSOR_COMES_WITHIN);
            judged.map_err(|e| e.code())
        };
        let secret = ElementNode {
            is_password: true,
            ..control("Edit", (100, 10, 200, 30))
        };
        assert_eq!(code(Ok(Some(secret))), Err("POLICY_DENIED"));
        assert_eq!(code(Err("no answer".into())), Err("STALE_ELEMENT"));
        let plain = control("Edit", (100, 10, 200, 30));
        assert_eq!(code(Ok(Some(plain))), Ok(Some(Cursor::InText(None))));
        assert_eq!(code(Ok(None)), Err("NOT_SUPPORTED"));
        // It is looked for some time, not only once. The cursor can have been in the password
        // field before the click.
        let secret = ElementNode {
            is_password: true,
            ..control("Edit", (100, 10, 200, 30))
        };
        for focused in [Err("busy".into()), Ok(Some(secret))] {
            let early = field(Some(&label)).judge(focused, None, Duration::ZERO);
            assert_eq!(early.unwrap(), None);
        }
    }

    #[test]
    fn a_cell_is_known_by_its_table() {
        let table = control("Table", (0, 0, 400, 300));
        let cell = control("Edit", (100, 40, 200, 60));
        assert_eq!(
            field(Some(&cell)).cursor_in(&table, None),
            Some(Cursor::OnCell)
        );
        // Windows Forms calls the cell a field. Ctrl+End went to the table and led the text into
        // its last cell.
        let in_forms = Field {
            in_windows_forms: true,
            ..field(Some(&cell))
        };
        assert_eq!(in_forms.cursor_in(&cell, None), Some(Cursor::OnCell));
        let editor = ElementNode {
            native_hwnd: 7,
            ..control("Edit", (103, 43, 197, 57))
        };
        assert_eq!(
            in_forms.cursor_in(&editor, None),
            Some(Cursor::InText(None)),
            "it is open"
        );
        // WPF gives the focus to the cell when the words in it are clicked.
        let words = control("Text", (104, 44, 140, 56));
        let of_wpf = ElementNode {
            class_name: CELL_OF_WPF.into(),
            ..control("Control", (100, 40, 200, 60))
        };
        assert_eq!(
            field(Some(&words)).cursor_in(&of_wpf, None),
            Some(Cursor::OnCell)
        );
        let slider = control("Slider", (100, 40, 200, 60));
        assert_eq!(field(Some(&slider)).cursor_in(&table, None), None);
    }
}
