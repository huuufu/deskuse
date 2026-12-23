//! What stands in the columns of a list of Windows, apart from the first one.
//!
//! The older interface tells all of them with one question: "Size: 10 KB, Kind: Text". What is
//! empty is missing there, and a text ends after 79 characters without a sign. So one that may
//! have been cut is asked for again as the cell of a table. That takes about a millisecond for
//! each cell, which is too much to do it with all of them.

use std::cell::OnceCell;

use windows::core::{w, Interface};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationGridPattern, UIA_GridPatternId,
};
use windows::Win32::UI::Controls::{
    HDM_GETITEMCOUNT, HDM_ORDERTOINDEX, LVM_GETCOLUMNWIDTH, LVM_GETHEADER,
};
use winuse_common::RowCell;

use super::lists::{ask, object_of_class, window, Told, ANSWER_LIMIT_MS};

/// The longest text of a column that the older interface tells, in the units of Windows.
const TOLD_MAX: usize = 79;
/// The same for a cell of a table.
const CELL_MAX: usize = 259;

/// A column of a list.
#[derive(Debug, Clone, PartialEq)]
struct Column {
    head: String,
    /// Its place from the left, from 0. A person can move columns.
    place: i32,
    /// Programs keep what is only for themselves in columns without a width.
    is_shown: bool,
}

/// The columns of a list.
pub(super) struct Columns {
    list: isize,
    /// All but the one with the names, in the order in which they are told.
    others: Vec<Column>,
    /// Where the one with the names begins, counted from the left edge of a row, and its width.
    pub names: (i32, i32),
    /// The list as a table, once that is needed.
    table: OnceCell<Option<IUIAutomationGridPattern>>,
}

impl Columns {
    /// `None` for a list without heads.
    pub fn of(list: isize) -> Option<Self> {
        /// More columns than any program has.
        const MOST: usize = 200;
        let heads = ask(list, LVM_GETHEADER, 0, 0).filter(|&heads| heads != 0)? as isize;
        let count = ask(heads, HDM_GETITEMCOUNT, 0, 0)?.min(MOST);
        let number_at = |place| ask(heads, HDM_ORDERTOINDEX, place, 0);
        let places = turned_round(&(0..count).map(number_at).collect::<Option<Vec<_>>>()?)?;
        let width = |number| ask(list, LVM_GETCOLUMNWIDTH, number, 0).unwrap_or(0) as i32;
        let widths: Vec<i32> = (0..count).map(width).collect();
        let heads = object_of_class(heads, w!("SysHeader32"))?;
        let column = |&number: &usize| Column {
            head: Told::numbered(&heads, number as i32 + 1).name(),
            place: places[number] as i32,
            is_shown: widths[number] > 0,
        };
        let is_left_of_names = |&number: &usize| places[number] < places[0];
        let before = (0..count).filter(is_left_of_names);
        Some(Self {
            list,
            names: (before.map(|number| widths[number]).sum(), *widths.first()?),
            // Windows takes the places of the columns for their numbers when it lists them.
            others: places.iter().filter(|&&n| n != 0).map(column).collect(),
            table: OnceCell::new(),
        })
    }

    /// The columns of row `row` that have a text. `told` is what the older interface says.
    pub fn cells(&self, row: isize, told: &str) -> Vec<RowCell> {
        if told.is_empty() {
            return Vec::new();
        }
        // Where a head has no text, nothing tells where its column begins.
        if self.others.iter().any(|column| column.head.is_empty()) {
            if let Some(cells) = self.cells_of_table(row) {
                return cells;
            }
        }
        let (mut cells, rest) = cells_in(told, &self.others);
        cells.retain(|(column, _)| column.is_shown);
        let cells = cells.into_iter().map(|(column, text)| RowCell {
            head: column.head.trim().to_string(),
            text: match text.encode_utf16().count() < TOLD_MAX {
                true => text.trim().to_string(),
                false => self.whole(row, column, text),
            },
        });
        let rest = (!rest.is_empty()).then(|| RowCell {
            head: String::new(),
            text: rest.to_string(),
        });
        rest.into_iter().chain(cells).collect()
    }

    /// Whether the text of a column may have been cut in what the older interface says.
    pub fn may_be_cut(told: &str) -> bool {
        told.len() >= TOLD_MAX
    }

    /// The whole text of a cell of which the beginning is known.
    fn whole(&self, row: isize, column: &Column, start: &str) -> String {
        let whole = self.cell(row, column.place);
        let whole = whole.filter(|whole| whole.starts_with(start));
        whole.unwrap_or_else(|| cut_short(start))
    }

    /// The cells of a row as a table has them.
    fn cells_of_table(&self, row: isize) -> Option<Vec<RowCell>> {
        let shown = self.others.iter().filter(|column| column.is_shown);
        let mut cells = Vec::new();
        for column in shown {
            let text = self.cell(row, column.place)?;
            if !text.is_empty() {
                let head = column.head.trim().to_string();
                cells.push(RowCell { head, text });
            }
        }
        Some(cells)
    }

