//! The rows of the lists, trees and tables of Windows and Windows Forms.
//!
//! UI Automation finds the rows that can be seen by going through all of them: 3 ms each in a
//! list of Windows, up to 20 ms in one of Windows Forms. The program does nothing else in that
//! time, also when nobody waits for the answer any more. So these are never asked as a whole.
//! A list says by itself which rows it shows, and the older interface tells about one row after
//! the other. Each of these questions is short, and the program goes on in between.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{Interface, BSTR, VARIANT};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation8, IAccessible, IUIAutomation,
    IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElementArray,
    TreeScope_Children,
};
use windows::Win32::UI::Controls::{
    LVM_ENSUREVISIBLE, LVM_GETCOLUMNWIDTH, LVM_GETEXTENDEDLISTVIEWSTYLE, LVM_GETITEMCOUNT,
    LVM_GETTOPINDEX, LVM_GETVIEW, LVM_ISGROUPVIEWENABLED, LVS_EX_FULLROWSELECT, LVS_TYPEMASK,
    LV_VIEW_DETAILS, LV_VIEW_LIST, TVGN_CHILD, TVGN_FIRSTVISIBLE, TVGN_NEXT, TVGN_NEXTVISIBLE,
    TVGN_ROOT, TVM_ENSUREVISIBLE, TVM_GETCOUNT, TVM_GETNEXTITEM, TVM_MAPHTREEITEMTOACCID,
};
use windows::Win32::UI::HiDpi::{
    GetWindowDpiAwarenessContext, LogicalToPhysicalPointForPerMonitorDPI,
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetAncestor, GetClientRect, GetWindowLongW, IsWindowVisible,
    SendMessageTimeoutW, GA_PARENT, GWL_STYLE, LB_GETCOUNT, LB_GETTOPINDEX, LB_SETTOPINDEX,
    OBJID_CLIENT, SBM_GETSCROLLINFO, SCROLLINFO, SIF_RANGE, SMTO_ABORTIFHUNG,
};
use winuse_common::{Checked, ControlState, ElementNode, Rect};

use super::collect::{cut, describe, Questions, IS_CLOSED, IS_OPEN, SMALLEST};
use crate::dpi::{get_root_window_hwnd, is_window_answering, read_window_class};

/// How long a list may take to answer one message.
const ANSWER_LIMIT_MS: u32 = 300;
/// A plain list is quick for UI Automation. It takes this many lines until that can be felt.
const MANY_LINES: usize = 200;
/// The same for the rows of a table. For fewer of them one question for everything takes less
/// time than one for each row that shows.
const MANY_ROWS: i32 = 150;
/// More rows than any screen shows.
const MOST_SHOWN: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A list with columns, or with icons.
    Columns,
    Tree,
    /// A plain list: one line below the other.
    Lines,
    /// The table of Windows Forms.
    Table,
}

/// A list inside of a window. It is a window of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct List {
    pub hwnd: isize,
    kind: Kind,
}

/// Which row of a list: its number, or what a tree calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    list: List,
    at: isize,
}

fn window(hwnd: isize) -> HWND {
    HWND(hwnd as *mut std::ffi::c_void)
}

fn class_of(hwnd: isize) -> String {
    // SAFETY: a window that is gone has no class.
    unsafe { read_window_class(window(hwnd)) }
}

/// The windows inside of a window that can be seen, at every depth.
pub(super) fn windows_inside(hwnd: isize) -> Vec<isize> {
    /// More windows than any program has.
    const MOST: usize = 5_000;
    unsafe extern "system" fn note(child: HWND, list: LPARAM) -> BOOL {
        let list = &mut *(list.0 as *mut Vec<isize>);
        if IsWindowVisible(child).as_bool() {
            list.push(child.0 as isize);
        }
        (list.len() < MOST).into()
    }
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: the callback gets the list back that is passed here, and runs only during the call.
    unsafe {
        let _ = EnumChildWindows(
            window(hwnd),
            Some(note),
            LPARAM(&raw mut found as *mut _ as isize),
        );
    }
    found
}

/// Whether a window lies right inside of another one, with none in between.
pub(super) fn is_right_inside(child: isize, parent: isize) -> bool {
    // SAFETY: a plain call; a window that is gone has no parent.
    unsafe { GetAncestor(window(child), GA_PARENT) }.0 as isize == parent
}

