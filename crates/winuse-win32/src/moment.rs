//! Dates and times. A field for them consists of parts, one for the year, one for the month and
//! so on, in the order of the country, and each takes only its own number. So a date that is
//! typed has to be taken apart first.

use std::cell::Cell;
use std::time::{Duration, Instant};

use winuse_common::{ElementNode, Rect, WinUseError, WinUseResult};

use crate::behind::{class_of, has_stopped_drawing, is_qt};
use crate::dpi::get_root_window_hwnd;
use crate::page::{date_with_the_cursor, find_in_page, is_page, page_at, InPage};
use crate::uia::{
    uia_field_around, uia_parts_now, uia_parts_of, uia_takes_a_number, ControlAt, NumberPart,
    PlaceOfPart,
};

mod line;
mod picker;
#[cfg(test)]
mod played;
mod reading;

pub use line::Line;
use picker::{place_to_click, Pickers, FIRST_OPENS_WITHIN};

/// A date, a time or both, as a caller writes them: 2026-12-24, 18:05, 2026-12-24T18:05:30.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    /// Year, month and day. The day is missing where only a month is asked for.
    date: Option<(u32, u32, Option<u32>)>,
    /// Hour of 24, minute and second.
    time: Option<(u32, u32, Option<u32>)>,
}

impl Moment {
    /// Only what can be read in one way, and exists: 03/04/2026 is another day in every country.
    pub fn parse(text: &str) -> Option<Self> {
        Self::read(text).filter(Self::exists)
    }

    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let (text, half) = match text.rsplit_once(' ') {
            Some((rest, half)) if half.eq_ignore_ascii_case("am") => (rest.trim_end(), Some(0)),
            Some((rest, half)) if half.eq_ignore_ascii_case("pm") => (rest.trim_end(), Some(12)),
            _ => (text, None),
        };
        let (date, time) = match text.contains(':') {
            true => match text.rsplit_once(['T', ' ', '日']) {
                Some(("", time)) if text.starts_with('T') => (None, Some(time)),
                Some((date, time)) => (Some(date), Some(time)),
                None => (None, Some(text)),
            },
            false => (Some(text), None),
        };
        // A half of the day without a time says nothing.
        if half.is_some() && time.is_none() {
            return None;
        }
        let date = match date {
            Some(date) => Some(Self::read_date(date)?),
            None => None,
        };
        let time = match time {
            Some(time) => Some(Self::read_time(time, half)?),
            None => None,
        };
        // A month has no time.
        let is_whole = time.is_none() || date.is_none_or(|(_, _, day)| day.is_some());
        is_whole.then_some(Self { date, time })
    }

    /// The year comes first, or nobody knows which number is what.
    fn read_date(text: &str) -> Option<(u32, u32, Option<u32>)> {
        let fits = |c: char| c.is_ascii_digit() || "-/. 年月日".contains(c);
        if !text.chars().all(fits) {
            return None;
        }
        let runs = text.split(|c: char| !c.is_ascii_digit());
        let runs: Vec<&str> = runs.filter(|run| !run.is_empty()).collect();
        if runs.first()?.len() != 4 {
            return None;
        }
        let numbers = runs.iter().map(|run| run.parse().ok());
        match *numbers.collect::<Option<Vec<u32>>>()? {
            // 1999.10 is an amount.
            [_, _] if text.contains('.') => None,
            [year, month] => Some((year, month, None)),
            [year, month, day] => Some((year, month, Some(day))),
            _ => None,
        }
    }

    /// Only colons stand between the numbers. What comes after another sign is no second: in
    /// 10:15-05 it is how far the time is from that of Greenwich, and in 09:15.5 half a minute.
    fn read_time(text: &str, half: Option<u32>) -> Option<(u32, u32, Option<u32>)> {
        let number = |run: &str| {
            let is_one = (1..=2).contains(&run.len()) && run.bytes().all(|c| c.is_ascii_digit());
            is_one.then(|| run.parse().ok()).flatten()
        };
        let numbers = text.split(':').map(number);
        let (hour, minute, second) = match *numbers.collect::<Option<Vec<u32>>>()? {
            [hour, minute] => (hour, minute, None),
            [hour, minute, second] => (hour, minute, Some(second)),
            _ => return None,
        };
        let hour = match half {
            Some(half) => (1..=12).contains(&hour).then_some(hour % 12 + half)?,
            None => hour,
        };
        Some((hour, minute, second))
    }

    fn exists(&self) -> bool {
        let is_date = self.date.is_none_or(|(year, month, day)| {
            let days = 1..=days_in(year, month);
            (1..=12).contains(&month) && day.is_none_or(|day| days.contains(&day))
        });
        let is_time = self.time.is_none_or(|(hour, minute, second)| {
            hour < 24 && minute < 60 && second.is_none_or(|second| second < 60)
        });
        is_date && is_time
    }

    /// Whether a text says this moment, in the order of whatever country.
    pub fn is_said_by(&self, shown: &str) -> bool {
        line::says(shown, *self)
    }

    fn of(number: impl Fn(Part) -> Option<u32>) -> Self {
        let date = number(Part::Year).zip(number(Part::Month));
        let time = number(Part::Hour).zip(number(Part::Minute));
        Self {
            date: date.map(|(year, month)| (year, month, number(Part::Day))),
            time: time.map(|(hour, minute)| (hour, minute, number(Part::Second))),
        }
    }

    /// The one right before or after this in a field with these parts.
    fn beside(self, parts: &[Part], is_after: bool) -> Option<Self> {
        use Part::{Day, Hour, Minute, Month, Second, Year};
        let all = [Year, Month, Day, Hour, Minute, Second];
        let mut numbers = all.map(|part| self.number(part));
        let of = |numbers: &[Option<u32>; 6]| Self::of(|part| numbers[part as usize]);
        for part in all.into_iter().rev().filter(|part| parts.contains(part)) {
            let Some(number) = numbers[part as usize] else {
                continue;
            };
            let (year, month, _) = of(&numbers).date.unwrap_or((1, 1, None));
            let (first, last) = match part {
                Year => (1, 9_999),
                Month => (1, 12),
                Day => (1, days_in(year, month)),
                Hour => (0, 23),
                _ => (0, 59),
            };
            let is_at_the_end = number == if is_after { last } else { first };
            numbers[part as usize] = Some(match (is_at_the_end, is_after) {
                (false, true) => number + 1,
                (false, false) => number - 1,
                (true, true) => first,
                // The month before can have more days.
                (true, false) if part == Day => 31,
                (true, false) => last,
            });
            if !is_at_the_end {
                let (year, month, day) = of(&numbers).date.unwrap_or((1, 1, None));
                numbers[Day as usize] = day.map(|day| day.min(days_in(year, month)));
                return Some(of(&numbers));
            }
        }
        None
    }

    fn with_seconds(mut self) -> Self {
        self.time = self
            .time
            .map(|(hour, minute, second)| (hour, minute, second.or(Some(0))));
        self
    }

    /// The number for a part, when it has one. For the half of the day that is 1 before noon and 2
    /// after it.
    fn number(&self, part: Part) -> Option<u32> {
        let date = |number: fn((u32, u32, Option<u32>)) -> Option<u32>| self.date.and_then(number);
        let time = |number: fn((u32, u32, Option<u32>)) -> Option<u32>| self.time.and_then(number);
        match part {
            Part::Year => date(|(year, ..)| Some(year)),
            Part::Month => date(|(_, month, _)| Some(month)),
            Part::Day => date(|(_, _, day)| day),
            Part::Hour => time(|(hour, ..)| Some(hour)),
            Part::Minute => time(|(_, minute, _)| Some(minute)),
            Part::Second => time(|(_, _, second)| second),
            Part::Half => time(|(hour, ..)| Some(1 + hour / 12)),
        }
    }
}

fn hour_of_twelve(hour: u32) -> u32 {
    (hour + 11) % 12 + 1
}

fn days_in(year: u32, month: u32) -> u32 {
    let has_one_more =
        year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    match month {
        2 => 28 + u32::from(has_one_more),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Whether a text is more than the one number that a part of a field takes.
fn has_many_numbers(text: &str) -> bool {
    let numbers = text.split(|c: char| !c.is_ascii_digit());
    numbers.filter(|number| !number.is_empty()).count() > 1
}

/// A part of a field. One that comes first can change those behind it: a month of 30 days takes
/// the 31st with it, and noon follows the hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
    /// Before or after noon.
    Half,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Self::Year => "year",
            Self::Month => "month",
            Self::Day => "day",
            Self::Hour => "hour",
            Self::Minute => "minute",
            Self::Second => "second",
            Self::Half => "half of the day",
        }
    }
}

/// How a field is clicked and gets its keys: with the mouse and the keyboard, or in the
/// background.
pub trait Hands {
    fn click(&self, at: (i32, i32)) -> WinUseResult<()>;
    fn write(&self, text: &str) -> WinUseResult<()>;
    /// One key, or several at the same time.
    fn press(&self, keys: &[&str]) -> WinUseResult<()>;
}

