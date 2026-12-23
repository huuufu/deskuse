//! The rows of the lists, trees and tables of Windows and Windows Forms.
//!
//! UI Automation finds the rows that can be seen by going through all of them: 3 ms each in a
//! list of Windows, up to 20 ms in one of Windows Forms. The program does nothing else in that
//! time, also when nobody waits for the answer any more. So these are never asked as a whole.
//! A list says by itself which rows it shows, and the older interface tells about one row after
//! the other. Each of these questions is short, and the program goes on in between.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{w, Interface, BSTR, PCWSTR, VARIANT};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation8, CreateStdAccessibleProxyW, IAccessible,
    IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElementArray,
    TreeScope_Children,
};
use windows::Win32::UI::Controls::{
    GetComboBoxInfo, COMBOBOXINFO, LVM_ENSUREVISIBLE, LVM_GETEXTENDEDLISTVIEWSTYLE,
    LVM_GETIMAGELIST, LVM_GETITEMCOUNT, LVM_GETITEMSPACING, LVM_GETTOPINDEX, LVM_GETVIEW,
    LVM_ISGROUPVIEWENABLED, LVSIL_SMALL, LVSIL_STATE, LVS_AUTOARRANGE, LVS_EX_FULLROWSELECT,
    LVS_OWNERDATA, LVS_TYPEMASK, LV_VIEW_DETAILS, LV_VIEW_LIST, LV_VIEW_SMALLICON, LV_VIEW_TILE,
    TVGN_CHILD, TVGN_FIRSTVISIBLE, TVGN_NEXT, TVGN_NEXTVISIBLE, TVGN_ROOT, TVM_ENSUREVISIBLE,
    TVM_GETCOUNT, TVM_GETNEXTITEM, TVM_MAPHTREEITEMTOACCID,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, GetWindowDpiAwarenessContext, LogicalToPhysicalPointForPerMonitorDPI,
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClientRect, GetWindowLongW, SendMessageTimeoutW, GA_PARENT, GWL_EXSTYLE,
    GWL_STYLE, LB_GETCOUNT, LB_GETTOPINDEX, LB_SETTOPINDEX, OBJID_CLIENT, SBM_GETSCROLLINFO,
    SCROLLINFO, SIF_RANGE, SMTO_ABORTIFHUNG, WS_EX_LAYOUTRTL,
};
use winuse_common::{Checked, ControlState, ElementNode, Rect, RowCell};

use super::collect::{describe, Questions, HEAD, IS_CLOSED, IS_OPEN, SMALLEST};
use super::columns::{cut_short, Columns};
use crate::dpi::{get_root_window_hwnd, is_window_answering, read_window_class, windows_inside};

/// How long a list may take to answer one message.
pub(super) const ANSWER_LIMIT_MS: u32 = 300;
/// A plain list is quick for UI Automation. It takes this many lines until that can be felt.
const MANY_LINES: usize = 200;
/// The same for the rows of a table. For fewer of them one question for everything takes less
/// time than one for each row that shows.
const MANY_ROWS: i32 = 150;
/// More rows than any screen shows.
const MOST_SHOWN: usize = 2_000;
/// Of so many rows that do not lie in the order of their numbers, each one is asked where it is.
const FEW_ROWS: isize = 500;
/// The longest name of a row that the older interface tells, in the units of Windows.
const NAME_MAX: usize = 255;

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

pub(super) fn window(hwnd: isize) -> HWND {
    HWND(hwnd as *mut std::ffi::c_void)
}

fn class_of(hwnd: isize) -> String {
    // SAFETY: a window that is gone has no class.
    unsafe { read_window_class(window(hwnd)) }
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

/// Send a window a message. `None` when there is no answer in time.
pub(super) fn ask(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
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
        let object = Told::of(object_of(hwnd, Kind::Table)?);
        // SAFETY: a call to a program that may be gone, which is an error.
        let rows = unsafe { object.object.accChildCount() }.ok()?;
        Some(object.role() == ROLE_TABLE && rows > MANY_ROWS)
    });
    many.unwrap_or(false)
}

