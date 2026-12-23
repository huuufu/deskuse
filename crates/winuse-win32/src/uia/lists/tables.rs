//! The rows of a table of Windows Forms.
//!
//! UI Automation takes 20 to 400 ms for one row, so the table itself is asked. It tells what is
//! in a whole row with one question, and as quickly where a row is that can be seen. What a row or
//! a cell is called takes longer the further down it is: since version 5 .NET counts the rows above
//! it for that. So only a few names are asked for, and the others are made from them.
//!
//! Where a row is that cannot be seen is never asked. Newer versions do not tell, and the .NET
//! Framework works it out from every row in between, one inside of the other: with ten thousand of
//! them the program is gone, because its stack is full. So the table is moved by its scroll bar,
//! which counts in pixels, until the row can be seen.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use windows::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, SBM_SETSCROLLINFO, SBS_VERT, SB_ENDSCROLL, SB_THUMBTRACK, SIF_POS, WM_HSCROLL,
    WM_VSCROLL, WS_EX_RTLREADING,
};

use super::*;
use crate::behind::keyboard_focus_in;
use crate::dpi::foreground_window;
use crate::uia::collect::{kept, what_it_is, NOTHING, OF_A_TABLE};

/// Rows can have different heights, so the way to one of them is found step by step.
const TRIES: usize = 6;
/// A table with more pixels than this has some hundred rows. As many of them between a row and
/// those that can be seen are no danger, see above.
const FAR: i32 = 6_000;
/// What a cell with a picture is called. Its program says of the picture only what class it has.
const PICTURE: &str = "Image";

/// A scroll bar of a table. It is a window of its own.
struct ScrollBar {
    hwnd: isize,
    table: isize,
    is_upright: bool,
}

impl ScrollBar {
    fn of(table: isize, is_upright: bool) -> Option<Self> {
        let is_it = |&bar: &isize| {
            // SAFETY: plain calls; a window that is gone has no style.
            let (shows, style) = unsafe {
                (
                    IsWindowVisible(window(bar)).as_bool(),
                    GetWindowLongW(window(bar), GWL_STYLE),
                )
            };
            is_scroll_bar(bar)
                && is_right_inside(bar, table)
                && shows
                && (style & SBS_VERT != 0) == is_upright
        };
        let hwnd = windows_inside(table).into_iter().find(is_it)?;
        Some(Self {
            hwnd,
            table,
            is_upright,
        })
    }

    fn about(&self) -> SCROLLINFO {
        about_bar(self.hwnd, SIF_ALL)
    }

    /// The last place that it can stand at.
    fn last(&self) -> i32 {
        let about = self.about();
        (about.nMax + 1).saturating_sub_unsigned(about.nPage)
    }

    /// Move the table as if somebody had pulled the bar to a place. It takes the place from the
    /// bar, and not from the message.
    fn go_to(&self, to: i32) {
        let mut place = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_POS,
            nPos: to.min(self.last()).max(0),
            ..Default::default()
        };
        let pulled = match self.is_upright {
            true => WM_VSCROLL,
            false => WM_HSCROLL,
        };
        ask(self.hwnd, SBM_SETSCROLLINFO, 1, &raw mut place as isize);
        for what in [SB_THUMBTRACK, SB_ENDSCROLL] {
            ask(self.table, pulled, what.0 as usize, self.hwnd);
        }
    }
}

/// A column of a table, by its cell in the first row.
#[derive(Debug, Clone, PartialEq)]
struct Column {
    /// Which object this cell is in its row.
    number: i32,
    /// What it is called.
    name: String,
}

/// The first row of a table: what its cells are called, and so those of all others.
#[derive(Debug)]
struct Sample {
    /// What this row counts as, in the names of its cells.
    row: String,
    columns: Vec<Column>,
}

impl Sample {
    /// The row that is meant when `text` is what a cell can be called: "Name Row 12". A number
    /// alone rather stands in a cell.
    fn row_in(&self, text: &str) -> Option<i32> {
        let is_number = |c: char| c.is_ascii_digit();
        let end = text.trim_end_matches(|c| !is_number(c));
        let before = end.trim_end_matches(is_number);
        let mut names = self.columns.iter().map(|column| column.name.to_lowercase());
        let can_be = !before.is_empty() && names.any(|name| name.contains(before));
        end[before.len()..].parse().ok().filter(|_| can_be)
    }

    /// What stands in the cells of a row, of which the table has told `value`. `None` when that
    /// cannot be taken apart: a cell can have the sign between two of them in it.
    fn texts_in<'a>(&self, value: &'a str) -> Option<Vec<&'a str>> {
        let texts: Vec<&str> = value.split(';').collect();
        (texts.len() == self.columns.len()).then_some(texts)
    }

    /// What the cell of a column is called in the row with this number.
    fn name_in(&self, column: &Column, row: &str) -> String {
        called_in(&column.name, &self.row, row)
    }
}

/// The number at the end of what a row is called: "Row 12".
fn number_of(row: &str) -> &str {
    let end = row.trim_end();
    let name = end.trim_end_matches(|c: char| c.is_ascii_digit());
    &end[name.len()..]
}