/// What a window of this class can be. Programs give the lists of Windows names of their own:
/// "SysListView32", "WindowsForms10.SysListView32.app.0.141b42a_r6_ad1", "TListView".
fn kind_of(class: &str) -> Option<Kind> {
    let class = class.to_ascii_lowercase();
    if class.contains("listview") {
        Some(Kind::Columns)
    } else if class.contains("treeview") {
        Some(Kind::Tree)
    } else if class.contains("listbox") || class == "combolbox" {
        Some(Kind::Lines)
    } else if class.starts_with("windowsforms10.window.") {
        Some(Kind::Table)
    } else {
        None
    }
}

fn ask(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
    let mut answer = 0;
    // SAFETY: waits at most this long for the program of a window that may be gone. An address
    // in a message is that of a structure of a fixed size, which is there until this returns.
    let sent = unsafe {
        SendMessageTimeoutW(
            window(hwnd),
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            ANSWER_LIMIT_MS,
            Some(&mut answer),
        )
    };
    (sent.0 != 0).then_some(answer)
}

/// How a list shows its rows: with columns, as icons.
fn view_of(hwnd: isize) -> u32 {
    // SAFETY: a plain call.
    let style = unsafe { GetWindowLongW(window(hwnd), GWL_STYLE) } as u32;
    match ask(hwnd, LVM_GETVIEW, 0, 0) {
        Some(view) if view != 0 => view as u32,
        // Icons, or an old list that does not know the question. The numbers are the same.
        _ => style & LVS_TYPEMASK,
    }
}

/// Whether a window of Windows Forms has a scroll bar in it that is long enough for so many
/// rows. The scroll bar of a table is a window, and counts pixels.
fn scrolls_far(hwnd: isize, all: &[isize]) -> bool {
    const SHORTEST_ROW: i32 = 12;
    all.iter().any(|&bar| {
        let class = class_of(bar).to_ascii_lowercase();
        class.starts_with("windowsforms10.scrollbar.")
            && is_right_inside(bar, hwnd)
            && length_of(bar) > MANY_ROWS * SHORTEST_ROW
    })
}

/// How far the scroll bar in window `bar` goes.
fn length_of(bar: isize) -> i32 {
    let mut about = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE,
        ..Default::default()
    };
    // Windows itself carries what stands behind the address from one program to the other.
    ask(bar, SBM_GETSCROLLINFO, 0, &raw mut about as isize);
    about.nMax.saturating_sub(about.nMin)
}

/// Whether a window of Windows Forms is a table with more rows than are asked for at once.
fn has_many_rows(hwnd: isize) -> bool {
    const LIMIT: Duration = Duration::from_millis(300);
    let many = on_its_own_thread(LIMIT, move || {
        let object = Told::of(object_of(hwnd)?);
        // SAFETY: a call to a program that may be gone, which is an error.
        let rows = unsafe { object.object.accChildCount() }.ok()?;
        Some(object.role() == ROLE_TABLE && rows > MANY_ROWS)
    });
    many.unwrap_or(false)
}

/// A window as the older interface knows it.
fn object_of(hwnd: isize) -> Option<IAccessible> {
    let mut object: Option<IAccessible> = None;
    // SAFETY: fills in the pointer with an object of this interface.
    unsafe {
        AccessibleObjectFromWindow(
            window(hwnd),
            OBJID_CLIENT.0 as u32,
            &IAccessible::IID,
            std::ptr::from_mut(&mut object).cast(),
        )
        .ok()?;
    }
    object
}

impl List {
    /// The window as a list, when it is one that must not be asked as a whole.
    fn at(hwnd: isize, all: &[isize]) -> Option<Self> {
        let kind = kind_of(&class_of(hwnd))?;
        let count = |message| ask(hwnd, message, 0, 0).unwrap_or(0);
        let takes_long = match kind {
            Kind::Columns => count(LVM_GETITEMCOUNT) > 0,
            Kind::Tree => count(TVM_GETCOUNT) > 0,
            Kind::Lines => count(LB_GETCOUNT) > MANY_LINES,
            // Every other surface of Windows Forms is a window of this class, too.
            Kind::Table => scrolls_far(hwnd, all) && has_many_rows(hwnd),
        };
        takes_long.then_some(Self { hwnd, kind })
    }

    /// The lists in a window, and the window itself when it is one.
    pub fn all_in(hwnd: isize) -> Vec<Self> {
        Self::all_of(hwnd, &windows_inside(hwnd))
    }

