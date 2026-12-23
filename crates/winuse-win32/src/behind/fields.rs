//! Text for fields that are windows of their own: those of Windows, and what was made from one.
//!
//! They get what a person gives them: first the cursor, so that the program hears that the last
//! field was left and this one was entered, and then one character after the other, so that it
//! can refuse some and fill in others.

use super::*;
use crate::window_text::text_of_control;

/// What kind of field a window of its own is, for typing into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// It takes text and can be told where the cursor goes.
    Text,
    Password,
    /// Anything else. It may take text or not.
    Other,
}

pub fn field_kind(hwnd: isize) -> FieldKind {
    let class = class_of(hwnd).to_ascii_lowercase();
    let is_edit = class == "edit" || class.contains(".edit.") || class.starts_with("tedit");
    if is_edit && style_of(hwnd) & ES_PASSWORD as u32 != 0 {
        return FieldKind::Password;
    }
    if is_edit || class.contains("richedit") || class == "scintilla" {
        FieldKind::Text
    } else {
        FieldKind::Other
    }
}

/// The field to type into in a control that is made of several windows: a combo box, a number
/// with two arrows. The control itself when it is a field, and `None` when it has none or more
/// than one.
pub fn field_in(control: isize) -> Option<isize> {
    let is_field = |hwnd: &isize| field_kind(*hwnd) != FieldKind::Other;
    if is_field(&control) {
        return Some(control);
    }
    /// A combo box can be in another one.
    const DEEPEST: usize = 3;
    let mut level: Vec<isize> = vec![control];
    for _ in 0..DEEPEST {
        level = level.into_iter().flat_map(children_of).collect();
        let mut fields = level.iter().copied().filter(is_field);
        match (fields.next(), fields.next()) {
            (None, _) => {}
            (one, None) => return one,
            _ => return None,
        }
    }
    None
}

/// What is being written in a cell of a table. A small field lies over the cell while the cursor is
/// in it, and until that is left, the cell itself says what was in it before.
pub fn text_over(cell: &ElementNode) -> Option<String> {
    const LONGEST: usize = 1_000;
    let field = child_at(cell.hwnd, cell.rect.center());
    let is_cell = cell.native_hwnd == 0 && field != cell.hwnd;
    let place = place_of(field);
    let lies_over = place.intersection(cell.rect) == Some(place);
    (is_cell && lies_over && field_kind(field) == FieldKind::Text)
        .then(|| text_of_control(field, LONGEST))
        .flatten()
}

/// Whether a field has been opened for the cell at a point: it lies there, or inside of the cell.
/// The one that had the cursor before can be anywhere else in the window.
pub fn is_opened_at(field: isize, point: (i32, i32), cell: Option<Rect>) -> bool {
    let place = place_of(field);
    let lies_in = |cell: Rect| place.intersection(cell) == Some(place);
    place.contains(point.0, point.1) || cell.is_some_and(lies_in)
}

/// Which part of the text in a field is replaced by what is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Into {
    /// Nothing: the text goes behind what is there.
    TheEnd,
    /// All of it.
    Everything,
    /// What is selected, or nothing: the text goes to where the cursor is.
    TheCursor,
}

/// Type into a field that is a window of its own and takes the text ([`ensure_takes`]). `at` is a
/// point of it that can be clicked. For [`Into::TheCursor`] the click says where the text goes.
pub fn type_into(
    runtime: &RuntimeState,
    field: isize,
    at: Option<(i32, i32)>,
    text: &str,
    into: Into,
    press_enter: bool,
) -> WinUseResult<()> {
    /// Longer texts are put in as a whole, as in front.
    const LONG: usize = 500;
    let text = text.replace("\r\n", "\n");
    match (into, at) {
        (Into::TheCursor, Some(at)) => {
            post_click(runtime, field, at, 1)?;
            wait_until_read(field);
        }
        (_, Some(at)) => enter_field(runtime, field, at)?,
        (_, None) => {}
    }
    if into != Into::TheCursor {
        place_cursor(field, into);
    }
    let enter = ["enter".to_string()];
    if text.is_empty() && into == Into::Everything {
        if !is_empty(field) {
            post_keys(runtime, field, &["delete".to_string()], 1)?;
        }
    } else if has_lines(field) && (text.contains('\n') || text.chars().count() > LONG) {
        put_text_in(runtime, field, &text)?;
    } else {
        for (n, line) in text.split('\n').enumerate() {
            // In a field of one line it is the key, which is what a person would press there.
            if n > 0 {
                post_keys(runtime, field, &enter, 1)?;
                wait_until_read(field);
            }
            if !post_characters(runtime, field, line)? {
                return Err(WinUseError::Internal(
                    "the program does not take messages; nothing was typed".into(),
                ));
            }
        }
    }
    if press_enter {
        post_keys(runtime, field, &enter, 1)?;
    }
    Ok(())
}