/// What a cell with this name in the row `here` is called in the row `there`. The number of the row
/// stands behind the head of the column, which may have one, too.
fn called_in(name: &str, here: &str, there: &str) -> String {
    match name.rfind(here).filter(|_| !here.is_empty()) {
        Some(at) => format!("{}{there}{}", &name[..at], &name[at + here.len()..]),
        None => name.to_string(),
    }
}

/// A cell in which `text` stands, in a column whose cells are like `kind`.
fn cell_with(kind: ElementNode, name: String, text: &str) -> ElementNode {
    let checked = match (kind.control_type.as_str(), text) {
        ("CheckBox", "True" | "Checked") => Some(Checked::Yes),
        ("CheckBox", "False" | "Unchecked") => Some(Checked::No),
        ("CheckBox", "Indeterminate") => Some(Checked::Partly),
        _ => None,
    };
    let is_text = checked.is_none() && kind.control_type != PICTURE;
    ElementNode {
        name,
        value: kept(text).filter(|_| is_text),
        state: ControlState {
            checked,
            ..kind.state
        },
        ..kind
    }
}

/// A row or a column that can be seen, and from where to where it goes on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part {
    number: i32,
    begins: i32,
    ends: i32,
}

/// The parts of a table between two places. `place` tells where the one with a number is, and is
/// asked for `first`, when that is known to be there, and for one that comes right after another.
/// `hit` tells which one is at a place, and where. False when some are missing.
fn one_after_the_other(
    (from, to): (i32, i32),
    first: Option<i32>,
    place: impl Fn(i32) -> Option<Part>,
    hit: impl Fn(i32) -> Option<Part>,
    until: Instant,
) -> (Vec<Part>, bool) {
    let mut parts: Vec<Part> = Vec::new();
    let (mut at, mut next) = (from, first);
    while at < to {
        if Instant::now() >= until {
            return (parts, false);
        }
        let follows = next.and_then(&place);
        let follows = follows.filter(|part| part.begins == at && part.ends > at);
        let found = follows.map(|part| (at, part));
        let Some((begins, part)) = found.or_else(|| beside(at, parts.is_empty(), &hit)) else {
            break;
        };
        // Some columns stay at the edge while the others are scrolled. The .NET Framework tells the
        // place that they had among the others.
        let ends = match (part.begins..part.ends).contains(&(begins + 1)) {
            true => part.ends,
            false => begins + (part.ends - part.begins).max(1),
        };
        parts.push(Part {
            begins,
            ends,
            ..part
        });
        (at, next) = (ends, Some(part.number + 1));
    }
    (parts, true)
}

/// What begins at a place, and where exactly: there can be a line before the first of them.
fn beside<T>(at: i32, is_first: bool, hit: impl Fn(i32) -> Option<T>) -> Option<(i32, T)> {
    const LINE: i32 = 3;
    let next = at + 1;
    let last = next + if is_first { LINE } else { 0 };
    let found = (next..=last).find_map(|place| Some((place, hit(place)?)));
    found.map(|(place, found)| (if place == next { at } else { place }, found))
}

/// Where something ends that begins at `from`, and goes to `to` at the most.
fn end_of(from: i32, to: i32, is_part_of_it: impl Fn(i32) -> bool) -> i32 {
    let (mut inside, mut step) = (from, 8);
    let mut outside = loop {
        let at = inside + step;
        if at >= to || !is_part_of_it(at) {
            break at.min(to);
        }
        (inside, step) = (at, step * 2);
    };
    while outside - inside > 1 {
        let middle = inside + (outside - inside) / 2;
        match is_part_of_it(middle) {
            true => inside = middle,
            false => outside = middle,
        }
    }
    outside
}

/// How far a table has to be scrolled until its part `wanted` can be seen in full: in the pixels
/// of the screen, when each part takes `size` of them on average. `None` when it can be seen.
fn way_to(wanted: i32, parts: &[Part], size: i32) -> Option<i32> {
    let is_behind = |pair: &[Part]| pair[1].number != pair[0].number + 1;
    // Those before the last gap stay where they are.
    let gap = parts.windows(2).rposition(is_behind);
    let scrolled = &parts[gap.map_or(0, |gap| gap + 1)..];
    let (first, last) = (scrolled.first()?, scrolled.last()?);
    let middle = (first.begins + last.ends) / 2;
    let Some(at) = parts.iter().position(|part| part.number == wanted) else {
        let here = scrolled.iter().find(|part| part.ends > middle)?;
        return Some((wanted - here.number).saturating_mul(size));
    };
    let is_whole = |part: &Part| part != first && part != last;
    let part = parts[at];
    let stays = gap.is_some_and(|gap| at <= gap);
    (!stays && !is_whole(&part)).then(|| (part.begins + part.ends) / 2 - middle)
}