    /// The same when the windows inside of it are known.
    pub fn all_of(hwnd: isize, windows: &[isize]) -> Vec<Self> {
        let lists = windows.iter().chain([&hwnd]);
        lists.filter_map(|&hwnd| Self::at(hwnd, windows)).collect()
    }

    /// What fits `question` in the row of a table at this height of the screen. `None` for every
    /// other list: nothing in its rows is asked for by its place.
    ///
    /// # Safety
    /// On the thread that made `uia`.
    pub unsafe fn cells_at(
        self,
        uia: &IUIAutomation,
        y: i32,
        question: &IUIAutomationCondition,
        details: &IUIAutomationCacheRequest,
    ) -> Option<IUIAutomationElementArray> {
        // The calls of the older interface have no limit of their own.
        let answers = Duration::from_millis(u64::from(ANSWER_LIMIT_MS));
        if self.kind != Kind::Table || !is_window_answering(self.hwnd, answers) {
            return None;
        }
        let (row, _) = Open::of(self)?.row_of_table_at(y)?;
        let row = uia.ElementFromIAccessible(&row, 0).ok()?;
        row.FindAllBuildCache(TreeScope_Children, question, details)
            .ok()
    }

    /// The rows that can be seen, from the top.
    pub fn rows_on_screen(self, limit: Duration) -> Rows {
        let until = Instant::now() + limit;
        let rows = on_its_own_thread(limit, move || {
            let list = Open::of(self)?;
            match self.kind {
                Kind::Table => list.rows_of_table(until),
                _ => {
                    let rows = list.rows(until);
                    let all = Instant::now() < until;
                    Some(Rows::These { rows, all })
                }
            }
        });
        rows.unwrap_or(Rows::NotTold)
    }

    /// The rows that contain `text`, in capitals or not, wherever they are. The rows of a table
    /// cannot be brought into view, so they are not among them.
    pub fn rows_that_say(self, text: &str, limit: Duration) -> Vec<(Row, ElementNode)> {
        if self.kind == Kind::Table {
            return Vec::new();
        }
        let until = Instant::now() + limit;
        let text = text.to_lowercase();
        let search = move || Some(Open::of(self)?.search(&text, until));
        on_its_own_thread(limit, search).unwrap_or_default()
    }
}

/// What a list has told.
#[derive(Debug)]
pub(super) enum Rows {
    These {
        rows: Vec<ElementNode>,
        /// None is missing.
        all: bool,
    },
    /// Its program does not answer.
    NotTold,
}

impl Row {
    /// Bring it into view. In a tree the branches around it are opened. Nothing is chosen.
    pub fn show(self) -> bool {
        let (hwnd, at) = (self.list.hwnd, self.at);
        let done = match self.list.kind {
            Kind::Columns => ask(hwnd, LVM_ENSUREVISIBLE, at as usize, 0),
            Kind::Tree => ask(hwnd, TVM_ENSUREVISIBLE, 0, at),
            // Two lines above it stay in view.
            Kind::Lines => ask(
                hwnd,
                LB_SETTOPINDEX,
                at.saturating_sub(2).max(0) as usize,
                0,
            ),
            Kind::Table => None,
        };
        done.is_some()
    }
}

/// Ask on a thread that can be given up: these calls have no limit of their own, and a program
/// that hangs keeps whoever asks it. `question` ends by itself when `limit` is over.
fn on_its_own_thread<T: Send + 'static>(
    limit: Duration,
    question: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    /// What it has until then is not lost.
    const ENDS_WITHIN: Duration = Duration::from_millis(150);
    let (tell, told) = mpsc::channel();
    let asks = std::thread::Builder::new().name("deskuse-lists".into());
    asks.spawn(move || {
        // SAFETY: initialized for this thread, and given up on it when nothing uses it any more.
        let answer = unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .is_ok()
                .then(|| {
                    let answer = question();
                    CoUninitialize();
                    answer
                })
                .flatten()
        };
        let _ = tell.send(answer);
    })
    .ok()?;
    told.recv_timeout(limit + ENDS_WITHIN).ok()?
}

/// This thread counts in the pixels of the program of a window for as long as this exists. One
/// that knows nothing of the scaling of a monitor tells other places than are on the screen.
struct ItsPixels(DPI_AWARENESS_CONTEXT);

