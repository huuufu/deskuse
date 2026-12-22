//! Dates and times. A field for them consists of parts, one for the year, one for the month and
//! so on, in the order of the country, and each takes only its own number. So a date that is
//! typed has to be taken apart first.

use std::time::{Duration, Instant};

use winuse_common::{ElementNode, WinUseError, WinUseResult};

use crate::behind::{class_of, is_qt, place_of, style_of, wait_until_read};
use crate::locale::halves_of_the_day;
use crate::page::is_page;
use crate::uia::{uia_field_around, uia_parts_of, uia_value_of, ControlAt, NumberPart};
use crate::window_text::text_of_control;

/// A date, a time or both, as a caller writes them: 2026-12-24, 18:05, 2026-12-24T18:05:30.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// Year, month and day. The day is missing where only a month is asked for.
    date: Option<(u32, u32, Option<u32>)>,
    /// Hour of 24, minute and second.
    time: Option<(u32, u32, Option<u32>)>,
}

impl Moment {
    /// Only what can be read in one way: 03/04/2026 is another day in every country.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (text, half) = match text.rsplit_once(' ') {
            Some((rest, half)) if half.eq_ignore_ascii_case("am") => (rest, Some(0)),
            Some((rest, half)) if half.eq_ignore_ascii_case("pm") => (rest, Some(12)),
            _ => (text, None),
        };
        let fits = |c: char| c.is_ascii_digit() || "-/.: T年月日".contains(c);
        if !text.chars().all(fits) {
            return None;
        }
        let runs = text.split(|c: char| !c.is_ascii_digit());
        let runs: Vec<&str> = runs.filter(|run| !run.is_empty()).collect();
        let numbers: Vec<u32> = runs
            .iter()
            .map(|run| run.parse().ok())
            .collect::<Option<_>>()?;
        let (date, time) = match (runs.first()?.len() == 4, text.contains(':')) {
            (true, true) => numbers.split_at_checked(3)?,
            (true, false) => (&numbers[..], &[][..]),
            (false, true) => (&[][..], &numbers[..]),
            (false, false) => return None,
        };
        let date = match *date {
            [] => None,
            [year, month] => Some((year, month, None)),
            [year, month, day] => Some((year, month, Some(day))),
            _ => return None,
        };
        let hour = |hour: u32| match half {
            Some(half) => (1..=12).contains(&hour).then_some(hour % 12 + half),
            None => Some(hour),
        };
        let time = match *time {
            [] => None,
            [h, minute] => Some((hour(h)?, minute, None)),
            [h, minute, second] => Some((hour(h)?, minute, Some(second))),
            _ => return None,
        };
        let is_date = date.is_none_or(|(_, month, day)| {
            (1..=12).contains(&month) && day.is_none_or(|day| (1..=31).contains(&day))
        });
        let is_time = time.is_none_or(|(hour, minute, second)| {
            hour < 24 && minute < 60 && second.is_none_or(|second| second < 60)
        });
        (is_date && is_time).then_some(Self { date, time })
    }

    /// Whether a text says this moment, in the order of whatever country.
    pub fn is_said_by(&self, shown: &str) -> bool {
        let mut said = numbers_in(shown);
        let mut says = |number: u32| match said.iter().position(|&n| n == number) {
            Some(at) => {
                said.remove(at);
                true
            }
            None => false,
        };
        let date = self.date.is_none_or(|(year, month, day)| {
            says(year) && says(month) && day.is_none_or(&mut says)
        });
        date && self.time.is_none_or(|(hour, minute, second)| {
            (says(hour) || says(hour_of_twelve(hour)))
                && says(minute)
                && second.is_none_or(&mut says)
        })
    }

    /// The number for a part of a field that has all of these. The half of the day has none.
    fn number(&self, part: Part, parts: &[Part]) -> u32 {
        let (year, month, day) = self.date.unwrap_or_default();
        let (hour, minute, second) = self.time.unwrap_or_default();
        match part {
            Part::Year => year,
            Part::Month => month,
            Part::Day => day.unwrap_or(1),
            Part::Hour if parts.contains(&Part::Half) => hour_of_twelve(hour),
            Part::Hour => hour,
            Part::Minute => minute,
            Part::Second => second.unwrap_or(0),
            Part::Half => 0,
        }
    }

    fn is_before_noon(&self) -> bool {
        self.time.is_none_or(|(hour, ..)| hour < 12)
    }
}