/// The first of some rows whose number is not less than `wanted`. The numbers go up from row to
/// row, and mostly by one: those of rows that are hidden are missing.
fn first_from(wanted: i32, rows: Range<i32>, number_at: impl Fn(i32) -> i32) -> i32 {
    let (mut from, mut to) = (rows.start, rows.end);
    let mut at = from;
    let mut is_halved = false;
    while from < to {
        let number = number_at(at);
        match number.cmp(&wanted) {
            std::cmp::Ordering::Equal => return at,
            std::cmp::Ordering::Less => from = at + 1,
            std::cmp::Ordering::Greater => to = at,
        }
        // It is as far away as its number, when none is missing in between.
        at = at.saturating_add(wanted.saturating_sub(number));
        if is_halved || !(from..to).contains(&at) {
            at = from + (to - from) / 2;
        }
        is_halved = !is_halved;
    }
    from
}

impl Told {
    fn value(&self) -> String {
        // SAFETY: a call to a program that may be gone, which is an error.
        text(unsafe { self.object.get_accValue(&self.which()) })
    }

    /// One of the objects in it, which count from 1.
    fn child(&self, number: i32) -> Option<Self> {
        // SAFETY: as above.
        let child = unsafe { self.object.get_accChild(&VARIANT::from(number)) };
        Some(Self::of(child.ok()?.cast().ok()?))
    }
}

/// A table, and what holds for all of its rows.
struct Table<'a> {
    list: &'a Open,
    all: Told,
    /// Which of its objects are rows. The heads of the columns come before them, and the scroll
    /// bars after them.
    rows: Range<i32>,
    /// The first one.
    row: Told,
    upright: Option<ScrollBar>,
    sideways: Option<ScrollBar>,
    sample: Sample,
    /// Each row has a head of its own, which only counts them.
    rows_have_heads: bool,
    /// Whether its program is known to run on a newer .NET than the .NET Framework. There the
    /// numbers in the names count every row that is not hidden, so they are known without a
    /// question; the answer takes 7 ms for each thousand rows above. In the .NET Framework it
    /// comes at once, and the numbers of hidden rows are missing.
    is_newer: Cell<bool>,
    uia: IUIAutomation,
    /// What the cells of a column are, by its number. It takes 4 ms to find out for one, so this
    /// waits until somebody wants to know.
    kinds: RefCell<HashMap<i32, ElementNode>>,
}