/// How long a program may be busy with something else.
const ANSWERS_WITHIN: Duration = Duration::from_secs(2);

/// Refuse what a person could not type there. A message gets it in all the same, and the program
/// would take it for its own.
pub fn ensure_takes(field: isize, text: &str) -> WinUseResult<()> {
    let refused = |why: &str| {
        Err(WinUseError::NotSupported(format!(
            "{why} Nothing was typed."
        )))
    };
    if !is_window_answering(field, ANSWERS_WITHIN) {
        return Err(WinUseError::Timeout(
            "The program does not answer, so nothing was typed. Wait a moment and try again."
                .into(),
        ));
    }
    let digits_only = style_of(field) & ES_NUMBER as u32 != 0;
    if !is_enabled(field) {
        refused("This field is disabled.")
    } else if is_read_only(field) {
        refused("This field is read-only.")
    } else if digits_only
        && !text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '\r' | '\n'))
    {
        refused("This field takes only digits.")
    } else {
        Ok(())
    }
}

/// Whether a window takes input, and so does everything that it is in.
fn is_enabled(hwnd: isize) -> bool {
    let mut at = window(hwnd);
    // SAFETY: plain calls; a window that is gone has no parent.
    unsafe {
        while IsWindowEnabled(at).as_bool() {
            match GetAncestor(at, GA_PARENT) {
                parent if parent.is_invalid() => return true,
                parent => at = parent,
            }
        }
    }
    false
}

fn is_read_only(field: isize) -> bool {
    const EM_GETOPTIONS: u32 = 0x044E;
    const SCI_GETREADONLY: u32 = 2140;
    let class = class_of(field).to_ascii_lowercase();
    let is = |answer: Option<usize>, bit: u32| answer.is_some_and(|it| it as u32 & bit != 0);
    if class == "scintilla" {
        return is(ask(field, SCI_GETREADONLY, 0, 0), 1);
    }
    style_of(field) & ES_READONLY as u32 != 0
        || class.contains("richedit") && is(ask(field, EM_GETOPTIONS, 0, 0), ES_READONLY as u32)
}

/// Whether there is nothing in a field. The key that takes out what is selected can mean a whole
/// row of a table then.
pub fn is_empty(field: isize) -> bool {
    text_of_control(field, 1).is_some_and(|text| text.is_empty())
}

/// Whether a field has room for more than one line.
pub fn has_lines(field: isize) -> bool {
    style_of(field) & ES_MULTILINE as u32 != 0 || class_of(field).eq_ignore_ascii_case("scintilla")
}