fn hour_of_twelve(hour: u32) -> u32 {
    (hour + 11) % 12 + 1
}

fn numbers_in(text: &str) -> Vec<u32> {
    let runs = text.split(|c: char| !c.is_ascii_digit());
    runs.filter_map(|run| run.parse().ok()).collect()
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

/// How a field is clicked and gets its keys: with the mouse and the keyboard, or in the
/// background.
pub trait Hands {
    fn click(&self, at: (i32, i32)) -> WinUseResult<()>;
    fn write(&self, text: &str) -> WinUseResult<()>;
    /// One key, or several at the same time.
    fn press(&self, keys: &[&str]) -> WinUseResult<()>;
}

/// More than any field shows for a date.
const LONGEST: usize = 100;

/// A field that takes a date or a time.
#[derive(Debug, Clone, Copy)]
pub enum MomentField {
    /// In a page. Its parts are controls of their own.
    Page(ControlAt),
    /// In a line of text. Keys lead from one part to the next.
    Line(Line),
}

/// Who has made a field that shows its parts in a line.
#[derive(Debug, Clone, Copy)]
pub enum Line {
    /// Windows, also for Windows Forms.
    Windows(isize),
    Qt(ControlAt),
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
        if is_qt(window) && field.control_type == "Spinner" && Moment::parse(text).is_some() {
            let line = Line::Qt(at);
            let is_number = numbers_in(&line.shown()?).len() < 2;
            return (!is_number).then_some(Self::Line(line));
        }
        if !is_page(window) {
            return None;
        }
        let field = match field.control_type.as_str() {
            // The one for a time is a group, which has no name here.
            "Edit" | "Control" => at,
            // A part was hit, but all of them are meant.
            "Spinner" if Moment::parse(text).is_some() => uia_field_around(at)?,
            _ => return None,
        };
        (!uia_parts_of(field).is_empty()).then_some(Self::Page(field))
    }

    /// The numbers that it shows now, in its order. `None` when it does not tell.
    pub fn shown(&self) -> Option<String> {
        match *self {
            Self::Page(field) => {
                // The field itself still tells what it was before.
                let parts = uia_parts_of(field);
                let entered = parts.iter().filter(|part| !part.is_empty);
                let numbers: Vec<String> = entered.map(|part| part.now.to_string()).collect();
                (!parts.is_empty()).then(|| numbers.join(" "))
            }
            Self::Line(line) => line.shown(),
        }
    }

    /// Fill it in. An empty text empties it.
    pub fn fill_in(&self, text: &str, hands: &impl Hands) -> WinUseResult<()> {
        match *self {
            Self::Page(field) => fill_in_page(field, text, hands),
            Self::Line(line) => fill_in_line(line, text, hands),
        }
    }
}

fn fill_in_page(field: ControlAt, text: &str, hands: &impl Hands) -> WinUseResult<()> {
    let parts = uia_parts_of(field);
    let most: Vec<u32> = parts.iter().map(|part| part.most).collect();
    let kinds = kinds_of(&most).ok_or_else(|| {
        WinUseError::NotSupported(
            "This field consists of several parts, so nothing was typed. Type into each of them; observe shows them."
                .into(),
        )
    })?;
    let moment = asked_for(text, &kinds)?;
    let mut parts = parts;
    for (n, &kind) in kinds.iter().enumerate() {
        let part = parts[n];
        // One that is fixed by the limits of the field.
        if !part.is_enabled {
            continue;
        }
        hands.click(part.rect.center())?;
        let number = match moment {
            None => {
                hands.press(&["delete"])?;
                0
            }
            Some(moment) if kind == Part::Half => {
                // From nothing, up leads to the first one and down to the last.
                hands.press(&["delete"])?;
                let (key, number) = match moment.is_before_noon() {
                    true => ("up", 1),
                    false => ("down", 2),
                };
                hands.press(&[key])?;
                number
            }
            Some(moment) => {
                let number = moment.number(kind, &kinds);
                hands.write(&number.to_string())?;
                number
            }
        };
        if n + 1 < kinds.len() {
            parts = parts_with(field, n, number).unwrap_or(parts);
        }
    }
    Ok(())
}