/// A field that takes a date or a time.
#[derive(Debug, Clone, Copy)]
pub enum MomentField {
    /// In a page. Its parts are controls of their own.
    Page(ControlAt),
    /// One of these parts, by its place in the field. It takes a number, or the beginning of a name.
    Part(ControlAt, Rect),
    /// In a line of text. Keys lead from one part to the next.
    Line(Line),
}

impl MomentField {
    /// What a control is that gets `text`, when it is one of them. `window` is the innermost one
    /// at its place.
    pub fn of(control: Option<&ElementNode>, window: isize, text: &str) -> Option<Self> {
        if class_of(window)
            .to_ascii_lowercase()
            .contains("sysdatetimepick32")
        {
            return Some(Self::Line(Line::Windows(window)));
        }
        let field = control.filter(|el| el.source != "ocr")?;
        let at = ControlAt::behind(field);
        if is_qt(window) && field.control_type == "Spinner" {
            let line = Line::Qt(at);
            // It can also show a word instead of a date, for example "never".
            let is_moment = line.is_readable() || Moment::parse(text).is_some();
            return (is_moment && !uia_takes_a_number(at)).then_some(Self::Line(line));
        }
        if !is_page(window) {
            return None;
        }
        let field = match field.control_type.as_str() {
            // The one for a time is a group, which has no name here.
            "Edit" | "Control" => at,
            // A part was hit. It takes one number, and more than that is for all of them.
            "Spinner" => match (uia_field_around(at), has_many_numbers(text)) {
                (Some(around), true) => around?,
                (Some(around), false) => return Some(Self::Part(around?, field.rect)),
                (None, _) => return Some(Self::Page(at)),
            },
            _ => return None,
        };
        // When the page does not say what it is, it must not get the text as it is: the year
        // would take the digits of the day. Whoever fills it in asks again.
        let is_plain = uia_parts_of(field).is_some_and(|parts| parts.is_empty());
        (!is_plain).then_some(Self::Page(field))
    }

    /// What a click has made of a field of a page for text. Many pages show what a date is for in
    /// one of these, and make a field for a date of it when it gets the cursor.
    pub fn with_the_cursor(page: isize, text: &str) -> Option<Self> {
        Moment::parse(text)?;
        // A page that is covered goes on to tell which field had the cursor before.
        if has_stopped_drawing(get_root_window_hwnd(page)) {
            return None;
        }
        let field = date_with_the_cursor(page)?;
        Self::of(Some(&field), page, text)
    }

    /// What it shows now. A field of a page tells only numbers: they are given as a date is typed.
    /// `None` when it does not tell.
    pub fn shown(&self) -> Option<String> {
        match *self {
            Self::Page(field) => {
                let parts = uia_parts_of(field).filter(|parts| !parts.is_empty());
                parts.map(|parts| said_by(&parts))
            }
            Self::Part(field, place) => {
                let parts = uia_parts_of(field)?;
                let number = entered(&parts, part_at(&parts, place)?);
                Some(number.map(|number| number.to_string()).unwrap_or_default())
            }
            Self::Line(line) => line.shown(),
        }
    }

    /// Whether it has to be seen to before it is filled in that something else in the page lies
    /// over the middle of it. While a calendar is open a page answers slowly, so that is closed
    /// first then, with a click that is seen to.
    pub fn can_be_covered(&self) -> bool {
        match *self {
            Self::Page(field) => picker::open_over(field.hwnd).is_empty(),
            // The button of the field can lie over a part, which is no harm.
            Self::Part(..) | Self::Line(_) => false,
        }
    }

    /// Fill it in. An empty text empties it. When it does not take just that, it says again what
    /// it said before, and that is an error.
    pub fn fill_in(&self, text: &str, hands: &impl Hands) -> WinUseResult<()> {
        match *self {
            Self::Page(field) => fill_in_page(&OnPage::new(field, hands), text),
            Self::Part(field, place) => fill_in_part(&OnPage::new(field, hands), place, text),
            Self::Line(line) => line.fill_in(text, hands),
        }
    }
}

/// A field that consists of controls for numbers, and the hands that fill it in.
trait InParts: Hands {
    /// `None` when the page does not tell them now, and nothing when the field is gone.
    fn parts(&self) -> Option<Vec<NumberPart>>;
    /// Whether it tells what is entered. A page that is covered does not.
    fn tells(&self) -> bool;
    /// Whether something else in the page gets the clicks at a point of it.
    fn is_covered(&self, at: (i32, i32)) -> bool;
    /// The windows that the page has open above its own: the calendar of a field.
    fn open_pickers(&self) -> Vec<isize>;
    /// Leave the page alone for some time.
    fn wait(&self, how_long: Duration);
}

struct OnPage<'a, H> {
    field: ControlAt,
    /// Whether it was found. From then on it is that field, wherever it goes.
    is_found: Cell<bool>,
    hands: &'a H,
}

impl<'a, H> OnPage<'a, H> {
    fn new(field: ControlAt, hands: &'a H) -> Self {
        Self {
            field,
            is_found: Cell::new(false),
            hands,
        }
    }
}

impl<H: Hands> InParts for OnPage<'_, H> {
    fn parts(&self) -> Option<Vec<NumberPart>> {
        let parts = match self.is_found.get() {
            true => uia_parts_now(self.field),
            false => uia_parts_of(self.field),
        }?;
        self.is_found.set(!parts.is_empty());
        Some(parts)
    }

    fn tells(&self) -> bool {
        !has_stopped_drawing(get_root_window_hwnd(self.field.hwnd))
    }

    fn is_covered(&self, at: (i32, i32)) -> bool {
        let window = self.field.hwnd;
        let field = ElementNode {
            // Its parts belong to it.
            control_type: "Edit".into(),
            rect: self.field.rect,
            ..ElementNode::default()
        };
        let page = page_at(window, at).unwrap_or(window);
        match find_in_page(page, &field, vec![at]) {
            // The rim of the field is tried as well.
            InPage::There { at: found, .. } => found != at,
            InPage::SomethingElse => true,
            InPage::NotTold | InPage::NoAnswer => false,
        }
    }

    fn open_pickers(&self) -> Vec<isize> {
        picker::open_over(self.field.hwnd)
    }

    fn wait(&self, how_long: Duration) {
        std::thread::sleep(how_long);
    }
}

impl<H: Hands> Hands for OnPage<'_, H> {
    fn click(&self, at: (i32, i32)) -> WinUseResult<()> {
        self.hands.click(at)
    }

    fn write(&self, text: &str) -> WinUseResult<()> {
        self.hands.write(text)
    }

    fn press(&self, keys: &[&str]) -> WinUseResult<()> {
        self.hands.press(keys)
    }
}

/// What a field consists of before anything is done to it.
fn parts_before(field: &impl InParts) -> WinUseResult<Vec<NumberPart>> {
    let parts = field.parts().filter(|parts| !parts.is_empty());
    parts.ok_or_else(not_told)
}

/// The same when it has been clicked or typed into.
fn parts_now(field: &impl InParts) -> WinUseResult<Vec<NumberPart>> {
    match field.parts() {
        Some(parts) if parts.is_empty() => Err(has_changed()),
        Some(parts) => Ok(parts),
        None => Err(no_longer_told()),
    }
}

fn fill_in_page(field: &impl InParts, text: &str) -> WinUseResult<()> {
    let parts = parts_before(field)?;
    // It says no before anything is clicked.
    numbers_for(&parts, text)?;
    let pickers = Pickers::close_those_before(field, &parts)?;
    let filled = fill_in_parts(field, &pickers, text);
    // Whatever has come of it: a calendar that stays open gets the next keys, and hides the page.
    let closed = pickers.close(field);
    filled.and(closed.map(|_| ()))
}

fn part_at(parts: &[NumberPart], place: Rect) -> Option<usize> {
    let (x, y) = place.center();
    parts.iter().position(|part| part.rect.contains(x, y))
}

/// The number in one part of a field, when there is one.
fn entered(parts: &[NumberPart], n: usize) -> Option<u32> {
    let part = parts.get(n).filter(|part| !part.is_empty)?;
    Some(part.now)
}