    fn cell(&self, row: isize, place: i32) -> Option<String> {
        let table = self.table.get_or_init(|| table_of(self.list)).as_ref()?;
        // SAFETY: calls to a program that may be gone, which are errors. The table is used on the
        // thread that made it only.
        let text = unsafe { table.GetItem(row as i32, place).ok()?.CurrentName() };
        let text = text.ok()?.to_string();
        let text = text.trim();
        Some(match text.encode_utf16().count() < CELL_MAX {
            true => text.to_string(),
            false => cut_short(text),
        })
    }
}

/// A list of Windows as a table. It gives out one cell without going through the rows.
fn table_of(list: isize) -> Option<IUIAutomationGridPattern> {
    // SAFETY: calls to a program that may be gone, which are errors. COM is ready on this thread,
    // and the objects do not leave it.
    unsafe {
        let uia: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        uia.SetConnectionTimeout(ANSWER_LIMIT_MS).ok()?;
        uia.SetTransactionTimeout(ANSWER_LIMIT_MS).ok()?;
        let list = uia.ElementFromHandle(window(list)).ok()?;
        list.GetCurrentPattern(UIA_GridPatternId).ok()?.cast().ok()
    }
}

/// A text of which only the beginning was told, with a sign that it goes on. A number at its end
/// is left out: it would be read as another one, or be the first half of one that is secret.
pub(super) fn cut_short(beginning: &str) -> String {
    let is_of_a_number = |c: char| c.is_numeric() || c.is_whitespace() || c == '-';
    format!("{}\u{2026}", beginning.trim_end_matches(is_of_a_number))
}

/// Which place each number has, from which number is at each place.
fn turned_round(numbers: &[usize]) -> Option<Vec<usize>> {
    let place = |number| numbers.iter().position(|&there| there == number);
    (0..numbers.len()).map(place).collect()
}

/// The text of each column in what is told of a row, and what belongs to none. A text can have
/// something in it that looks like the next column, so the last one is looked for first.
fn cells_in<'a>(told: &'a str, columns: &'a [Column]) -> (Vec<(&'a Column, &'a str)>, &'a str) {
    let mut rest = told;
    let mut cells = Vec::new();
    for column in columns.iter().rev().filter(|c| !c.head.is_empty()) {
        let head = format!("{}: ", column.head);
        let between = format!(", {head}");
        let found = match rest.rfind(&between) {
            Some(at) => Some((at, at + between.len())),
            None => rest.starts_with(&head).then_some((0, head.len())),
        };
        if let Some((end, begin)) = found {
            cells.push((column, &rest[begin..]));
            rest = &rest[..end];
        }
    }
    cells.reverse();
    (cells, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(heads: &[&str]) -> Vec<Column> {
        let column = |(place, head): (i32, &&str)| Column {
            head: (*head).into(),
            place,
            is_shown: true,
        };
        (1..).zip(heads).map(column).collect()
    }

    /// "Order 12" was found for "12", and "Size: 12" was not.
    #[test]
    fn each_column_is_told_on_its_own() {
        let columns = columns(&["Size", "Kind", "Size", "Note"]);
        let cells = |told: &'static str| {
            let (cells, rest) = cells_in(told, &columns);
            let cells: Vec<_> = cells.iter().map(|(c, text)| (c.place, *text)).collect();
            (cells, rest)
        };
        assert_eq!(cells("Size: 12, Note: a"), (vec![(3, "12"), (4, "a")], ""));
        let all = cells("Size: 1, Kind: x, y, Size: 2, Note: to: b");
        let told = vec![(1, "1"), (2, "x, y"), (3, "2"), (4, "to: b")];
        assert_eq!(all, (told, ""));
        // What looks like a column in the text of another one.
        let all = cells("Kind: a, Note: b, Note: c");
        assert_eq!(all, (vec![(2, "a, Note: b"), (4, "c")], ""));
        // One without a head stands in front of the others.
        assert_eq!(cells("12, Kind: x"), (vec![(2, "x")], "12"));
        assert_eq!(cells("something else"), (vec![], "something else"));
    }

    #[test]
    fn half_a_number_is_not_told() {
        assert_eq!(cut_short("The first par"), "The first par\u{2026}");
        assert_eq!(cut_short("card 4111 1111-1"), "card\u{2026}");
    }

    /// Two orders that Windows was seen to use after columns had been moved.
    #[test]
    fn columns_that_were_moved_are_told_in_a_different_order() {
        let told = |numbers: &[usize]| turned_round(numbers).unwrap();
        assert_eq!(told(&[0, 1, 2]), [0, 1, 2]);
        assert_eq!(told(&[6, 1, 0, 2, 3, 4, 5]), [2, 1, 3, 4, 5, 6, 0]);
        assert_eq!(told(&[0, 1, 3, 4, 5, 2, 6]), [0, 1, 5, 2, 3, 4, 6]);
        assert_eq!(turned_round(&[0, 0, 1]), None, "nobody knows");
    }
}