/// The parts as they are when one of them has got its number: those behind it move, above all
/// behind a month that is written as a word.
fn parts_with(field: ControlAt, n: usize, number: u32) -> Option<Vec<NumberPart>> {
    /// A page that is covered may not tell it at all.
    const TELLS_WITHIN: Duration = Duration::from_millis(120);
    let since = Instant::now();
    loop {
        let parts = uia_parts_of(field);
        let part = parts.get(n)?;
        if part.now == number || since.elapsed() >= TELLS_WITHIN {
            return Some(parts);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What the parts of a field of a page are, by the most that each can be.
fn kinds_of(most: &[u32]) -> Option<Vec<Part>> {
    const WEEKS: u32 = 53;
    let dates = match (most.iter().any(|&most| most >= 1_000), most.len()) {
        (false, _) => 0,
        (true, 2) => 2,
        (true, _) => 3,
    };
    let (date, time) = most.split_at_checked(dates)?;
    if date.contains(&WEEKS) {
        return None;
    }
    let mut kinds: Vec<Part> = date
        .iter()
        .map(|&most| match most {
            1_000.. => Part::Year,
            13.. => Part::Day,
            _ => Part::Month,
        })
        .collect();
    let mut clock = [Part::Hour, Part::Minute, Part::Second].into_iter();
    for &most in time {
        kinds.push(match most {
            2 => Part::Half,
            _ => clock.next()?,
        });
    }
    // Within a few days of one month nobody can tell which is which.
    let is_clear = kinds.iter().filter(|&&kind| kind == Part::Month).count() <= 1;
    (is_clear && !kinds.is_empty()).then_some(kinds)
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
        moment.date.is_some() == date && moment.time.is_some() == time && with_day
    };
    match Moment::parse(text).filter(fits) {
        Some(moment) => Ok(Some(moment)),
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

fn fill_in_line(line: Line, text: &str, hands: &impl Hands) -> WinUseResult<()> {
    let filler = Filler { line, hands };
    let parts = match parts_shown(&filler.shown()?, None) {
        Shown::Parts(parts) => parts,
        Shown::MonthOrDay(at) => {
            asked_for(text, &[Part::Year, Part::Month, Part::Day])?;
            filler.enter()?;
            filler.go_to(at, &[])?;
            filler.go_up_to_the_end()?;
            let now = filler.shown_at_last()?;
            let is_month = changing_in(&now).get(at).is_some_and(|it| it.text == "12");
            match parts_shown(&now, Some(is_month)) {
                Shown::Parts(parts) => parts,
                _ => return Err(unknown_order()),
            }
        }
        Shown::Unknown => return Err(unknown_order()),
    };
    let moment = asked_for(text, &parts)?.ok_or_else(|| {
        WinUseError::NotSupported(
            "This field always says a date or a time, so it cannot be emptied. Nothing was typed."
                .into(),
        )
    })?;
    filler.enter()?;
    // On the way to the 29th of February it can become the 28th.
    for _ in 0..2 {
        for (n, &part) in parts.iter().enumerate() {
            match (n, line) {
                (1.., Line::Windows(_)) => hands.press(&["right"])?,
                _ => filler.go_to(n, &parts)?,
            }
            let width = match part {
                Part::Year => 4,
                Part::Half => {
                    let is_before = moment.is_before_noon();
                    if is_before_noon(&filler.shown_at_last()?) != Some(is_before) {
                        hands.press(&[if is_before { "down" } else { "up" }])?;
                    }
                    continue;
                }
                _ => 2,
            };
            hands.write(&format!("{:0width$}", moment.number(part, &parts)))?;
        }
        if moment.is_said_by(&filler.shown_at_last()?) || !parts.contains(&Part::Day) {
            break;
        }
    }
    Ok(())
}

impl Line {
    fn shown(self) -> Option<String> {
        match self {
            Self::Windows(window) => text_of_control(window, LONGEST),
            Self::Qt(field) => uia_value_of(field),
        }
    }

    fn window(self) -> isize {
        match self {
            Self::Windows(window) => window,
            Self::Qt(field) => field.hwnd,
        }
    }
}

/// Fills in a field that shows its parts in a line.
struct Filler<'a, H> {
    line: Line,
    hands: &'a H,
}

fn unknown_order() -> WinUseError {
    WinUseError::NotSupported(
        "The order of the parts of this field is not known, so nothing was typed. Click a part of it and use the arrow keys (hotkey)."
            .into(),
    )
}

impl<H: Hands> Filler<'_, H> {
    fn shown(&self) -> WinUseResult<String> {
        self.line.shown().ok_or_else(unknown_order)
    }

    /// What it shows when all keys have arrived.
    fn shown_at_last(&self) -> WinUseResult<String> {
        wait_until_read(self.line.window());
        self.shown()
    }

    /// Give it the cursor.
    fn enter(&self) -> WinUseResult<()> {
        match self.line {
            // A click leads to one of its parts there, see below.
            Line::Windows(_) => Ok(()),
            Line::Qt(field) => self.hands.click(field.rect.center()),
        }
    }

    /// Go to its part `n`. `parts` are all of them, as far as they are known.
    fn go_to(&self, n: usize, parts: &[Part]) -> WinUseResult<()> {
        let shown = self.shown()?;
        let before = changing_in(&shown);
        let first = before.first().ok_or_else(unknown_order)?;
        let begins_with_it = shown.starts_with(first.text);
        let window = match self.line {
            Line::Windows(window) => window,
            Line::Qt(_) if begins_with_it => {
                self.hands.press(&["home"])?;
                // A part is selected only on the way to it.
                (0..n.max(1)).try_for_each(|_| self.hands.press(&["ctrl", "right"]))?;
                return match n {
                    0 => self.hands.press(&["ctrl", "left"]),
                    _ => Ok(()),
                };
            }
            Line::Qt(_) => return Err(unknown_order()),
        };
        const DTS_SHOWNONE: u32 = 2;
        let rect = place_of(window);
        // Some have a box in front of it that switches them on.
        let aside = match style_of(window) & DTS_SHOWNONE {
            0 => 8,
            _ => rect.height() + 6,
        };
        self.hands.click((rect.left + aside, rect.center().1))?;
        let mut steps = n;
        if !begins_with_it {
            // The day of the week. A click there leads nowhere, so the cursor can be anywhere.
            self.hands.press(&["up"])?;
            let now = self.shown_at_last()?;
            let now = changing_in(&now);
            let changed = |&at: &usize| before.get(at) != now.get(at);
            let at = (0..before.len())
                .filter(changed)
                .min_by_key(|&at| (parts.get(at), at));
            self.hands.press(&["down"])?;
            // Behind the last one comes the first.
            steps += before.len() - at.ok_or_else(unknown_order)?;
        }
        (0..steps).try_for_each(|_| self.hands.press(&["right"]))
    }

    /// Make the part with the cursor so high that a day is more than a month can be.
    fn go_up_to_the_end(&self) -> WinUseResult<()> {
        match self.line {
            Line::Windows(_) => self.hands.press(&["end"]),
            // Ten more each time.
            Line::Qt(_) => (0..2).try_for_each(|_| self.hands.press(&["pageup"])),
        }
    }
}

/// What a line shows tells the order of its parts.
#[derive(Debug, PartialEq, Eq)]
enum Shown {
    Parts(Vec<Part>),
    /// The number at this place and another one are the month and the day, and both can be both.
    MonthOrDay(usize),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Date,
    Time,
    /// The month as a word.
    Month,
    /// AM or PM.
    Half,
    /// The day of the week, or the word behind a number in Chinese.
    Fixed,
}

/// A number or a word in a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece<'a> {
    text: &'a str,
    sort: Sort,
}

/// The pieces that are parts of the field, in their order.
fn changing_in(shown: &str) -> Vec<Piece<'_>> {
    let mut pieces = pieces_of(shown);
    let of_date = |piece: &Piece| piece.sort == Sort::Date;
    let dates: Vec<usize> = (0..pieces.len())
        .filter(|&at| of_date(&pieces[at]))
        .collect();
    // With two numbers a word can be the month. It stands between them, or right before both.
    if let [one, other] = dates[..] {
        let is_name = |&at: &usize| {
            pieces[at].sort == Sort::Fixed && !"年月日년월일".contains(pieces[at].text)
        };
        let between = (one..other).rfind(is_name);
        if let Some(month) = between.or(one.checked_sub(1).filter(is_name)) {
            pieces[month].sort = Sort::Month;
        }
    }
    pieces.retain(|piece| piece.sort != Sort::Fixed);
    pieces
}