/// Enter a number into one part of a field, or the beginning of a name. An empty text empties it.
fn fill_in_part(field: &impl InParts, place: Rect, text: &str) -> WinUseResult<()> {
    let parts = parts_before(field)?;
    let n = part_at(&parts, place).ok_or_else(has_changed)?;
    let (least, most) = (parts[n].least, parts[n].most);
    let text = text.trim();
    let is_word = !text.is_empty() && !text.contains(|c: char| c.is_ascii_digit());
    let number = text.parse().ok();
    let number = number.filter(|number| (least..=most).contains(number));
    if number.is_none() && !is_word && !text.is_empty() {
        return Err(WinUseError::InvalidParams(format!(
            "This part of the field takes a number from {least} to {most}. Nothing was typed."
        )));
    }
    if !parts[n].is_enabled {
        return Err(WinUseError::NotSupported(
            "This part of the field cannot be changed, so nothing was typed.".into(),
        ));
    }
    let pickers = Pickers::close_those_before(field, &parts)?;
    let place = match parts[n].place {
        PlaceOfPart::Free(place) => Some(place),
        PlaceOfPart::UnderTheButton(_) | PlaceOfPart::CutOff => {
            place_to_click(&parts).map(|(place, _)| place)
        }
    };
    if place.is_some_and(|place| field.is_covered(place)) {
        return Err(covered());
    }
    let go_there = || -> WinUseResult<NumberPart> {
        let parts = parts_now(field)?;
        let part = parts.get(n).ok_or_else(has_changed)?;
        put_cursor(field, &pickers, &parts, n, |n| parts[n].is_word)?;
        Ok(*part)
    };
    let write = |number: Option<u32>| -> WinUseResult<bool> {
        let part = go_there()?;
        write_number(field, &pickers, &part, part.is_word, number)?;
        comes_true(field, &pickers, |parts| entered(parts, n) == number)
    };
    let written = match is_word {
        // Only the page knows the names.
        true => go_there().and_then(|_| field.write(text)),
        false => {
            let before = entered(&parts_now(field)?, n);
            // The first time a calendar can have opened that got the keys.
            let is_there = write(number).and_then(|is_there| Ok(is_there || write(number)?));
            is_there.and_then(|is_there| match is_there {
                true => Ok(()),
                false => Err(why_not(not_taken(), write(before))),
            })
        }
    };
    let closed = pickers.close(field);
    written.and(closed.map(|_| ()))
}

/// What the parts of a field are, and the number that each of them gets.
fn numbers_for(parts: &[NumberPart], text: &str) -> WinUseResult<(Vec<Part>, Vec<Option<u32>>)> {
    let kinds = kinds_of(parts).ok_or_else(|| {
        WinUseError::NotSupported(
            "This field consists of several parts, so nothing was typed. Type into each of them; observe shows them."
                .into(),
        )
    })?;
    let moment = asked_for(text, &kinds)?.map(Moment::with_seconds);
    let mut numbers = Vec::new();
    for (part, &kind) in parts.iter().zip(&kinds) {
        let number = moment.and_then(|moment| number_for(part, kind, &kinds, moment));
        let (least, most) = (part.least, part.most);
        if number.is_some_and(|number| !(least..=most).contains(&number)) {
            let numbers = match least == most {
                true => least.to_string(),
                false => format!("from {least} to {most}"),
            };
            return Err(WinUseError::InvalidParams(format!(
                "This field does not take this date or time: its {} can only be {numbers}. Nothing was typed.",
                kind.name()
            )));
        }
        numbers.push(number);
    }
    Ok((kinds, numbers))
}

fn fill_in_parts(field: &impl InParts, pickers: &Pickers, text: &str) -> WinUseResult<()> {
    // Once more: something may have been chosen in a calendar that was open.
    let before = parts_now(field)?;
    let (kinds, numbers) = numbers_for(&before, text)?;
    // The page has told only that a click gets to the middle of the field.
    let is_covered = |part: &NumberPart| match part.place {
        PlaceOfPart::Free(place) => part.is_enabled && field.is_covered(place),
        // The page has told that the field itself is hit.
        PlaceOfPart::UnderTheButton(_) | PlaceOfPart::CutOff => false,
    };
    if field.tells() && before.iter().any(is_covered) {
        return Err(covered());
    }
    let put_in = || -> WinUseResult<()> {
        if enter(field, pickers, &numbers, &kinds)? {
            return Ok(());
        }
        // On the way from one date to another there can be one that the page refuses. An empty
        // field has no date until the last part is there.
        write_parts(field, pickers, &vec![None; kinds.len()], &kinds)?;
        enter(field, pickers, &numbers, &kinds)?
            .then_some(())
            .ok_or_else(not_taken)
    };
    let Err(why) = put_in() else {
        return Ok(());
    };
    // The page has put something else in its place, and nothing can be put back.
    if field.parts().is_some_and(|parts| parts.is_empty()) {
        return Err(has_changed());
    }
    let as_before = before
        .iter()
        .map(|part| (!part.is_empty).then_some(part.now));
    let as_before: Vec<Option<u32>> = as_before.collect();
    // It may never have changed: a read-only one, or one that something lies over.
    let is_as_before =
        || field.tells() && field.parts().is_some_and(|parts| say(&parts, &as_before));
    let is_back = match is_as_before() {
        true => Ok(true),
        false => enter(field, pickers, &as_before, &kinds),
    };
    Err(match (why, is_back) {
        (why, Err(_)) if is_as_before() => why,
        (WinUseError::StaleElement(_), Ok(false) | Err(WinUseError::StaleElement(_))) => {
            not_put_back()
        }
        (why, is_back) => why_not(why, is_back),
    })
}

fn not_told() -> WinUseError {
    WinUseError::Timeout(
        "The page does not tell in time what this field consists of, and one for a date or a time takes no plain text, so nothing was typed. Wait a moment, close a calendar or a list that is open in the page, and try again."
            .into(),
    )
}

fn no_longer_told() -> WinUseError {
    WinUseError::Timeout(
        "The page no longer tells what this field says, so the date or time may be in it, or only a part of it. Look at the field (observe) before you go on."
            .into(),
    )
}

fn covered() -> WinUseError {
    WinUseError::StaleElement(
        "Something else in the page lies over a part of this field, so the date or time was not typed. Close that first, or scroll. observe shows it."
            .into(),
    )
}

/// Why a field does not say what it should, when it was tried to put back what it said before.
fn why_not(why: WinUseError, is_back: WinUseResult<bool>) -> WinUseError {
    use WinUseError::NotSupported;
    match (why, is_back) {
        (why, Ok(true)) => why,
        (NotSupported(_), Ok(false) | Err(NotSupported(_))) => not_put_back(),
        // The person has stopped it, or the program does not answer.
        (NotSupported(_), Err(stopped)) => stopped,
        (why, _) => why,
    }
}

fn has_changed() -> WinUseError {
    WinUseError::StaleElement(
        "This field has changed while the date or time was typed. Look at it (observe) before you go on."
            .into(),
    )
}

fn opens_its_calendar() -> WinUseError {
    WinUseError::NotSupported(
        "A click on this field opens its calendar and does not put the cursor into it, so the date or time was not typed. Click the field and choose in the calendar; observe shows it."
            .into(),
    )
}

/// Enter a number into each part, or nothing.
fn write_parts(
    field: &impl InParts,
    pickers: &Pickers,
    numbers: &[Option<u32>],
    kinds: &[Part],
) -> WinUseResult<()> {
    let parts = parts_now(field)?;
    if parts.len() != kinds.len() {
        return Err(has_changed());
    }
    let is_name = |n: usize| parts[n].is_word || kinds[n] == Part::Half;
    // From the last one to the first: the name of a month moves what is behind it.
    for (n, (part, number)) in parts.iter().zip(numbers).enumerate().rev() {
        // It takes no keys, and another one would get them.
        if !part.is_enabled {
            continue;
        }
        put_cursor(field, pickers, &parts, n, is_name)?;
        write_number(field, pickers, part, is_name(n), *number)?;
    }
    Ok(())
}

/// Enter a number into the part that has the cursor, or nothing.
fn write_number(
    field: &impl InParts,
    pickers: &Pickers,
    part: &NumberPart,
    is_name: bool,
    number: Option<u32>,
) -> WinUseResult<()> {
    let press = |key: &str| {
        field.press(&[key])?;
        pickers.close_after_key(field)
    };
    match number {
        None => press("delete"),
        // A browser takes digits for a name together with those that were typed a moment ago. So
        // it is emptied, and from there up leads to the first name and down to the last.
        Some(number) if is_name => {
            press("delete")?;
            let up = number.saturating_sub(part.least) + 1;
            let down = part.most.saturating_sub(number) + 1;
            let key = if up <= down { "up" } else { "down" };
            (0..up.min(down)).try_for_each(|_| press(key))
        }
        // With the first digit the field can say a date already.
        Some(number) if pickers.opens_by_itself() => {
            let digits = number.to_string();
            digits
                .split("")
                .filter(|it| !it.is_empty())
                .try_for_each(|digit| {
                    field.write(digit)?;
                    pickers.close_after_key(field)
                })
        }
        Some(number) => field.write(&number.to_string()),
    }
}

/// Put the cursor into part `n`.
fn put_cursor(
    field: &impl InParts,
    pickers: &Pickers,
    parts: &[NumberPart],
    n: usize,
    is_name: impl Fn(usize) -> bool,
) -> WinUseResult<()> {
    match field.tells() {
        true => put_cursor_into(field, pickers, n),
        false => put_cursor_blindly_into(field, pickers, parts, n, is_name),
    }
}

