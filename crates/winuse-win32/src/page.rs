//! What a window shows at a place, and where its cursor is, told by the window itself.
//!
//! A browser, and a program that is built on one, draws all its controls into one window, and so
//! does Qt. Where one of them lies over another, an open list or a banner, only the program knows
//! which one gets the click. It can be asked no matter what lies over its window.
//!
//! The first answer of a page is a guess from the places of its controls. It looks for the real
//! one only after that, and the next question gets what it has found. One thing it never tells:
//! that it has found the text inside of an entry of a menu, a tab or a check box. The rim around
//! that text it does tell of.
//!
//! Qt answers at once, but names the first of several controls that lie at a place, and not the
//! one on top. So its controls are gone through from the top.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::core::{Interface, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, IDispatch, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    AccessibleChildren, AccessibleObjectFromWindow, IAccessible,
};
use windows::Win32::UI::WindowsAndMessaging::OBJID_CLIENT;
use winuse_common::{ElementNode, Rect, WinUseError, WinUseResult};

use crate::behind::{child_at, children_of, is_held_by_a_dialog, is_qt};
use crate::dpi::{get_root_window_hwnd, get_window_info, read_window_class};
use crate::hidden::has_stopped_drawing;
use crate::uia::uncover::{put_back, uncover, Way};
use crate::uia::{entries_around, uia_is_written_in, ControlAt};

/// How long a page may need to find out what is at a point. Mostly it is one picture, and on a PC
/// that is busy with something else it was never more than this.
const FINDS_OUT_WITHIN: Duration = Duration::from_millis(40);
/// Between two questions about it.
const BETWEEN_QUESTIONS: Duration = Duration::from_millis(5);
/// How long the entries that may lie over a control are waited for. In a page with ten thousand
/// things it takes longer to find them.
const ENTRIES_WITHIN: Duration = Duration::from_millis(120);
/// After this time no other place of a control is tried.
const TRIES_FOR: Duration = Duration::from_millis(400);
/// How long a window may take for all questions about one control.
const ANSWERS_WITHIN: Duration = Duration::from_secs(1);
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

/// Where a window of a browser, or of a program that is built on one, shows its page.
pub fn place_of_page(hwnd: isize) -> Option<Rect> {
    // Each tab has a window of its own, and only that of the open one can be seen.
    let inside = children_of(hwnd).filter_map(get_window_info);
    let pages = inside.filter(|child| child.is_visible && is_page(child.hwnd));
    pages.map(|page| page.rect).max_by_key(Rect::area)
}

/// What a page, or a window of Qt, has where a control should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InPage {
    /// The control. A click at this point reaches it, and nothing else that is in it.
    There { at: (i32, i32), is_password: bool },
    /// Something else. It lies over the control, or the control is somewhere else now.
    SomethingElse,
    /// The window does not say.
    NotTold,
    /// It does not answer.
    NoAnswer,
}

/// Find a place where a click reaches a control of the page, or of the window of Qt, `page`. The
/// `places` are tried one after the other, and then the rim of the control.
pub fn find_in_page(page: isize, control: &ElementNode, places: Vec<(i32, i32)>) -> InPage {
    let meant = Meant::of(control);
    let found = ask(page, move |page| {
        let mut entries = None;
        Some(page.find(&meant, &places, &mut entries))
    });
    found.map_or(InPage::NoAnswer, |found| found.unwrap_or(InPage::NotTold))
}

/// Which of these places on a control get a click that is not for it.
pub(crate) fn places_under_something(
    page: isize,
    control: &ElementNode,
    places: Vec<(i32, i32)>,
) -> Vec<(i32, i32)> {
    let meant = Meant::of(control);
    let within = ANSWERS_WITHIN * (1 + places.len() as u32);
    let found = ask_for(page, within, move |page| {
        let mut entries = None;
        let mut covered = places;
        covered.retain(|&place| match page.find(&meant, &[place], &mut entries) {
            // The rim of the control is tried as well.
            InPage::There { at, .. } => at != place,
            InPage::SomethingElse => true,
            InPage::NotTold | InPage::NoAnswer => false,
        });
        // The click that comes next can open a calendar, and a question about all of the page that
        // is not answered by then goes round in circles for many seconds, see `circle`.
        if let Some(Entries::AskedFor(entries)) = entries {
            let _ = entries.recv_timeout(ANSWERS_WITHIN / 2);
        }
        Some(covered)
    });
    found.flatten().unwrap_or_default()
}

/// The same, but a control that nothing can hit where it is gets scrolled to where it can be hit:
/// one that is cut off by its list, or that lies under a header or a banner of the page. Returns
/// the control as it is then. `places` tells where to try one.
pub fn find_or_uncover(
    page: isize,
    control: &ElementNode,
    places: impl Fn(&ElementNode) -> Vec<(i32, i32)>,
) -> (InPage, ElementNode) {
    let found = find_in_page(page, control, places(control));
    let mut control = control.clone();
    if found != InPage::SomethingElse {
        return (found, control);
    }
    let mut tried = Vec::new();
    while let Some((way, rect)) = uncover(ControlAt::behind(&control), tried.clone()) {
        let moved = ElementNode {
            rect,
            ..control.clone()
        };
        let found = find_in_page(page, &moved, places(&moved));
        tracing::debug!("{way:?} has moved it to {rect:?}, and there is {found:?}");
        if found != InPage::SomethingElse {
            return (found, moved);
        }
        match way {
            // There all of it is shown, which is no harm when it cannot be used.
            Way::IntoView => control = moved,
            // A dialog covers all of the page. That stays as the person has left it.
            Way::UpOrDown | Way::Sideways => put_back(ControlAt::behind(&moved), control.rect),
        }
        tried.push(way);
    }
    (found, control)
}

/// What a page has answered at first about a point, before anybody needed to know it.
struct AskedEarly {
    page: isize,
    point: (i32, i32),
    at: Instant,
    guess: Option<Glimpse>,
    entries: Entries,
}

/// The entries that share a place with a control.
enum Entries {
    /// They come as soon as UI Automation has told them.
    AskedFor(mpsc::Receiver<Vec<Rect>>),
    Known(Vec<Rect>),
}

impl Entries {
    /// None when they do not come `within` this time.
    fn wait(&mut self, within: Duration) -> &[Rect] {
        if let Self::AskedFor(coming) = self {
            match coming.recv_timeout(within) {
                Err(mpsc::RecvTimeoutError::Timeout) => return &[],
                told => *self = Self::Known(told.unwrap_or_default()),
            }
        }
        match self {
            Self::Known(entries) => entries,
            Self::AskedFor(_) => &[],
        }
    }
}

static ASKED_EARLY: Mutex<Option<AskedEarly>> = Mutex::new(None);

