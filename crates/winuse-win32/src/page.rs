//! What a page shows at a place, told by the page itself.
//!
//! A browser, and a program that is built on one, draws all its controls into one window. Where
//! one of them lies over another, an open list or a banner, only the page knows which one gets
//! the click. It can be asked no matter what lies over its window.
//!
//! Its first answer is a guess from the places of its controls. It looks for the real one only
//! after that, and the next question gets what it has found. One thing it never tells: that it
//! has found the text inside of an entry of a menu, a tab or a check box. The rim around that
//! text it does tell of.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{Interface, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, IDispatch, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::WindowsAndMessaging::OBJID_CLIENT;
use winuse_common::{ElementNode, Rect, WinUseError, WinUseResult};

use crate::behind::child_at;
use crate::dpi::{get_root_window_hwnd, read_window_class};
use crate::hidden::has_stopped_drawing;

/// How long a page needs to find out what is at a point.
pub(crate) const LOOKS_FOR: Duration = Duration::from_millis(12);
/// How long a page may take for all questions about one control.
const ANSWERS_WITHIN: Duration = Duration::from_millis(500);
/// Two places are the same when no edge is off by more.
const NEAR: i32 = 2;

/// Whether a window is one that a browser draws, or a program that is built on one. What is sent
/// there arrives like the input of a person, also when nobody can see the window.
pub fn is_page(hwnd: isize) -> bool {
    // SAFETY: a window that is gone has no class.
    let class = unsafe { read_window_class(HWND(hwnd as *mut std::ffi::c_void)) };
    class.starts_with("Chrome_WidgetWin_") || class == "Chrome_RenderWidgetHostHWND"
}

/// The window of the page at a point of window `surface`, when there is one.
pub fn page_at(surface: isize, point: (i32, i32)) -> Option<isize> {
    Some(child_at(surface, point)).filter(|&there| is_page(there))
}

/// What a page has where a control should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InPage {
    /// The control. A click at this point reaches it.
    There { at: (i32, i32), is_password: bool },
    /// Something else. It lies over the control, or the control is somewhere else now.
    SomethingElse,
    /// The page does not say.
    NotTold,
}

/// Find a place where a click reaches a control of the page in window `page`. The `places` are
/// tried one after the other.
pub fn find_in_page(page: isize, control: &ElementNode, places: Vec<(i32, i32)>) -> InPage {
    let keeps = keeps_its_text(control);
    let (name, rect) = (said(&control.name), control.rect);
    let found = ask(page, move |page| {
        Some(page.find(&name, rect, keeps, &places))
    });
    found.unwrap_or(InPage::NotTold)
}

/// Whether a page is silent about the text inside of a control, because the control says it all.
fn keeps_its_text(control: &ElementNode) -> bool {
    let offers = |pattern: &str| control.patterns.iter().any(|p| p == pattern);
    match control.control_type.as_str() {
        "MenuItem" | "TabItem" | "CheckBox" | "RadioButton" => true,
        // An option of a list, not a point in a text.
        "ListItem" => offers("Select") || offers("Invoke"),
        // A switch, not a button.
        "Button" => offers("Toggle"),
        _ => false,
    }
}

/// Where the text goes that is typed into a page now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cursor {
    /// Into the control that was clicked.
    InIt,
    /// Into another field. A click can open one.
    InAnother,
    InPassword,
    /// Into a field that nobody can change.
    InReadOnly,
    /// Into nothing. The page would take the letters for shortcuts.
    Nowhere,
}