/// Put the cursor into a part with a click, and see that it is there.
fn put_cursor_into(field: &impl InParts, pickers: &Pickers, n: usize) -> WinUseResult<()> {
    let mut clicked = None;
    loop {
        // A narrow field scrolls to the part that has the cursor, and the others move with it.
        let parts = parts_now(field)?;
        let place = match parts.get(n).map(|part| part.place) {
            Some(PlaceOfPart::Free(place)) => place,
            _ if focused_part(field).is_some() => break,
            _ => {
                let (place, is_on_the_button) = place_to_click(&parts).ok_or_else(covered)?;
                field.click(place)?;
                if is_on_the_button {
                    pickers.expect_one();
                }
                pickers.close_after_click(field)?;
                break;
            }
        };
        if clicked == Some(place) {
            return Err(covered());
        }
        field.click(place)?;
        let mut has_opened = pickers.close_after_click(field)?;
        if gets_the_keys(field, pickers, n, &mut has_opened)? {
            return Ok(());
        }
        if has_opened {
            break;
        }
        clicked = Some(place);
    }
    // Another part has the cursor, or the button that opens the calendar. Keys lead from there on.
    match go_with_keys_to(field, n)? {
        true => Ok(()),
        false => Err(opens_its_calendar()),
    }
}

/// Go from part to part, or from the button behind them. False when that leads nowhere.
fn go_with_keys_to(field: &impl InParts, n: usize) -> WinUseResult<bool> {
    const MOVES_WITHIN: Duration = Duration::from_millis(400);
    /// Each part is passed once, and the cursor can go on by itself after a number.
    const MOST: usize = 10;
    let mut at = focused_part(field);
    for _ in 0..MOST {
        if at == Some(n) {
            return Ok(true);
        }
        match at.is_some_and(|at| at < n) {
            true => field.press(&["tab"])?,
            false => field.press(&["shift", "tab"])?,
        }
        let (pressed, before) = (Instant::now(), at);
        while at == before {
            if pressed.elapsed() >= MOVES_WITHIN {
                return Ok(false);
            }
            at = focused_part(field);
        }
    }
    Ok(false)
}

/// The part that has the cursor, when that does not change any more.
fn focused_part(field: &impl InParts) -> Option<usize> {
    const STAYS_FOR: Duration = Duration::from_millis(40);
    const COMES_TO_REST_WITHIN: Duration = Duration::from_millis(400);
    let focused = || {
        let parts = field.parts().unwrap_or_default();
        parts.iter().position(|part| part.has_focus)
    };
    let began = Instant::now();
    let mut at = focused();
    loop {
        std::thread::sleep(STAYS_FOR);
        let now = focused();
        if now == at || began.elapsed() >= COMES_TO_REST_WITHIN {
            return now;
        }
        at = now;
    }
}

/// The same when the page does not tell what has the cursor.
fn put_cursor_blindly_into(
    field: &impl InParts,
    pickers: &Pickers,
    parts: &[NumberPart],
    n: usize,
    is_name: impl Fn(usize) -> bool,
) -> WinUseResult<()> {
    let is_free = |part: &NumberPart| matches!(part.place, PlaceOfPart::Free(_));
    if !parts.iter().all(is_free) {
        // The field scrolls, and nobody would know where its parts are then. Its button stays, has
        // the cursor after a click, and is behind all parts.
        let button = parts.iter().find_map(|part| match part.place {
            PlaceOfPart::UnderTheButton(place) => Some(place),
            _ => None,
        });
        field.click(button.ok_or_else(too_narrow)?)?;
        pickers.let_an_unseen_one_go(field);
        let mut back = parts[n..].iter().filter(|part| part.is_enabled);
        return back.try_for_each(|_| field.press(&["shift", "tab"]));
    }
    // Nobody knows how long a name is now. Only its beginning is where it was.
    let name = (0..=n).find(|&n| is_name(n) && parts[n].is_enabled);
    let place = match (name, parts[n].place) {
        (Some(name), _) => beginning_of(parts, name),
        (None, PlaceOfPart::Free(place)) => place,
        (None, _) => return Err(covered()),
    };
    field.click(place)?;
    pickers.let_an_unseen_one_go(field);
    // The arrows lead nowhere in Arabic.
    let mut between = parts[name.unwrap_or(n)..n]
        .iter()
        .filter(|part| part.is_enabled);
    between.try_for_each(|_| field.press(&["tab"]))
}

fn too_narrow() -> WinUseError {
    WinUseError::NotSupported(
        "This field is too narrow to show all of its parts, and another window covers it, so nothing was typed. Call it again with background=false."
            .into(),
    )
}