/// Let a page begin to find out whether a control is at a point. [`find_in_page`] waits the
/// shorter for it then.
pub fn ask_early(page: isize, control: &ElementNode, point: (i32, i32)) {
    let control = control.rect;
    let asks = std::thread::Builder::new().name("deskuse-page".into());
    let asks = asks.spawn(move || {
        with_com(|| {
            let page_there = Page::of(page).filter(|page| page.guesses)?;
            let at = Instant::now();
            let guess = page_there.glimpse(point);
            let entries = entries_around(get_root_window_hwnd(page), control);
            let entries = Entries::AskedFor(entries);
            *ASKED_EARLY.lock() = Some(AskedEarly {
                page,
                point,
                at,
                guess,
                entries,
            });
            Some(())
        })
    });
    // Without a thread it is asked when it is needed.
    drop(asks);
}

/// Ask a page about a point until what it says is no guess any more. Another answer than the first
/// one is the real one. When it stays the same, that is certain only after some time. `asked` is
/// when the first question was. True when the answer has changed.
pub(crate) fn has_found_out<T>(
    asked: Instant,
    first: &T,
    ask_again: impl Fn() -> T,
    is_same: impl Fn(&T, &T) -> bool,
) -> bool {
    loop {
        let is_over = asked.elapsed() >= FINDS_OUT_WITHIN;
        if !is_same(first, &ask_again()) {
            return true;
        }
        if is_over {
            return false;
        }
        std::thread::sleep(BETWEEN_QUESTIONS);
    }
}

/// The control that a call means.
#[derive(Debug, Clone)]
struct Meant {
    name: String,
    at: Rect,
    /// A page is silent about the text inside of it, because the control says it all.
    keeps_its_text: bool,
    /// It does something when it is clicked. A plain entry of a list does not: what is in it does.
    acts: bool,
    /// What is inside belongs to it: the field of a number, the arrow of a list.
    is_whole: bool,
    /// It can be a part of a field for a date.
    may_be_part: bool,
    is_link: bool,
    /// What a page calls such a control. `None` for one that it can call in more than one way.
    kind: Option<Kind>,
    /// It is one of several that look the same and lie side by side.
    is_one_of_many: bool,
}

impl Meant {
    fn of(control: &ElementNode) -> Self {
        let offers = |pattern: &str| control.patterns.iter().any(|p| p == pattern);
        let kind = control.control_type.as_str();
        // An option of a list, and not a point in a text.
        let is_choice = offers("Select") || offers("Invoke");
        Self {
            name: said(&control.name),
            at: control.rect,
            keeps_its_text: match kind {
                "MenuItem" | "TabItem" | "CheckBox" | "RadioButton" => true,
                "ListItem" => is_choice,
                // A switch, and not a button.
                "Button" => offers("Toggle"),
                _ => false,
            },
            acts: is_choice || !matches!(kind, "ListItem" | "DataItem" | "Text"),
            is_whole: matches!(
                kind,
                "Edit" | "Document" | "ComboBox" | "Spinner" | "Slider" | "DatePicker"
            ),
            may_be_part: matches!(kind, "Button" | "Spinner"),
            is_link: kind == "Link",
            kind: match kind {
                "ListItem" | "TreeItem" => Some(Kind::Entry),
                "MenuItem" | "TabItem" | "Button" | "CheckBox" | "RadioButton" => Some(Kind::Acts),
                "Link" => Some(Kind::Link),
                "ComboBox" => Some(Kind::Choice),
                "Edit" => Some(Kind::Field),
                _ => None,
            },
            is_one_of_many: matches!(kind, "ListItem" | "TreeItem" | "MenuItem" | "TabItem"),
        }
    }

    /// Whether something that lies where the control should be is another one: the entry of an open
    /// list that covers a field of the same size, or the next entry of a menu that has moved.
    fn is_not(&self, part: &Part) -> bool {
        // What is secret in a name is not in the one that was given to the caller.
        let is_told = !self.name.is_empty() && !self.name.contains("[redacted:");
        let takes_a_value = |kind| matches!(kind, Kind::Field | Kind::Date | Kind::Choice);
        let is_of_another_kind = self.kind.is_some_and(|kind| {
            kind != part.kind && !(takes_a_value(kind) && takes_a_value(part.kind))
        });
        is_told
            && part.acts()
            && !part.name.is_empty()
            && part.name != self.name
            && (is_of_another_kind || self.is_one_of_many)
    }
}

/// Where the cursor of a window was at some time.
#[derive(Debug, Clone, Default)]
pub struct CursorWas(Option<Told>);

/// Where the cursor of a page, or of a window of Qt, is now.
pub fn cursor_of(window: isize) -> CursorWas {
    CursorWas(ask(window, |page| page.focus(None)).flatten())
}

/// Where the thing in a page is that has the cursor. `None` when only the page as a whole has it.
pub(crate) fn place_of_the_cursor(page: isize) -> Option<Rect> {
    let told = cursor_of(page).0?;
    let part = told.around.first()?;
    (part.kind != Kind::Page).then_some(part.at)
}

/// What has the cursor in a page, when that can be a field for a date or a time.
pub(crate) fn date_with_the_cursor(page: isize) -> Option<ElementNode> {
    let told = cursor_of(page).0?;
    let part = told.around.first()?;
    let kind = match part.kind {
        Kind::Date => "Edit",
        Kind::Field if told.is_number => "Spinner",
        // One for a time, or something else with controls in it.
        Kind::Group => "Control",
        _ => return None,
    };
    Some(ElementNode {
        control_type: kind.into(),
        rect: part.at,
        hwnd: page,
        ..ElementNode::default()
    })
}

/// A click into a page or a window of Qt, for finding out where it has put the cursor.
#[derive(Debug, Clone)]
pub struct Clicked<'a> {
    pub at: (i32, i32),
    /// The control there, when one is known.
    pub control: Option<&'a ElementNode>,
    /// Where the cursor was before the click.
    pub before: CursorWas,
}

/// Where the cursor of a window is, as far as it matters for a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cursor {
    /// In the field that was clicked.
    InIt,
    /// In another field, which the click has opened, or passed the cursor on to.
    InAnother,
    /// On a cell of a table. It has to be opened first, or a key means something for the table.
    OnCell,
    InPassword,
    /// In a field that nobody can change.
    InReadOnly,
    /// In nothing that takes letters. The program would take them for shortcuts.
    Nowhere,
}