fn pieces_of(text: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut rest = text;
    let mut after_colon = false;
    while let Some(first) = rest.chars().next() {
        let same = |c: char| match first.is_ascii_digit() {
            true => c.is_ascii_digit(),
            false => c.is_alphabetic() == first.is_alphabetic() && !c.is_ascii_digit(),
        };
        let end = rest.find(|c| !same(c)).unwrap_or(rest.len());
        let (text, behind) = rest.split_at(end);
        let sort = if first.is_ascii_digit() {
            let in_time = after_colon || behind.trim_start().starts_with(':');
            Some(if in_time { Sort::Time } else { Sort::Date })
        } else if !first.is_alphabetic() {
            None
        } else if is_before_noon(text).is_some() {
            Some(Sort::Half)
        } else {
            Some(Sort::Fixed)
        };
        pieces.extend(sort.map(|sort| Piece { text, sort }));
        after_colon = text.trim() == ":";
        rest = behind;
    }
    pieces
}

/// Which half of the day a text names, in the words of the settings of Windows or in English.
fn is_before_noon(text: &str) -> Option<bool> {
    let [before, after] = halves_of_the_day();
    let names = |half: &str, english: &str| {
        let has = |word: &str| !word.is_empty() && text.contains(word);
        has(half) || has(english)
    };
    match (names(&before, "AM"), names(&after, "PM")) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

fn parts_shown(shown: &str, first_is_month: Option<bool>) -> Shown {
    let pieces = changing_in(shown);
    let mut clock = [Part::Hour, Part::Minute, Part::Second].into_iter();
    let mut parts: Vec<Option<Part>> = pieces
        .iter()
        .map(|piece| match piece.sort {
            Sort::Time => clock.next(),
            Sort::Month => Some(Part::Month),
            Sort::Half => Some(Part::Half),
            Sort::Date | Sort::Fixed => None,
        })
        .collect();
    let mut dates: Vec<usize> = (0..pieces.len())
        .filter(|&at| pieces[at].sort == Sort::Date)
        .collect();
    let year = dates.iter().position(|&at| pieces[at].text.len() == 4);
    if let Some(year) = year {
        parts[dates.remove(year)] = Some(Part::Year);
    }
    match (year, dates[..].as_ref()) {
        (_, []) => {}
        (Some(_), &[only]) => {
            let has_month = parts.contains(&Some(Part::Month));
            parts[only] = Some(if has_month { Part::Day } else { Part::Month });
        }
        (Some(year), &[one, other]) => {
            let is_day = |at: usize| pieces[at].text.parse().is_ok_and(|number: u32| number > 12);
            let month_first = match (is_day(one), is_day(other)) {
                (true, _) => false,
                (_, true) => true,
                // Where the year comes first, the month follows everywhere.
                _ if year == 0 => true,
                _ => match first_is_month {
                    Some(is_month) => is_month,
                    None => return Shown::MonthOrDay(one),
                },
            };
            let (month, day) = if month_first {
                (one, other)
            } else {
                (other, one)
            };
            (parts[month], parts[day]) = (Some(Part::Month), Some(Part::Day));
        }
        _ => return Shown::Unknown,
    }
    match parts.into_iter().collect::<Option<Vec<Part>>>() {
        Some(parts) if !parts.is_empty() => Shown::Parts(parts),
        _ => Shown::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Part::*;

    #[test]
    fn only_what_can_be_read_in_one_way_is_a_moment() {
        let date = |y, m, d| (Some((y, m, d)), None);
        let time = |h, m, s| (None, Some((h, m, s)));
        for (text, (date, time)) in [
            ("2026-12-24", date(2026, 12, Some(24))),
            (" 2026/1/5 ", date(2026, 1, Some(5))),
            ("2026年3月20日", date(2026, 3, Some(20))),
            ("2028-04", date(2028, 4, None)),
            ("18:05", time(18, 5, None)),
            ("07:08:09", time(7, 8, Some(9))),
            ("6:05 PM", time(18, 5, None)),
            ("12:30 am", time(0, 30, None)),
        ] {
            assert_eq!(Moment::parse(text), Some(Moment { date, time }), "{text}");
        }
        let both = Moment::parse("2026-12-24T10:15").unwrap();
        assert_eq!(Moment::parse("2026-12-24 10:15"), Some(both));
        assert!(both.date.is_some() && both.time.is_some());
        for text in [
            "",
            "24",
            "3.5",
            "03/04/2026",
            "tomorrow",
            "2026-13-01",
            "2026-12-32",
            "25:00",
            "13:00 PM",
            "2026-12-24T10:15Z",
            "10:15:30:40",
            "2026",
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
        assert!(says("18:05", "06:05 PM") && says("00:30", "上午 12:30"));
        assert!(!says("10:45", "9:45"));
        assert!(!says("2026-12-24", ""));
    }

    #[test]
    fn the_parts_of_a_field_in_a_page_are_known_by_their_limits() {
        // English, Chinese and German; the last year that a page knows, and one with a limit.
        assert_eq!(kinds_of(&[12, 31, 275_760]), Some(vec![Month, Day, Year]));
        assert_eq!(kinds_of(&[2030, 12, 31]), Some(vec![Year, Month, Day]));
        let all = kinds_of(&[31, 12, 275_760, 23, 59]);
        assert_eq!(all, Some(vec![Day, Month, Year, Hour, Minute]));
        let clock = kinds_of(&[12, 59, 59, 2]);
        assert_eq!(clock, Some(vec![Hour, Minute, Second, Half]));
        assert_eq!(kinds_of(&[2, 12, 59]), Some(vec![Half, Hour, Minute]));
        assert_eq!(kinds_of(&[12, 275_760]), Some(vec![Month, Year]));
        // Weeks, thousandths of a second, and a few days in March.
        assert_eq!(kinds_of(&[53, 275_760]), None);
        assert_eq!(kinds_of(&[23, 59, 59, 999]), None);
        assert_eq!(kinds_of(&[3, 9, 2026]), None);
        assert_eq!(kinds_of(&[]), None);
    }

    #[test]
    fn a_line_tells_the_order_of_its_parts_by_what_it_shows() {
        for (shown, parts) in [
            ("2026/03/15", vec![Year, Month, Day]),
            ("2026-3-5", vec![Year, Month, Day]),
            ("3/15/2026", vec![Month, Day, Year]),
            ("15.03.2026", vec![Day, Month, Year]),
            ("2026年3月20日 星期五", vec![Year, Month, Day]),
            ("Friday, March 20, 2026", vec![Month, Day, Year]),
            ("20 March 2026", vec![Day, Month, Year]),
            ("Freitag, 20. März 2026", vec![Day, Month, Year]),
            ("viernes, 20 de marzo de 2026", vec![Day, Month, Year]),
            ("2026年3月", vec![Year, Month]),
            ("10:15:30", vec![Hour, Minute, Second]),
            ("10:15 PM", vec![Hour, Minute, Half]),
            ("2026-03-15 10:15", vec![Year, Month, Day, Hour, Minute]),
            ("03/2028", vec![Month, Year]),
        ] {
            assert_eq!(parts_shown(shown, None), Shown::Parts(parts), "{shown}");
        }
        assert_eq!(parts_shown("5/3/2026", None), Shown::MonthOrDay(0));
        let english = vec![Month, Day, Year];
        assert_eq!(parts_shown("5/3/2026", Some(true)), Shown::Parts(english));
        let british = vec![Day, Month, Year];
        assert_eq!(parts_shown("5/3/2026", Some(false)), Shown::Parts(british));
        for shown in ["", "26/03/15", "3 2026 5 7", "7"] {
            assert_eq!(parts_shown(shown, None), Shown::Unknown, "{shown}");
        }
    }

    #[test]
    fn a_field_says_what_it_takes() {
        let refused = |text, parts: &[Part]| asked_for(text, parts).unwrap_err().to_string();
        assert!(refused("tomorrow", &[Year, Month, Day]).contains("2026-12-24."));
        assert!(refused("2026-12-24", &[Year, Month, Day, Hour, Minute]).contains("T18:05"));
        assert!(refused("2026-12-24", &[Month, Year]).contains("like 2026-12."));
        assert!(refused("2026-12-24T10:00", &[Hour, Minute]).contains("like 18:05"));
        assert_eq!(asked_for("  ", &[Hour, Minute]).unwrap(), None);
        let noon = asked_for("12:05", &[Hour, Minute, Half]).unwrap().unwrap();
        assert!(!noon.is_before_noon());
        assert_eq!(noon.number(Hour, &[Hour, Minute, Half]), 12);
        let night = Moment::parse("00:05").unwrap();
        assert_eq!(night.number(Hour, &[Hour, Minute, Half]), 12);
        assert!(night.is_before_noon());
    }
}