impl<'a> Table<'a> {
    fn of(list: &'a Open) -> Option<Self> {
        let all = Told::of(list.object.clone());
        let has_heads = all.part(1).name() == all.part(1).value();
        let first = 1 + i32::from(has_heads);
        let bar = |is_upright: bool| ScrollBar::of(list.list.hwnd, is_upright);
        let (upright, sideways) = (bar(true), bar(false));
        let bars = i32::from(upright.is_some()) + i32::from(sideways.is_some());
        let rows = first..all.count() + 1 - bars;
        let row = all.child(first).filter(|_| !rows.is_empty())?;
        let mut rows_have_heads = false;
        let columns = (1..=row.count()).filter_map(|number| {
            let cell = row.part(number);
            let is_cell = cell.role() == ROLE_CELL;
            rows_have_heads |= !is_cell;
            is_cell.then(|| Column {
                number,
                name: cell.name().trim().to_string(),
            })
        });
        let columns: Vec<_> = columns.collect();
        // SAFETY: makes an object for this thread, which has been initialized for it.
        let uia = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) };
        (!columns.is_empty()).then_some(Self {
            list,
            rows,
            sample: Sample {
                row: number_of(&row.name()).to_string(),
                columns,
            },
            all,
            row,
            upright,
            sideways,
            rows_have_heads,
            is_newer: Cell::new(false),
            uia: uia.ok()?,
            kinds: RefCell::default(),
        })
    }

    /// What the cells of a column are, and what can be done with them.
    fn kind_of(&self, column: &Column) -> ElementNode {
        let ask = || {
            let cell = self.row.child(column.number)?;
            // SAFETY: on the thread that made this object. A program that is gone is an error.
            unsafe {
                what_it_is(
                    &self.uia,
                    &self.uia.ElementFromIAccessible(&cell.object, 0).ok()?,
                )
            }
        };
        let hwnd = get_root_window_hwnd(self.list.list.hwnd);
        let mut kinds = self.kinds.borrow_mut();
        let kind = kinds.entry(column.number).or_insert_with(|| {
            let mut kind = ask().unwrap_or_default();
            if !kind.is_interactive {
                // Often it is a button: a pen, a bin.
                kind.control_type = PICTURE.to_string();
                kind.is_interactive = true;
            }
            ElementNode {
                class_name: OF_A_TABLE.to_string(),
                hwnd,
                ..kind
            }
        });
        kind.clone()
    }

    /// What a row counts as in the names of its cells.
    fn number(&self, at: i32) -> Option<i32> {
        match self.is_newer.get() {
            true => Some(self.counted(at)),
            false => number_of(&self.all.part(at).name()).parse().ok(),
        }
    }

    /// The same when no row before it is hidden.
    fn counted(&self, at: i32) -> i32 {
        self.sample.row.parse().unwrap_or(0) + (at - self.rows.start)
    }

    /// The first row that counts as this much or more.
    fn row_from(&self, number: i32) -> i32 {
        first_from(number, self.rows.clone(), |at| {
            self.number(at).unwrap_or(-1)
        })
    }

    /// The numbers of the rows that can be seen.
    fn numbers(&self, rows: &[Part]) -> Vec<String> {
        let last = rows.last().map_or(self.rows.start, |row| row.number);
        let is_each = self.number(last) == Some(self.counted(last));
        let number = |row: &Part| {
            let counted = self.counted(row.number);
            match is_each {
                true => counted,
                false => self.number(row.number).unwrap_or(counted),
            }
        };
        rows.iter().map(|row| number(row).to_string()).collect()
    }

    /// A newer .NET does not tell where a row is that cannot be seen, and `rows` can be. The
    /// one above those that are scrolled is such a row. When there is none, it is one below them,
    /// but not the next one: the .NET Framework takes as many more for rows that can be seen as
    /// stay at the top.
    fn see_what_it_runs_on(&self, rows: &[Part]) {
        let follows = |pair: &&[Part]| pair[1].number == pair[0].number + 1;
        let Some(last) = rows.last().map(|row| row.number) else {
            return;
        };
        let scrolled = rows.windows(2).rev().take_while(follows).count() as i32;
        let mut hidden = [last - scrolled - 1, last + 1 + rows.len() as i32].into_iter();
        let place = hidden
            .find(|at| self.rows.contains(at))
            .and_then(|at| self.all.part(at).place());
        self.is_newer
            .set(place.is_some_and(|place| place.height() == 0));
    }

    /// Which row is at this height of the screen, and where. Not for those that stay at the top.
    fn row_at(&self, y: i32) -> Option<Part> {
        /// More rows than anybody lets stay at the top.
        const STAY: i32 = 50;
        let row = self.list.row_of_table_at(y)?;
        let (value, place) = (row.value(), row.place()?);
        // First what is in it: a guess can be far away, and must not be asked where it is then.
        let is_it = |at: &i32| {
            let there = self.all.part(*at);
            self.rows.contains(at) && there.value() == value && there.place() == Some(place)
        };
        // The scroll bar tells which one it is when all of them have the same height.
        let bar = self.upright.as_ref().map(ScrollBar::about);
        let (count, bar) = (self.rows.end - self.rows.start, bar.unwrap_or_default());
        let height = place.height().max(1);
        let is_even = bar.nMax % height == 0 && (0..STAY).contains(&(count - bar.nMax / height));
        let from_the_top = place.top - self.top_of_rows();
        let at = self.rows.start + (bar.nPos + from_the_top) / height;
        let at = Some(at).filter(|at| (is_even || bar.nMax == 0) && is_it(at));
        let at = at.or_else(|| {
            let at = self.row_from(number_of(&row.name()).parse().ok()?);
            Some(at).filter(is_it)
        });
        Some(Part {
            number: at?,
            begins: place.top,
            ends: place.bottom,
        })
    }

    /// Where the first row begins, below the heads of the columns.
    fn top_of_rows(&self) -> i32 {
        let heads = (self.rows.start > 1).then(|| self.all.part(1).place());
        heads
            .flatten()
            .map_or(self.list.shows.top, |heads| heads.bottom)
    }

    /// The rows that stay at the top while the others are scrolled. The .NET Framework tells the
    /// place that they would have among the others, so points are asked which row they hit.
    fn rows_that_stay(&self) -> Vec<Part> {
        let mut rows: Vec<Part> = Vec::new();
        let mut at = self.top_of_rows();
        for number in self.rows.clone() {
            let row = self.all.part(number);
            let (value, name) = (row.value(), row.name());
            // The name of a row further down takes longer.
            let is_it = |y: i32| {
                let hit = self.list.row_of_table_at(y);
                hit.is_some_and(|hit| hit.value() == value && hit.name() == name)
            };
            let hit = |y: i32| is_it(y).then_some(());
            let Some((begins, ())) = beside(at, rows.is_empty(), hit) else {
                break;
            };
            at = end_of(begins + 1, self.list.shows.bottom, is_it);
            rows.push(Part {
                number,
                begins,
                ends: at,
            });
        }
        rows
    }

    /// The rows that can be seen, from the top. False when some are missing.
    fn rows_in_sight(&self, until: Instant) -> (Vec<Part>, bool) {
        let place = |number: i32| {
            let is_row = self.rows.contains(&number);
            let place = is_row.then(|| self.all.part(number).place())??;
            Some(Part {
                number,
                begins: place.top,
                ends: place.bottom,
            })
        };
        let is_scrolled = self
            .upright
            .as_ref()
            .is_some_and(|bar| bar.about().nPos > 0);
        let (mut rows, first) = match is_scrolled {
            true => (self.rows_that_stay(), None),
            false => (Vec::new(), Some(self.rows.start)),
        };
        let begins = rows
            .last()
            .map_or_else(|| self.top_of_rows(), |row| row.ends);
        let edges = (begins, self.list.shows.bottom);
        let (others, all) = one_after_the_other(edges, first, place, |y| self.row_at(y), until);
        rows.extend(others);
        self.see_what_it_runs_on(&rows);
        (rows, all)
    }

    /// The columns that can be seen when these rows can be, by their numbers in the sample. In a
    /// table that is written from the right they are told as in a mirror.
    fn columns_in_sight(&self, rows: &[Part]) -> Option<Vec<Part>> {
        // The heads are always there. The last row is not one of those that stay.
        let (number, y) = match (self.all.part(1).place(), rows.last()) {
            (Some(heads), _) if self.rows.start > 1 => (1, heads.center().1),
            (_, row) => {
                let row = row?;
                let ends = row.ends.min(self.list.shows.bottom);
                (row.number, (row.begins + ends) / 2)
            }
        };
        let row = self.all.child(number)?;
        let mirrored = |place: Rect| match self.is_from_the_right() {
            true => Rect::new(-place.right, place.top, -place.left, place.bottom),
            false => place,
        };
        let place = |number: i32| {
            let column = self.sample.columns.get(usize::try_from(number).ok()?)?;
            let place = mirrored(row.part(column.number).place()?);
            Some(Part {
                number,
                begins: place.left,
                ends: place.right,
            })
        };
        let hit = |x: i32| {
            let x = if self.is_from_the_right() { -x } else { x };
            // SAFETY: a call to a program that may be gone, which is an error.
            let cell = unsafe { self.all.object.accHitTest(x, y) }.ok()?;
            let there = mirrored(Told::of(object_in(&cell)?).place()?);
            let is_there = |part: &Part| (part.begins, part.ends) == (there.left, there.right);
            let mut all = (0..self.sample.columns.len() as i32).filter_map(place);
            all.find(is_there)
        };
        let whole = mirrored(row.place()?);
        let head = self.rows_have_heads.then(|| row.part(1).place()).flatten();
        let begins = whole.left + head.map_or(0, |head| head.width());
        let edges = (begins, mirrored(self.list.shows).right);
        let is_scrolled = self.sideways.as_ref().is_some_and(|bar| {
            let about = bar.about();
            let first = if self.is_from_the_right() {
                bar.last()
            } else {
                0
            };
            about.nPos != first
        });
        let first = (!is_scrolled).then_some(0);
        let soon = Instant::now() + SHOWS_WITHIN;
        Some(one_after_the_other(edges, first, place, hit, soon).0)
    }

    fn is_from_the_right(&self) -> bool {
        // SAFETY: a plain call; a window that is gone has no style.
        let style = unsafe { GetWindowLongW(window(self.list.list.hwnd), GWL_EXSTYLE) } as u32;
        style & WS_EX_RTLREADING.0 != 0
    }

    /// The place on the screen where a row and a column cross, when enough of it can be seen.
    fn crossing(&self, row: Part, column: Part) -> Option<Rect> {
        let (left, right) = match self.is_from_the_right() {
            true => (-column.ends, -column.begins),
            false => (column.begins, column.ends),
        };
        let place = Rect::new(left, row.begins, right, row.ends);
        let seen = place.intersection(self.list.shows)?;
        let is_enough = seen.width() >= SMALLEST && seen.height() >= SMALLEST;
        is_enough.then(|| on_the_screen(self.list.list.hwnd, seen))
    }

    /// The heads of these columns.
    fn heads(&self, columns: &[Part]) -> Vec<ElementNode> {
        let Some(heads) = self.all.child(1).filter(|_| self.rows.start > 1) else {
            return Vec::new();
        };
        let Some(place) = heads.place() else {
            return Vec::new();
        };
        let row = Part {
            number: 1,
            begins: place.top,
            ends: place.bottom,
        };
        let hwnd = get_root_window_hwnd(self.list.list.hwnd);
        let head = |&part: &Part| {
            let rect = self.crossing(row, part)?;
            let column = self.sample.columns.get(part.number as usize)?;
            let name = heads.part(column.number).name().trim().to_string();
            Some(ElementNode {
                value: kept(&name),
                name,
                control_type: HEAD.to_string(),
                class_name: OF_A_TABLE.to_string(),
                rect,
                image_rect: rect,
                is_enabled: true,
                is_interactive: true,
                patterns: ["Invoke", "Value"].map(str::to_string).to_vec(),
                source: "uia".to_string(),
                hwnd,
                ..ElementNode::default()
            })
        };
        columns.iter().filter_map(head).collect()
    }

    /// What stands in the cells of a row, of which the table has told `value`, in the columns with
    /// these numbers.
    fn texts(&self, at: i32, value: &str, columns: impl Iterator<Item = usize>) -> Vec<String> {
        // The last row can be the one for a new entry, and says no more than that.
        let is_last = at + 1 == self.rows.end;
        let said = |text: &str| match text {
            NOTHING => String::new(),
            text => text.to_string(),
        };
        if let Some(texts) = self.sample.texts_in(value).filter(|_| !is_last) {
            return columns.map(|column| said(texts[column])).collect();
        }
        let row = self.all.child(at);
        let text = |column: usize| {
            let number = self.sample.columns[column].number;
            row.as_ref().map(|row| row.part(number).value())
        };
        columns
            .map(|column| said(&text(column).unwrap_or_default()))
            .collect()
    }

    /// The cells of a row, of which the table has told `value`, that say `text`.
    fn cells_that_say(&self, at: i32, value: &str, text: &str) -> Vec<(Row, ElementNode)> {
        let says = |said: &str| said.to_lowercase().contains(text);
        let row = self
            .number(at)
            .unwrap_or_else(|| self.counted(at))
            .to_string();
        let texts = self.texts(at, value, 0..self.sample.columns.len());
        let cells = self.sample.columns.iter().zip(texts);
        let cells = cells.filter_map(|(column, text)| {
            let name = self.sample.name_in(column, &row);
            if !says(&name) && !says(&text) {
                return None;
            }
            let which = Row {
                list: self.list.list,
                at: at as isize,
                cell: column.number,
            };
            Some((which, cell_with(self.kind_of(column), name, &text)))
        });
        cells.collect()
    }

    /// Move the table until one of `count` parts can be seen. `look` tells which ones can be seen
    /// now.
    fn bring(&self, bar: &ScrollBar, wanted: i32, count: i32, look: impl Fn() -> Vec<Part>) {
        let size = (bar.about().nMax / count.max(1)).max(1);
        for _ in 0..TRIES {
            let Some(by) = way_to(wanted, &look(), size) else {
                return;
            };
            let is_mirrored = !bar.is_upright && self.is_from_the_right();
            let stood = bar.about().nPos;
            bar.go_to(stood.saturating_add(if is_mirrored { -by } else { by }));
            // This is as far as it goes.
            if bar.about().nPos == stood {
                return;
            }
        }
    }
}