impl ItsPixels {
    fn of(hwnd: isize) -> Self {
        // SAFETY: plain calls; put back when this is dropped.
        unsafe {
            Self(SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(
                window(hwnd),
            )))
        }
    }
}

impl Drop for ItsPixels {
    fn drop(&mut self) {
        // SAFETY: what this thread had before.
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

/// A place in the pixels of the program of `hwnd` as one on the screen.
fn on_the_screen(hwnd: isize, place: Rect) -> Rect {
    let corner = |x: i32, y: i32| {
        let mut at = POINT { x, y };
        // SAFETY: changes the two numbers, or leaves them.
        unsafe {
            let _ = LogicalToPhysicalPointForPerMonitorDPI(window(hwnd), &mut at);
        }
        at
    };
    let (from, to) = (
        corner(place.left, place.top),
        corner(place.right, place.bottom),
    );
    Rect::new(from.x, from.y, to.x, to.y)
}

/// The part of a window that the windows around it do not cut off, in its own pixels.
fn part_that_shows(hwnd: isize) -> Option<Rect> {
    /// More windows inside of each other than any program has.
    const DEEPEST: usize = 64;
    let inside = |hwnd: HWND| {
        let (mut size, mut at) = (RECT::default(), POINT::default());
        // SAFETY: fills in the two structures; a window that is gone is an error.
        unsafe {
            GetClientRect(hwnd, &mut size).ok()?;
            ClientToScreen(hwnd, &mut at).as_bool().then_some(())?;
        }
        Some(Rect::new(at.x, at.y, at.x + size.right, at.y + size.bottom))
    };
    let mut at = window(hwnd);
    let mut shows = inside(at)?;
    for _ in 0..DEEPEST {
        // SAFETY: a plain call.
        let around = unsafe { GetAncestor(at, GA_PARENT) };
        // SAFETY: the same for the one around that: only the desktop has none.
        let is_desktop =
            around.0.is_null() || unsafe { GetAncestor(around, GA_PARENT) }.0.is_null();
        if is_desktop {
            break;
        }
        shows = shows.intersection(inside(around)?)?;
        at = around;
    }
    Some(shows)
}

/// The list as the older interface knows it.
struct Open {
    list: List,
    object: IAccessible,
    /// The part of it that shows, in the pixels of its program.
    shows: Rect,
    /// Its rows are objects of their own, and not numbers.
    has_objects: bool,
    /// How wide the column with the names is, when a row takes a click only there.
    first_column: Option<i32>,
}

impl Open {
    fn of(list: List) -> Option<Self> {
        let _pixels = ItsPixels::of(list.hwnd);
        let object = object_of(list.hwnd)?;
        // SAFETY: a call to a program that may be gone, which is an error.
        let has_objects = list.kind != Kind::Table
            && unsafe { object.get_accChild(&VARIANT::from(1i32)) }.is_ok();
        let ask = |message, wparam| ask(list.hwnd, message, wparam, 0).unwrap_or(0);
        let is_name_only = list.kind == Kind::Columns
            && view_of(list.hwnd) == LV_VIEW_DETAILS
            && ask(LVM_GETEXTENDEDLISTVIEWSTYLE, 0) & LVS_EX_FULLROWSELECT as usize == 0;
        Some(Self {
            shows: part_that_shows(list.hwnd)?,
            has_objects,
            first_column: is_name_only.then(|| ask(LVM_GETCOLUMNWIDTH, 0) as i32),
            list,
            object,
        })
    }

    fn ask(&self, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
        ask(self.list.hwnd, message, wparam, lparam)
    }

    /// Whether the rows lie below each other in the order of their numbers.
    fn is_in_order(&self) -> bool {
        self.list.kind != Kind::Columns
            || (matches!(view_of(self.list.hwnd), LV_VIEW_DETAILS | LV_VIEW_LIST)
                && self.ask(LVM_ISGROUPVIEWENABLED, 0, 0).unwrap_or(0) == 0)
    }

    /// The rows from the first one that can be seen on, down to the last one.
    fn rows_from_the_top(&self) -> Box<dyn Iterator<Item = isize> + '_> {
        let count = |message| self.ask(message, 0, 0).unwrap_or(0) as isize;
        let next = |way: u32, item: isize| {
            let item = self.ask(TVM_GETNEXTITEM, way as usize, item)? as isize;
            (item != 0).then_some(item)
        };
        match self.list.kind {
            Kind::Columns => {
                let first = match self.is_in_order() {
                    true => count(LVM_GETTOPINDEX),
                    false => 0,
                };
                Box::new(first..count(LVM_GETITEMCOUNT))
            }
            Kind::Lines => Box::new(count(LB_GETTOPINDEX)..count(LB_GETCOUNT)),
            Kind::Tree => Box::new(std::iter::successors(
                next(TVGN_FIRSTVISIBLE, 0),
                move |&item| next(TVGN_NEXTVISIBLE, item),
            )),
            Kind::Table => Box::new(std::iter::empty()),
        }
    }

    /// All rows, those in closed branches of a tree as well.
    fn all(&self) -> Box<dyn Iterator<Item = isize> + '_> {
        let count = |message| self.ask(message, 0, 0).unwrap_or(0) as isize;
        match self.list.kind {
            Kind::Columns => Box::new(0..count(LVM_GETITEMCOUNT)),
            Kind::Lines => Box::new(0..count(LB_GETCOUNT)),
            Kind::Tree => {
                let next = |way: u32, item: isize| {
                    let item = self.ask(TVM_GETNEXTITEM, way as usize, item)? as isize;
                    (item != 0).then_some(item)
                };
                let mut to_do: Vec<isize> = next(TVGN_ROOT, 0).into_iter().collect();
                Box::new(std::iter::from_fn(move || {
                    let item = to_do.pop()?;
                    // First what is in it, then what is below it.
                    to_do.extend(next(TVGN_NEXT, item));
                    to_do.extend(next(TVGN_CHILD, item));
                    Some(item)
                }))
            }
            Kind::Table => Box::new(std::iter::empty()),
        }
    }