/// Refuse to type when the text would go anywhere but into the field that was clicked, or into one
/// that the click has led to. `open_cell` is called when a cell of a table was clicked. Without a
/// click the text goes to where the cursor is.
///
/// True when it is a cell that was opened now: all of its text is selected.
pub fn ensure_cursor_in_a_field(
    window: isize,
    clicked: Option<&Clicked<'_>>,
    open_cell: impl Fn() -> WinUseResult<()>,
) -> WinUseResult<bool> {
    /// So long what is told can be from before the click.
    const FROM_BEFORE: Duration = Duration::from_millis(120);
    const COMES_WITHIN: Duration = Duration::from_millis(400);
    let refused = |why: &str| Err(WinUseError::NotSupported(why.into()));
    let aim = clicked.map(Aim::of);
    let meant_at = clicked.and_then(|it| it.control).map(|el| el.rect);
    let into_field = aim.as_ref().is_some_and(|aim| aim.is_field);
    let (mut since, mut has_opened) = (Instant::now(), false);
    loop {
        let told = ask(window, move |page| page.focus(meant_at)).flatten();
        let cursor = told.as_ref().map(|told| {
            let takes_text = || takes_text(window, told, aim.as_ref());
            told.cursor(aim.as_ref(), takes_text)
        });
        let waited = since.elapsed();
        match cursor {
            Some(Cursor::InIt) => return Ok(has_opened),
            Some(Cursor::InAnother) if waited >= FROM_BEFORE => return Ok(has_opened),
            Some(Cursor::InPassword) if waited >= FROM_BEFORE => {
                return Err(WinUseError::PolicyDenied(
                    "The cursor is in a password field; nothing was typed. Let the person fill it in (request_human)."
                        .into(),
                ));
            }
            Some(Cursor::OnCell) if !has_opened && waited >= FROM_BEFORE / 4 => {
                open_cell()?;
                (since, has_opened) = (Instant::now(), true);
            }
            _ if waited < COMES_WITHIN => {}
            _ if is_held_by_a_dialog(get_root_window_hwnd(window)) => {
                return refused(
                    "The click has opened a dialog, and nothing was typed. observe shows it.",
                );
            }
            // A page that is not drawn does not tell what has changed.
            _ if into_field && has_stopped_drawing(get_root_window_hwnd(window)) => {
                return Ok(false);
            }
            None => {
                return Err(WinUseError::Timeout(
                    "The program does not answer, so it is not known whether the cursor is in a field. Nothing was typed. Wait a moment and try again."
                        .into(),
                ));
            }
            Some(Cursor::InReadOnly) => {
                return refused("This field is read-only, so nothing was typed.");
            }
            _ if has_opened => {
                return refused("This cell does not open for text, so nothing was typed.");
            }
            _ if clicked.is_none() => {
                return refused(
                    "No field of this window has the cursor, so nothing was typed. Name the field with 'find' or 'element_id'.",
                );
            }
            _ => {
                return refused(
                    "The click did not put the cursor into a field, so nothing was typed. The control may be disabled, or not take text.",
                );
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Where a click should have put the cursor.
#[derive(Debug, Clone)]
struct Aim {
    at: (i32, i32),
    /// The control that is meant, with its name.
    control: Option<(String, Rect)>,
    before: Option<Told>,
    is_field: bool,
    is_cell: bool,
}

impl Aim {
    fn of(clicked: &Clicked<'_>) -> Self {
        let kind = clicked.control.map_or("", |el| el.control_type.as_str());
        Self {
            at: clicked.at,
            control: clicked.control.map(|el| (said(&el.name), el.rect)),
            before: clicked.before.0.clone(),
            is_field: matches!(kind, "Edit" | "Document" | "ComboBox" | "Spinner"),
            is_cell: matches!(kind, "DataItem" | "ListItem"),
        }
    }

    /// Whether what has the cursor now is what was clicked, or belongs to the label that was.
    fn is_met_by(&self, told: &Told) -> bool {
        let Some(first) = told.around.first() else {
            return false;
        };
        let is_there = first.at.contains(self.at.0, self.at.1);
        is_there
            || self.control.as_ref().is_some_and(|(name, at)| {
                let mut around = told.around.iter();
                around.any(|part| is_same_place(part.at, *at))
                    || lies_in(first.at, *at)
                    || (!self.is_field && !name.is_empty() && first.name == *name)
            })
    }
}

/// Whether letters go into what has the cursor. A group or a drop-down list in a page can be an
/// editor, and says that only through UI Automation.
fn takes_text(window: isize, told: &Told, aim: Option<&Aim>) -> bool {
    let Some(part) = told.around.first() else {
        return false;
    };
    // It was asked already, when the page told of it as a field.
    let is_known = aim.is_some_and(|aim| aim.is_field && aim.is_met_by(told));
    match (part.kind, is_page(window)) {
        (Kind::Field | Kind::Date, _) => true,
        // Some editors are a page of their own.
        (Kind::Page, true) => !told.is_read_only,
        // Qt knows of nothing that has the cursor. What was clicked may be drawn by the program.
        (Kind::Page, false) => aim.is_some_and(|aim| aim.control.is_none()),
        (Kind::Group | Kind::Choice, true) => {
            is_known || uia_is_written_in(get_root_window_hwnd(window), part.at)
        }
        (Kind::Choice, false) => is_known,
        _ => false,
    }
}

/// Ask a window something. `None` when it does not answer in time: a program that hangs keeps the
/// thread that has asked it.
fn ask<T: Send + 'static>(
    page: isize,
    question: impl FnOnce(&Page) -> Option<T> + Send + 'static,
) -> Option<Option<T>> {
    ask_for(page, ANSWERS_WITHIN, question)
}

fn ask_for<T: Send + 'static>(
    page: isize,
    within: Duration,
    question: impl FnOnce(&Page) -> Option<T> + Send + 'static,
) -> Option<Option<T>> {
    let (tell, told) = mpsc::channel();
    let asks = std::thread::Builder::new().name("deskuse-page".into());
    asks.spawn(move || {
        let answer = with_com(|| question(&Page::of(page)?));
        let _ = tell.send(answer);
    })
    .ok()?;
    told.recv_timeout(within).ok()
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

/// Whether one of two names is in the other one, as whole words. A field with the label "Phone" can
/// be called "Phone *" or "Work phone".
fn share_a_name(a: &str, b: &str) -> bool {
    let joins = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    let is_in = |one: &str, other: &str| {
        other.match_indices(one).any(|(at, part)| {
            let (before, after) = (&other[..at], &other[at + part.len()..]);
            !joins(before.chars().next_back()) && !joins(after.chars().next())
        })
    };
    !a.is_empty() && !b.is_empty() && (is_in(a, b) || is_in(b, a))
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

fn lies_in(inner: Rect, outer: Rect) -> bool {
    inner.intersection(outer) == Some(inner)
}

/// Places right inside of the edges of a control, where no text is. At the sides there can be a
/// button that belongs to it.
fn rim(control: Rect) -> [(i32, i32); 4] {
    let (x, y) = control.center();
    [
        (x, control.top + 2),
        (x, control.bottom - 3),
        (control.right - 3, y),
        (control.left + 2, y),
    ]
}

/// The middles of the edges, as far out as they belong to it. Text rarely goes as far.
fn edges(entry: Rect) -> [(i32, i32); 4] {
    let (x, y) = entry.center();
    [
        (entry.left + 1, y),
        (entry.right - 2, y),
        (x, entry.top + 1),
        (x, entry.bottom - 2),
    ]
}

/// Places at the ends of a link that goes over several lines: in the first line and in the last
/// one. What is in the middle between them can belong to the text around it.
fn ends_of(link: Rect) -> [(i32, i32); 2] {
    let half_a_line = (link.height() / 4).min(9);
    [
        (link.right - 4, link.top + half_a_line),
        (link.left + 4, link.bottom - half_a_line),
    ]
}

/// What a window has told: the innermost thing, and what that is a part of.
#[derive(Debug, Clone, PartialEq)]
struct Told {
    /// From the inside to the outside.
    around: Vec<Part>,
    /// It has buttons for the next number. The parts of a date are of this kind, too.
    is_number: bool,
    takes_focus: bool,
    is_password: bool,
    is_read_only: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Part {
    at: Rect,
    kind: Kind,
    name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The page as a whole, or its window.
    Page,
    /// Something with other things in it. An editor of a page can be one, too, and so is a field
    /// for a time.
    Group,
    /// Something to write into.
    Field,
    /// A field for a date. It does not tell of its parts.
    Date,
    /// A drop-down list, or a field with one.
    Choice,
    /// A button, a box, a tab.
    Acts,
    Link,
    /// An entry of a list or a tree.
    Entry,
    /// A table, a list or a tree, and what a table consists of.
    Table,
    Other,
}

impl Part {
    /// Whether it does something when it is clicked, so that nothing under it gets the click.
    fn acts(&self) -> bool {
        matches!(
            self.kind,
            Kind::Acts | Kind::Link | Kind::Entry | Kind::Field | Kind::Date | Kind::Choice
        )
    }
}

/// Whether a click at a point reaches the control that is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reaches {
    It,
    /// Something in it that does something else.
    WhatIsInIt,
    SomethingElse,
}

impl Told {
    fn reaches(&self, meant: &Meant, (x, y): (i32, i32)) -> Reaches {
        let Some(first) = self.around.first() else {
            return Reaches::SomethingElse;
        };
        let its_place = |part: &Part| is_same_place(part.at, meant.at);
        let mut there = self.around.iter().filter(|part| its_place(part)).peekable();
        if there.peek().is_some() && there.all(|part| meant.is_not(part)) {
            return Reaches::SomethingElse;
        }
        if let Some(own) = self.around.iter().position(its_place) {
            let acts = |part: &&Part| match part.kind {
                Kind::Acts | Kind::Field | Kind::Date | Kind::Choice => true,
                // In a plain entry the link is what a person clicks.
                Kind::Link | Kind::Entry => meant.acts,
                _ => false,
            };
            let another = self.around[..own]
                .iter()
                .filter(acts)
                .any(|part| part.name != meant.name);
            return match another && !meant.is_whole {
                true => Reaches::WhatIsInIt,
                false => Reaches::It,
            };
        }
        let has_it = meant.may_be_part
            && lies_in(meant.at, first.at)
            && first.at.height() <= 2 * meant.at.height()
            && self.answers_for(meant, first);
        // A label answers with what it describes, which lies beside it. A cover has the point.
        let is_described = matches!(
            first.kind,
            Kind::Acts | Kind::Field | Kind::Date | Kind::Choice
        ) && !first.at.contains(x, y)
            && share_a_name(&first.name, &meant.name);
        match has_it || is_described {
            true => Reaches::It,
            false => Reaches::SomethingElse,
        }
    }

    /// Whether this is a field for a date or a time, and tells nothing of `part`: the month, or
    /// the button that opens the calendar.
    fn answers_for(&self, part: &Meant, field: &Part) -> bool {
        /// Between the button and the end of its field.
        const MARGIN: i32 = 8;
        let is_at_the_end = (field.at.right - part.at.right).min(part.at.left - field.at.left);
        match field.kind {
            Kind::Date => true,
            // A time is a group. Its numbers have its name, too.
            Kind::Group if self.takes_focus && part.is_whole => part.name.contains(&field.name),
            Kind::Group if self.takes_focus => is_at_the_end <= MARGIN,
            _ => false,
        }
    }

    /// Where the cursor is when this has it.
    fn cursor(&self, aim: Option<&Aim>, takes_text: impl FnOnce() -> bool) -> Cursor {
        let Some(part) = self.around.first() else {
            return Cursor::Nowhere;
        };
        let is_it = aim.is_none_or(|aim| aim.is_met_by(self));
        if aim.is_some_and(|aim| aim.is_cell) && matches!(part.kind, Kind::Entry | Kind::Table) {
            // Some programs tell the whole table.
            let cell = aim.and_then(|aim| aim.control.as_ref());
            let holds_it = cell.is_some_and(|(_, cell)| lies_in(*cell, part.at));
            return match is_it || holds_it {
                true => Cursor::OnCell,
                false => Cursor::Nowhere,
            };
        }
        if !takes_text() {
            return match part.kind == Kind::Field && self.is_read_only {
                true => Cursor::InReadOnly,
                false => Cursor::Nowhere,
            };
        }
        // The cursor was there before, and the click has not moved it.
        let before = aim.and_then(|aim| aim.before.as_ref());
        let has_stayed = before.is_none_or(|before| before.around.first() == Some(part));
        match () {
            _ if !is_it && has_stayed => Cursor::Nowhere,
            _ if self.is_password => Cursor::InPassword,
            _ if self.is_read_only => Cursor::InReadOnly,
            _ if is_it => Cursor::InIt,
            _ => Cursor::InAnother,
        }
    }
}

/// As much of something in a page as tells it from what is beside, over or in it.
type Glimpse = (Rect, String);

struct Page {
    hwnd: isize,
    object: IAccessible,
    /// Its first answer about a point is a guess.
    guesses: bool,
    is_qt: bool,
}

impl Page {
    fn of(hwnd: isize) -> Option<Self> {
        let mut object: Option<IAccessible> = None;
        // SAFETY: fills in the pointer with an object of this interface.
        unsafe {
            AccessibleObjectFromWindow(
                HWND(hwnd as *mut std::ffi::c_void),
                OBJID_CLIENT.0 as u32,
                &IAccessible::IID,
                std::ptr::from_mut(&mut object).cast(),
            )
            .ok()?;
        }
        Some(Self {
            hwnd,
            object: object?,
            guesses: is_page(hwnd),
            is_qt: is_qt(hwnd),
        })
    }

    /// What is told of the `entries` around the control is kept there for the next question.
    fn find(&self, meant: &Meant, places: &[(i32, i32)], entries: &mut Option<Entries>) -> InPage {
        const TWO_LINES: i32 = 28;
        let mut places = places.to_vec();
        if meant.is_link && meant.at.height() >= TWO_LINES {
            places.extend(ends_of(meant.at));
        }
        let rim = rim(meant.at);
        let places: Vec<(i32, i32)> = match (places.split_first(), meant.keeps_its_text) {
            // The other places lie on the text as well.
            (Some((first, others)), true) => [&[*first][..], &rim, others].concat(),
            _ => [&places[..], &rim].concat(),
        };
        let mut early = ASKED_EARLY.lock().take().filter(|early| {
            let is_fresh = early.at.elapsed() < 4 * FINDS_OUT_WITHIN;
            is_fresh && early.page == self.hwnd && places.first() == Some(&early.point)
        });
        let began = Instant::now();
        let none = || Entries::Known(Vec::new());
        let entries = entries.get_or_insert_with(|| match (&mut early, self.guesses) {
            (Some(early), _) => std::mem::replace(&mut early.entries, none()),
            (None, true) => {
                let window = get_root_window_hwnd(self.hwnd);
                Entries::AskedFor(entries_around(window, meant.at))
            }
            (None, false) => none(),
        });
        let mut is_silent = false;
        // What has been found over the control. Where it is, no other place has to be tried.
        let mut covers: Vec<Rect> = Vec::new();
        for place in places {
            if began.elapsed() >= TRIES_FOR {
                break;
            }
            if covers.iter().any(|over| over.contains(place.0, place.1)) {
                continue;
            }
            let (there, stays) = self.look(place, meant.at, early.take());
            let reaches = there.as_ref().map(|told| told.reaches(meant, place));
            if let (Some(told), Some(Reaches::It)) = (&there, reaches) {
                let left = ENTRIES_WITHIN.saturating_sub(began.elapsed());
                if stays && self.is_under_one_of(entries.wait(left), place, meant) {
                    continue;
                }
                return InPage::There {
                    at: place,
                    is_password: told.is_password,
                };
            }
            let first = there.as_ref().and_then(|told| told.around.first());
            let over = first.filter(|part| reaches == Some(Reaches::SomethingElse) && part.acts());
            covers.extend(over.map(|part| part.at));
            // It has found nothing else there, or something that it does not tell of. A table of
            // Qt tells only of its cells, and nothing of its heads.
            let is_head = self.is_qt
                && first.is_some_and(|part| part.kind == Kind::Table && lies_in(meant.at, part.at));
            let may_be = reaches.is_none() || is_head || (self.guesses && meant.keeps_its_text);
            is_silent |= may_be && reaches != Some(Reaches::WhatIsInIt) && stays;
        }
        match is_silent {
            true => InPage::NotTold,
            false => InPage::SomethingElse,
        }
    }

    /// Whether an entry of an open list lies over a control at a place. Where the text of the entry
    /// is, the page finds something that it does not tell of, and answers with what it has told
    /// last, or with a guess. So it is asked for the entry first: when it goes on to tell of that
    /// at the place of the control, the entry is there.
    fn is_under_one_of(&self, entries: &[Rect], place: (i32, i32), meant: &Meant) -> bool {
        let here = entries.iter().filter(|at| at.contains(place.0, place.1));
        let mut here = here.filter(|entry| !self.is_part_of(place, **entry));
        here.any(|&entry| {
            let tells_of_it = edges(entry).into_iter().any(|at| {
                let (told, _) = self.look(at, entry, None);
                let mut around = told.into_iter().flat_map(|told| told.around);
                around.any(|part| is_same_place(part.at, entry))
            });
            let (told, _) = self.look(place, meant.at, None);
            tells_of_it && told.is_some_and(|told| told.reaches(meant, place) != Reaches::It)
        })
    }

    /// Whether what is at a point belongs to an entry: a button in a row of a list.
    fn is_part_of(&self, point: (i32, i32), entry: Rect) -> bool {
        const HIGHEST: usize = 12;
        let mut next = self.at(point);
        for _ in 0..HIGHEST {
            let Some((it, at)) = next.and_then(|it| place_of(&it).map(|at| (it, at))) else {
                return false;
            };
            if is_same_place(at, entry) {
                return true;
            }
            if lies_in(entry, at) {
                return false;
            }
            next = parent_of(&it);
        }
        false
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
        let mut at = self.object.clone();
        for _ in 0..DEEPEST {
            let Some(inside) = object_in(&question(&at).ok()?) else {
                break;
            };
            at = inside;
        }
        Some(at)
    }

    /// What the window has at a point, and whether it has said so from the beginning.
    fn look(
        &self,
        at: (i32, i32),
        control: Rect,
        early: Option<AskedEarly>,
    ) -> (Option<Told>, bool) {
        if !self.guesses {
            return (self.of_qt(at, control), true);
        }
        let (asked, first) = match early {
            Some(early) => (early.at, early.guess),
            None => (Instant::now(), self.glimpse(at)),
        };
        let has_changed = has_found_out(asked, &first, || self.glimpse(at), |a, b| a == b);
        (self.told_at(at, control), !has_changed)
    }

    /// The innermost thing at a point, for comparing it with another one.
    fn glimpse(&self, at: (i32, i32)) -> Option<Glimpse> {
        let it = self.at(at)?;
        Some((place_of(&it)?, name_of(&it)))
    }

    fn told_at(&self, at: (i32, i32), control: Rect) -> Option<Told> {
        tell(self.at(at)?, Some(control))
    }

    fn of_qt(&self, at: (i32, i32), control: Rect) -> Option<Told> {
        let told = self.told_at(at, control)?;
        // Something that does nothing can lie over a control and let the click through.
        let is_plain = !told.around.iter().any(|part| {
            matches!(
                part.kind,
                Kind::Acts | Kind::Field | Kind::Choice | Kind::Entry
            )
        });
        match self.is_qt && is_plain {
            true => tell(self.hit(at)?, Some(control)),
            false => Some(told),
        }
    }

    /// The innermost thing at a point.
    fn at(&self, point: (i32, i32)) -> Option<IAccessible> {
        match self.is_qt {
            true => self.topmost(point),
            false => self.hit(point),
        }
    }

    fn hit(&self, (x, y): (i32, i32)) -> Option<IAccessible> {
        // SAFETY: a call to a program that may be gone, which is an error.
        self.innermost(|it| unsafe { it.accHitTest(x, y) })
    }

    /// The same by the order in which Qt draws: of the controls in another one the last is on top.
    fn topmost(&self, point: (i32, i32)) -> Option<IAccessible> {
        const DEEPEST: usize = 48;
        let mut at = self.object.clone();
        for _ in 0..DEEPEST {
            let inside = match kind_of(&at) {
                // The entries of a list do not lie over each other, and can be many.
                Kind::Table => {
                    // SAFETY: a call to a program that may be gone, which is an error.
                    let hit = unsafe { at.accHitTest(point.0, point.1) };
                    hit.ok().and_then(|hit| object_in(&hit))
                }
                _ => last_child_at(&at, point),
            };
            match inside {
                Some(inside) => at = inside,
                None => break,
            }
        }
        Some(at)
    }
}

/// The last thing in another one that shows at a point.
fn last_child_at(around: &IAccessible, (x, y): (i32, i32)) -> Option<IAccessible> {
    /// More are a list, and nothing that lies over each other.
    const MANY: i32 = 256;
    const INVISIBLE: i32 = 0x8000;
    // SAFETY: a call to a program that may be gone, which is an error.
    let count = unsafe { around.accChildCount() }.ok()?;
    if !(1..=MANY).contains(&count) {
        return None;
    }
    let mut children = vec![VARIANT::default(); count as usize];
    let mut told = 0;
    // SAFETY: fills in at most as many as there is room for, and says how many.
    unsafe { AccessibleChildren(around, 0, &mut children, &mut told) }.ok()?;
    let children = children.iter().take(told.max(0) as usize).rev();
    children.filter_map(object_in).find(|child| {
        place_of(child).is_some_and(|place| place.contains(x, y))
            && state_of(child) & INVISIBLE == 0
    })
}

/// What there is to know about something in a window, and about what it is a part of. A page needs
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
        is_number: role_of(&it) == Some(SPIN_BOX),
        takes_focus: state & FOCUSABLE != 0,
        is_password: state & PROTECTED != 0,
        is_read_only: state & READ_ONLY != 0,
    };
    let mut next = Some(it);
    while let Some(it) = next.filter(|_| told.around.len() < AROUND) {
        let at = place_of(&it)?;
        told.around.push(Part {
            at,
            kind: kind_of(&it),
            name: name_of(&it),
        });
        if control.is_none_or(|control| ends_at(at, control)) {
            break;
        }
        next = parent_of(&it);
    }
    Some(told)
}

/// Whether nothing around something at this place can be a control: it is the control, or not in
/// it. What is in a control can be larger than it is, but not by much.
fn ends_at(place: Rect, control: Rect) -> bool {
    const MUCH: i64 = 4;
    let (x, y) = place.center();
    let is_in_it = control.contains(x, y) && place.area() <= MUCH * control.area();
    is_same_place(place, control) || !is_in_it
}

/// The state of something that can have the keyboard focus.
const FOCUSABLE: i32 = 0x10_0000;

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

fn parent_of(it: &IAccessible) -> Option<IAccessible> {
    // SAFETY: a call to a program that may be gone, which is an error.
    unsafe { it.accParent() }.and_then(|it| it.cast()).ok()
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

const SPIN_BOX: i32 = 52;

fn role_of(it: &IAccessible) -> Option<i32> {
    // SAFETY: a plain question.
    let role = unsafe { it.get_accRole(&itself()) };
    role.ok().and_then(|role| i32::try_from(&role).ok())
}

fn kind_of(it: &IAccessible) -> Kind {
    match role_of(it) {
        // window, client area, document
        None | Some(9 | 10 | 15) => Kind::Page,
        // pane, grouping
        Some(16 | 20) => Kind::Group,
        // text. A page calls a paragraph a text, too.
        Some(42 | SPIN_BOX) if state_of(it) & FOCUSABLE != 0 => Kind::Field,
        // drop-down list, which a page calls a date
        Some(47) => Kind::Date,
        // combo box
        Some(46) => Kind::Choice,
        // menu item, tab, push button, check box, radio button, slider, buttons with a list
        Some(12 | 37 | 43 | 44 | 45 | 51 | 56 | 57 | 58 | 62) => Kind::Acts,
        // link
        Some(30) => Kind::Link,
        // list item, tree item
        Some(34 | 36) => Kind::Entry,
        // table, row, cell, list, tree
        Some(24 | 28 | 29 | 33 | 35) => Kind::Table,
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

    const PAGE: Rect = Rect {
        left: 0,
        top: 0,
        right: 800,
        bottom: 600,
    };

    /// Left, top, right, bottom.
    type Edges = (i32, i32, i32, i32);

    fn part(kind: Kind, name: &str, at: Edges) -> Part {
        Part {
            at: Rect::new(at.0, at.1, at.2, at.3),
            kind,
            name: name.into(),
        }
    }

    fn told(around: &[Part]) -> Told {
        Told {
            around: around.to_vec(),
            is_number: false,
            takes_focus: true,
            is_password: false,
            is_read_only: false,
        }
    }

    fn meant(kind: &str, name: &str, at: Edges, patterns: &[&str]) -> Meant {
        Meant::of(&ElementNode {
            name: name.into(),
            control_type: kind.into(),
            rect: Rect::new(at.0, at.1, at.2, at.3),
            patterns: patterns.iter().map(|p| (*p).to_string()).collect(),
            ..ElementNode::default()
        })
    }

    fn middle(meant: &Meant) -> (i32, i32) {
        meant.at.center()
    }

    #[test]
    fn entries_that_come_late_are_there_for_the_next_place() {
        const AT_ONCE: Duration = Duration::ZERO;
        let (tell, told) = mpsc::channel();
        let mut entries = Entries::AskedFor(told);
        assert!(entries.wait(AT_ONCE).is_empty());
        tell.send(vec![PAGE]).unwrap();
        assert_eq!(entries.wait(AT_ONCE), [PAGE]);
        assert_eq!(entries.wait(AT_ONCE), [PAGE]);
        // Nobody answers.
        let mut entries = Entries::AskedFor(mpsc::channel().1);
        assert!(entries.wait(AT_ONCE).is_empty());
        assert!(matches!(entries, Entries::Known(_)));
    }

    #[test]
    fn a_part_of_the_control_is_the_control() {
        let entry = meant("ListItem", "Chile", (10, 10, 110, 30), &["Select"]);
        let list = part(Kind::Table, "", (8, 8, 112, 90));
        let own = part(Kind::Entry, "chile", (10, 10, 110, 30));
        let text = part(Kind::Other, "chile", (20, 12, 60, 28));
        let at = middle(&entry);
        let is = |around: &[Part]| told(around).reaches(&entry, at);
        assert_eq!(is(&[text, own, list.clone()]), Reaches::It);
        // A page rounds differently from time to time.
        let rounded = part(Kind::Entry, "", (11, 10, 109, 31));
        assert_eq!(is(&[rounded]), Reaches::It);
        assert_eq!(is(&[list]), Reaches::SomethingElse);
        assert_eq!(is(&[]), Reaches::SomethingElse);
    }

    /// "OK" lay under a banner that speaks of cookies, "Order now" under a tool bar, and "Send"
    /// under a button with another name. All of them got the click.
    #[test]
    fn what_lies_over_a_control_is_not_the_control() {
        let ok = meant("Button", "OK", (300, 200, 360, 224), &["Invoke"]);
        for cover in [
            part(Kind::Acts, "accept cookies", (280, 190, 420, 230)),
            part(Kind::Other, "tools", (0, 190, 800, 234)),
            part(Kind::Acts, "ok, but later", (290, 195, 400, 228)),
            part(Kind::Field, "search", (290, 196, 500, 228)),
        ] {
            let around = [cover, part(Kind::Page, "", (0, 0, 800, 600))];
            assert_eq!(
                told(&around).reaches(&ok, middle(&ok)),
                Reaches::SomethingElse,
                "{around:?}"
            );
        }
    }

    /// A list stayed open over the next field, and its "Green" was as large and lay two pixels off.
    #[test]
    fn what_has_the_size_of_a_control_is_not_always_the_control() {
        const AT: Edges = (54, 273, 275, 305);
        let green = part(Kind::Entry, "green", (54, 275, 275, 303));
        let list = part(Kind::Table, "suggestions", (54, 247, 275, 331));
        let covered = told(&[green, list]);
        let field = meant("ComboBox", "Back", AT, &["ExpandCollapse"]);
        let at = middle(&field);
        assert_eq!(covered.reaches(&field, at), Reaches::SomethingElse);
        // Its name can be missing, or be written in it, and a page has more than one word for it.
        for (kind, name) in [
            (Kind::Choice, "back"),
            (Kind::Choice, "pick"),
            (Kind::Field, "pick"),
            (Kind::Acts, "back"),
            (Kind::Acts, ""),
            (Kind::Group, "colours"),
        ] {
            let own = told(&[part(kind, name, AT)]);
            assert_eq!(own.reaches(&field, at), Reaches::It, "{kind:?} {name}");
        }
        // A tab with a link in it that fills it and is called otherwise.
        let tab = meant("TabItem", "Settings tab", AT, &["Select"]);
        let inside = part(Kind::Link, "settings", AT);
        let both = told(&[inside.clone(), part(Kind::Acts, "settings tab", AT)]);
        assert_eq!(both.reaches(&tab, at), Reaches::It);
        assert_eq!(told(&[inside]).reaches(&tab, at), Reaches::SomethingElse);
    }

    #[test]
    fn the_next_entry_is_not_the_entry() {
        const AT: Edges = (10, 40, 210, 68);
        let small = told(&[part(Kind::Entry, "small", AT)]);
        let entry = |name| meant("ListItem", name, AT, &["Select"]);
        let is = |meant: Meant| small.reaches(&meant, middle(&meant));
        assert_eq!(is(entry("Small")), Reaches::It);
        assert_eq!(is(entry("Extra small")), Reaches::SomethingElse);
        // Nobody can compare a name with what was taken out of it.
        assert_eq!(is(entry("Card [REDACTED:CREDIT_CARD]")), Reaches::It);
        let menu = told(&[part(Kind::Acts, "copy", AT)]);
        let paste = meant("MenuItem", "Paste", AT, &["Invoke"]);
        assert_eq!(menu.reaches(&paste, middle(&paste)), Reaches::SomethingElse);
        // A button can say something else a moment later.
        let counts = meant("Button", "Like (3)", AT, &["Invoke"]);
        let now = told(&[part(Kind::Acts, "like (4)", AT)]);
        assert_eq!(now.reaches(&counts, middle(&counts)), Reaches::It);
    }

    #[test]
    fn a_label_stands_for_its_box() {
        let label = meant("Text", "Send newsletter", (40, 10, 160, 26), &[]);
        let square = (20, 12, 32, 24);
        let is = |kind, name: &str| told(&[part(kind, name, square)]).reaches(&label, (100, 18));
        assert_eq!(is(Kind::Acts, "send newsletter"), Reaches::It);
        assert_eq!(is(Kind::Acts, "send newsletter (weekly)"), Reaches::It);
        assert_eq!(is(Kind::Acts, "resend newsletters"), Reaches::SomethingElse);
        assert_eq!(is(Kind::Acts, ""), Reaches::SomethingElse);
        assert_eq!(is(Kind::Group, "send newsletter"), Reaches::SomethingElse);
        assert!(share_a_name("phone *", "phone") && share_a_name("work phone", "phone"));
        assert!(share_a_name("电话", "电话 *") && share_a_name("用户名称", "名称"));
        assert!(!share_a_name("ok", "cookies") && !share_a_name("", "phone"));
    }

    #[test]
    fn a_date_answers_for_its_parts() {
        let button = meant("Button", "Show calendar", (90, 12, 108, 28), &["Invoke"]);
        let at = middle(&button);
        let field = (10, 10, 110, 30);
        let is = |told: &Told| told.reaches(&button, at);
        assert_eq!(
            is(&told(&[part(Kind::Date, "birthday", field)])),
            Reaches::It
        );
        // A time is a group that takes the focus. The banner over a button is a group, too.
        let time = told(&[part(Kind::Group, "alarm", field)]);
        assert_eq!(is(&time), Reaches::It);
        let hours = meant("Spinner", "Hours Alarm", (12, 12, 28, 28), &["Value"]);
        assert_eq!(time.reaches(&hours, middle(&hours)), Reaches::It);
        let amount = meant("Spinner", "Amount", (12, 12, 28, 28), &["Value"]);
        assert_eq!(
            time.reaches(&amount, middle(&amount)),
            Reaches::SomethingElse
        );
        let ok = meant("Button", "OK", (40, 12, 70, 28), &["Invoke"]);
        assert_eq!(time.reaches(&ok, middle(&ok)), Reaches::SomethingElse);
        let banner = Told {
            is_number: false,
            takes_focus: false,
            ..time
        };
        assert_eq!(is(&banner), Reaches::SomethingElse);
        let high = part(Kind::Group, "cookies", (8, 8, 112, 90));
        assert_eq!(is(&told(&[high])), Reaches::SomethingElse);
    }

    /// The middle of "Anna" was its button "Delete".
    #[test]
    fn a_button_in_an_entry_is_not_the_entry() {
        let own = |name: &str| part(Kind::Entry, name, (0, 0, 300, 30));
        let entry = |patterns: &[&str]| meant("ListItem", "Anna Delete", (0, 0, 300, 30), patterns);
        let delete = part(Kind::Acts, "delete", (120, 4, 180, 26));
        let word = part(Kind::Other, "delete", (130, 8, 170, 22));
        let there = told(&[word, delete, own("anna delete")]);
        let option = entry(&["Select"]);
        assert_eq!(there.reaches(&option, (150, 15)), Reaches::WhatIsInIt);
        assert_eq!(there.reaches(&entry(&[]), (150, 15)), Reaches::WhatIsInIt);
        // A link that says the same is the entry, and in a plain one every link.
        let link = |name: &str| told(&[part(Kind::Link, name, (4, 4, 90, 26)), own("home")]);
        let home = |patterns: &[&str]| meant("ListItem", "Home", (0, 0, 300, 30), patterns);
        assert_eq!(
            link("home").reaches(&home(&["Select"]), (20, 15)),
            Reaches::It
        );
        assert_eq!(link("more").reaches(&home(&[]), (20, 15)), Reaches::It);
        assert_eq!(
            link("more").reaches(&home(&["Select"]), (20, 15)),
            Reaches::WhatIsInIt
        );
        // The field in a number belongs to it.
        let count = meant("Spinner", "Count", (0, 0, 80, 20), &["Value"]);
        let inside = told(&[
            part(Kind::Field, "", (2, 2, 60, 18)),
            part(Kind::Field, "count", (0, 0, 80, 20)),
        ]);
        assert_eq!(inside.reaches(&count, (40, 10)), Reaches::It);
    }

    /// A click on a control, or on a bare place, while something else had the cursor.
    fn click(control: Option<(&str, &str, Edges)>, before: &Told) -> Aim {
        let node = control.map(|(kind, name, at)| ElementNode {
            name: name.into(),
            control_type: kind.into(),
            rect: Rect::new(at.0, at.1, at.2, at.3),
            ..ElementNode::default()
        });
        Aim::of(&Clicked {
            at: node.as_ref().map_or((500, 500), |node| node.rect.center()),
            control: node.as_ref(),
            before: CursorWas(Some(before.clone())),
        })
    }

    #[test]
    fn letters_go_into_a_field_or_nowhere() {
        const COMPANY: Edges = (10, 10, 110, 30);
        let nothing = told(&[part(Kind::Page, "", (0, 0, 800, 600))]);
        let own = told(&[part(Kind::Field, "company", COMPANY)]);
        let phone = told(&[part(Kind::Field, "work phone", (70, 40, 170, 60))]);
        let field = |before: &Told| click(Some(("Edit", "Company", COMPANY)), before);
        let after = |told: &Told, aim: Aim| {
            let takes_text = || told.around[0].kind == Kind::Field;
            told.cursor(Some(&aim), takes_text)
        };
        assert_eq!(after(&own, field(&nothing)), Cursor::InIt);
        assert_eq!(after(&own, field(&own)), Cursor::InIt);
        assert_eq!(after(&nothing, field(&own)), Cursor::Nowhere);
        assert_eq!(after(&phone, field(&phone)), Cursor::Nowhere, "disabled");
        // A label passes the cursor on, and "Search" opens a field.
        let label = |before: &Told| click(Some(("Text", "Phone", (10, 40, 60, 56))), before);
        let search = |before: &Told| click(Some(("Button", "Search", (300, 10, 380, 30))), before);
        assert_eq!(after(&phone, label(&own)), Cursor::InAnother);
        assert_eq!(after(&own, search(&nothing)), Cursor::InAnother);
        // The text went into whatever had the cursor when the click had moved nothing.
        assert_eq!(after(&phone, label(&phone)), Cursor::Nowhere);
        assert_eq!(after(&own, search(&own)), Cursor::Nowhere);
        assert_eq!(after(&own, click(None, &own)), Cursor::Nowhere);
        let same = |before: &Told| click(Some(("Text", "Company", (10, 40, 60, 56))), before);
        assert_eq!(after(&own, same(&own)), Cursor::InIt, "its label");
        // Without a click the cursor decides.
        assert_eq!(own.cursor(None, || true), Cursor::InIt);
        assert_eq!(nothing.cursor(None, || false), Cursor::Nowhere);
    }

    #[test]
    fn a_password_or_a_fixed_field_gets_no_letters() {
        const AT: Edges = (10, 10, 110, 30);
        let own = told(&[part(Kind::Field, "company", AT)]);
        let nothing = told(&[part(Kind::Page, "", (0, 0, 800, 600))]);
        let field = || click(Some(("Edit", "Company", AT)), &nothing);
        let search = |before: &Told| click(Some(("Button", "Search", (300, 10, 380, 30))), before);
        let read_only = Told {
            is_read_only: true,
            ..own.clone()
        };
        let secret = Told {
            is_password: true,
            ..own
        };
        let after = |told: &Told, aim: &Aim| told.cursor(Some(aim), || true);
        assert_eq!(after(&read_only, &field()), Cursor::InReadOnly);
        assert_eq!(after(&secret, &field()), Cursor::InPassword);
        assert_eq!(after(&secret, &search(&nothing)), Cursor::InPassword);
        assert_eq!(after(&secret, &search(&secret)), Cursor::Nowhere);
        assert_eq!(secret.cursor(None, || true), Cursor::InPassword);
    }

    /// Qt tells the cell or the whole table after a click on a cell. Ctrl+End went to the table.
    #[test]
    fn a_cell_is_opened_before_letters_go_there() {
        const CELL: Edges = (100, 40, 200, 60);
        let nothing = told(&[part(Kind::Page, "", (0, 0, 800, 600))]);
        let aim = click(Some(("DataItem", "Nails", CELL)), &nothing);
        let on = |kind, name: &str, at| told(&[part(kind, name, at)]).cursor(Some(&aim), || true);
        assert_eq!(on(Kind::Table, "", (0, 0, 400, 300)), Cursor::OnCell);
        assert_eq!(on(Kind::Entry, "nails", CELL), Cursor::OnCell);
        assert_eq!(
            on(Kind::Entry, "glue", (100, 80, 200, 100)),
            Cursor::Nowhere
        );
        assert_eq!(on(Kind::Field, "", CELL), Cursor::InIt);
    }

    #[test]
    fn nothing_is_asked_beyond_the_control() {
        let button = Rect::new(100, 100, 180, 124);
        let ends = |left, top, right, bottom| ends_at(Rect::new(left, top, right, bottom), button);
        assert!(ends(100, 101, 179, 124), "the button");
        assert!(!ends(120, 104, 160, 120), "its text");
        assert!(!ends(98, 98, 184, 128), "a picture that sticks out of it");
        assert!(ends(0, 90, 800, 130), "the row");
        assert!(ends(0, 0, 90, 90), "something else");
        assert!(ends_at(PAGE, button));
    }

    #[test]
    fn the_rim_is_inside() {
        let control = Rect::new(100, 50, 180, 74);
        let ends = ends_of(control);
        let mut places = rim(control).into_iter().chain(ends);
        assert!(places.all(|(x, y)| control.contains(x, y)));
        assert_eq!(said("  Save \n AS "), "save as");
    }
}