/// A table that is so long that not every row may be asked where it is.
fn long_table(hwnd: isize) -> Option<List> {
    let kind = kind_of(&class_of(hwnd)).filter(|&kind| kind == Kind::Table)?;
    let bar = ScrollBar::of(hwnd, true)?;
    (bar.about().nMax > FAR).then_some(List { hwnd, kind })
}

/// Move a table back to its beginning when a point is on one of the rows that stay at the top while
/// the others are scrolled. They remain where they are, and can be asked for everything then. In
/// the .NET Framework the question where they are would end the program otherwise.
pub(in crate::uia) fn bring_back_for(hwnd: isize, point: (i32, i32)) {
    let Some(list) = long_table(hwnd) else {
        return;
    };
    on_its_own_thread(SHOWS_WITHIN, move || {
        let list = Open::of(list)?;
        let _pixels = ItsPixels::of(hwnd);
        let table = Table::of(&list)?;
        let bar = table
            .upright
            .as_ref()
            .filter(|bar| bar.about().nPos > FAR)?;
        let (_, y) = in_its_pixels(hwnd, point);
        let stays = |row: &Part| (row.begins..row.ends).contains(&y);
        table.rows_that_stay().iter().find(|row| stays(row))?;
        table.rows_in_sight(Instant::now() + SHOWS_WITHIN);
        if !table.is_newer.get() {
            bar.go_to(0);
        }
        Some(())
    });
}