    /// A row as a number of the list, which is enough to ask for its name.
    fn by_number(&self, at: isize) -> Option<Told> {
        let number = match self.list.kind {
            Kind::Tree => match self.ask(TVM_MAPHTREEITEMTOACCID, at as usize, 0)? as i32 {
                // An old tree has no numbers. What it calls the row itself stands for one.
                0 => at as i32,
                number => number,
            },
            _ => i32::try_from(at).ok()?.checked_add(1)?,
        };
        Some(Told {
            object: self.object.clone(),
            number,
        })
    }

    /// A row as an object of its own, when it is one.
    fn row(&self, at: isize) -> Option<Told> {
        let row = self.by_number(at)?;
        if !self.has_objects {
            return Some(row);
        }
        // SAFETY: a call to a program that may be gone, which is an error.
        let object = unsafe { self.object.get_accChild(&row.which()) };
        let object = object.and_then(|object| object.cast());
        Some(object.map_or(row, Told::of))
    }

    /// The rows that can be seen.
    fn rows(&self, until: Instant) -> Vec<ElementNode> {
        let _pixels = ItsPixels::of(self.list.hwnd);
        let in_order = self.is_in_order();
        let mut rows = Vec::new();
        for at in self.rows_from_the_top() {
            if rows.len() >= MOST_SHOWN || Instant::now() >= until {
                break;
            }
            let Some(row) = self.row(at) else {
                continue;
            };
            let place = row.place().and_then(|place| {
                let place = place.intersection(self.shows)?;
                let can_be_hit = place.width() >= SMALLEST && place.height() >= SMALLEST;
                can_be_hit.then(|| self.where_it_is_hit(at, place))
            });
            match place {
                Some(place) => rows.push(self.describe(&row, place)),
                None if in_order && !rows.is_empty() => break,
                None => {}
            }
        }
        rows
    }

    /// The part of a row that takes a click. In most lists with columns that is the name only, and
    /// the middle of the row lies in another column.
    fn where_it_is_hit(&self, at: isize, place: Rect) -> Rect {
        /// A box to tick stands in front of the name, and is not meant.
        const BEHIND_A_BOX: i32 = 56;
        let Some(name) = self.first_column else {
            return place;
        };
        let widths = [name, name / 2, name / 4, BEHIND_A_BOX];
        let parts = widths.into_iter().map(|width| {
            let width = width.max(BEHIND_A_BOX).min(place.width());
            Rect::new(place.left, place.top, place.left + width, place.bottom)
        });
        let mut parts = parts.filter(|part| {
            let (x, y) = part.center();
            // SAFETY: a call to a program that may be gone, which is an error.
            let hit = unsafe { self.object.accHitTest(x, y) };
            hit.is_ok_and(|hit| i32::try_from(&hit).is_ok_and(|hit| hit as isize == at + 1))
        });
        parts.next().unwrap_or(place)
    }