/// A list as the older interface knows it. For most of them that is what Windows itself says about
/// the class. The programs of .NET since version 5 answer for their lists and trees themselves,
/// and take groups and the first branches for rows, forget the ticks and tell no columns.
fn object_of(hwnd: isize, kind: Kind) -> Option<IAccessible> {
    match kind {
        Kind::Columns => return object_of_class(hwnd, w!("SysListView32")),
        Kind::Tree => return object_of_class(hwnd, w!("SysTreeView32")),
        Kind::Lines | Kind::Table => {}
    }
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

/// What Windows itself says about a window of this class, whatever its program calls it.
pub(super) fn object_of_class(hwnd: isize, class: PCWSTR) -> Option<IAccessible> {
    let mut object: Option<IAccessible> = None;
    // SAFETY: fills in the pointer with an object of this interface.
    unsafe {
        CreateStdAccessibleProxyW(
            window(hwnd),
            class,
            OBJID_CLIENT.0,
            &IAccessible::IID,
            std::ptr::from_mut(&mut object).cast(),
        )
        .ok()?;
    }
    object
}

impl List {
    /// The window as a list, when it is one that must not be asked as a whole. An error when it
    /// does not answer.
    fn at(hwnd: isize, all: &[isize]) -> Result<Option<Self>, Silent> {
        let Some(kind) = kind_of(&class_of(hwnd)) else {
            return Ok(None);
        };
        let count = |message| ask(hwnd, message, 0, 0).ok_or(Silent);
        let takes_long = match kind {
            Kind::Columns => count(LVM_GETITEMCOUNT)? > 0,
            Kind::Tree => count(TVM_GETCOUNT)? > 0,
            Kind::Lines => count(LB_GETCOUNT)? > MANY_LINES,
            // Every other surface of Windows Forms is a window of this class, too.
            Kind::Table => scrolls_far(hwnd, all) && has_many_rows(hwnd),
        };
        Ok(takes_long.then_some(Self { hwnd, kind }))
    }

    /// The lists in a window, and the window itself when it is one.
    pub fn all_in(hwnd: isize) -> Vec<Self> {
        Self::all_of(hwnd, &windows_inside(hwnd)).0
    }

    /// The same when the windows inside of it are known, and those that do not answer.
    pub fn all_of(hwnd: isize, windows: &[isize]) -> (Vec<Self>, Vec<isize>) {
        let (mut lists, mut silent) = (Vec::new(), Vec::new());
        for &hwnd in windows.iter().chain([&hwnd]) {
            match Self::at(hwnd, windows) {
                Ok(list) => lists.extend(list),
                Err(Silent) => silent.push(hwnd),
            }
        }
        (lists, silent)
    }

    /// The list that a combo box of Windows opens. It is a window of its own, which is there all
    /// the time.
    pub fn of_combo_box(hwnd: isize) -> Option<Self> {
        let mut about = COMBOBOXINFO {
            cbSize: std::mem::size_of::<COMBOBOXINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: fills in the structure; any other window is an error.
        unsafe { GetComboBoxInfo(window(hwnd), &mut about) }.ok()?;
        let hwnd = about.hwndList.0 as isize;
        (hwnd != 0).then_some(Self {
            hwnd,
            kind: Kind::Lines,
        })
    }

    /// How many lines a plain list has. `None` when its program does not answer.
    pub fn count_lines(self) -> Option<usize> {
        ask(self.hwnd, LB_GETCOUNT, 0, 0)
    }

    /// What the lines from `from` to `to` of a plain list say, as far as the time lasts. `None`
    /// when its program does not answer.
    pub fn lines(self, from: usize, to: usize, limit: Duration) -> Option<Vec<String>> {
        let until = Instant::now() + limit;
        on_its_own_thread(limit, move || {
            let list = Open::of(self)?;
            let mut lines = Vec::new();
            for at in from..to {
                if Instant::now() >= until {
                    break;
                }
                lines.push(list.by_number(at as isize)?.name().trim().to_string());
            }
            Some(lines)
        })
    }

    /// Bring a line of a plain list into view, and tell where it is then.
    pub fn bring(self, at: usize, limit: Duration) -> Option<ElementNode> {
        on_its_own_thread(limit, move || {
            let list = Open::of(self)?;
            let _pixels = ItsPixels::of(self.hwnd);
            let at = at as isize;
            let line = list.row(at)?;
            let is_shown = |place: Rect| place.intersection(list.shows) == Some(place);
            if !line.place().is_some_and(is_shown) {
                Row { list: self, at }.show();
            }
            let place = line.place()?.intersection(list.shows)?;
            Some(list.describe(at, &line, place))
        })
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

    /// The rows that can be seen, from the top: no more than `most`, and only those that contain
    /// `text` when there is one. Those of a table are told in any case.
    pub fn rows_on_screen(self, text: Option<&str>, most: usize, limit: Duration) -> Rows {
        let until = Instant::now() + limit;
        let text = text.map(str::to_lowercase);
        let rows = on_its_own_thread(limit, move || {
            let list = Open::of(self)?;
            match self.kind {
                Kind::Table => list.rows_of_table(until),
                _ => Some(list.rows(text.as_deref(), most.min(MOST_SHOWN), until)),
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

/// A window that does not answer.
#[derive(Debug)]
struct Silent;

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
        let mut at = RECT::default();
        // SAFETY: fills in the structure, and changes it as the two points that it has; a window
        // that is gone is an error.
        unsafe {
            GetClientRect(hwnd, &mut at).ok()?;
            // Both points at once: in a program that is written from the right to the left the
            // left edge of a window becomes the right one.
            let points = std::ptr::from_mut(&mut at).cast::<POINT>();
            MapWindowPoints(hwnd, None, std::slice::from_raw_parts_mut(points, 2));
        }
        Some(Rect::new(at.left, at.top, at.right, at.bottom))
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

/// Where a row is.
#[derive(Clone, Copy)]
struct Place {
    whole: Rect,
    /// The part of it that can be seen.
    seen: Rect,
}

/// The list as the older interface knows it.
struct Open {
    list: List,
    object: IAccessible,
    /// The part of it that shows, in the pixels of its program.
    shows: Rect,
    /// Its rows are objects of their own, and not numbers.
    has_objects: bool,
    /// How a list with columns shows its rows.
    view: Option<u32>,
    columns: Option<Columns>,
    /// Whether there is a box to tick in front of its rows. Only a tree can have some with one
    /// and some without.
    has_boxes: OnceCell<bool>,
}

impl Open {
    fn of(list: List) -> Option<Self> {
        let _pixels = ItsPixels::of(list.hwnd);
        let object = object_of(list.hwnd, list.kind)?;
        // SAFETY: a call to a program that may be gone, which is an error.
        let has_objects = list.kind == Kind::Lines
            && unsafe { object.get_accChild(&VARIANT::from(1i32)) }.is_ok();
        let view = (list.kind == Kind::Columns).then(|| view_of(list.hwnd));
        let has_columns = matches!(view, Some(LV_VIEW_DETAILS | LV_VIEW_TILE));
        Some(Self {
            shows: part_that_shows(list.hwnd)?,
            columns: has_columns.then(|| Columns::of(list.hwnd)).flatten(),
            has_boxes: OnceCell::new(),
            view,
            has_objects,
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
            || (matches!(self.view, Some(LV_VIEW_DETAILS | LV_VIEW_LIST))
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
            Kind::Columns => Box::new(count(LVM_GETTOPINDEX)..count(LVM_GETITEMCOUNT)),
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
        Some(Told::numbered(&self.object, number))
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

    /// Where a row is, when it can be seen.
    fn in_sight(&self, row: &Told) -> Option<Place> {
        let whole = row.place()?;
        let seen = whole.intersection(self.shows)?;
        let can_be_hit = seen.width() >= SMALLEST && seen.height() >= SMALLEST;
        can_be_hit.then_some(Place { whole, seen })
    }

    /// The rows that can be seen: those that contain `text`, and at most `most`.
    fn rows(&self, text: Option<&str>, most: usize, until: Instant) -> Rows {
        let _pixels = ItsPixels::of(self.list.hwnd);
        let (seen, mut all) = match self.is_in_order() {
            true => self.seen_from_the_top(until),
            false => self.seen_anywhere(until),
        };
        let mut rows = Vec::new();
        for (at, place) in seen {
            if rows.len() >= most || Instant::now() >= until {
                all = false;
                break;
            }
            let Some(row) = self.row(at) else {
                continue;
            };
            if text.is_none_or(|text| self.says(at, &row, text)) {
                let target = self.where_it_is_hit(at, &row, place);
                rows.push(self.describe(at, &row, target));
            }
        }
        Rows::These { rows, all }
    }

    /// Which rows can be seen when they lie in the order of their numbers. False when some may be
    /// missing.
    fn seen_from_the_top(&self, until: Instant) -> (Vec<(isize, Place)>, bool) {
        let mut seen = Vec::new();
        for at in self.rows_from_the_top() {
            if Instant::now() >= until {
                return (seen, false);
            }
            let Some(row) = self.row(at) else {
                continue;
            };
            match self.in_sight(&row) {
                Some(place) => seen.push((at, place)),
                None if seen.is_empty() => {}
                None => break,
            }
        }
        (seen, true)
    }

    /// The same for a list that shows them as icons or in groups, as one reads them.
    fn seen_anywhere(&self, until: Instant) -> (Vec<(isize, Place)>, bool) {
        let count = self.ask(LVM_GETITEMCOUNT, 0, 0).unwrap_or(0) as isize;
        let mut known: HashMap<isize, Option<Place>> = HashMap::new();
        let mut look = |at: isize| {
            let place = || self.in_sight(&self.by_number(at)?);
            let is_new = (0..count).contains(&at) && !known.contains_key(&at);
            is_new.then(|| *known.entry(at).or_insert_with(place))?
        };
        if count <= FEW_ROWS {
            for at in 0..count {
                look(at);
            }
        } else {
            let mut found: Vec<Rect> = Vec::new();
            let has_gaps = !self.is_filled_in_order();
            for (x, y) in self.points() {
                let is_enough = !found.is_empty() && !has_gaps;
                if is_enough || Instant::now() >= until || found.len() >= MOST_SHOWN {
                    break;
                }
                if found.iter().rev().any(|seen| seen.contains(x, y)) {
                    continue;
                }
                // What is beside one that can be seen is mostly there, too, and no point may
                // have hit it.
                let mut next: Vec<isize> = self.hit(x, y).into_iter().collect();
                while let Some(at) = next.pop() {
                    if let Some(place) = look(at) {
                        found.push(place.seen);
                        next.extend([at - 1, at + 1]);
                    }
                }
            }
        }
        let seen = known
            .into_iter()
            .filter_map(|(at, place)| Some((at, place?)));
        let mut seen: Vec<_> = seen.collect();
        seen.sort_by_key(|&(at, place)| (place.whole.top, place.whole.left, at));
        (seen, Instant::now() < until)
    }

    /// Whether a list of icons puts one behind the other by itself, so that all numbers between
    /// two that can be seen can be seen as well.
    fn is_filled_in_order(&self) -> bool {
        // SAFETY: a plain call.
        let style = unsafe { GetWindowLongW(window(self.list.hwnd), GWL_STYLE) } as u32;
        style & (LVS_AUTOARRANGE | LVS_OWNERDATA) != 0
            && self.ask(LVM_ISGROUPVIEWENABLED, 0, 0).unwrap_or(1) == 0
    }

    /// Points all over the list, so close together that each row is hit by one of them.
    fn points(&self) -> impl Iterator<Item = (i32, i32)> {
        /// A row is hit on its name only, and that begins somewhere here.
        const NAMES_BEGIN: i32 = 240;
        let is_small = usize::from(self.view == Some(LV_VIEW_SMALLICON));
        let apart = self.ask(LVM_GETITEMSPACING, is_small, 0).unwrap_or(0);
        let apart = |bits: usize| ((apart >> bits) & 0xFFFF) as i32 / 2;
        let shows = self.shows;
        let (across, down, right) = match self.view {
            Some(LV_VIEW_DETAILS) => (20, 8, shows.right.min(shows.left + NAMES_BEGIN)),
            _ => (apart(0).clamp(16, 100), apart(16).clamp(8, 60), shows.right),
        };
        let lines = (shows.top + down / 2..shows.bottom).step_by(down as usize);
        lines.flat_map(move |y| {
            let line = (shows.left + across / 2..right).step_by(across as usize);
            line.map(move |x| (x, y))
        })
    }

    /// The row that a click at this point is for.
    fn hit(&self, x: i32, y: i32) -> Option<isize> {
        // SAFETY: a call to a program that may be gone, which is an error.
        let hit = unsafe { self.object.accHitTest(x, y) }.ok()?;
        let number = i32::try_from(&hit).ok().filter(|&number| number > 0)?;
        Some(number as isize - 1)
    }

    /// The part of a row that takes a click. In most lists with columns that is the name only, and
    /// the middle of the row lies in another column. A tile is wider than what is in it.
    fn where_it_is_hit(&self, at: isize, row: &Told, place: Place) -> Rect {
        /// The whole of it, what is on the left or at the top, and the corner between them.
        const PARTS: [(i32, i32); 5] = [(1, 1), (2, 1), (4, 1), (1, 2), (2, 2)];
        let is_whole_row = || {
            let style = self.ask(LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0).unwrap_or(0);
            self.view == Some(LV_VIEW_DETAILS) && style & LVS_EX_FULLROWSELECT as usize != 0
        };
        let Place { whole, seen } = place;
        match self.view {
            None => return seen,
            // The older interface says that these are hit everywhere, which is not so.
            Some(LV_VIEW_DETAILS | LV_VIEW_LIST) if !is_whole_row() => {
                let all = (0, whole.width());
                let names = self.columns.as_ref().map_or(all, |columns| columns.names);
                let name = self.place_of_name(names, &row.name(), whole);
                let can_be_hit = |name: &Rect| name.width() >= SMALLEST;
                return name.intersection(seen).filter(can_be_hit).unwrap_or(seen);
            }
            Some(LV_VIEW_DETAILS) => return seen,
            Some(_) => {}
        }
        let part = |(across, down): (i32, i32)| {
            let (right, bottom) = (seen.width() / across, seen.height() / down);
            Rect::new(seen.left, seen.top, seen.left + right, seen.top + bottom)
        };
        let is_hit = |part: &Rect| {
            let (x, y) = part.center();
            self.hit(x, y) == Some(at)
        };
        PARTS.into_iter().map(part).find(is_hit).unwrap_or(seen)
    }

    /// Where the name of a row stands, whose column begins at `names` in the row and has that
    /// width. Its picture belongs to it; a box to tick stands before both, and is not meant.
    fn place_of_name(&self, names: (i32, i32), name: &str, row: Rect) -> Rect {
        // SAFETY: plain calls; a window that is gone has neither.
        let (style, dpi) = unsafe {
            (
                GetWindowLongW(window(self.list.hwnd), GWL_EXSTYLE) as u32,
                GetDpiForWindow(window(self.list.hwnd)).max(96),
            )
        };
        let has = |pictures: u32| {
            self.ask(LVM_GETIMAGELIST, pictures as usize, 0)
                .unwrap_or(0)
                != 0
        };
        let (from, to) = about_the_name(
            has(LVSIL_STATE),
            has(LVSIL_SMALL),
            name.chars().count(),
            |pixels| pixels * dpi as i32 / 96,
        );
        let (from, to) = (
            names.0 + from,
            names.0 + to.min(names.1.max(from + SMALLEST)),
        );
        match style & WS_EX_LAYOUTRTL.0 != 0 {
            true => Rect::new(row.right - to, row.top, row.right - from, row.bottom),
            false => Rect::new(row.left + from, row.top, row.left + to, row.bottom),
        }
    }

    /// The rows that contain `text`. First only their names are looked at, which is quick, and
    /// only when none fits, the other columns.
    fn search(&self, text: &str, until: Instant) -> Vec<(Row, ElementNode)> {
        let _pixels = ItsPixels::of(self.list.hwnd);
        let by_name = self.rows_where(text, until, |at| Some(vec![self.by_number(at)?.name()]));
        if !by_name.is_empty() || self.columns.is_none() {
            return by_name;
        }
        self.rows_where(text, until, |at| {
            Some(self.columns_with(at, &self.by_number(at)?, text))
        })
    }

    /// Whether the name or another column of a row contains `text`.
    fn says(&self, at: isize, row: &Told, text: &str) -> bool {
        let has = |said: &String| said.to_lowercase().contains(text);
        has(&row.name())
            || (self.columns.is_some() && self.columns_with(at, row, text).iter().any(has))
    }

    /// What stands in the other columns of a row, when `text` can be among it.
    fn columns_with(&self, at: isize, row: &Told, text: &str) -> Vec<String> {
        let told = row.columns();
        // To take a row apart takes longer than to see that the text is not in there.
        match Columns::may_be_cut(&told) || told.to_lowercase().contains(text) {
            true => self
                .cells(at, &told)
                .into_iter()
                .map(|cell| cell.text)
                .collect(),
            false => Vec::new(),
        }
    }

    /// The rows for which one of the texts that `says` tells contains `text`, up to the first one
    /// that is exactly that.
    fn rows_where(
        &self,
        text: &str,
        until: Instant,
        says: impl Fn(isize) -> Option<Vec<String>>,
    ) -> Vec<(Row, ElementNode)> {
        const MOST_FOUND: usize = 50;
        let mut found = Vec::new();
        for at in self.all() {
            if found.len() >= MOST_FOUND || Instant::now() >= until {
                break;
            }
            let told = says(at).unwrap_or_default();
            let told: Vec<_> = told.iter().map(|told| told.trim().to_lowercase()).collect();
            if !told.iter().any(|told| told.contains(text)) {
                continue;
            }
            let Some(row) = self.row(at) else {
                continue;
            };
            let place = row.place().unwrap_or_default();
            let which = Row {
                list: self.list,
                at,
            };
            found.push((which, self.describe(at, &row, place)));
            if told.iter().any(|told| told == text) {
                break;
            }
        }
        found
    }

    /// What stands in the other columns of a row, of which `told` is what is known.
    fn cells(&self, at: isize, told: &str) -> Vec<RowCell> {
        let columns = self.columns.as_ref();
        columns.map_or_else(Vec::new, |columns| columns.cells(at, told))
    }

    /// A row as an answer describes it. `place` is in the pixels of its program.
    fn describe(&self, at: isize, row: &Told, place: Rect) -> ElementNode {
        let place = on_the_screen(self.list.hwnd, place);
        let state = row.state();
        let has = |bit: u32| state & bit != 0;
        // A list and a tree can have a box in front of each row. A click on the row does not
        // tick it, so the row is not called a box.
        let ask = || row.role() == ROLE_CHECK_BOX;
        let has_box = match self.list.kind {
            Kind::Tree => ask(),
            _ => *self.has_boxes.get_or_init(ask),
        };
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
        let mut name = row.name();
        if name.encode_utf16().count() >= NAME_MAX && self.list.kind != Kind::Lines {
            name = cut_short(&name);
        }
        ElementNode {
            name: name.trim().to_string(),
            control_type: kind.to_string(),
            cells: match self.columns.is_some() {
                true => self.cells(at, &row.columns()),
                false => Vec::new(),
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
            let mut rows: Vec<Vec<ElementNode>> = Vec::new();
            let mut all = true;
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
                    all = false;
                    break;
                };
                let cells = (0..cells.Length().unwrap_or(0)).map(|n| cells.GetElement(n));
                let cells = cells.filter_map(|cell| describe(&cell.ok()?, window));
                rows.push(cells.collect());
            }
            // It has more rows than fit into it, so some of them have to be there.
            all &= rows.iter().any(|row| !is_heads(row));
            let rows = without_heads_of_rows(rows);
            Some(Rows::These { rows, all })
        }
    }

    /// The row of a table at this height, and where the next one begins.
    fn row_of_table_at(&self, y: i32) -> Option<(IAccessible, i32)> {
        let _pixels = ItsPixels::of(self.list.hwnd);
        // The scroll bar stands on the left when the program is written from the right.
        let edges = [self.shows.left + 3, self.shows.right - 3];
        edges.into_iter().find_map(|x| self.row_of_table_near(x, y))
    }

    fn row_of_table_near(&self, x: i32, y: i32) -> Option<(IAccessible, i32)> {
        // SAFETY: calls to a program that may be gone, which are errors.
        let cell = unsafe { self.object.accHitTest(x, y) };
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
pub(super) struct Told {
    object: IAccessible,
    number: i32,
}

impl Told {
    fn of(object: IAccessible) -> Self {
        Self { object, number: 0 }
    }

    pub fn numbered(object: &IAccessible, number: i32) -> Self {
        let object = object.clone();
        Self { object, number }
    }

    fn which(&self) -> VARIANT {
        VARIANT::from(self.number)
    }

    pub fn name(&self) -> String {
        // SAFETY: a call to a program that may be gone, which is an error.
        text(unsafe { self.object.get_accName(&self.which()) })
    }

    /// What stands in the other columns of a list, see `columns`.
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

/// Whether these are the heads of the columns, and not a row with cells.
fn is_heads(row: &[ElementNode]) -> bool {
    row.iter().all(|cell| cell.control_type == HEAD)
}

/// The cells of a table, and the heads of its columns. The head of a row only counts the rows, and
/// stands in the corner of the table above the first one as well.
fn without_heads_of_rows(rows: Vec<Vec<ElementNode>>) -> Vec<ElementNode> {
    let is_head = |cell: &ElementNode| cell.control_type == HEAD;
    let rows_have_heads = rows
        .iter()
        .any(|row| !is_heads(row) && row.iter().any(is_head));
    let kept = rows.into_iter().flat_map(|mut row| {
        if !is_heads(&row) {
            row.retain(|cell| !is_head(cell));
        } else if rows_have_heads && !row.is_empty() {
            row.remove(0);
        }
        row
    });
    kept.collect()
}

/// Where a name is that has so many letters, with the picture before it: from where to where in
/// its column. It is not known how wide it is, so this is no more than it can be, and a click in
/// the middle hits it for certain.
fn about_the_name(
    has_box: bool,
    has_picture: bool,
    letters: usize,
    scaled: impl Fn(i32) -> i32,
) -> (i32, i32) {
    /// A box or a small picture, and the gap behind it or before the first letter.
    const PICTURE: i32 = 16;
    const GAP: i32 = 4;
    /// The narrowest letters have a little more than half of this.
    const LETTER: i32 = 5;
    /// The middle of so many letters and a picture is not in the gap between them.
    const SOME: usize = 7;
    let from = if has_box { PICTURE + GAP } else { 0 };
    let name = GAP + (letters.min(200) as i32 * LETTER).max(3 * GAP);
    let to = match has_picture {
        true if letters < SOME => PICTURE,
        true => PICTURE + GAP + name,
        false => name,
    };
    (scaled(from), scaled(from + to))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a table that is written from the right, nothing but their order tells which heads are
    /// those of rows: Windows Forms says that they stand on the other side.
    #[test]
    fn of_the_heads_of_a_table_only_those_of_columns_are_told() {
        let row = |cells: &[&str]| -> Vec<ElementNode> {
            let cell = |cell: &&str| ElementNode {
                name: cell.trim_start_matches('#').into(),
                control_type: if cell.starts_with('#') { HEAD } else { "Edit" }.into(),
                ..ElementNode::default()
            };
            cells.iter().map(cell).collect()
        };
        let names = |rows: Vec<Vec<ElementNode>>| -> Vec<String> {
            let rows = without_heads_of_rows(rows);
            rows.into_iter().map(|cell| cell.name).collect()
        };
        let heads = row(&["#corner", "#Person", "#City"]);
        let first = row(&["#0", "Miller", "Bonn"]);
        assert_eq!(
            names(vec![heads.clone(), first, row(&["#1", "Smith", "Ulm"])]),
            ["Person", "City", "Miller", "Bonn", "Smith", "Ulm"]
        );
        let without = vec![heads[1..].to_vec(), row(&["Miller", "Bonn"])];
        assert_eq!(names(without), ["Person", "City", "Miller", "Bonn"]);
        assert_eq!(names(vec![vec![]]), Vec::<String>::new());
    }

    /// The middle of the column lay behind a short name, and the click chose nothing.
    #[test]
    fn the_middle_of_a_name_is_on_the_name() {
        let middle = |has_box: bool, has_picture: bool, letters: usize| {
            let (from, to) = about_the_name(has_box, has_picture, letters, |pixels| pixels);
            (from + to) / 2
        };
        // One narrow letter is three pixels wide, and stands four pixels behind the edge.
        for letters in [2, 5, 30, 90] {
            let (from, to) = (4, 4 + 3 * letters as i32);
            assert!(
                (from..to).contains(&middle(false, false, letters)),
                "{letters}"
            );
        }
        assert_eq!(middle(false, false, 1), 8);
        // On the picture or on the name behind it, and never on the box.
        for letters in [1, 3, 6, 7, 30] {
            let (picture, name) = (20..36, 44..44 + 3 * letters as i32);
            let middle = middle(true, true, letters);
            let is_hit = picture.contains(&middle) || name.contains(&middle);
            assert!(is_hit, "{letters}: {middle}");
        }
        assert_eq!(about_the_name(true, false, 4, |pixels| pixels * 2).0, 40);
    }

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