/// After a click into a page: refuse to type when the text would go anywhere but into a field.
/// `meant` is the control that was clicked, with its name.
pub fn ensure_cursor_in_a_field(page: isize, meant: Option<(&str, Rect)>) -> WinUseResult<()> {
    /// So long what is told can be from before the click.
    const FROM_BEFORE: Duration = Duration::from_millis(120);
    const COMES_WITHIN: Duration = Duration::from_millis(400);
    let meant = meant.map(|(name, rect)| (said(name), rect));
    let clicked = Instant::now();
    loop {
        let meant = meant.clone();
        let cursor = ask(page, move |page| {
            let meant = meant.as_ref().map(|(name, rect)| (name.as_str(), *rect));
            let told = page.focus(meant.map(|(_, rect)| rect))?;
            Some(told.cursor(meant))
        });
        let waited = clicked.elapsed();
        let why = match cursor {
            None | Some(Cursor::InIt) => return Ok(()),
            Some(Cursor::InAnother) if waited >= FROM_BEFORE => return Ok(()),
            Some(Cursor::InPassword) if waited >= FROM_BEFORE => {
                return Err(WinUseError::PolicyDenied(
                    "The cursor is in a password field; nothing was typed. Let the person fill it in (request_human)."
                        .into(),
                ));
            }
            Some(Cursor::InReadOnly) => "This field is read-only, so nothing was typed.",
            _ => "The click did not put the cursor into a field, so nothing was typed. The control may be disabled, or not take text.",
        };
        // A page that is not drawn does not tell what has changed.
        if waited >= COMES_WITHIN {
            return match has_stopped_drawing(get_root_window_hwnd(page)) {
                true => Ok(()),
                false => Err(WinUseError::NotSupported(why.into())),
            };
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Ask a page something. A program that hangs keeps the thread that has asked it.
fn ask<T: Send + 'static>(
    page: isize,
    question: impl FnOnce(&Page) -> Option<T> + Send + 'static,
) -> Option<T> {
    let (tell, told) = mpsc::channel();
    let asks = std::thread::Builder::new().name("deskuse-page".into());
    asks.spawn(move || {
        let answer = with_com(|| question(&Page::of(page)?));
        let _ = tell.send(answer);
    })
    .ok()?;
    told.recv_timeout(ANSWERS_WITHIN).ok()?
}

fn with_com<T>(ask: impl FnOnce() -> Option<T>) -> Option<T> {
    // SAFETY: initialized for this thread, and given up on it when nothing uses it any more.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let answer = ask();
        CoUninitialize();
        answer
    }
}

/// A name for comparing: how it is written does not matter.
fn said(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

fn is_same_place(a: Rect, b: Rect) -> bool {
    let off = [
        a.left - b.left,
        a.top - b.top,
        a.right - b.right,
        a.bottom - b.bottom,
    ];
    off.iter().all(|off| off.abs() <= NEAR)
}

/// Places right inside of the edges of a control, where no text is.
fn rim(control: Rect) -> [(i32, i32); 4] {
    let (x, y) = control.center();
    [
        (control.right - 3, y),
        (control.left + 2, y),
        (x, control.top + 2),
        (x, control.bottom - 3),
    ]
}

/// What a page has told of a point: the innermost thing there, and what that is a part of.
#[derive(Debug, PartialEq)]
struct Told {
    /// From the inside to the outside.
    around: Vec<Rect>,
    name: String,
    kind: Kind,
    is_password: bool,
    is_read_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The page as a whole, or its window.
    Page,
    /// Something with other things in it. An editor of a page can be one, too.
    Group,
    /// Something to write into.
    Field,
    Other,
}

impl Told {
    /// Whether it is the control that is meant, or a part of it. A label stands for what it
    /// describes.
    fn is(&self, name: &str, control: Rect) -> bool {
        let at = self.around.iter().any(|&at| is_same_place(at, control));
        let is_label = !matches!(self.kind, Kind::Page | Kind::Group)
            && !name.is_empty()
            && !self.name.is_empty()
            && (self.name.contains(name) || name.contains(&self.name));
        // A date does not tell of its parts, for example of the button that opens the calendar.
        let has_it = self.kind != Kind::Page
            && self.around.first().is_some_and(|field| {
                field.intersection(control) == Some(control)
                    && field.height() <= 2 * control.height()
            });
        at || is_label || has_it
    }

    fn cursor(&self, meant: Option<(&str, Rect)>) -> Cursor {
        let is_it = meant.is_some_and(|(name, rect)| self.is(name, rect));
        let takes_text = match self.kind {
            // Some editors are a page of their own.
            Kind::Page => !self.is_read_only,
            Kind::Group | Kind::Field => true,
            Kind::Other => false,
        };
        match (takes_text, is_it) {
            (false, _) => Cursor::Nowhere,
            _ if self.is_password => Cursor::InPassword,
            _ if self.is_read_only => Cursor::InReadOnly,
            (true, true) => Cursor::InIt,
            (true, false) => Cursor::InAnother,
        }
    }

    fn there(&self, at: (i32, i32)) -> InPage {
        InPage::There {
            at,
            is_password: self.is_password,
        }
    }
}

struct Page(IAccessible);

impl Page {
    fn of(hwnd: isize) -> Option<Self> {
        let mut page: Option<IAccessible> = None;
        // SAFETY: fills in the pointer with an object of this interface.
        unsafe {
            AccessibleObjectFromWindow(
                HWND(hwnd as *mut std::ffi::c_void),
                OBJID_CLIENT.0 as u32,
                &IAccessible::IID,
                std::ptr::from_mut(&mut page).cast(),
            )
            .ok()?;
        }
        page.map(Self)
    }

    fn find(&self, name: &str, control: Rect, keeps: bool, places: &[(i32, i32)]) -> InPage {
        let mut not_told = None;
        for &place in places {
            let guess = self.at(place);
            let there = self.look(place, control);
            if let Some(told) = there.as_ref().filter(|told| told.is(name, control)) {
                return told.there(place);
            }
            let may_be = keeps || there.is_none();
            if may_be && guess.and_then(|guess| tell(guess, Some(control))) == there {
                not_told.get_or_insert(place);
            }
        }
        let Some(place) = not_told else {
            return InPage::SomethingElse;
        };
        // It has found nothing else there, or something that it does not tell of. When that is
        // the text of the control, the rim is told to be the control.
        for rim in rim(control) {
            self.at(rim);
            let told = self.look(rim, control);
            if let Some(told) = told.filter(|told| told.is(name, control)) {
                return told.there(place);
            }
        }
        InPage::NotTold
    }

    /// The control that has the cursor. `meant` is where it should be.
    fn focus(&self, meant: Option<Rect>) -> Option<Told> {
        // SAFETY: a call to a program that may be gone, which is an error.
        tell(self.innermost(|it| unsafe { it.accFocus() })?, meant)
    }

    /// It answers with what is in it, and that with what is in that.
    fn innermost(
        &self,
        question: impl Fn(&IAccessible) -> windows::core::Result<VARIANT>,
    ) -> Option<IAccessible> {
        const DEEPEST: usize = 6;
        let mut at = self.0.clone();
        for _ in 0..DEEPEST {
            let Some(inside) = object_in(&question(&at).ok()?) else {
                break;
            };
            at = inside;
        }
        Some(at)
    }

    /// What the page has found at a point where it was asked a moment ago.
    fn look(&self, at: (i32, i32), control: Rect) -> Option<Told> {
        std::thread::sleep(LOOKS_FOR);
        tell(self.at(at)?, Some(control))
    }

    /// The answer of the page about a point. The first one is a guess.
    fn at(&self, (x, y): (i32, i32)) -> Option<IAccessible> {
        // SAFETY: a call to a program that may be gone, which is an error.
        self.innermost(|it| unsafe { it.accHitTest(x, y) })
    }
}

/// What there is to know about a control of a page, and about what it is a part of. A page needs
/// a while to tell where a whole section is, so nothing further out is asked than has to be to
/// know whether it is `control`.
fn tell(it: IAccessible, control: Option<Rect>) -> Option<Told> {
    /// More things around a control than its own parts and those that hold it.
    const AROUND: usize = 10;
    const READ_ONLY: i32 = 0x40;
    const PROTECTED: i32 = 0x2000_0000;
    let state = state_of(&it);
    let mut told = Told {
        around: Vec::new(),
        name: name_of(&it),
        kind: kind_of(&it),
        is_password: state & PROTECTED != 0,
        is_read_only: state & READ_ONLY != 0,
    };
    let mut next = Some(it);
    while let Some(it) = next.filter(|_| told.around.len() < AROUND) {
        let place = place_of(&it)?;
        told.around.push(place);
        if control.is_none_or(|control| ends_at(place, control)) {
            break;
        }
        // SAFETY: a call to a program that may be gone, which is an error.
        next = unsafe { it.accParent() }.and_then(|it| it.cast()).ok();
    }
    Some(told)
}

/// Whether nothing around something at this place can be a control: it is the control, or much
/// larger already.
fn ends_at(place: Rect, control: Rect) -> bool {
    const MUCH: i64 = 4;
    let holds_it = place.intersection(control) == Some(control);
    is_same_place(place, control) || (holds_it && place.area() > MUCH * control.area())
}

/// The object in an answer. A number stands for the one that was asked.
fn object_in(answer: &VARIANT) -> Option<IAccessible> {
    const VT_DISPATCH: u16 = 9;
    // SAFETY: the field that is read is the one that the type of the answer names. The answer
    // keeps the object until it is dropped, and the clone has a share of its own.
    unsafe {
        let answer = &answer.as_raw().Anonymous.Anonymous;
        if answer.vt != VT_DISPATCH {
            return None;
        }
        let object = answer.Anonymous.pdispVal;
        IDispatch::from_raw_borrowed(&object)?.cast().ok()
    }
}

/// The object itself, and none of its children.
fn itself() -> VARIANT {
    VARIANT::from(0i32)
}

fn place_of(it: &IAccessible) -> Option<Rect> {
    let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
    // SAFETY: fills in the four numbers.
    unsafe { it.accLocation(&mut x, &mut y, &mut width, &mut height, &itself()) }.ok()?;
    Some(Rect::new(x, y, x + width, y + height))
}

fn name_of(it: &IAccessible) -> String {
    // SAFETY: a plain question.
    let name = unsafe { it.get_accName(&itself()) };
    said(&name.unwrap_or_default().to_string())
}

fn kind_of(it: &IAccessible) -> Kind {
    // SAFETY: a plain question.
    let role = unsafe { it.get_accRole(&itself()) };
    let role = role.ok().and_then(|role| i32::try_from(&role).ok());
    match role {
        // window, client area, document
        None | Some(9 | 10 | 15) => Kind::Page,
        // pane, grouping
        Some(16 | 20) => Kind::Group,
        // text, combo box, drop-down list (a date), spin box
        Some(42 | 46 | 47 | 52) => Kind::Field,
        Some(_) => Kind::Other,
    }
}

fn state_of(it: &IAccessible) -> i32 {
    // SAFETY: a plain question.
    let state = unsafe { it.get_accState(&itself()) };
    let state = state.ok().and_then(|state| i32::try_from(&state).ok());
    state.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(name: &str, kind: Kind, around: &[Rect]) -> Told {
        Told {
            around: around.to_vec(),
            name: name.into(),
            kind,
            is_password: false,
            is_read_only: false,
        }
    }

    #[test]
    fn a_part_of_the_control_is_the_control() {
        let (text, entry) = (Rect::new(20, 12, 60, 28), Rect::new(10, 10, 110, 30));
        let list = Rect::new(8, 8, 112, 90);
        assert!(told("chile", Kind::Other, &[text, entry, list]).is("chile", entry));
        // A page rounds differently from time to time.
        let rounded = Rect::new(11, 10, 109, 31);
        assert!(told("", Kind::Page, &[rounded]).is("", entry));
        assert!(!told("", Kind::Page, &[list]).is("", entry));
        // A date does not tell of the button in it. A banner that lies over it is larger.
        let button = Rect::new(80, 12, 98, 28);
        assert!(told("birthday", Kind::Group, &[entry, list]).is("show calendar", button));
        assert!(!told("cookies", Kind::Group, &[list]).is("show calendar", button));
    }

    #[test]
    fn a_label_stands_for_its_box() {
        let (label, square) = (Rect::new(40, 10, 160, 26), Rect::new(20, 12, 32, 24));
        let is = |name, kind, at, wanted| told(name, kind, &[at]).is(wanted, label);
        assert!(is(
            "send newsletter",
            Kind::Other,
            square,
            "send newsletter"
        ));
        assert!(is("phone *", Kind::Field, square, "phone"));
        // The whole page has a name, too.
        let page = Rect::new(0, 0, 800, 600);
        assert!(!is("phone book", Kind::Page, page, "phone"));
        assert!(!is("", Kind::Other, square, "phone"));
    }

    #[test]
    fn letters_go_into_a_field_or_nowhere() {
        let (field, page) = (Rect::new(10, 10, 110, 30), Rect::new(0, 0, 800, 600));
        let meant = Some(("company", field));
        let read_only = |told: Told| Told {
            is_read_only: true,
            ..told
        };
        let whole = || told("", Kind::Page, &[page]);
        assert_eq!(read_only(whole()).cursor(meant), Cursor::Nowhere);
        // An editor that is a page of its own.
        assert_eq!(whole().cursor(meant), Cursor::InAnother);
        let company = || told("company", Kind::Field, &[field, page]);
        assert_eq!(company().cursor(meant), Cursor::InIt);
        assert_eq!(read_only(company()).cursor(meant), Cursor::InReadOnly);
        let secret = Told {
            is_password: true,
            ..company()
        };
        assert_eq!(secret.cursor(meant), Cursor::InPassword);
        // A click on "Search" can open a field, or do something else.
        let other = Rect::new(300, 10, 400, 30);
        let opened = told("", Kind::Field, &[other, page]);
        assert_eq!(opened.cursor(meant), Cursor::InAnother);
        let button = told("search", Kind::Other, &[other, page]);
        assert_eq!(button.cursor(meant), Cursor::Nowhere);
        assert_eq!(button.cursor(None), Cursor::Nowhere);
    }

    #[test]
    fn nothing_is_asked_beyond_the_control() {
        let button = Rect::new(100, 100, 180, 124);
        let ends = |left, top, right, bottom| ends_at(Rect::new(left, top, right, bottom), button);
        assert!(ends(100, 101, 179, 124), "the button");
        assert!(!ends(120, 104, 160, 120), "its text");
        assert!(!ends(90, 96, 190, 130), "the cell of a table around it");
        assert!(ends(0, 90, 800, 130), "the row");
        assert!(!ends(0, 0, 90, 90), "something else");
    }

    #[test]
    fn the_rim_is_inside() {
        let control = Rect::new(100, 50, 180, 74);
        assert!(rim(control).iter().all(|&(x, y)| control.contains(x, y)));
        assert_eq!(said("  Save \n AS "), "save as");
    }
}