/// The cell with the keyboard focus, when that is far away from the rows of its table that can be
/// seen, and so without its place. `None` when UI Automation can be asked for it: that would ask
/// for the place as well.
pub(in crate::uia) fn cell_far_away_with_the_focus(limit: Duration) -> Option<ElementNode> {
    let front = foreground_window();
    let list = long_table(keyboard_focus_in(front)?)?;
    on_its_own_thread(limit, move || {
        let list = Open::of(list)?;
        let _pixels = ItsPixels::of(list.list.hwnd);
        let table = Table::of(&list)?;
        let (rows, _) = table.rows_in_sight(Instant::now() + limit);
        // SAFETY: calls to a program that may be gone, which are errors.
        let focus = unsafe { table.all.object.accFocus() };
        let cell = Told::of(object_in(&focus.ok()?)?);
        if table.is_newer.get() || cell.role() != ROLE_CELL {
            return None;
        }
        // SAFETY: as above.
        let row = Told::of(unsafe { cell.object.accParent() }.ok()?.cast().ok()?).name();
        let row = table.row_from(number_of(&row).parse().ok()?);
        let height = rows.last().map_or(1, |row| row.ends - row.begins).max(1);
        let is_near = |seen: &Part| (seen.number - row).abs() < FAR / height;
        if rows.last().is_some_and(is_near) {
            return None;
        }
        // SAFETY: as above, on the thread that made this object.
        let kind = unsafe {
            what_it_is(
                &table.uia,
                &table.uia.ElementFromIAccessible(&cell.object, 0).ok()?,
            )
        };
        let kind = ElementNode {
            class_name: OF_A_TABLE.to_string(),
            hwnd: front,
            ..kind?
        };
        Some(cell_with(
            kind,
            cell.name().trim().to_string(),
            &cell.value(),
        ))
    })
}

impl Open {
    /// The rows of a table that can be seen, and the heads of its columns.
    pub(super) fn rows_of_table(&self, until: Instant) -> Option<Rows> {
        let _pixels = ItsPixels::of(self.list.hwnd);
        let table = Table::of(self)?;
        let (rows, mut all) = table.rows_in_sight(until);
        // It has rows, so one of them has to be there.
        let columns = table.columns_in_sight(&rows).filter(|_| !rows.is_empty())?;
        let mut told = table.heads(&columns);
        let numbers = table.numbers(&rows);
        for (row, number) in rows.into_iter().zip(numbers) {
            if Instant::now() >= until {
                all = false;
                break;
            }
            let value = table.all.part(row.number).value();
            let which = columns.iter().map(|part| part.number as usize);
            let texts = table.texts(row.number, &value, which);
            told.extend(columns.iter().zip(texts).filter_map(|(&part, text)| {
                let rect = table.crossing(row, part)?;
                let column = &table.sample.columns[part.number as usize];
                let name = table.sample.name_in(column, &number);
                Some(ElementNode {
                    rect,
                    image_rect: rect,
                    ..cell_with(table.kind_of(column), name, &text)
                })
            }));
        }
        Some(Rows::These { rows: told, all })
    }