    /// The rows that contain `text`. First only their names are looked at, which is quick, and
    /// only when none fits, the other columns.
    fn search(&self, text: &str, until: Instant) -> Vec<(Row, ElementNode)> {
        let _pixels = ItsPixels::of(self.list.hwnd);
        let by_name = self.rows_where(text, until, |at| Some(self.by_number(at)?.name()));
        if !by_name.is_empty() || self.list.kind != Kind::Columns {
            return by_name;
        }
        self.rows_where(text, until, |at| Some(self.by_number(at)?.columns()))
    }

    /// The rows for which `says` contains `text`, up to the first one that is exactly that.
    fn rows_where(
        &self,
        text: &str,
        until: Instant,
        says: impl Fn(isize) -> Option<String>,
    ) -> Vec<(Row, ElementNode)> {
        const MOST_FOUND: usize = 50;
        let mut found = Vec::new();
        for at in self.all() {
            if found.len() >= MOST_FOUND || Instant::now() >= until {
                break;
            }
            let told = says(at).map(|told| told.trim().to_lowercase());
            let Some(told) = told.filter(|told| told.contains(text)) else {
                continue;
            };
            let Some(row) = self.row(at) else {
                continue;
            };
            let place = row.place().unwrap_or_default();
            let which = Row {
                list: self.list,
                at,
            };
            found.push((which, self.describe(&row, place)));
            if told == text {
                break;
            }
        }
        found
    }

    /// A row as an answer describes it. `place` is in the pixels of its program.
    fn describe(&self, row: &Told, place: Rect) -> ElementNode {
        let place = on_the_screen(self.list.hwnd, place);
        let state = row.state();
        let has = |bit: u32| state & bit != 0;
        // A list and a tree can have a box in front of each row. A click on the row does not
        // tick it, so the row is not called a box.
        let has_box = row.role() == ROLE_CHECK_BOX;
        let kind = match self.list.kind {
            Kind::Tree => "TreeItem",
            Kind::Lines if has_box => "CheckBox",
            _ => "ListItem",
        };
        let checked = match has(STATE_TICKED) {
            _ if !has_box => None,
            _ if has(STATE_PARTLY) => Some(Checked::Partly),
            true => Some(Checked::Yes),
            false => Some(Checked::No),
        };
        let open = match has(STATE_OPEN) {
            true => Some(true),
            false => has(STATE_CLOSED).then_some(false),
        };
        let says_open = open.map(|open| if open { IS_OPEN } else { IS_CLOSED });
        let patterns = [Some("Select"), says_open].into_iter().flatten();
        ElementNode {
            name: row.name().trim().to_string(),
            control_type: kind.to_string(),
            value: match self.list.kind {
                Kind::Columns => cut(&row.columns()),
                _ => None,
            },
            rect: place,
            image_rect: place,
            is_enabled: !has(STATE_DISABLED),
            is_interactive: true,
            state: ControlState {
                checked,
                selected: has(STATE_SELECTED),
                open,
            },
            source: "uia".to_string(),
            patterns: patterns.map(str::to_string).collect(),
            hwnd: get_root_window_hwnd(self.list.hwnd),
            ..ElementNode::default()
        }
    }