/// Whether a part has the focus after a click, when a calendar that the click has opened is closed
/// again.
fn gets_the_keys(
    field: &impl InParts,
    pickers: &Pickers,
    n: usize,
    has_opened: &mut bool,
) -> WinUseResult<bool> {
    const COMES_WITHIN: Duration = Duration::from_millis(400);
    let clicked = Instant::now();
    loop {
        *has_opened |= pickers.close(field)?;
        let parts = field.parts().unwrap_or_default();
        if parts.get(n).is_some_and(|part| part.has_focus) {
            return Ok(true);
        }
        let limit = if *has_opened {
            COMES_WITHIN
        } else {
            FIRST_OPENS_WITHIN
        };
        if clicked.elapsed() >= limit {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A place at the beginning of a part. In Arabic that is its right edge.
fn beginning_of(parts: &[NumberPart], n: usize) -> (i32, i32) {
    const INSIDE: i32 = 3;
    let (first, last) = (parts[0].rect, parts[parts.len() - 1].rect);
    let place = parts[n].rect;
    let x = match first.left > last.left {
        true => place.right - INSIDE,
        false => place.left + INSIDE,
    };
    (x, place.center().1)
}

/// Enter them, and wait for it. True when the field shows all of them then, and when it does not
/// tell.
fn enter(
    field: &impl InParts,
    pickers: &Pickers,
    numbers: &[Option<u32>],
    kinds: &[Part],
) -> WinUseResult<bool> {
    write_parts(field, pickers, numbers, kinds)?;
    comes_true(field, pickers, |parts| say(parts, numbers))
}

/// Wait until the parts of a field show what was typed. True also when it does not tell.
fn comes_true(
    field: &impl InParts,
    pickers: &Pickers,
    is_there: impl Fn(&[NumberPart]) -> bool,
) -> WinUseResult<bool> {
    /// Far more than a page takes for it, because nothing of this is wanted twice.
    const TELLS_WITHIN: Duration = Duration::from_millis(600);
    /// The same when a calendar has got some of the keys.
    const TELLS_SOON: Duration = Duration::from_millis(150);
    let (mut typed, mut within) = (Instant::now(), TELLS_WITHIN);
    loop {
        // One that opens by itself may have opened with the last key, and then nothing is missing.
        if pickers.close_after_keys(field)? {
            if !field.tells() {
                return Ok(false);
            }
            (typed, within) = (Instant::now(), TELLS_SOON);
        }
        if !field.tells() || is_there(&field.parts().unwrap_or_default()) {
            return Ok(true);
        }
        if typed.elapsed() >= within {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether the parts of a field show these numbers.
fn say(parts: &[NumberPart], numbers: &[Option<u32>]) -> bool {
    let is_entered = |(part, number): (&NumberPart, &Option<u32>)| match number {
        Some(number) => !part.is_empty && part.now == *number,
        None => part.is_empty || !part.is_enabled,
    };
    parts.len() == numbers.len() && parts.iter().zip(numbers).all(is_entered)
}

/// The number of a moment in the way in which a part counts. Hours go from 1 to 12 or from 0 to
/// 23, and in some languages from 0 to 11 or from 1 to 24.
fn number_for(part: &NumberPart, kind: Part, kinds: &[Part], moment: Moment) -> Option<u32> {
    let number = moment.number(kind)?;
    Some(match (kind, kinds.contains(&Part::Half)) {
        (Part::Hour, true) if part.least == 0 => number % 12,
        (Part::Hour, true) => hour_of_twelve(number),
        (Part::Hour, false) if part.most == 24 && number == 0 => 24,
        _ => number,
    })
}

/// What the parts of a field of a page are, by the numbers that each can be. `None` when they can
/// be more than one thing: within a few days of one month nobody can tell which is which.
fn kinds_of(parts: &[NumberPart]) -> Option<Vec<Part>> {
    use Part::{Day, Half, Hour, Minute, Month, Second, Year};
    const DATES: [&[Part]; 7] = [
        &[],
        &[Year, Month, Day],
        &[Year, Day, Month],
        &[Month, Day, Year],
        &[Day, Month, Year],
        &[Year, Month],
        &[Month, Year],
    ];
    const TIMES: [&[Part]; 7] = [
        &[],
        &[Hour, Minute],
        &[Hour, Minute, Second],
        &[Half, Hour, Minute],
        &[Half, Hour, Minute, Second],
        &[Hour, Minute, Half],
        &[Hour, Minute, Second, Half],
    ];
    let all = DATES
        .iter()
        .flat_map(|date| TIMES.iter().map(|time| [*date, *time].concat()));
    let mut fitting = all.filter(|kinds| !kinds.is_empty() && can_be(parts, kinds));
    fitting.next().filter(|_| fitting.next().is_none())
}

/// Whether the parts of a field can be these. A part has all of its numbers, or fewer when a
/// limit of the field lies within the only year, month, day or hour that is left.
fn can_be(parts: &[NumberPart], kinds: &[Part]) -> bool {
    let is_fixed = |part: &NumberPart| part.least == part.most;
    let fits = |(part, &kind): (&NumberPart, &Part)| {
        let numbers = (part.least, part.most);
        let has_all = match kind {
            Part::Year => numbers.0 > 0 && numbers.1 >= 1_000,
            Part::Month => numbers == (1, 12),
            Part::Day => numbers.0 == 1 && (28..=31).contains(&numbers.1),
            Part::Hour => matches!(numbers, (0, 23) | (1, 12) | (0, 11) | (1, 24)),
            Part::Minute | Part::Second => numbers == (0, 59),
            Part::Half => numbers == (1, 2),
        };
        let (first, last) = match kind {
            Part::Year | Part::Half => return has_all,
            Part::Month => (1, 12),
            Part::Day => (1, 31),
            Part::Hour => (0, 24),
            Part::Minute | Part::Second => (0, 59),
        };
        let mut greater = parts.iter().zip(kinds).filter(|(_, it)| **it < kind);
        has_all || first <= numbers.0 && numbers.1 <= last && greater.all(|(it, _)| is_fixed(it))
    };
    // Within one year a week can look the same as a month without a name.
    let year = parts.iter().zip(kinds).find(|(_, it)| **it == Part::Year);
    let can_be_a_week = !kinds.contains(&Part::Day)
        && year.is_some_and(|(year, _)| is_fixed(year))
        && !parts.iter().any(|part| part.is_word);
    parts.len() == kinds.len() && parts.iter().zip(kinds).all(fits) && !can_be_a_week
}

/// What the parts of a field of a page show, written as a date is typed.
fn said_by(parts: &[NumberPart]) -> String {
    let entered = |part: &NumberPart| (!part.is_empty).then_some(part.now);
    let Some(kinds) = kinds_of(parts) else {
        let numbers = parts.iter().filter_map(entered);
        let numbers: Vec<String> = numbers.map(|number| number.to_string()).collect();
        return numbers.join(" ");
    };
    if parts.iter().all(|part| part.is_empty) {
        return String::new();
    }
    let number = |kind: Part| {
        let at = kinds.iter().position(|it| *it == kind)?;
        Some(entered(&parts[at]))
    };
    let hour = match (number(Part::Hour), number(Part::Half)) {
        (Some(Some(hour)), Some(half)) => Some(half.map(|half| hour % 12 + (half - 1) * 12)),
        (hour, _) => hour,
    };
    let join = |numbers: [Option<Option<u32>>; 3], first: usize, sign: &str| {
        let numbers = numbers.into_iter().zip([first, 2, 2]);
        let numbers = numbers.filter_map(|(number, width)| {
            Some(match number? {
                Some(number) => format!("{number:0width$}"),
                None => "_".repeat(width),
            })
        });
        numbers.collect::<Vec<_>>().join(sign)
    };
    let date = [Part::Year, Part::Month, Part::Day].map(number);
    let time = [hour, number(Part::Minute), number(Part::Second)];
    let both = [join(date, 4, "-"), join(time, 2, ":")];
    let shown = both.iter().filter(|it| !it.is_empty());
    shown.map(String::as_str).collect::<Vec<_>>().join("T")
}

/// What a field with these parts gets. `None`: it is emptied.
fn asked_for(text: &str, parts: &[Part]) -> WinUseResult<Option<Moment>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let has = |part| parts.contains(&part);
    let (date, day, time) = (has(Part::Year), has(Part::Day), has(Part::Hour));
    let fits = |moment: &Moment| {
        let with_day = moment.date.is_none_or(|(_, _, it)| it.is_some() == day);
        // A second that the field does not have would be lost.
        let second = moment.time.and_then(|(_, _, second)| second);
        let with_second = second.is_none_or(|it| it == 0 || has(Part::Second));
        moment.date.is_some() == date && moment.time.is_some() == time && with_day && with_second
    };
    match Moment::read(text).filter(fits) {
        Some(moment) if moment.exists() => Ok(Some(moment)),
        Some(_) => Err(WinUseError::InvalidParams(
            "This date or time does not exist. Nothing was typed.".into(),
        )),
        None => Err(WinUseError::InvalidParams(format!(
            "This field takes {}. Nothing was typed.",
            match (date, day, time) {
                (true, true, true) => "a date and a time, written like 2026-12-24T18:05",
                (true, true, false) => "a date, written like 2026-12-24",
                (true, false, _) => "a month, written like 2026-12",
                (false, _, _) => "a time, written like 18:05",
            }
        ))),
    }
}

fn not_taken() -> WinUseError {
    WinUseError::NotSupported(
        "This field did not take this date or time, so it says again what it said before. It may have limits, or take only some values."
            .into(),
    )
}

fn not_put_back() -> WinUseError {
    WinUseError::NotSupported(
        "This field did not take this date or time, and what it said before could not be put back. Look at it (observe) before you go on."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use Part::*;

    #[test]
    fn only_what_can_be_read_in_one_way_is_a_moment() {
        let date = |y, m, d| (Some((y, m, d)), None);
        let time = |h, m, s| (None, Some((h, m, s)));
        for (text, (date, time)) in [
            ("2026-12-24", date(2026, 12, Some(24))),
            (" 2026/1/5 ", date(2026, 1, Some(5))),
            ("2026. 12. 24.", date(2026, 12, Some(24))),
            ("2026年3月20日", date(2026, 3, Some(20))),
            ("2028-02-29", date(2028, 2, Some(29))),
            ("2028-04", date(2028, 4, None)),
            ("18:05", time(18, 5, None)),
            ("T18:05", time(18, 5, None)),
            ("07:08:09", time(7, 8, Some(9))),
            ("6:05 PM", time(18, 5, None)),
            ("12:30 am", time(0, 30, None)),
            ("6:05  PM ", time(18, 5, None)),
        ] {
            assert_eq!(Moment::parse(text), Some(Moment { date, time }), "{text}");
        }
        let both = Moment::parse("2026-12-24T10:15").unwrap();
        for same in [
            "2026-12-24 10:15",
            "2026年12月24日10:15",
            "2026. 12. 24. 10:15 AM",
        ] {
            assert_eq!(Moment::parse(same), Some(both), "{same}");
        }
        assert!(both.date.is_some() && both.time.is_some());
        for text in [
            "",
            "24",
            "3.5",
            "03/04/2026",
            "tomorrow",
            "2026-13-01",
            "2026-12-32",
            "2026-02-29",
            "1900-02-29",
            "2026-04-31",
            "25:00",
            "13:00 PM",
            "2026-12-24T10:15Z",
            "T2026-12-24",
            "日18:05",
            "10:15:30:40",
            // Behind the time there is how far it is from that of Greenwich, or a fraction.
            "2026-12-24T10:15-05",
            "2026-12-24T10:15-05:00",
            "2026-12-24T10:15+05:30",
            "2026-12-24T10:15 07",
            "2026-12-24T09:15.5",
            "2026-12-24T09:15:30.5",
            "2026-12-24T09:15/30",
            "18:05-19",
            "18:05-19:30",
            "18:05 19:30",
            "05-10:15",
            "10:15.",
            "10:15:",
            ":10:15",
            "010:15",
            // Not whole.
            "2026-12T10:15",
            "2026-12-24T",
            "2026-12-24T10",
            "2026-12-24 PM",
            "2026",
            "1234.5",
            "1999.10",
            "0.00",
            "1234.12",
        ] {
            assert_eq!(Moment::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_moment_is_known_again_in_the_order_of_any_country() {
        let says = |typed: &str, shown: &str| Moment::parse(typed).unwrap().is_said_by(shown);
        assert!(says("2026-12-24", "12/24/2026"));
        assert!(says("2026-12-24", "2026年12月24日 星期四"));
        assert!(says("2026-03-03", "3.3.2026"));
        assert!(!says("2026-03-03", "3.4.2026"));
        assert!(says("2026-12", "December 2026") && !says("2026-11", "December 2026"));
        assert!(says("18:05", "06:05 PM") && says("00:30", "上午 12:30"));
        assert!(says("2026-12-24", "24.12.2026 10:15") && says("10:15", "10:15:00"));
        assert!(!says("10:45", "9:45") && !says("10:15", "10:15:30"));
        assert!(!says("2026-12-24", "") && !says("2026-12-24T10:15", "24.12.2026"));
        // Nobody can tell which country this is from, but the time is told.
        assert!(says("2026-04-03", "3/4/2026") && says("2026-04-03", "4/3/2026"));
        assert!(says("19:05", "07:05 p. m.") && !says("07:05", "07:05 p. m."));
        assert!(says("2026-04-03T10:15", "2026-04-03T10:15:00"));
    }

    #[test]
    fn there_is_a_moment_before_and_after_each() {
        let parts = |text: &str| {
            let mut parts = vec![Year, Month, Day, Hour, Minute, Second];
            parts.truncate(4 + text.matches(':').count());
            parts
        };
        for (before, after) in [
            ("2026-03-04", "2026-03-05"),
            ("2026-02-28", "2026-03-01"),
            ("2025-12-31", "2026-01-01"),
            ("2026-03", "2026-04"),
            ("2025-12", "2026-01"),
            ("16:59", "17:00"),
            ("16:59:59", "17:00:00"),
            ("2026-02-28T23:59", "2026-03-01T00:00"),
            ("2026-02-28T23:59:59", "2026-03-01T00:00:00"),
        ] {
            let [first, last] =
                [before, after].map(|text| Moment::parse(text).unwrap().with_seconds());
            let next = first.beside(&parts(before), true).unwrap();
            assert_eq!(next, last, "after {before}");
            let previous = last.beside(&parts(after), false).unwrap();
            assert_eq!(previous, first, "before {after}");
            assert!(first < last);
        }
        // Without a date the day is over.
        let midnight = Moment::parse("00:00").unwrap();
        assert_eq!(midnight.beside(&[Hour, Minute], false), None);
    }

    fn part((least, most): (u32, u32)) -> NumberPart {
        NumberPart {
            rect: Rect::new(0, 0, 10, 10),
            place: PlaceOfPart::Free((5, 5)),
            now: 0,
            least,
            most,
            is_empty: true,
            is_word: false,
            is_enabled: true,
            has_focus: false,
        }
    }

    const YEARS: (u32, u32) = (1, 275_760);
    const HALVES: (u32, u32) = (1, 2);

    #[test]
    fn the_parts_of_a_field_in_a_page_are_known_by_their_limits() {
        let kinds = |limits: &[(u32, u32)]| {
            let parts: Vec<NumberPart> = limits.iter().copied().map(part).collect();
            kinds_of(&parts)
        };
        // English, Chinese and German; the last year that a page knows, and one with a limit.
        assert_eq!(
            kinds(&[(1, 12), (1, 31), YEARS]),
            Some(vec![Month, Day, Year])
        );
        assert_eq!(
            kinds(&[(1, 2030), (1, 12), (1, 31)]),
            Some(vec![Year, Month, Day])
        );
        let all = kinds(&[(1, 31), (1, 12), YEARS, (0, 23), (0, 59)]);
        assert_eq!(all, Some(vec![Day, Month, Year, Hour, Minute]));
        let clock = kinds(&[(1, 12), (0, 59), (0, 59), HALVES]);
        assert_eq!(clock, Some(vec![Hour, Minute, Second, Half]));
        assert_eq!(
            kinds(&[HALVES, (1, 12), (0, 59)]),
            Some(vec![Half, Hour, Minute])
        );
        assert_eq!(kinds(&[(1, 12), YEARS]), Some(vec![Month, Year]));
        // Between one and two in the morning, and three minutes of one hour.
        assert_eq!(kinds(&[(1, 2), (0, 59)]), Some(vec![Hour, Minute]));
        assert_eq!(
            kinds(&[(1, 2), (0, 59), HALVES]),
            Some(vec![Hour, Minute, Half])
        );
        assert_eq!(
            kinds(&[(10, 10), (0, 2), HALVES]),
            Some(vec![Hour, Minute, Half])
        );
        // A few days in March: the month and the year have only one number left.
        let march = kinds(&[(3, 3), (2, 9), (2026, 2026)]);
        assert_eq!(march, Some(vec![Month, Day, Year]));
        let march = kinds(&[(2, 9), (3, 3), (2026, 2026)]);
        assert_eq!(march, Some(vec![Day, Month, Year]));
        // Only one day is left, a week, weeks of one year, thousandths, and two amounts.
        for limits in [
            &[(3, 3), (5, 5), (2026, 2026)][..],
            &[(1, 53), YEARS],
            &[(10, 12), (2026, 2026)],
            &[(0, 23), (0, 59), (0, 59), (0, 999)],
            &[(0, 100_000), (0, 12)],
            &[(0, 100_000), (1, 12)],
            &[(3, 9), (2026, 2030)],
            &[],
        ] {
            assert_eq!(kinds(limits), None, "{limits:?}");
        }
        // With a name it can only be a month.
        let mut months = [part((3, 10)), part((2026, 2026))];
        assert_eq!(kinds_of(&months), None);
        months[0].is_word = true;
        assert_eq!(kinds_of(&months), Some(vec![Month, Year]));
    }

    /// A field of a page: each of its parts is ten wide, and the name of a month is longer.
    struct Played {
        parts: RefCell<Vec<NumberPart>>,
        cursor: Cell<usize>,
        /// Something lies over the part at this place, and gets its clicks.
        is_covered_at: Option<usize>,
        tells_what_covers_it: bool,
        clicks: Cell<usize>,
        /// As in Arabic, from the right to the left.
        is_mirrored: bool,
        /// What it tells while it is covered: how it was before.
        when_covered: Option<Vec<NumberPart>>,
        /// The part at this place cannot be changed.
        is_stuck: Option<usize>,
        /// The program goes back to the first of these when it gets the second one.
        refuses: Option<(&'static str, &'static str)>,
        opens: Opens,
        /// The calendar that is open. It gets all keys.
        picker: Cell<Option<isize>>,
        /// Those of another window of the browser.
        of_others: Vec<isize>,
        /// As many as were open until now.
        pickers: Cell<isize>,
        /// Keys that the page itself got, and nothing in it.
        lost: Cell<usize>,
        /// The digits that one part has got until now, as a number.
        typed: Cell<u32>,
        /// The page does not tell of its parts.
        is_silent: bool,
        /// How often it takes keys. Then the page puts another field in its place.
        stays_for: Cell<usize>,
    }

    /// What opens the calendar of a field.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Opens {
        Nothing,
        AnyClick,
        /// The first click, which gives it the focus.
        Focus,
        /// Its button, which lies over all of it. That has the cursor then.
        Button,
        /// The same button, but over the last part only.
        ButtonAtTheEnd,
        /// The page opens it once, long after the click.
        Late,
        /// The page opens that of the next field, whenever this one says something else.
        EachDate,
    }

    impl Played {
        fn new(limits: &[(u32, u32)], now: &[u32]) -> Self {
            let mut parts: Vec<NumberPart> = limits.iter().copied().map(part).collect();
            for (part, now) in parts.iter_mut().zip(now) {
                (part.now, part.is_empty) = (*now, false);
            }
            let field = Self {
                parts: RefCell::new(parts),
                cursor: Cell::new(usize::MAX),
                is_covered_at: None,
                tells_what_covers_it: false,
                clicks: Cell::new(0),
                is_mirrored: false,
                when_covered: None,
                is_stuck: None,
                refuses: None,
                opens: Opens::Nothing,
                picker: Cell::new(None),
                of_others: Vec::new(),
                pickers: Cell::new(0),
                lost: Cell::new(0),
                typed: Cell::new(0),
                is_silent: false,
                stays_for: Cell::new(usize::MAX),
            };
            field.lay_out();
            field
        }

        fn lay_out(&self) {
            let mut left = 0;
            let mut parts = self.parts.borrow_mut();
            let last = parts.len() - 1;
            for (n, part) in parts.iter_mut().enumerate() {
                let long = if part.is_word {
                    part.now as i32 * 10
                } else {
                    0
                };
                let right = left + 10 + long;
                part.rect = match self.is_mirrored {
                    true => Rect::new(-right, 0, -left, 10),
                    false => Rect::new(left, 0, right, 10),
                };
                let is_free = match self.opens {
                    Opens::Button => false,
                    Opens::ButtonAtTheEnd => n < last,
                    _ => true,
                };
                part.place = match is_free {
                    true => PlaceOfPart::Free(part.rect.center()),
                    false => PlaceOfPart::UnderTheButton(part.rect.center()),
                };
                left = right + 5;
            }
        }

        fn open(&self) {
            self.pickers.set(self.pickers.get() + 1);
            self.picker.set(Some(self.pickers.get()));
        }

        fn change(&self, change: impl Fn(&mut NumberPart)) {
            if self.picker.get().is_some() {
                return;
            }
            if self.cursor.get() >= self.parts.borrow().len() {
                self.lost.set(self.lost.get() + 1);
                return;
            }
            if self.is_stuck != Some(self.cursor.get()) {
                change(&mut self.parts.borrow_mut()[self.cursor.get()]);
            }
            if let Some((before, _)) = self.refuses.filter(|(_, it)| self.says() == *it) {
                let before = Moment::parse(before).unwrap();
                let mut parts = self.parts.borrow_mut();
                let kinds = kinds_of(&parts).unwrap();
                for (part, kind) in parts.iter_mut().zip(kinds) {
                    part.now = before.number(kind).unwrap();
                }
            }
            self.lay_out();
            let is_a_date = self.parts.borrow().iter().all(|part| !part.is_empty);
            if self.opens == Opens::EachDate && is_a_date {
                self.open();
            }
        }

        fn says(&self) -> String {
            said_by(&self.parts.borrow())
        }
    }

    impl Hands for Played {
        fn click(&self, (x, y): (i32, i32)) -> WinUseResult<()> {
            let parts = self.parts.borrow();
            let hit = parts.iter().position(|part| part.rect.contains(x, y));
            let hit = hit.expect("the click hits a part");
            self.clicks.set(self.clicks.get() + 1);
            self.typed.set(0);
            self.picker.set(None);
            if self.is_covered_at == Some(hit) {
                return Ok(());
            }
            let (button, is_first) = (parts.len(), self.cursor.get() > parts.len());
            let hits_the_button = matches!(parts[hit].place, PlaceOfPart::UnderTheButton(_));
            self.cursor.set(if hits_the_button { button } else { hit });
            let opens = match self.opens {
                Opens::Nothing | Opens::Late | Opens::EachDate => false,
                Opens::AnyClick => true,
                Opens::Focus => is_first,
                Opens::Button | Opens::ButtonAtTheEnd => hits_the_button,
            };
            // Only the first one is slow enough to take the keys when the page is covered.
            if opens && (self.tells() || self.pickers.get() == 0) {
                self.open();
            }
            Ok(())
        }

        fn write(&self, text: &str) -> WinUseResult<()> {
            let is_word = |part: &NumberPart| part.is_word;
            assert!(!self
                .parts
                .borrow()
                .get(self.cursor.get())
                .is_some_and(is_word));
            if self.opens == Opens::Late && self.pickers.get() == 0 {
                self.open();
            }
            self.stays_for.set(self.stays_for.get().saturating_sub(1));
            // One digit after the other. A calendar that one of them opens gets the next ones.
            for digit in text.chars() {
                let digit = digit.to_digit(10).expect("a number");
                if self.picker.get().is_none() {
                    let typed = self.typed.get() * 10 + digit;
                    self.typed.set(typed);
                    self.change(|part| (part.now, part.is_empty) = (typed, false));
                }
            }
            Ok(())
        }

        fn press(&self, keys: &[&str]) -> WinUseResult<()> {
            match (keys, self.picker.get()) {
                (["escape"], None) => panic!("this would close the dialog around the field"),
                // What was typed until then is not forgotten.
                (["escape"], Some(_)) => {
                    self.picker.set(None);
                    return Ok(());
                }
                (_, Some(_)) => {}
                (["tab"], None) => self.cursor.set(self.cursor.get() + 1),
                (["shift", "tab"], None) => self.cursor.set(self.cursor.get().wrapping_sub(1)),
                _ => self.press_in_a_part(keys),
            }
            self.typed.set(0);
            Ok(())
        }
    }

    impl Played {
        fn press_in_a_part(&self, keys: &[&str]) {
            self.change(|part| match (keys, part.is_empty) {
                (["delete"], _) => (part.now, part.is_empty) = (0, true),
                (["up"], true) => (part.now, part.is_empty) = (part.least, false),
                (["down"], true) => (part.now, part.is_empty) = (part.most, false),
                (["up"], false) => part.now += 1,
                (["down"], false) => part.now -= 1,
                _ => panic!("nobody needs {keys:?} here"),
            });
        }
    }

    impl InParts for Played {
        fn parts(&self) -> Option<Vec<NumberPart>> {
            if self.is_silent {
                return None;
            }
            if self.stays_for.get() == 0 {
                return Some(Vec::new());
            }
            if let Some(told) = &self.when_covered {
                return Some(told.clone());
            }
            let mut parts = self.parts.borrow().clone();
            for (n, part) in parts.iter_mut().enumerate() {
                part.has_focus = n == self.cursor.get();
            }
            Some(parts)
        }

        fn tells(&self) -> bool {
            self.when_covered.is_none()
        }

        fn is_covered(&self, (x, y): (i32, i32)) -> bool {
            let covered = self.is_covered_at.filter(|_| self.tells_what_covers_it);
            covered.is_some_and(|n| self.parts.borrow()[n].rect.contains(x, y))
        }

        fn open_pickers(&self) -> Vec<isize> {
            // One that is open over a covered page is not shown.
            let open = self.picker.get().filter(|_| self.tells());
            self.of_others.iter().copied().chain(open).collect()
        }

        fn wait(&self, _: Duration) {
            assert!(!self.tells());
            self.picker.set(None);
        }
    }

    #[test]
    fn each_part_of_a_field_in_a_page_gets_its_number() {
        let english: &[(u32, u32)] = &[(1, 12), (1, 31), YEARS];
        let german: &[(u32, u32)] = &[(1, 31), (1, 12), YEARS];
        for limits in [english, german] {
            let field = Played::new(limits, &[]);
            fill_in_page(&field, "2026-04-03").unwrap();
            assert_eq!(field.says(), "2026-04-03");
            fill_in_page(&field, "").unwrap();
            assert_eq!(field.says(), "");
        }
        for (hours, half) in [
            ((1, 12), true),
            ((0, 11), true),
            ((0, 23), false),
            ((1, 24), false),
        ] {
            let mut limits = vec![hours, (0, 59)];
            limits.extend(half.then_some(HALVES));
            let field = Played::new(&limits, &[]);
            for time in ["00:30", "07:05", "12:00", "18:05", "23:59"] {
                fill_in_page(&field, time).unwrap();
                let shown = field.says().replace("24:", "00:");
                assert_eq!(shown, time, "{limits:?}");
            }
        }
        // What stands behind the name of a month moves when that changes.
        let field = Played::new(&[(1, 12), YEARS], &[3, 2026]);
        field.parts.borrow_mut()[0].is_word = true;
        field.lay_out();
        fill_in_page(&field, "2027-11").unwrap();
        assert_eq!(field.says(), "2027-11");
    }

    #[test]
    fn a_field_in_a_page_takes_all_or_says_what_it_said() {
        let limits: &[(u32, u32)] = &[(3, 3), (2, 9), (2026, 2026)];
        let field = Played::new(limits, &[3, 5, 2026]);
        fill_in_page(&field, "2026-03-07").unwrap();
        for outside in ["2026-03-10", "2026-04-05", "2027-03-05"] {
            let why = fill_in_page(&field, outside).unwrap_err();
            assert_eq!(why.code(), "INVALID_PARAMS", "{why}");
        }
        assert_eq!(field.says(), "2026-03-07");
        // The program does not let go of the month.
        let mut field = Played::new(&[(1, 31), (1, 12), YEARS], &[5, 3, 2026]);
        field.is_stuck = Some(1);
        let why = fill_in_page(&field, "2027-04-06").unwrap_err();
        assert!(why.to_string().contains("says again"), "{why}");
        assert_eq!(field.says(), "2026-03-05");
        // It lets go of it, but takes no Saturday, and one comes into being on the way.
        field.is_stuck = None;
        field.refuses = Some(("2026-03-05", "2026-03-07"));
        fill_in_page(&field, "2026-04-07").unwrap();
        assert_eq!(field.says(), "2026-04-07");
        let why = fill_in_page(&field, "2026-03-07").unwrap_err();
        assert!(why.to_string().contains("says again"), "{why}");
        assert_eq!(field.says(), "2026-04-07");
    }

    #[test]
    fn a_part_that_something_lies_over_gets_no_keys_and_no_other_one_gets_them() {
        for covered in 0..3 {
            let mut field = Played::new(&[(1, 31), (1, 12), YEARS], &[5, 3, 2026]);
            field.is_covered_at = Some(covered);
            let why = fill_in_page(&field, "2027-04-06").unwrap_err();
            assert_eq!(why.code(), "STALE_ELEMENT", "{why}");
            assert_eq!(field.says(), "2026-03-05", "{covered}");
            // When the page knows it before, nothing is clicked at all.
            (field.tells_what_covers_it, field.clicks) = (true, Cell::new(0));
            assert!(fill_in_page(&field, "2027-04-06").is_err());
            assert_eq!(field.clicks.get(), 0);
        }
    }

    #[test]
    fn a_page_that_is_covered_gets_each_number_where_it_belongs() {
        for is_mirrored in [false, true] {
            let mut field = Played::new(&[(1, 12), YEARS], &[9, 2026]);
            field.parts.borrow_mut()[0].is_word = true;
            field.is_mirrored = is_mirrored;
            field.lay_out();
            // It goes on telling this, with a name that is longer or shorter than the one it has.
            field.when_covered = field.parts();
            for month in ["2027-11", "2028-01", "2026-05"] {
                fill_in_page(&field, month).unwrap();
                assert_eq!(field.says(), month);
            }
        }
    }

    #[test]
    fn a_calendar_that_opens_by_itself_gets_no_keys_and_is_closed() {
        use Opens::*;
        for opens in [AnyClick, Focus, Button, ButtonAtTheEnd, Late] {
            for is_covered in [false, true] {
                // Nobody can know of a late one then.
                if is_covered && opens == Late {
                    continue;
                }
                let mut field = Played::new(&[(1, 12), (1, 31), YEARS], &[5, 6, 2026]);
                field.opens = opens;
                field.lay_out();
                field.when_covered = field.parts().filter(|_| is_covered);
                let filled = fill_in_page(&field, "2027-04-03");
                assert!(filled.is_ok(), "{opens:?} {is_covered} {filled:?}");
                assert_eq!(field.says(), "2027-04-03", "{opens:?} {is_covered}");
                assert_eq!(field.picker.get(), None, "{opens:?} {is_covered}");
                assert_eq!(field.lost.get(), 0, "{opens:?} {is_covered}");
            }
        }
    }

    /// A date for a journey opened the calendar for the way back: the date was there, and it was
    /// taken for one that has got only some of its digits, and wiped out.
    #[test]
    fn a_calendar_that_opens_with_the_last_digit_takes_nothing_away() {
        for text in ["2026-04-03", "2026-12-24", "2027-10-10", ""] {
            for is_word in [false, true] {
                let mut field = Played::new(&[(1, 12), (1, 31), YEARS], &[5, 6, 2026]);
                field.opens = Opens::EachDate;
                field.parts.borrow_mut()[0].is_word = is_word;
                field.lay_out();
                let filled = fill_in_page(&field, text);
                assert!(filled.is_ok(), "{text} {is_word}: {filled:?}");
                assert_eq!(field.says(), text, "{is_word}");
                assert_eq!((field.picker.get(), field.lost.get()), (None, 0), "{text}");
            }
        }
        // One part of it.
        let mut field = Played::new(&[(0, 23), (0, 59)], &[8, 30]);
        field.opens = Opens::EachDate;
        for (n, number) in [(1, "5"), (0, "18"), (1, "45")] {
            let part = field.parts.borrow()[n].rect;
            fill_in_part(&field, part, number).unwrap();
        }
        assert_eq!((field.says().as_str(), field.picker.get()), ("18:45", None));
    }

    #[test]
    fn a_calendar_that_was_open_before_is_closed_with_a_click() {
        // Escape would take back what was chosen in it.
        let mut field = Played::new(&[(1, 12), (1, 31), YEARS], &[5, 6, 2026]);
        field.open();
        fill_in_page(&field, "2027-04-03").unwrap();
        assert_eq!(
            (field.says().as_str(), field.picker.get()),
            ("2027-04-03", None)
        );
        assert_eq!(field.clicks.get(), 4);
        // One of another window stays, and gets no Escape.
        field.of_others = vec![-1];
        fill_in_page(&field, "2027-04-05").unwrap();
        assert_eq!(field.says(), "2027-04-05");
        (field.of_others, field.clicks) = (Vec::new(), Cell::new(4));
        // A text that it does not take closes nothing, and neither does one that is covered.
        field.open();
        assert!(fill_in_page(&field, "tomorrow").is_err());
        (field.is_covered_at, field.tells_what_covers_it) = (Some(0), true);
        assert!(fill_in_page(&field, "2027-04-05").is_err());
        assert!(field.picker.get().is_some() && field.clicks.get() == 4);
    }

    #[test]
    fn one_part_of_a_field_takes_one_number() {
        use Opens::*;
        for opens in [Nothing, AnyClick, Button, ButtonAtTheEnd, Late] {
            // A week, which is no date that could be typed as a whole.
            let mut field = Played::new(&[(1, 53), YEARS], &[10, 2026]);
            field.opens = opens;
            field.lay_out();
            let part = |n: usize| field.parts.borrow()[n].rect;
            fill_in_part(&field, part(0), " 12 ").unwrap();
            fill_in_part(&field, part(1), "2027").unwrap();
            let now = field
                .parts()
                .unwrap()
                .iter()
                .map(|part| part.now)
                .collect::<Vec<_>>();
            assert_eq!(now, [12, 2027], "{opens:?}");
            assert_eq!(
                (field.picker.get(), field.lost.get()),
                (None, 0),
                "{opens:?}"
            );
            for wrong in ["54", "0", "-3", "2.5"] {
                let why = fill_in_part(&field, part(0), wrong).unwrap_err();
                assert!(why.to_string().contains("from 1 to 53"), "{why}");
            }
        }
        // The name of a month, no number, and a part that the program keeps as it is.
        let mut field = Played::new(&[(1, 12), YEARS], &[3, 2026]);
        field.parts.borrow_mut()[0].is_word = true;
        field.lay_out();
        let month = field.parts.borrow()[0].rect;
        fill_in_part(&field, month, "11").unwrap();
        assert_eq!(field.says(), "2026-11");
        let year = field.parts.borrow()[1].rect;
        fill_in_part(&field, year, "").unwrap();
        assert_eq!(field.says(), "____-11");
        fill_in_part(&field, year, "2026").unwrap();
        field.is_stuck = Some(1);
        let why = fill_in_part(&field, year, "2027").unwrap_err();
        assert!(why.to_string().contains("says again"), "{why}");
        assert_eq!(field.says(), "2026-11");
    }

    #[test]
    fn nothing_is_typed_when_the_page_does_not_tell_its_parts() {
        let mut field = Played::new(&[(1, 12), (1, 31), YEARS], &[5, 6, 2026]);
        field.is_silent = true;
        let why = fill_in_page(&field, "2027-04-03").unwrap_err();
        assert_eq!(why.code(), "TIMEOUT", "{why}");
        assert_eq!(
            (field.says().as_str(), field.clicks.get()),
            ("2026-05-06", 0)
        );
    }

    /// Before the first click nothing was typed, and after it nobody can say so.
    #[test]
    fn a_field_that_goes_away_while_it_is_filled_in_is_no_field_that_was_left_alone() {
        for stays_for in 0..3 {
            let field = Played::new(&[(1, 12), (1, 31), YEARS], &[]);
            field.stays_for.set(stays_for);
            let why = fill_in_page(&field, "2027-04-03").unwrap_err().to_string();
            let is_untouched = why.contains("nothing was typed");
            assert_eq!(is_untouched, stays_for == 0, "{stays_for}: {why}");
            assert_eq!(why.contains("has changed"), stays_for > 0, "{why}");
        }
    }

    #[test]
    fn a_field_of_a_page_is_told_as_a_date_is_typed() {
        let mut parts: Vec<NumberPart> = [(1, 31), (1, 12), YEARS, (1, 12), (0, 59), HALVES]
            .into_iter()
            .map(part)
            .collect();
        assert_eq!(said_by(&parts), "");
        for (part, now) in parts.iter_mut().zip([3, 4, 2026, 12, 5, 1]) {
            (part.now, part.is_empty) = (now, false);
        }
        assert_eq!(said_by(&parts), "2026-04-03T00:05");
        parts[0].is_empty = true;
        parts[5].now = 2;
        assert_eq!(said_by(&parts), "2026-04-__T12:05");
        parts[5].is_empty = true;
        assert_eq!(said_by(&parts), "2026-04-__T__:05");
    }

    #[test]
    fn a_field_says_what_it_takes() {
        let refused = |text, parts: &[Part]| asked_for(text, parts).unwrap_err().to_string();
        assert!(refused("tomorrow", &[Year, Month, Day]).contains("2026-12-24."));
        assert!(refused("03/04/2026", &[Year, Month, Day]).contains("2026-12-24."));
        assert!(refused("2026-12-24", &[Year, Month, Day, Hour, Minute]).contains("T18:05"));
        assert!(refused("2026-12-24", &[Month, Year]).contains("like 2026-12."));
        assert!(refused("2026-12-24T10:00", &[Hour, Minute]).contains("like 18:05"));
        assert!(refused("2026-02-30", &[Year, Month, Day]).contains("does not exist"));
        // The seconds would be lost.
        assert!(refused("18:05:30", &[Hour, Minute]).contains("like 18:05"));
        assert!(asked_for("18:05:00", &[Hour, Minute]).is_ok());
        assert_eq!(asked_for("  ", &[Hour, Minute]).unwrap(), None);
    }

    #[test]
    fn a_part_takes_one_number_and_more_is_for_the_field() {
        assert!(!has_many_numbers("12") && !has_many_numbers("") && !has_many_numbers("+5 "));
        assert!(has_many_numbers("2026-12-24") && has_many_numbers("03/04/2026"));
    }
}