    /// The cells of the table that say `text`, in the order of their rows, up to the first one that
    /// says just that. None has a place.
    pub(super) fn search_table(&self, text: &str, until: Instant) -> Said {
        let _pixels = ItsPixels::of(self.list.hwnd);
        let Some(table) = Table::of(self) else {
            return Said::default();
        };
        table.rows_in_sight(until);
        let mut said = Said {
            all: true,
            ..Said::default()
        };
        if let Some(number) = table.sample.row_in(text) {
            let at = table.row_from(number);
            if table.rows.contains(&at) {
                said.rows = table.cells_that_say(at, &table.all.part(at).value(), text);
            }
            if !said.rows.is_empty() {
                return said;
            }
        }
        for at in table.rows.clone() {
            if said.rows.len() >= MOST_FOUND || Instant::now() >= until {
                said.all = false;
                break;
            }
            let value = table.all.part(at).value();
            if !value.to_lowercase().contains(text) {
                continue;
            }
            let cells = table.cells_that_say(at, &value, text);
            let is_just_this = |(_, cell): &(Row, ElementNode)| {
                let value = cell.value.as_ref();
                value.is_some_and(|value| value.trim().to_lowercase() == text)
            };
            let is_over = cells.iter().any(is_just_this);
            said.rows.extend(cells);
            if is_over {
                break;
            }
        }
        said
    }