    /// The rows of a table that can be seen, and the heads of its columns. What is in a row is
    /// asked with one question for each.
    fn rows_of_table(&self, until: Instant) -> Option<Rows> {
        // SAFETY: calls to a program that may be gone, which are errors. The objects are used on
        // this thread only.
        unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            let questions = Questions::new(&uia).ok()?;
            let window = Some(get_root_window_hwnd(self.list.hwnd));
            let mut rows = Vec::new();
            let mut y = self.shows.top + 1;
            while y < self.shows.bottom {
                let Some((row, below)) = self.row_of_table_at(y) else {
                    break;
                };
                y = below;
                questions.limit(until.saturating_duration_since(Instant::now()));
                let (wanted, details) = (questions.wanted(), &questions.details);
                let cells = uia
                    .ElementFromIAccessible(&row, 0)
                    .and_then(|row| row.FindAllBuildCache(TreeScope_Children, wanted, details));
                let (Ok(cells), true) = (cells, Instant::now() < until) else {
                    return Some(Rows::These { rows, all: false });
                };
                for n in 0..cells.Length().unwrap_or(0) {
                    let cell = cells.GetElement(n).ok();
                    rows.extend(cell.and_then(|cell| describe(&cell, window)));
                }
            }
            Some(Rows::These { rows, all: true })
        }
    }

    /// The row of a table at this height, and where the next one begins.
    fn row_of_table_at(&self, y: i32) -> Option<(IAccessible, i32)> {
        let _pixels = ItsPixels::of(self.list.hwnd);
        // SAFETY: calls to a program that may be gone, which are errors.
        let cell = unsafe { self.object.accHitTest(self.shows.left + 3, y) };
        let mut row = Told::of(object_in(&cell.ok()?)?);
        if row.role() != ROLE_ROW {
            // SAFETY: as above.
            row = Told::of(unsafe { row.object.accParent() }.ok()?.cast().ok()?);
        }
        let place = row.place().filter(|_| row.role() == ROLE_ROW)?;
        Some((row.object, place.bottom.max(y + 1)))
    }
}

const ROLE_TABLE: u32 = 24;
const ROLE_ROW: u32 = 28;
const ROLE_CHECK_BOX: u32 = 44;
const STATE_DISABLED: u32 = 0x1;
const STATE_SELECTED: u32 = 0x2;
const STATE_TICKED: u32 = 0x10;
const STATE_PARTLY: u32 = 0x20;
const STATE_OPEN: u32 = 0x200;
const STATE_CLOSED: u32 = 0x400;

/// What the older interface tells of: an object, or one of its children by a number.
struct Told {
    object: IAccessible,
    number: i32,
}

impl Told {
    fn of(object: IAccessible) -> Self {
        Self { object, number: 0 }
    }

    fn which(&self) -> VARIANT {
        VARIANT::from(self.number)
    }

    fn name(&self) -> String {
        // SAFETY: a call to a program that may be gone, which is an error.
        text(unsafe { self.object.get_accName(&self.which()) })
    }

    /// What stands in the other columns of a list: "Size: 10 KB, Kind: Text".
    fn columns(&self) -> String {
        // SAFETY: as above.
        text(unsafe { self.object.get_accDescription(&self.which()) })
    }

    fn role(&self) -> u32 {
        // SAFETY: as above.
        number_in(unsafe { self.object.get_accRole(&self.which()) })
    }

    fn state(&self) -> u32 {
        // SAFETY: as above.
        number_in(unsafe { self.object.get_accState(&self.which()) })
    }

    fn place(&self) -> Option<Rect> {
        let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
        // SAFETY: fills in the four numbers.
        unsafe {
            self.object
                .accLocation(&mut x, &mut y, &mut width, &mut height, &self.which())
        }
        .ok()?;
        Some(Rect::new(x, y, x + width, y + height))
    }
}

fn text(answer: windows::core::Result<BSTR>) -> String {
    answer.map(|told| told.to_string()).unwrap_or_default()
}

fn number_in(answer: windows::core::Result<VARIANT>) -> u32 {
    let number = answer.ok().and_then(|told| i32::try_from(&told).ok());
    number.unwrap_or(0) as u32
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_known_by_the_name_that_a_program_gives_it() {
        for (class, kind) in [
            ("SysListView32", Some(Kind::Columns)),
            (
                "WindowsForms10.SysListView32.app.0.141b42a_r6_ad1",
                Some(Kind::Columns),
            ),
            ("TListView", Some(Kind::Columns)),
            ("ListView20WndClass", Some(Kind::Columns)),
            ("SysTreeView32", Some(Kind::Tree)),
            ("ListBox", Some(Kind::Lines)),
            ("ComboLBox", Some(Kind::Lines)),
            (
                "WindowsForms10.LISTBOX.app.0.141b42a_r6_ad1",
                Some(Kind::Lines),
            ),
            (
                "WindowsForms10.Window.8.app.0.141b42a_r6_ad1",
                Some(Kind::Table),
            ),
            ("WindowsForms10.BUTTON.app.0.141b42a_r6_ad1", None),
            ("Button", None),
            ("ComboBox", None),
            ("Chrome_WidgetWin_1", None),
        ] {
            assert_eq!(kind_of(class), kind, "{class}");
        }
    }
}