/// Wait until a field has the cursor. False when it does not get it in time.
pub fn wait_for_cursor(field: isize, within: Duration) -> bool {
    let since = Instant::now();
    loop {
        if about_the_thread_of(field).is_some_and(|it| it.hwndFocus == window(field)) {
            return true;
        }
        if since.elapsed() >= within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Give a field the cursor with a click, unless it has it.
fn enter_field(runtime: &RuntimeState, field: isize, at: (i32, i32)) -> WinUseResult<()> {
    if wait_for_cursor(field, Duration::ZERO) || !post_click(runtime, field, at, 1)? {
        return Ok(());
    }
    wait_for_cursor(field, Duration::from_millis(300));
    // The button of the mouse still has to go up.
    wait_until_read(field);
    Ok(())
}

/// Put the cursor of a field where the text is to go.
pub fn place_cursor(hwnd: isize, into: Into) {
    const EM_SETSEL: u32 = 0x00B1;
    /// The same for the editor in Notepad++ and many others.
    const SCI_SETSEL: u32 = 2160;
    const SCI_GETLENGTH: u32 = 2006;
    let scintilla = class_of(hwnd).eq_ignore_ascii_case("scintilla");
    let (select, length) = if scintilla {
        (SCI_SETSEL, SCI_GETLENGTH)
    } else {
        (EM_SETSEL, WM_GETTEXTLENGTH)
    };
    let end = ask(hwnd, length, 0, 0).unwrap_or(0);
    let shown = text_of_control(hwnd, 64).unwrap_or_default();
    let from = match into {
        Into::TheEnd if !is_empty_mask(&shown) => end,
        _ => 0,
    };
    ask(hwnd, select, from, end as isize);
}

/// Whether a field shows only the places that are to be filled in: "(___) ___-____". Behind them
/// it takes nothing.
fn is_empty_mask(text: &str) -> bool {
    text.contains('_') && !text.chars().any(char::is_alphanumeric)
}

/// Put a text into a field as a whole. The program can undo it in one step.
pub fn put_text_in(runtime: &RuntimeState, field: isize, text: &str) -> WinUseResult<()> {
    const EM_REPLACESEL: u32 = 0x00C2;
    const CAN_BE_UNDONE: usize = 1;
    /// Some programs search or calculate with every change.
    const TAKES_IT_WITHIN: Duration = Duration::from_secs(5);
    runtime.ensure_may_go_on()?;
    if class_of(field).eq_ignore_ascii_case("scintilla") {
        return match post_characters(runtime, field, text)? {
            true => Ok(()),
            false => Err(stopped_taking_text(0)),
        };
    }
    let text: Vec<u16> = text
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let text = text.as_ptr() as isize;
    match ask_within(TAKES_IT_WITHIN, field, EM_REPLACESEL, CAN_BE_UNDONE, text) {
        Some(_) => Ok(()),
        None => Err(WinUseError::Timeout(
            "The text was sent, but the program is still busy with it. Look at the field before you type it again."
                .into(),
        )),
    }
}

/// Move a slider of Windows to a position, and tell its program as the slider itself does. False
/// when the window is none, or does not go there.
pub fn move_slider(runtime: &RuntimeState, slider: isize, to: i32) -> WinUseResult<bool> {
    const TBM_GETPOS: u32 = 0x0400;
    const TBM_SETPOS: u32 = 0x0405;
    const TBS_VERT: u32 = 2;
    const TB_THUMBPOSITION: usize = 4;
    const TB_ENDTRACK: usize = 8;
    let class = class_of(slider).to_ascii_lowercase();
    if !class.contains("msctls_trackbar32") || !is_enabled(slider) {
        return Ok(false);
    }
    runtime.ensure_may_go_on()?;
    // SAFETY: a plain call; a window that is gone has no parent.
    let parent = unsafe { GetAncestor(window(slider), GA_PARENT) }.0 as isize;
    let scrolled = match style_of(slider) & TBS_VERT {
        0 => WM_HSCROLL,
        _ => WM_VSCROLL,
    };
    ask(slider, TBM_SETPOS, 1, to as isize);
    let position = (to as u16 as usize) << 16;
    ask(parent, scrolled, TB_THUMBPOSITION | position, slider);
    ask(parent, scrolled, TB_ENDTRACK, slider);
    Ok(ask(slider, TBM_GETPOS, 0, 0) == Some(to as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_mask_is_filled_in_from_its_beginning() {
        assert!(is_empty_mask("(___) ___-____"));
        assert!(is_empty_mask("__/__/____"));
        for text in ["", "--", "(555) ___-____", "snake_case", "你_"] {
            assert!(!is_empty_mask(text), "{text}");
        }
    }
}