    /// Bring a cell of the table into view. Nothing is chosen.
    pub(super) fn show_cell(&self, at: i32, cell: i32) -> Option<()> {
        let _pixels = ItsPixels::of(self.list.hwnd);
        let table = Table::of(self)?;
        let until = Instant::now() + SHOWS_WITHIN;
        let rows = || table.rows_in_sight(until).0;
        if let Some(bar) = &table.upright {
            table.bring(bar, at, table.rows.end - table.rows.start, rows);
        }
        let columns = &table.sample.columns;
        let column = columns.iter().position(|column| column.number == cell)?;
        if let Some(bar) = &table.sideways {
            let rows = rows();
            let look = || table.columns_in_sight(&rows).unwrap_or_default();
            table.bring(bar, column as i32, columns.len() as i32, look);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Sample {
        let column = |number: i32, name: &str| Column {
            number,
            name: name.into(),
        };
        Sample {
            row: "1".into(),
            columns: vec![
                column(2, "Name Row 1, Not sorted."),
                column(3, "Q1 Row 1, Not sorted."),
                column(4, "Paid Row 1"),
            ],
        }
    }

    #[test]
    fn a_cell_is_called_after_its_column_and_the_number_of_its_row() {
        assert_eq!(number_of("Row 12"), "12");
        assert_eq!(number_of("\u{884c} 7 "), "7");
        assert_eq!(number_of("Top Row"), "");
        let sample = sample();
        let name = |column: usize| sample.name_in(&sample.columns[column], "900");
        assert_eq!(name(1), "Q1 Row 900, Not sorted.");
        assert_eq!(name(2), "Paid Row 900");
        assert_eq!(called_in("Name", "1", "900"), "Name");
        assert_eq!(called_in("Name Row 1", "", "900"), "Name Row 1");
    }

    #[test]
    fn a_text_can_be_what_a_cell_is_called_or_what_stands_in_it() {
        let sample = sample();
        assert_eq!(sample.row_in("name row 900"), Some(900));
        assert_eq!(sample.row_in("row 12"), Some(12));
        assert_eq!(sample.row_in("q1 row 900, not sorted."), Some(900));
        for text in ["miller", "900", "invoice 900", "name"] {
            assert_eq!(sample.row_in(text), None, "{text}");
        }
        let texts = sample.texts_in("Miller;42;True");
        assert_eq!(texts, Some(vec!["Miller", "42", "True"]));
        assert_eq!(sample.texts_in("Miller; Sons;42;True"), None);
    }

    /// Two columns stay at the edge. When the others were scrolled, the .NET Framework told a place
    /// for them that is far beside the table, and their cells were clicked there.
    #[test]
    fn columns_that_stay_at_the_edge_are_where_they_can_be_seen() {
        const WIDE: i32 = 20;
        let look = |from: i32, scrolled: i32, tells: bool| {
            // As the program tells it: like all others, or, in newer versions, right.
            let told = |number: i32| {
                let stays = number < 2 && tells;
                let begins = 100 + number * WIDE - if stays { 0 } else { scrolled * WIDE };
                let part = Part {
                    number,
                    begins,
                    ends: begins + WIDE,
                };
                (number < 1_000).then_some(part)
            };
            let hit = |x: i32| {
                let column = (x >= 100).then(|| (x - 100) / WIDE)?;
                told(if column < 2 {
                    column
                } else {
                    column + scrolled
                })
            };
            let until = Instant::now() + Duration::from_secs(60);
            let first = (scrolled == 0).then_some(0);
            one_after_the_other((from, 200), first, told, hit, until).0
        };
        for tells in [false, true] {
            let numbers = |scrolled: i32| -> Vec<i32> {
                let parts = look(100, scrolled, tells);
                for (at, part) in parts.iter().enumerate() {
                    assert_eq!(part.begins, 100 + at as i32 * WIDE, "{part:?}");
                    assert_eq!(part.ends - part.begins, WIDE, "{part:?}");
                }
                let numbers = parts.iter().map(|part| part.number).collect();
                // There can be a line before the first one.
                assert_eq!(look(98, scrolled, tells), parts);
                numbers
            };
            assert_eq!(numbers(0), [0, 1, 2, 3, 4]);
            assert_eq!(numbers(300), [0, 1, 302, 303, 304]);
        }
        let parts = look(100, 300, false);
        assert_eq!(way_to(1, &parts, WIDE), None, "stays");
        assert_eq!(way_to(303, &parts, WIDE), None, "in the middle");
        assert_eq!(way_to(302, &parts, WIDE), Some(-WIDE), "at the edge");
        assert_eq!(way_to(403, &parts, WIDE), Some(100 * WIDE));
        assert_eq!(way_to(3, &parts, WIDE), Some(-300 * WIDE));
        assert_eq!(way_to(3, &[], WIDE), None);
    }

    /// With ten thousand rows between them, the question where a row is ended the program.
    #[test]
    fn only_a_row_beside_one_that_can_be_seen_is_asked_where_it_is() {
        const HIGH: i32 = 20;
        for scrolled in [0, 20_000] {
            let place = |number: i32| {
                let can_be_seen = (scrolled..=scrolled + 5).contains(&number);
                assert!(can_be_seen, "{number}, scrolled by {scrolled}");
                let begins = (number - scrolled) * HIGH;
                Some(Part {
                    number,
                    begins,
                    ends: begins + HIGH,
                })
            };
            let hit = |y: i32| place(scrolled + y / HIGH);
            let until = Instant::now() + Duration::from_secs(60);
            let first = (scrolled == 0).then_some(0);
            let rows = one_after_the_other((0, 100), first, place, hit, until);
            assert_eq!((rows.0.len(), rows.1), (5, true));
        }
    }

    #[test]
    fn where_a_row_ends_is_found_by_points() {
        for (ends, to) in [(3, 400), (23, 400), (24, 400), (150, 400), (900, 400)] {
            let asked = std::cell::Cell::new(0);
            let end = end_of(0, to, |at| {
                asked.set(asked.get() + 1);
                at < ends
            });
            assert_eq!(end, ends.min(to));
            assert!(asked.get() <= 16, "{ends}: {}", asked.get());
        }
    }

    #[test]
    fn a_box_in_a_table_is_ticked_or_not_and_has_no_text() {
        let cell = |kind: &str, text: &str| {
            let kind = ElementNode {
                control_type: kind.into(),
                ..ElementNode::default()
            };
            let cell = cell_with(kind, "Paid Row 1".into(), text);
            (cell.value, cell.state.checked)
        };
        assert_eq!(cell("CheckBox", "True"), (None, Some(Checked::Yes)));
        assert_eq!(cell("CheckBox", "Unchecked"), (None, Some(Checked::No)));
        let partly = (None, Some(Checked::Partly));
        assert_eq!(cell("CheckBox", "Indeterminate"), partly);
        assert_eq!(cell("Edit", "True"), (Some("True".into()), None));
        assert_eq!(cell(PICTURE, "System.Drawing.Bitmap"), (None, None));
    }

    #[test]
    fn a_row_is_found_by_its_number_also_when_rows_are_hidden() {
        let find = |shown: &[i32], number: i32| {
            let asked = std::cell::Cell::new(0);
            let at = first_from(number, 2..shown.len() as i32 + 2, |at| {
                asked.set(asked.get() + 1);
                shown[at as usize - 2]
            });
            (at, asked.get())
        };
        // The first object has the heads of the columns.
        let all: Vec<i32> = (0..1_000).collect();
        assert_eq!(find(&all, 0), (2, 1));
        assert_eq!(find(&all, 900), (902, 2));
        assert_eq!(find(&all, 5_000).0, 1_002);
        for hidden in [|row: &i32| row % 7 != 3, |row: &i32| row % 10 == 4] {
            let shown: Vec<i32> = all.iter().copied().filter(hidden).collect();
            for (at, &number) in shown.iter().enumerate() {
                let (found, asked) = find(&shown, number);
                assert_eq!(found, at as i32 + 2, "{number}");
                assert!(asked <= 20, "{number}: {asked}");
            }
            // The one after it, for a row that is hidden.
            let hidden = all.iter().find(|&row| !shown.contains(row)).unwrap();
            let next = shown.iter().position(|row| row > hidden).unwrap();
            assert_eq!(find(&shown, *hidden).0, next as i32 + 2);
        }
    }
}
