//! A date or a time that a field shows in one line of text. Keys lead a cursor from one part to
//! the next, and each part takes digits. The line itself has to tell which part is which, and
//! where it does not, the parts are tried out: a month never goes above 12.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use parking_lot::Mutex;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongW, GWL_EXSTYLE, WS_EX_LAYOUTRTL};
use winuse_common::{WinUseError, WinUseResult};

use super::reading::{changing_in, pieces_of, read, Doubt, Known, Piece, Reading, Sort};
use super::{asked_for, days_in, hour_of_twelve, not_put_back, not_taken, why_not};
use super::{Hands, Moment, Part};
use crate::behind::{place_of, style_of, wait_until_read};
use crate::locale::DayWords;
use crate::uia::{uia_selected_in, uia_value_of, ControlAt};
use crate::window_text::text_of_control;

/// More than any field shows for a date.
const LONGEST: usize = 100;
/// More steps than any way from one part to another has.
const MOST_STEPS: usize = 20;

/// What it said before is worth more than time.
const WAITS_TO_PUT_BACK: usize = 40;

/// Who has made a field that shows its parts in a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// Windows, also for Windows Forms.
    Windows(isize),
    Qt(ControlAt),
}

impl Line {
    pub(super) fn shown(self) -> Option<String> {
        match self {
            Self::Windows(window) => text_of_control(window, LONGEST),
            Self::Qt(field) => uia_value_of(field),
        }
    }

    /// Whether it shows a date or a time now.
    pub(super) fn is_readable(self) -> bool {
        let shown = self.shown().unwrap_or_default();
        read(&shown, &DayWords::of_this_pc(), Known::default()).is_some()
    }

    pub(super) fn fill_in(self, text: &str, hands: &impl Hands) -> WinUseResult<()> {
        let words = &DayWords::of_this_pc();
        let field = &OnScreen { line: self, hands };
        Filler::new(field, words).fill_in(text)
    }

    fn window(self) -> isize {
        match self {
            Self::Windows(window) => window,
            Self::Qt(field) => field.hwnd,
        }
    }
}

/// How a field takes keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Maker {
    /// A number that gives no date, or one outside of the limits, changes nothing. An arrow key
    /// goes to the limit then. After the last part comes the first.
    Windows,
    /// It takes the digits as far as they make sense. A name takes none, and the day of the week
    /// is a part, too.
    Qt,
}

impl Maker {
    /// So often it is worth to wait for what a field says next: a date that it takes needs less,
    /// also between narrow limits. This keeps a refusal within about two seconds. In Qt each step
    /// takes longer.
    fn most_waits(self) -> usize {
        match self {
            Self::Windows => WAITS_TO_PUT_BACK,
            Self::Qt => 30,
        }
    }
}

/// A field that shows its parts in a line, and the hands that fill it in.
pub(super) trait InLine: Hands {
    fn maker(&self) -> Maker;
    fn shown(&self) -> Option<String>;
    /// What is selected of that: after how many signs it begins, and how many it has. A field of
    /// Windows does not tell it.
    fn selected(&self) -> Option<(usize, usize)>;
    /// Wait until all keys have arrived.
    fn wait(&self);
    /// Give it the cursor. In a field of Windows it goes to the first part, when nothing else
    /// stands in front of that.
    fn enter(&self) -> WinUseResult<()>;
    /// Whether the month comes first, when that was found out before and it still says the same.
    fn known_order(&self, shown: &str) -> Option<bool>;
    fn keep_order(&self, shown: &str, month_is_first: bool);
    /// Whether a box in front of the date switches it on.
    fn has_box(&self) -> bool;
    fn click_box(&self) -> WinUseResult<()>;
}

/// To find out the order of a field takes other dates for a moment, and the program hears of them:
/// a field for the end of a time can follow the one for its beginning. So it is done only once, as
/// long as the field still says what it said then.
struct Order {
    field: Line,
    shown: String,
    month_is_first: bool,
}

static ORDERS: Mutex<Vec<Order>> = Mutex::new(Vec::new());

struct OnScreen<'a, H> {
    line: Line,
    hands: &'a H,
}

impl<H: Hands> Hands for OnScreen<'_, H> {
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

impl<H: Hands> InLine for OnScreen<'_, H> {
    fn maker(&self) -> Maker {
        match self.line {
            Line::Windows(_) => Maker::Windows,
            Line::Qt(_) => Maker::Qt,
        }
    }

    fn shown(&self) -> Option<String> {
        self.line.shown()
    }

    fn selected(&self) -> Option<(usize, usize)> {
        match self.line {
            Line::Windows(_) => None,
            Line::Qt(field) => uia_selected_in(field),
        }
    }

    fn wait(&self) {
        wait_until_read(self.line.window());
    }

    fn enter(&self) -> WinUseResult<()> {
        match self.line {
            Line::Windows(window) if self.has_box() => {
                self.click(near_the_beginning(window, place_of(window).height() + 6))
            }
            Line::Windows(window) => self.click(near_the_beginning(window, 8)),
            Line::Qt(field) => self.click(field.rect.center()),
        }
    }

    fn known_order(&self, shown: &str) -> Option<bool> {
        let orders = ORDERS.lock();
        let mut orders = orders.iter();
        let order = orders.find(|it| it.field == self.line && it.shown == shown);
        order.map(|it| it.month_is_first)
    }

    fn keep_order(&self, shown: &str, month_is_first: bool) {
        /// Fields that are filled in more than once are few.
        const MOST: usize = 32;
        let mut orders = ORDERS.lock();
        orders.retain(|it| it.field != self.line);
        if orders.len() == MOST {
            orders.remove(0);
        }
        orders.push(Order {
            field: self.line,
            shown: shown.into(),
            month_is_first,
        });
    }

    fn has_box(&self) -> bool {
        const DTS_SHOWNONE: u32 = 2;
        match self.line {
            Line::Windows(window) => style_of(window) & DTS_SHOWNONE != 0,
            Line::Qt(_) => false,
        }
    }

    fn click_box(&self) -> WinUseResult<()> {
        let window = self.line.window();
        self.click(near_the_beginning(window, place_of(window).height() / 2))
    }
}

/// A point of a window at this distance from where its text begins. In Hebrew and Arabic that can
/// be its right edge.
fn near_the_beginning(window: isize, aside: i32) -> (i32, i32) {
    let place = place_of(window);
    // SAFETY: a plain call; a window that is gone has no style.
    let style = unsafe { GetWindowLongW(HWND(window as *mut std::ffi::c_void), GWL_EXSTYLE) };
    let x = match style as u32 & WS_EX_LAYOUTRTL.0 {
        0 => place.left + aside,
        _ => place.right - 1 - aside,
    };
    (x, place.center().1)
}

/// Whether a line says a moment. Where it does not tell the month from the day, both ways count.
pub(super) fn says(shown: &str, moment: Moment) -> bool {
    if shown.chars().nth(LONGEST).is_some() {
        return false;
    }
    let words = &DayWords::of_this_pc();
    let has = |parts: &[Part], part| parts.contains(&part);
    [true, false].into_iter().any(|month_is_first| {
        let known = Known {
            month_is_first: Some(month_is_first),
            counts_to_24: true,
        };
        read(shown, words, known).is_some_and(|Reading { parts, .. }| {
            let day = moment.date.and_then(|(_, _, day)| day);
            (moment.date.is_none() || has(&parts, Part::Year))
                && (day.is_none() || has(&parts, Part::Day))
                && (moment.time.is_none() || has(&parts, Part::Hour))
                && shows(shown, words, &wanted_for(moment.with_seconds(), &parts))
        })
    })
}

/// What a part should show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Number(u32),
    Year(u32),
    /// As a number or as a name.
    Month(u32),
    /// Of 24. Beside a half of the day it can be one of 12.
    Hour(u32),
    /// Whether it is the one before noon.
    Half(bool),
    /// Nobody has asked for it.
    Anything,
}

impl Wanted {
    fn number(self) -> Option<u32> {
        match self {
            Self::Number(number) | Self::Month(number) | Self::Hour(number) => Some(number),
            Self::Year(year) => Some(year),
            Self::Half(_) | Self::Anything => None,
        }
    }

    /// The number that a few keys can lead to from another one.
    fn steps_to(self) -> Option<u32> {
        self.number().filter(|_| !matches!(self, Self::Year(_)))
    }
}

fn wanted_for(moment: Moment, parts: &[Part]) -> Vec<Wanted> {
    let wanted = |&part: &Part| {
        let Some(number) = moment.number(part) else {
            return Wanted::Anything;
        };
        match part {
            Part::Year => Wanted::Year(number),
            Part::Month => Wanted::Month(number),
            Part::Hour => Wanted::Hour(number),
            Part::Half => Wanted::Half(number == 1),
            Part::Day | Part::Minute | Part::Second => Wanted::Number(number),
        }
    };
    parts.iter().map(wanted).collect()
}

/// The moment that the parts of a line show.
fn moment_in(pieces: &[Piece], parts: &[Part]) -> Moment {
    let half = pieces.iter().find_map(|piece| match piece.sort {
        Sort::Half(is_before_noon) => Some(if is_before_noon { 0 } else { 12 }),
        _ => None,
    });
    let shown = Moment::of(|part| {
        let at = parts.iter().position(|it| *it == part)?;
        let number = pieces.get(at)?.number;
        match (part, half) {
            (Part::Hour, Some(half)) => Some(number % 12 + half),
            _ => Some(number),
        }
    });
    shown.with_seconds()
}

/// Whether a line shows all of this, part by part.
fn shows(shown: &str, words: &DayWords, wanted: &[Wanted]) -> bool {
    let pieces = changing_in(shown, words);
    let has_half = has_half(wanted);
    let is_there = |(piece, wanted): (&Piece, &Wanted)| is_there(piece, *wanted, has_half);
    pieces.len() == wanted.len() && pieces.iter().zip(wanted).all(is_there)
}

fn has_half(wanted: &[Wanted]) -> bool {
    wanted.iter().any(|it| matches!(it, Wanted::Half(_)))
}

fn is_there(piece: &Piece, wanted: Wanted, has_half: bool) -> bool {
    match (wanted, piece.sort) {
        (Wanted::Anything, _) => true,
        (Wanted::Half(wanted), Sort::Half(half)) => wanted == half,
        (Wanted::Half(_), _) | (_, Sort::Half(_)) => false,
        (Wanted::Year(year), _) => piece.number == year && piece.digits == 4,
        (Wanted::Hour(hour), _) if has_half => {
            piece.number == hour || piece.number == hour_of_twelve(hour)
        }
        (Wanted::Number(number) | Wanted::Month(number) | Wanted::Hour(number), _) => {
            piece.number == number
        }
    }
}

fn unknown_order() -> WinUseError {
    WinUseError::NotSupported(
        "The order of the parts of this field is not known, so it says what it said before. Click a part of it and use the arrow keys (hotkey)."
            .into(),
    )
}

fn unknown_half() -> WinUseError {
    WinUseError::NotSupported(
        "This field does not show whether its time is before or after noon, so it says what it said before. Click a part of it and use the arrow keys (hotkey)."
            .into(),
    )
}

/// Fills in a field that shows its parts in a line.
struct Filler<'a, F> {
    field: &'a F,
    words: &'a DayWords,
    /// The part of a field of Windows with the cursor, and how many there are, when that is known.
    cursor: Cell<Option<(usize, usize)>>,
    /// Whether a click at the beginning gives the cursor to the first part.
    begins_with_a_part: Cell<bool>,
    /// Whether it has got through all keys.
    is_at_rest: Cell<bool>,
    /// Whether the last date was refused for good. It does not exist: a picker of Windows that
    /// shows only the month keeps its day, also the 31st in February. Or it lies beyond the limit
    /// where the field stands.
    is_hopeless: Cell<bool>,
    /// Whether an arrow key has led to a limit instead of the next number, so that the part of the
    /// value that is not shown can be another one now.
    has_strayed: Cell<bool>,
    /// What it said each time when nothing more changed, on the way to one date.
    ends: RefCell<Vec<String>>,
    /// How often it can still wait for the field.
    waits: Cell<usize>,
}

impl<'a, F: InLine> Filler<'a, F> {
    fn new(field: &'a F, words: &'a DayWords) -> Self {
        Self {
            field,
            words,
            cursor: Cell::new(None),
            begins_with_a_part: Cell::new(false),
            is_at_rest: Cell::new(false),
            is_hopeless: Cell::new(false),
            has_strayed: Cell::new(false),
            ends: RefCell::new(Vec::new()),
            waits: Cell::new(field.maker().most_waits()),
        }
    }

    fn fill_in(&self, text: &str) -> WinUseResult<()> {
        let before = self.shown_at_last()?;
        let reading = self.read(&before, Known::default())?;
        // The order can still be in doubt, but not what the parts are. Until here nothing was
        // touched.
        let moment = asked_for(text, &reading.parts)?.ok_or_else(|| {
            WinUseError::NotSupported(
                "This field always says a date or a time, so it cannot be emptied. Nothing was typed."
                    .into(),
            )
        })?;
        if self.field.maker() == Maker::Qt {
            self.enter()?;
        }
        let mut known = Known {
            month_is_first: self.field.known_order(&before),
            ..Known::default()
        };
        let mut was_off = false;
        let mut put_in = || {
            was_off = self.switch_on()?;
            self.put_in(moment, &mut known)
        };
        let is_in = put_in();
        let answer = is_in.or_else(|why| self.take_back(why, &before, known, was_off));
        if let (Some(month_is_first), Some(shown)) = (known.month_is_first, self.field.shown()) {
            self.field.keep_order(&shown, month_is_first);
        }
        answer
    }

    /// Put back what was there before, and tell why.
    fn take_back(
        &self,
        why: WinUseError,
        before: &str,
        known: Known,
        was_off: bool,
    ) -> WinUseResult<()> {
        // When the person has stopped it, this ends with the first key.
        let put_back = || {
            let is_back = self.put_back(before, known)?;
            if was_off {
                self.click_box()?;
            }
            Ok(is_back)
        };
        Err(why_not(why, put_back()))
    }

    /// Fill in a moment, and note what is found out about the field on the way.
    fn put_in(&self, moment: Moment, known: &mut Known) -> WinUseResult<()> {
        // Which part is one step back, so that the hour has room.
        let mut earlier = None;
        loop {
            let reading = self.read(&self.shown()?, *known)?;
            match reading.doubt {
                None => {
                    let (moment, parts) = (moment.with_seconds(), &reading.parts);
                    let is_in = self.write_all(&wanted_for(moment, parts), parts)?
                        || self.go_to_the_limit(moment, parts)?;
                    return is_in.then_some(()).ok_or_else(not_taken);
                }
                Some(Doubt::Order { month, day }) => {
                    if moment.number(Part::Day) == moment.number(Part::Month) {
                        let wanted = wanted_for(moment.with_seconds(), &reading.parts);
                        // Either way it is the same.
                        if self.write_all(&wanted, &reading.parts)? {
                            return Ok(());
                        }
                    }
                    let is_first = self.find_the_day(&reading.parts, [month, day], moment)?;
                    known.month_is_first = Some(is_first.ok_or_else(unknown_order)?);
                }
                Some(Doubt::Half(hour)) => {
                    match (self.counts_to_24(hour)?, earlier) {
                        (Some(true), _) => known.counts_to_24 = true,
                        (None, None) if reading.parts.contains(&Part::Year) => {
                            earlier = Some(self.go_to_an_earlier_date(&reading.parts, hour)?);
                        }
                        _ => {
                            if let Some(at) = earlier {
                                self.go_to(at)?;
                                self.press(&["up"])?;
                            }
                            // The same text can be half a day off now.
                            return Err(match self.has_strayed.get() {
                                true => not_put_back(),
                                false => unknown_half(),
                            });
                        }
                    }
                }
            }
        }
    }

    /// One step back in the first part that has one, so that the latest time is not in the way of
    /// the hour. This tells which part it is.
    fn go_to_an_earlier_date(&self, parts: &[Part], hour: usize) -> WinUseResult<usize> {
        let before = changing_in(&self.shown_at_last()?, self.words);
        let at = |part| parts.iter().position(|it| *it == part);
        // After the first day comes the last one.
        let has_one = |at: &usize| before.get(*at).is_some_and(|piece| piece.number > 1);
        let mut dates = [Part::Day, Part::Month, Part::Year].into_iter();
        let part = dates.find_map(|part| at(part).filter(has_one));
        let part = part.ok_or_else(unknown_order)?;
        self.go_to(part)?;
        self.press(&["down"])?;
        let now = changing_in(&self.shown_at_last()?, self.words);
        let number = |pieces: &[Piece], at: usize| pieces.get(at).map(|piece| piece.number);
        let is_one_back = number(&now, part).map(|it| it + 1) == number(&before, part)
            && [hour, hour + 1].map(|at| number(&now, at) == number(&before, at)) == [true; 2];
        if !is_one_back && self.field.maker() == Maker::Windows {
            self.has_strayed.set(true);
        }
        Ok(part)
    }

    fn read(&self, shown: &str, mut known: Known) -> WinUseResult<Reading> {
        let is_qt = self.field.maker() == Maker::Qt;
        // Without a half of the day beside it, Qt always counts the hours to 24. But a word that
        // nobody knows can be that half.
        let is_word = |piece: &Piece| piece.sort == Sort::Word;
        known.counts_to_24 |= is_qt && !pieces_of(shown, self.words).iter().any(is_word);
        let reading = read(shown, self.words, known).ok_or_else(unknown_order)?;
        let year = reading.parts.iter().position(|part| *part == Part::Year);
        if let Some(year) = year.filter(|_| !is_qt && !self.words.has_common_years) {
            // Windows counts the years as the country does. In none of the other calendars a
            // picker of Windows can show one of these.
            let year = changing_in(shown, self.words)[year].number;
            if !(1_753..2_100).contains(&year) {
                return Err(unknown_order());
            }
        }
        // In Qt this word can be a part of its own, and then the hour is not where it seems.
        match is_qt && reading.has_word_before_time {
            true => Err(unknown_order()),
            false => Ok(reading),
        }
    }

    fn shown(&self) -> WinUseResult<String> {
        self.field.shown().ok_or_else(|| {
            WinUseError::Timeout(
                "The program does not tell what this field shows, so nothing more was typed. Look at it (observe) before you go on."
                    .into(),
            )
        })
    }

    /// What it shows when all keys have arrived.
    fn shown_at_last(&self) -> WinUseResult<String> {
        if !self.is_at_rest.get() {
            let waits = self.waits.get().checked_sub(1).ok_or_else(not_taken)?;
            self.waits.set(waits);
            self.field.wait();
            self.is_at_rest.set(true);
        }
        self.shown()
    }

    fn press(&self, keys: &[&str]) -> WinUseResult<()> {
        self.is_at_rest.set(false);
        if keys != ["right"] {
            self.lose_the_cursor();
        }
        self.field.press(keys)
    }

    fn write(&self, text: &str) -> WinUseResult<()> {
        self.is_at_rest.set(false);
        self.lose_the_cursor();
        self.field.write(text)
    }

    /// When the program puts another date into a field with a box, the cursor goes to the box. So
    /// after a key that can have changed the date nobody knows where it is, and a click has to bring
    /// it back. Where that leads nowhere, to look for it each time would do more harm.
    fn lose_the_cursor(&self) {
        if self.field.has_box() && self.begins_with_a_part.get() {
            self.cursor.set(None);
        }
    }

    /// Give the field the cursor.
    fn enter(&self) -> WinUseResult<()> {
        self.is_at_rest.set(false);
        self.field.enter()
    }

    fn click_box(&self) -> WinUseResult<()> {
        self.is_at_rest.set(false);
        self.field.click_box()
    }

    /// Switch it on when its box is not ticked: it takes nothing then, and does not say so. True
    /// when it was off.
    fn switch_on(&self) -> WinUseResult<bool> {
        if !self.field.has_box() || self.find_the_cursor()?.is_some() {
            return Ok(false);
        }
        self.click_box()?;
        if self.find_the_cursor()?.is_some() {
            return Ok(true);
        }
        self.click_box()?;
        Ok(false)
    }

    /// Find the part with the cursor: the one that an arrow key changes. Where a limit is in the
    /// way, it is looked for from the next one on.
    fn find_the_cursor(&self) -> WinUseResult<Option<usize>> {
        // The more parts there are, the longer it takes. That says nothing about the date.
        let waits = self.waits.replace(usize::MAX);
        let found = self.look_for_the_cursor();
        self.waits.set(waits);
        found
    }

    fn look_for_the_cursor(&self) -> WinUseResult<Option<usize>> {
        let begins = self.go_to_the_beginning()?;
        let first = self.shown_at_last()?;
        let count = self.count_of_stops(&first);
        // The way back has to be that of the same part. A limit could look like it.
        let has_changed = Cell::new(false);
        let moves = |key: &str, only: Option<usize>| -> WinUseResult<Option<usize>> {
            let before = self.shown_at_last()?;
            self.press(&[key])?;
            let now = self.shown_at_last()?;
            has_changed.set(has_changed.get() || now != before);
            let pieces = |shown: &str| changing_in(shown, self.words);
            let at = moved(&pieces(&before), &pieces(&now), key == "up");
            let at = at.filter(|at| only.is_none_or(|only| only == *at));
            let numbers = |shown: &str| -> Vec<u32> {
                let pieces = changing_in(shown, self.words);
                pieces.iter().map(|piece| piece.number).collect()
            };
            if at.is_none() && numbers(&now) != numbers(&before) {
                self.has_strayed.set(true);
            }
            Ok(at)
        };
        // A limit that is in the way of one part can bring a date that another one can leave.
        for n in 0..2 * count {
            if n == count && !has_changed.get() {
                // No key does anything there: it is off, or takes only this date.
                return Ok(None);
            }
            // Where a click leads to the first part, it is known which one has the cursor.
            let only = begins.then_some(n % count);
            let go_there = || only.map_or(Ok(()), |n| self.go_to(n));
            go_there()?;
            // A program can take back what one of the keys has done, as when it takes no weekend.
            let (one, other) = (("up", "down"), ("down", "up"));
            let ways = if n % 2 == 0 {
                [one, other]
            } else {
                [other, one]
            };
            for (key, back) in ways {
                let at = moves(key, only)?;
                if at.is_none() {
                    continue;
                }
                go_there()?;
                if moves(back, only)? == at {
                    self.cursor
                        .set(at.filter(|_| !begins).map(|at| (at, count)));
                    return Ok(at);
                }
                self.has_strayed.set(true);
            }
            if !begins {
                self.press(&["right"])?;
            } else if has_changed.get() {
                // The program has put another date there, so it is switched on.
                return Ok(only);
            }
        }
        // It only went from one limit to the other.
        for key in ["up", "down", "right"].repeat(count) {
            if self.shown_at_last()? == first {
                break;
            }
            self.press(&[key])?;
        }
        Ok(None)
    }

    /// How many parts the cursor goes to. The box is one of them.
    fn count_of_stops(&self, shown: &str) -> usize {
        changing_in(shown, self.words).len() + usize::from(self.field.has_box())
    }

    /// Give the cursor to the part at `n`.
    fn go_to(&self, n: usize) -> WinUseResult<()> {
        if self.field.maker() == Maker::Qt {
            return self.go_to_section(n);
        }
        if self.cursor.get().is_none() && !self.go_to_the_beginning()? {
            self.find_the_cursor()?;
        }
        let (at, count) = self.cursor.get().ok_or_else(unknown_order)?;
        // Behind the last one comes the first.
        let steps = (n + count - at) % count;
        (0..steps).try_for_each(|_| self.press(&["right"]))?;
        self.cursor.set(Some((n, count)));
        Ok(())
    }

    /// Click the beginning. False when the day of the week or a word stands there: that leads
    /// nowhere, so the cursor can be anywhere.
    fn go_to_the_beginning(&self) -> WinUseResult<bool> {
        self.enter()?;
        let shown = self.shown()?;
        let first = pieces_of(&shown, self.words).first().copied();
        let is_there = first.is_some_and(|it| it.at == 0 && it.changes());
        self.begins_with_a_part.set(is_there);
        if is_there {
            self.cursor.set(Some((0, self.count_of_stops(&shown))));
        }
        Ok(is_there)
    }

    /// The same in Qt, where the day of the week is a part as well. Ctrl and an arrow key lead from
    /// one part to the next, but from the last one to another field. So each step is looked at.
    fn go_to_section(&self, n: usize) -> WinUseResult<()> {
        let mut lost = 0;
        let mut expected = None;
        self.shown_at_last()?;
        for _ in 0..MOST_STEPS {
            let (mut at, mut to) = self.section(n)?;
            if at != expected && expected.is_some() {
                self.is_at_rest.set(false);
                self.shown_at_last()?;
                (at, to) = self.section(n)?;
            }
            expected = match at {
                Some(at) if at == to => return Ok(()),
                Some(at) => {
                    let (key, next) = if at < to {
                        ("right", at + 1)
                    } else {
                        ("left", at - 1)
                    };
                    self.press(&["ctrl", key])?;
                    Some(next)
                }
                None if lost < 5 => {
                    if lost > 0 {
                        // Maybe the keys go to another field now.
                        std::thread::sleep(lost * Duration::from_millis(20));
                        self.enter()?;
                    }
                    lost += 1;
                    self.go_to_the_second_section()?;
                    Some(1)
                }
                None => break,
            };
        }
        Err(WinUseError::Timeout(
            "This field did not follow the keys in time, so not all of it was filled in. Look at it (observe) before you go on."
                .into(),
        ))
    }

    /// Which part of a field of Qt is selected, and which one the part at `n` is there.
    fn section(&self, n: usize) -> WinUseResult<(Option<usize>, usize)> {
        let shown = self.shown()?;
        let mut parts = pieces_of(&shown, self.words);
        parts.retain(|piece| piece.changes() || piece.sort == Sort::Weekday);
        let begins = parts.first().is_some_and(|piece| piece.at == 0);
        let changing = parts.iter().enumerate().filter(|(_, it)| it.changes());
        let to = changing.map(|(at, _)| at).nth(n).filter(|_| begins);
        let (before, length) = self.field.selected().ok_or_else(unknown_order)?;
        let is_there = |piece: &Piece| shown[..piece.at].chars().count() == before;
        let at = parts.iter().position(is_there).filter(|_| length > 0);
        Ok((at, to.ok_or_else(unknown_order)?))
    }

    /// In Qt a part is selected only on the way to it, and only then a number replaces what is
    /// there.
    fn go_to_the_second_section(&self) -> WinUseResult<()> {
        self.press(&["home"])?;
        self.press(&["ctrl", "right"])
    }

    /// Press a key several times on the part at `n`, which has the cursor.
    fn press_often(&self, n: usize, key: &str, times: u32) -> WinUseResult<()> {
        (0..times).try_for_each(|_| {
            if self.begins_with_a_part.get() {
                self.go_to(n)?;
            }
            self.press(&[key])
        })
    }

    /// Find out which of two numbers is the day. True when the month comes first. `usual` is where
    /// the month and the day usually are.
    ///
    /// Limits can keep a number from changing, and so can the program: one that asks for a month
    /// puts the day back to the first each time. So this looks for what neither of them can bring
    /// about.
    fn find_the_day(
        &self,
        parts: &[Part],
        usual: [usize; 2],
        wanted: Moment,
    ) -> WinUseResult<Option<bool>> {
        const YEAR: usize = 0;
        const MONTH: usize = 1;
        const DAY: usize = 2;
        let is_qt = self.field.maker() == Maker::Qt;
        let year = parts.iter().position(|part| *part == Part::Year);
        let places = [year.ok_or_else(unknown_order)?, usual[0], usual[1]];
        // The day that is asked for, or one near it, is the least detour. The program can put it
        // back a little, to a Monday for example, so the second one is as far away as possible.
        let [near, far] = match is_qt {
            true => [Try::TwentyMore; 2],
            false => [
                Try::Write(wanted.number(Part::Day).unwrap_or(1).clamp(13, 28)),
                Try::Write(28),
            ],
        };
        let (up, down) = (Try::Press("up"), Try::Press("down"));
        // An upper limit can be in the way, but not in the year or the month before.
        let mut steps = vec![(DAY, near), (MONTH, near), (YEAR, down)];
        steps.extend([(DAY, far), (MONTH, far)]);
        if !is_qt {
            for at in [MONTH, DAY] {
                steps.extend([(at, Try::Write(12)), (at, up)]);
            }
        }
        steps.extend([(MONTH, down), (DAY, far), (DAY, down), (MONTH, far)]);
        if is_qt {
            steps.extend([(YEAR, up), (YEAR, down)]);
            steps.extend([(DAY, far), (MONTH, far)]);
        }
        let mut before = self.numbers_at(places)?;
        let mut seen = vec![before];
        let mut in_vain = Vec::new();
        let mut month = None;
        for (at, how) in steps {
            if (at, how) == (YEAR, down) && !is_qt {
                // Neither of the two takes a number above 12, so a limit is close. When the year
                // that is asked for lies beyond it, nothing else has to be found out.
                let year = wanted.number(Part::Year).unwrap_or(before[YEAR]);
                if year != before[YEAR] {
                    let toward = if year > before[YEAR] { up } else { down };
                    let now = self.try_out(places, YEAR, toward)?;
                    if now[YEAR] == before[YEAR] {
                        return Err(not_taken());
                    }
                    before = now;
                    seen.push(before);
                }
            }
            // What changed nothing will not do so the next time.
            if !in_vain.contains(&(before, at, how)) {
                let now = self.try_out(places, at, how)?;
                if now == before {
                    in_vain.push((before, at, how));
                }
                before = now;
            }
            seen.push(before);
            month = the_month(&seen);
            if month.is_none() && may_be_the_month(&seen, at, how) {
                month = match self.is_a_month(places, at, how, &mut seen)? {
                    true => Some(at),
                    false => the_month(&seen),
                };
                before = seen.last().copied().unwrap_or(before);
            }
            if month.is_some() {
                break;
            }
        }
        for at in [MONTH, DAY] {
            // All that the field takes can lie within a few days of one month.
            let is_fixed = seen
                .iter()
                .all(|it| [it[YEAR], it[at]] == [seen[0][YEAR], seen[0][at]]);
            if month.is_none() && is_fixed && self.is_the_only_month(places, at, &mut seen)? {
                month = Some(at);
            }
        }
        // The other one of the two is the day.
        Ok(month.map(|month| places[month] < places[MONTH + DAY - month]))
    }

    fn numbers_at(&self, places: [usize; 3]) -> WinUseResult<[u32; 3]> {
        let pieces = changing_in(&self.shown_at_last()?, self.words);
        Ok(places.map(|at| pieces.get(at).map_or(0, |piece| piece.number)))
    }

    /// Change the number at one of the places, and tell what all of them are then.
    fn try_out(&self, places: [usize; 3], at: usize, how: Try) -> WinUseResult<[u32; 3]> {
        self.go_to(places[at])?;
        match how {
            Try::Press(key) => self.press(&[key])?,
            Try::Write(number) => self.write(&number.to_string())?,
            Try::TwentyMore => self.press_often(places[at], "pageup", 2)?,
        }
        self.numbers_at(places)
    }

    /// Whether the number at a place, which [`may_be_the_month`], is one. The first step that has
    /// led there can be the work of a program, which sets another date instead of one that it does
    /// not take. Only a month goes on like this.
    fn is_a_month(
        &self,
        places: [usize; 3],
        at: usize,
        how: Try,
        seen: &mut Vec<[u32; 3]>,
    ) -> WinUseResult<bool> {
        let &[.., before, now] = &seen[..] else {
            return Ok(false);
        };
        let mut then = |at: usize, how: Try| -> WinUseResult<[u32; 3]> {
            let then = self.try_out(places, at, how)?;
            seen.push(then);
            Ok(then)
        };
        if how != Try::TwentyMore {
            // Before January comes December. Before the first day comes the last one.
            return Ok(then(at, Try::Press("down"))? == before);
        }
        // The other one is the day when the program puts it back each time. It would have more than
        // twelve otherwise, and a month can always be another one.
        for how in [Try::TwentyMore, Try::Press("down")] {
            if then(3 - at, how)? != now {
                return Ok(false);
            }
        }
        let mut lower = now;
        lower[at] = 11;
        Ok(then(at, Try::Press("down"))? == lower)
    }

    /// Whether the number at a place, which nothing has changed, is the only month within the
    /// limits. It can also be a day that the program puts back each time.
    fn is_the_only_month(
        &self,
        places: [usize; 3],
        at: usize,
        seen: &mut Vec<[u32; 3]>,
    ) -> WinUseResult<bool> {
        let (now, day) = (seen[0][at], 3 - at);
        if self.field.maker() == Maker::Windows {
            // Another month leads to a limit, and so to another day. When it was that day already,
            // it takes a second time from the day beside it. After December comes January, so there
            // it is the first day.
            let away = if now == 12 { "up" } else { "down" };
            for _ in 0..2 {
                let before = self.numbers_at(places)?;
                let after = self.try_out(places, at, Try::Press("up"))?;
                seen.push(after);
                if after[at] != now || after[0] != before[0] {
                    return Ok(false);
                }
                if after[day] != before[day] {
                    return self.is_a_limit(places, at, before, after, seen);
                }
                seen.push(self.try_out(places, day, Try::Press(away))?);
            }
            return Ok(false);
        }
        // A digit that Qt does not take leaves the part selected. One that it takes does not, also
        // when the program puts another one there. For the days there is room above the first
        // month or below the last one.
        let (keys, digit) = match now < 9 {
            true => (["up", "down"], now + 1),
            false => (["down", "up"], (now - 1).min(9)),
        };
        let one = self.try_out(places, day, Try::Press(keys[0]))?;
        let other = self.try_out(places, day, Try::Press(keys[1]))?;
        seen.extend([one, other]);
        if one[day] == other[day] || [one, other].iter().any(|it| it[at] != now) {
            return Ok(false);
        }
        self.go_to(places[at])?;
        self.write(&digit.to_string())?;
        let is_as_before = self.numbers_at(places)? == other;
        let selected = self.section(places[at])?;
        Ok(is_as_before && selected.0 == Some(selected.1))
    }

    /// Whether another month has led from one day to a limit, which is another day of the same
    /// month. A program can do something like it with a day: one that starts everything on the
    /// first of a month makes the first of the next one out of each other day.
    fn is_a_limit(
        &self,
        places: [usize; 3],
        month: usize,
        before: [u32; 3],
        limit: [u32; 3],
        seen: &mut Vec<[u32; 3]>,
    ) -> WinUseResult<bool> {
        let day = 3 - month;
        let mut then = |at: usize, how: Try| -> WinUseResult<[u32; 3]> {
            let then = self.try_out(places, at, how)?;
            seen.push(then);
            Ok(then)
        };
        let (on, back) = match limit[day] > before[day] {
            true => ("up", "down"),
            false => ("down", "up"),
        };
        // Nothing leads beyond a limit, except round to the other one.
        let beyond = then(day, Try::Press(on))?;
        if beyond[month] != limit[month] || beyond[day].abs_diff(limit[day]) == 1 {
            return Ok(false);
        }
        // From two days before it the month leads there once more, and the next month does not.
        then(day, Try::Press(back))?;
        let inside = then(day, Try::Press(back))?;
        let is_far = inside[day].abs_diff(limit[day]) >= 2;
        if inside[month] != limit[month] || is_far && then(month, Try::Press("up"))? != limit {
            return Ok(false);
        }
        // The month before leads to the other limit, but not at the turn of the year.
        if matches!(limit[month], 2..=11) {
            let other = then(month, Try::Press("down"))?;
            return Ok(other[month] == limit[month] && other[day] < limit[day]);
        }
        Ok(is_far)
    }

    /// Whether the hour, which is not above 12 now, can be. `None` when a limit is in the way of
    /// finding out. If not, it is what it was before, also the half of the day that the field does
    /// not show.
    fn counts_to_24(&self, hour: usize) -> WinUseResult<Option<bool>> {
        let before = self.shown_at_last()?;
        let pieces = || -> WinUseResult<Vec<Piece>> {
            let pieces = changing_in(&self.shown_at_last()?, self.words);
            match hour < pieces.len() {
                true => Ok(pieces),
                false => Err(unknown_order()),
            }
        };
        let first = pieces()?;
        let now = first[hour].number;
        let is_same_beside = |other: &[Piece]| {
            let pairs = other.iter().zip(&first).enumerate();
            let mut beside = pairs.filter(|(at, _)| *at != hour);
            beside.all(|(_, (one, other))| one.number == other.number)
        };
        let is_at =
            |other: &[Piece], number: u32| other[hour].number == number && is_same_beside(other);
        let to_twelve = 12u32.saturating_sub(now);
        let is_windows = self.field.maker() == Maker::Windows;
        // What it shows at twelve, and one hour later. A limit can be in the way, and a program.
        let go_past_twelve = || -> WinUseResult<[Vec<Piece>; 2]> {
            self.go_to(hour)?;
            self.press_often(hour, "up", to_twelve)?;
            let at_twelve = pieces()?;
            if at_twelve[hour].number <= 12 && (is_windows || is_at(&at_twelve, 12)) {
                self.press_often(hour, "up", 1)?;
            }
            Ok([at_twelve, pieces()?])
        };
        let tried = go_past_twelve()?;
        let [at_twelve, later] = &tried;
        // A field that counts to 12 says 12 at midnight.
        let is_of_24 = |pieces: &[Piece]| !(1..=12).contains(&pieces[hour].number);
        if is_of_24(at_twelve) || is_of_24(later) {
            return Ok(Some(true));
        }
        let is_usual = is_at(at_twelve, 12);
        let has_passed = is_usual && later[hour].number == 1;
        // The latest time holds on to the hour. Only at the end of the day the keys lead to the
        // earliest one, and there they lead on.
        let is_after_noon = is_windows && !is_usual && later != at_twelve;
        if is_after_noon && later[hour].number != at_twelve[hour].number % 12 + 1 {
            // No limit makes it go by two hours at once.
            self.has_strayed.set(true);
        }
        let moved = (at_twelve[hour].number + 12 - now) % 12 + u32::from(has_passed);
        let can_be = (is_after_noon || has_passed).then_some(false);
        let write = |at: usize, number: u32| {
            self.go_to(at)?;
            self.write(&format!("{number:02}"))
        };
        let put_back = || -> WinUseResult<()> {
            // The hour can fit only when the minute is there, too.
            for _ in 0..2 {
                if is_after_noon {
                    write(hour, now % 12 + 12)?;
                }
                for (at, (is, was)) in pieces()?.iter().zip(&first).enumerate() {
                    if at != hour && is.number != was.number && was.is_time() {
                        write(at, was.number)?;
                    }
                }
            }
            Ok(())
        };
        if !is_after_noon {
            self.press_often(hour, "down", moved)?;
        }
        put_back()?;
        if is_after_noon && self.shown_at_last()? == before {
            // A program that skips the hour of lunch looks the same in the morning. So the way has
            // to be the same once more.
            let again = go_past_twelve()?;
            if again != tried && is_at(&again[0], 12) && is_at(&again[1], 1) {
                // It was the morning, and now it is again.
                write(hour, now)?;
            } else {
                put_back()?;
                self.has_strayed
                    .set(self.has_strayed.get() || again != tried);
            }
        }
        if self.shown_at_last()? != before {
            self.has_strayed.set(true);
        }
        // Where no key leads up, the program can be one that takes only a few hours, and a zero
        // could lead to one of the other half.
        let is_stuck = at_twelve == &first && now != 11;
        if can_be.is_some() || is_stuck || !is_windows {
            return Ok(can_be);
        }
        // The other end of the hours tells it as well: a field that counts to 12 takes a zero for
        // the 12 of the same half of the day.
        write(hour, 0)?;
        let at_zero = pieces()?;
        if is_of_24(&at_zero) {
            return Ok(Some(true));
        }
        if self.shown_at_last()? == before {
            return Ok(None);
        }
        write(hour, now)?;
        put_back()?;
        let is_back = is_at(&at_zero, 12) && self.shown_at_last()? == before;
        self.has_strayed.set(self.has_strayed.get() || !is_back);
        Ok(is_back.then_some(false))
    }

    /// Write all parts, until the field shows them. False when it does not get there.
    fn write_all(&self, wanted: &[Wanted], parts: &[Part]) -> WinUseResult<bool> {
        /// One part can stand in the way of another: the 31st, while the month has 30 days.
        const TIMES: usize = 12;
        /// A program can lead it on and on, for example always to the next month.
        const MOST_CORRECTED: usize = 4;
        let has_half = has_half(wanted);
        let is_qt = self.field.maker() == Maker::Qt;
        let hides_the_day = !is_qt && parts.contains(&Part::Month) && !parts.contains(&Part::Day);
        if !is_qt {
            // It gets the cursor also when it says all of this already.
            self.go_to(0)?;
        }
        // What it said before each round. A program can also lead it in a circle.
        let mut rounds: Vec<String> = Vec::new();
        let mut before: Vec<Piece> = Vec::new();
        let mut is_corrected = false;
        // Only the greatest part that is missing. Behind the others it can come to its number.
        let mut one_by_one = false;
        // Which parts of a field of Qt the arrow keys lead to their numbers, because it did not
        // take the digits, and the one that they have led when all else was there.
        let mut needs_steps = vec![false; parts.len()];
        let mut led = None;
        let ends_before = self.ends.borrow().len();
        for _ in 0..TIMES {
            let now = self.shown_at_last()?;
            if shows(&now, self.words, wanted) {
                return Ok(true);
            }
            if self.ends.borrow()[ends_before..].contains(&now) {
                // More room has led to where it was.
                return Ok(false);
            }
            let pieces = changing_in(&now, self.words);
            let numbers = before.iter().zip(&pieces).zip(wanted).zip(&needs_steps);
            for (((before, now), wanted), needs_steps) in numbers {
                is_corrected |= !needs_steps && has_another_number(before, now, *wanted);
            }
            if !is_qt && is_rounded(&before, &pieces, wanted, parts)? {
                self.is_hopeless.set(true);
                return Ok(false);
            }
            let missing: Vec<usize> = (0..pieces.len().min(wanted.len()))
                .filter(|&n| wanted[n].number().is_some())
                .filter(|&n| !is_there(&pieces[n], wanted[n], has_half))
                .collect();
            if led.is_some_and(|led| missing == [led]) {
                // All else is there, so the arrow keys have stopped at the limit.
                return Ok(false);
            }
            // The year needs more room, and then the others are written once more.
            let needs_the_year = |n: &usize| matches!(wanted[*n], Wanted::Year(_));
            let can_step = is_qt && !is_corrected && !missing.iter().any(needs_the_year);
            for (n, needs_steps) in needs_steps.iter_mut().enumerate() {
                let is_missing = missing.contains(&n) && before.len() == pieces.len();
                *needs_steps = can_step
                    && is_missing
                    && !*needs_steps
                    && was_refused(&before[n], &pieces[n], wanted[n]);
            }
            led = match missing[..] {
                [n] if needs_steps[n] => Some(n),
                _ => None,
            };
            if is_corrected && rounds.len() > MOST_CORRECTED {
                return Ok(false);
            }
            if rounds.contains(&now) && !needs_steps.contains(&true) {
                // When the program puts another number there, more room does not help, and neither
                // when it led nowhere else before, or not far enough.
                let is_tried = {
                    let ends = self.ends.borrow();
                    ends.len() > 1 || ends.contains(&now)
                };
                if is_corrected && !one_by_one && !is_qt {
                    // A Monday that is written into another month can lead back to this one.
                    one_by_one = true;
                } else if is_corrected || is_tried || !self.make_room(wanted, parts, &now)? {
                    return Ok(false);
                } else {
                    self.ends.borrow_mut().push(now);
                }
                rounds.clear();
                before.clear();
                continue;
            }
            self.is_hopeless.set(false);
            let greatest = missing.iter().copied().min_by_key(|&n| parts[n]);
            for (n, (piece, &wanted)) in pieces.iter().zip(wanted).enumerate() {
                let is_next = !one_by_one || greatest.is_none_or(|it| it == n);
                if is_next && !is_there(piece, wanted, has_half) {
                    if let (true, Some(number)) = (needs_steps[n], wanted.steps_to()) {
                        is_corrected |= !self.step_to(n, number, parts, 4)?;
                        continue;
                    }
                    self.go_to(n)?;
                    self.write_part(n, wanted, has_half)?;
                    if hides_the_day && changing_in(&self.shown_at_last()?, self.words).is_empty() {
                        // It shows nothing more, and its program fails with a date that does not
                        // exist. The old number brings it back.
                        self.is_hopeless.set(true);
                        let width = piece.digits.max(2);
                        self.write(&format!("{:0width$}", piece.number))?;
                    }
                }
            }
            if self.is_hopeless.get() && self.shown_at_last()? == now {
                return Ok(false);
            }
            if is_qt {
                // What gives no date is taken back when the cursor leaves the part.
                self.go_to_the_second_section()?;
            }
            rounds.push(now);
            before = pieces;
        }
        Ok(shows(&self.shown_at_last()?, self.words, wanted))
    }

    /// Write the part at `n`, which has the cursor.
    fn write_part(&self, n: usize, wanted: Wanted, has_half: bool) -> WinUseResult<()> {
        let is_qt = self.field.maker() == Maker::Qt;
        let sort = || -> WinUseResult<Option<Sort>> {
            let shown = self.shown_at_last()?;
            Ok(changing_in(&shown, self.words).get(n).map(|it| it.sort))
        };
        let (number, width) = match wanted {
            Wanted::Half(is_before_noon) => {
                return match (sort()? == Some(Sort::Half(is_before_noon)), is_before_noon) {
                    (true, _) => Ok(()),
                    (false, true) => self.press(&["down"]),
                    (false, false) => self.press(&["up"]),
                };
            }
            Wanted::Month(month) if is_qt => match sort()? {
                Some(Sort::Month(now)) => {
                    let key = if now < month { "up" } else { "down" };
                    return self.press_often(n, key, now.abs_diff(month));
                }
                _ => (month, 2),
            },
            // Windows takes one of 24 also beside a half of the day.
            Wanted::Hour(hour) if is_qt && has_half => (hour_of_twelve(hour), 2),
            Wanted::Hour(number) | Wanted::Month(number) | Wanted::Number(number) => (number, 2),
            Wanted::Year(year) => (year, 4),
            Wanted::Anything => return Ok(()),
        };
        self.write(&format!("{number:0width$}"))
    }

    /// A picker of Windows for a date also has a time that it does not show, and with that the last
    /// day that it takes can already be too late. From the day before, an arrow key leads right to
    /// the limit.
    fn go_to_the_limit(&self, moment: Moment, parts: &[Part]) -> WinUseResult<bool> {
        if self.field.maker() == Maker::Qt || self.is_hopeless.get() {
            return Ok(false);
        }
        let shown = self.shown_at_last()?;
        let now = moment_in(&changing_in(&shown, self.words), parts);
        let is_last = moment > now;
        let Some(beside) = moment.beside(parts, !is_last) else {
            return Ok(false);
        };
        if beside != now && !self.write_all(&wanted_for(beside, parts), parts)? {
            return Ok(false);
        }
        // One up in the greatest part that is another then is always too much.
        let differs = |at: &usize| moment.number(parts[*at]) != beside.number(parts[*at]);
        let greatest = (0..parts.len()).filter(differs).min_by_key(|&at| parts[at]);
        self.go_to(greatest.ok_or_else(unknown_order)?)?;
        self.press(&[if is_last { "up" } else { "down" }])?;
        let wanted = wanted_for(moment, parts);
        Ok(shows(&self.shown_at_last()?, self.words, &wanted))
    }

    /// Get past a limit that is in the way of every single part. False when it is another reason
    /// that the field does not take them.
    fn make_room(&self, wanted: &[Wanted], parts: &[Part], now: &str) -> WinUseResult<bool> {
        let pieces = changing_in(now, self.words);
        if pieces.len() != parts.len() {
            return Ok(false);
        }
        if self.field.maker() == Maker::Windows {
            // The arrow keys lead to the limit itself, and that is as near as it gets.
            let shown = moment_in(&pieces, parts);
            let differs = |at: &usize| match wanted[*at].number() {
                Some(number) => shown.number(parts[*at]) != Some(number),
                None => false,
            };
            let apart: Vec<usize> = (0..parts.len()).filter(differs).collect();
            let hides_the_day = parts.contains(&Part::Month) && !parts.contains(&Part::Day);
            return match apart.iter().copied().min_by_key(|&at| parts[at]) {
                // When it is only one of them, this very number was refused.
                Some(at) if apart.len() > 1 && !hides_the_day => {
                    self.go_as_far_as(at, wanted[at], parts)
                }
                _ => Ok(false),
            };
        }
        let at = |part| parts.iter().position(|it| *it == part);
        let has_half = has_half(wanted);
        let differs = |at: &usize| !is_there(&pieces[*at], wanted[*at], has_half);
        let (year, month, day) = (at(Part::Year), at(Part::Month), at(Part::Day));
        if let (Some(year), Some(month), Some(day)) = (year, month, day) {
            // When it is only one of them, this very date was refused.
            if [year, month, day].iter().filter(|at| differs(at)).count() < 2 {
                return Ok(false);
            }
            let is_later = |at: usize| match wanted[at] {
                Wanted::Year(number) | Wanted::Month(number) => number > pieces[at].number,
                _ => false,
            };
            let greatest = if differs(&year) { year } else { month };
            let is_later = is_later(greatest);
            // A later year fits at the beginning of this one, and a later month at the beginning
            // of this month; for earlier ones it is the end.
            let go_to_the_end = |at: usize, is_last: bool| {
                let date = moment_in(&changing_in(&self.shown_at_last()?, self.words), parts).date;
                let last = match (parts[at], date) {
                    (Part::Day, Some((year, month, _))) => days_in(year, month),
                    _ => 12,
                };
                self.step_to(at, if is_last { last } else { 1 }, parts, 9)
            };
            if greatest == year {
                go_to_the_end(day, is_later)?;
                go_to_the_end(month, !is_later)?;
            }
            go_to_the_end(day, !is_later)?;
            match wanted[greatest].steps_to() {
                Some(number) => {
                    self.step_to(greatest, number, parts, 4)?;
                }
                None => {
                    self.go_to(greatest)?;
                    self.write_part(greatest, wanted[greatest], has_half)?;
                }
            }
            let now = changing_in(&self.shown_at_last()?, self.words);
            if now.len() != parts.len() || is_there(&now[greatest], wanted[greatest], has_half) {
                return Ok(true);
            }
            // When not even the day that is nearest to it is taken, the limit lies between them.
            let is_at_the_end = |at: usize| match is_later {
                true => now[at].number == 1,
                false => now[at].number >= if at == month { 12 } else { 28 },
            };
            let is_nearest = is_at_the_end(day) && (greatest == month || is_at_the_end(month));
            self.is_hopeless.set(is_nearest);
            if !is_nearest && greatest == year {
                self.press(&[if is_later { "up" } else { "down" }])?;
            }
            return Ok(!is_nearest);
        }
        // In Qt the arrows of the hour lead past noon.
        let now = moment_in(&pieces, parts).number(Part::Hour);
        let (Some(at), Some(now), Maker::Qt) = (at(Part::Hour), now, self.field.maker()) else {
            return Ok(false);
        };
        match wanted[at] {
            Wanted::Hour(hour) if has_half && hour != now => {
                self.go_to(at)?;
                self.press_often(
                    at,
                    if now < hour { "up" } else { "down" },
                    now.abs_diff(hour),
                )?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Lead a part of a field of Windows to its number with the arrow keys. A limit in the way is
    /// where they stop. False when it stands there then, so that all beyond is out of reach.
    fn go_as_far_as(&self, at: usize, wanted: Wanted, parts: &[Part]) -> WinUseResult<bool> {
        /// A limit that is further away is found in the next round.
        const MOST: u32 = 12;
        let number = || -> WinUseResult<Option<u32>> {
            let pieces = changing_in(&self.shown_at_last()?, self.words);
            Ok(moment_in(&pieces, parts).number(parts[at]))
        };
        let (Some(before), Some(wanted)) = (number()?, wanted.number()) else {
            return Ok(false);
        };
        let steps = before.abs_diff(wanted).min(MOST);
        self.go_to(at)?;
        self.press_often(at, if wanted > before { "up" } else { "down" }, steps)?;
        let is_reached = number()?.is_some_and(|it| it.abs_diff(before) == steps);
        self.is_hopeless.set(!is_reached);
        Ok(is_reached)
    }

    /// Press the keys that lead a part of a field of Qt to a number, or as far as a limit. What is
    /// left of ten steps is made at once with `more` in it: it stops at the first and at the last
    /// number. False when the program has led it somewhere else.
    fn step_to(&self, at: usize, to: u32, parts: &[Part], more: u32) -> WinUseResult<bool> {
        let number = || -> WinUseResult<u32> {
            let pieces = changing_in(&self.shown_at_last()?, self.words);
            Ok(moment_in(&pieces, parts).number(parts[at]).unwrap_or(to))
        };
        let keys = |now: u32| match now < to {
            true => ("up", "pageup"),
            false => ("down", "pagedown"),
        };
        let mut now = number()?;
        if now == to {
            return Ok(true);
        }
        self.go_to(at)?;
        self.press_often(at, keys(now).1, (now.abs_diff(to) + more) / 10)?;
        now = number()?;
        if now == to {
            return Ok(true);
        }
        let ((key, _), left) = (keys(now), now.abs_diff(to) - 1);
        self.press(&[key])?;
        let next = number()?;
        if next.abs_diff(to) != left {
            // At a limit it stays where it is.
            return Ok(next == now);
        }
        self.press_often(at, key, left.min(10))?;
        Ok((next.min(to)..=next.max(to)).contains(&number()?))
    }

    /// Make the field say again what it said before.
    fn put_back(&self, before: &str, known: Known) -> WinUseResult<bool> {
        self.waits.set(WAITS_TO_PUT_BACK);
        if self.field.maker() == Maker::Qt {
            // It can have ended in the middle of a number.
            self.go_to_the_second_section()?;
        }
        let pieces = changing_in(before, self.words);
        // Which number is the day matters only when the limits lie close together.
        for month_is_first in [known.month_is_first, Some(true), Some(false)] {
            if self.shown_at_last()? == before {
                return Ok(true);
            }
            let known = Known {
                month_is_first,
                ..known
            };
            let parts = self.read(before, known)?.parts;
            self.ends.borrow_mut().clear();
            let moment = moment_in(&pieces, &parts);
            let is_back = self.write_all(&wanted_for(moment, &parts), &parts)?;
            if !is_back {
                self.go_to_the_limit(moment, &parts)?;
            }
        }
        Ok(self.shown_at_last()? == before)
    }
}

/// Whether a number that was written into a date is neither there now nor the one from before: the
/// program has put another one there.
fn has_another_number(before: &Piece, now: &Piece, wanted: Wanted) -> bool {
    let (Wanted::Year(wanted) | Wanted::Month(wanted) | Wanted::Number(wanted)) = wanted else {
        return false;
    };
    // Qt can take only the first digits, or only the last one, and a shorter month has no 31st.
    let is_a_part = [wanted / 1000, wanted / 100, wanted / 10, wanted % 10].contains(&now.number);
    let is_shorter = now.number >= 28 && now.number <= wanted.max(before.number);
    let is_number = before.sort == Sort::Number && now.sort == Sort::Number;
    is_number && ![before.number, wanted].contains(&now.number) && !is_a_part && !is_shorter
}

/// Whether the program has put another minute into a field that shows only a time. It does so each
/// time, and at the end of the day it leads to the next one. That is an error of its own, because
/// the field does not show it.
fn is_rounded(
    before: &[Piece],
    now: &[Piece],
    wanted: &[Wanted],
    parts: &[Part],
) -> WinUseResult<bool> {
    if parts.contains(&Part::Year) {
        return Ok(false);
    }
    let mut minutes = before.iter().zip(now).zip(wanted);
    let is_rounded = minutes.any(|((before, now), wanted)| {
        let numbers = [Some(before.number), wanted.number()];
        matches!(wanted, Wanted::Number(_)) && !numbers.contains(&Some(now.number))
    });
    let hour = |pieces: &[Piece]| moment_in(pieces, parts).number(Part::Hour);
    let is_wanted = |hour| wanted.contains(&Wanted::Hour(hour));
    let was_late = match hour(before) {
        Some(23) => true,
        Some(0) => is_rounded && is_wanted(23),
        before => before.is_some() && is_wanted(23),
    };
    if was_late && hour(now) == Some(0) && !is_wanted(0) {
        return Err(not_put_back());
    }
    // Beside a half of the day it can have been the hour of the other half.
    Ok(is_rounded && !has_half(wanted))
}

/// Whether a field of Qt did not take the digits of a number. It gets them one by one, and where
/// the second day lies before the lower limit it does not take the 2 of 20. The 0 or a last digit
/// can fit by itself.
fn was_refused(before: &Piece, now: &Piece, wanted: Wanted) -> bool {
    wanted
        .steps_to()
        .is_some_and(|it| [before.number, it / 10, it % 10].contains(&now.number))
}

/// How to find out what a number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Try {
    Press(&'static str),
    Write(u32),
    /// In Qt each digit alone would be a date of its own.
    TwentyMore,
}

/// Which of two numbers is the month, when the other one is too great for it. The year comes first
/// in each entry.
fn the_month(seen: &[[u32; 3]]) -> Option<usize> {
    let now = seen.last()?;
    let day = [1, 2].into_iter().find(|&at| now[at] > 12)?;
    Some(3 - day)
}

/// Whether the last step has done with the number at a place what it does with a month. Limits
/// alone cannot do the same with a day.
fn may_be_the_month(seen: &[[u32; 3]], at: usize, how: Try) -> bool {
    let &[.., before, now] = seen else {
        return false;
    };
    let only_this_changed = (0..3).all(|it| it == at || now[it] == before[it]);
    let is_so = match how {
        // After December comes January.
        Try::Press("up") => (before[at], now[at]) == (12, 1),
        // When the same day of the next year is allowed, there is room for all days of a month. So
        // 20 more that end at 12 are months.
        Try::TwentyMore => {
            let next_year = [before[0] + 1, before[1], before[2]];
            now[at] == 12 && seen.contains(&next_year)
        }
        Try::Press(_) | Try::Write(_) => false,
    };
    at > 0 && only_this_changed && is_so
}

/// The part that an arrow key has moved by one. Two others can change with it: noon follows the
/// hour, and the 31st a shorter month. `None` when more is different, as at a limit.
///
/// Beside the year the day can be another one of the same week, when the program asks for a Monday
/// for example. Only the key for the year makes another year. That is not so with the month: between
/// two limits the key for the year can lead from one month to the next.
fn moved(before: &[Piece], now: &[Piece], up: bool) -> Option<usize> {
    // After the last number comes the first.
    let is_next = |low: u32, high: u32| high == low + 1 || low >= 12 && high <= 1;
    let is_half = |piece: &Piece| matches!(piece.sort, Sort::Half(_));
    let is_same = |(before, now): (&Piece, &Piece)| {
        let is_shorter = before.number > now.number && now.number >= 28 && before.number <= 31;
        before.number == now.number || is_shorter
    };
    let has_moved = |(before, now): (&Piece, &Piece)| match up {
        true => is_next(before.number, now.number),
        false => is_next(now.number, before.number),
    };
    let pairs = || before.iter().zip(now).enumerate();
    let others: Vec<_> = pairs().filter(|(_, pair)| !is_same(*pair)).collect();
    let is_year = |(before, now): (&Piece, &Piece)| [before.digits, now.digits] == [4, 4];
    let is_near = |(before, now): (&Piece, &Piece)| before.number.abs_diff(now.number) < 7;
    match others[..] {
        [(at, pair)] if has_moved(pair) => Some(at),
        [(at, pair), (_, other)] | [(_, other), (at, pair)]
            if is_year(pair) && has_moved(pair) && is_near(other) =>
        {
            Some(at)
        }
        [] => pairs()
            .find(|(_, (before, now))| is_half(before) && before.sort != now.sort)
            .map(|(at, _)| at),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::played::{Now, OfDate, OfTime, Played, ENDLESS};
    use super::*;

    const MAKERS: [Maker; 2] = [Maker::Windows, Maker::Qt];

    fn words(language: &str) -> DayWords {
        DayWords::of(Some(language))
    }

    fn fill_in(field: &Played, text: &str, words: &DayWords) -> WinUseResult<()> {
        Filler::new(field, words).fill_in(text)
    }

    fn shown(field: &Played) -> String {
        field.shown().unwrap()
    }

    /// Type a date. The field says just that date then, or there is an error and it says what it
    /// said before. True when it was taken.
    fn takes(field: &Played, wanted: [u32; 3], words: &DayWords) -> bool {
        let [year, month, day] = wanted;
        let (before, limits) = (field.now(), field.limits());
        let what = || format!("{} within {limits:?} <- {wanted:?}", shown(field));
        match fill_in(field, &format!("{year}-{month:02}-{day:02}"), words) {
            Ok(()) => {
                assert_eq!(field.now()[..3], wanted, "{before:?} {}", what());
                true
            }
            Err(why) => {
                let is_back = !why.to_string().contains("could not be put back");
                let is_same = field.now()[..3] == before[..3];
                assert_eq!(is_back, is_same, "{before:?} {}: {why}", what());
                // In Qt no key leads from the 28th of February to a limit on the 31st of January.
                let can_get_back = field.maker() == Maker::Windows || limits.0[2] < 29;
                assert!(is_back || !can_get_back, "{before:?} {}: {why}", what());
                false
            }
        }
    }

    const DAYS: [[u32; 3]; 14] = [
        [2025, 3, 5],
        [2025, 12, 25],
        [2026, 1, 2],
        [2026, 1, 31],
        [2026, 2, 1],
        [2026, 2, 19],
        [2026, 3, 2],
        [2026, 3, 5],
        [2026, 3, 9],
        [2026, 3, 12],
        [2026, 4, 3],
        [2026, 8, 10],
        [2026, 12, 12],
        [2027, 11, 8],
    ];

    /// All limits of the days above, with each of them in the field and each of them typed.
    fn try_all(
        picture: &str,
        maker: Maker,
        may_refuse: impl Fn([u32; 3], [u32; 3], [u32; 3], [u32; 3]) -> bool,
    ) {
        let words = words("en-US");
        let [first, last] = [ENDLESS.0, ENDLESS.1].map(|[year, month, day, ..]| [year, month, day]);
        for least in [first].into_iter().chain(DAYS) {
            for most in DAYS.into_iter().chain([last]) {
                let allowed = |day: &[u32; 3]| (least..=most).contains(day);
                for before in DAYS.into_iter().filter(allowed) {
                    let [now, start, end] = [(before, 0), (least, 0), (most, 23)]
                        .map(|([year, month, day], hour)| [year, month, day, hour, 0]);
                    for wanted in DAYS {
                        let field = Played::new(maker, picture, now).within(start, end);
                        let is_taken = takes(&field, wanted, &words);
                        // With each of them the person waits, also when it is refused.
                        assert!(
                            maker == Maker::Qt || field.waits() < 35,
                            "{}",
                            field.waits()
                        );
                        let what = format!(
                            "{maker:?} {picture} {before:?} in {least:?}..={most:?} <- {wanted:?}"
                        );
                        let is_right = match is_taken {
                            true => allowed(&wanted),
                            false => !allowed(&wanted) || may_refuse(least, most, before, wanted),
                        };
                        assert!(is_right, "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn no_limit_brings_another_date_into_a_field_of_windows() {
        for picture in [
            "M/d/yyyy",
            "d/M/yyyy",
            "dd.MM.yyyy",
            "yyyy-MM-dd",
            "yyyy/dd/MM",
        ] {
            // When there is only one day, nothing tells which number is which.
            try_all(picture, Maker::Windows, |least, most, _, _| least == most);
        }
        // Behind the day of the week the cursor has to be found first, which needs some room.
        try_all("dddd M/d/yyyy", Maker::Windows, |least, most, _, _| {
            least[0] == most[0] && most[1] - least[1] < 2
        });
    }

    /// Whether the keys of Qt lead from one day to another one. They change one part at a time, and
    /// never go beyond a limit.
    fn leads_to(before: [u32; 3], wanted: [u32; 3], least: [u32; 3], most: [u32; 3]) -> bool {
        let (mut seen, mut next) = (vec![before], vec![before]);
        while let Some([year, month, day]) = next.pop() {
            let with = |year, month, day: u32| [year, month, day.min(days_in(year, month))];
            let years = (year - 1..=year + 1).map(|year| with(year, month, day));
            let months = (1..=12).map(|month| with(year, month, day));
            let days = (1..=31).map(|day| with(year, month, day));
            for date in years.chain(months).chain(days) {
                if (least..=most).contains(&date) && !seen.contains(&date) {
                    seen.push(date);
                    next.push(date);
                }
            }
        }
        seen.contains(&wanted)
    }

    #[test]
    fn no_limit_brings_another_date_into_a_field_of_qt() {
        for picture in [
            "M/d/yyyy",
            "d/M/yyyy",
            "dd.MM.yyyy",
            "yyyy/dd/MM",
            "dddd M/d/yyyy",
            "MMMM d, yyyy",
        ] {
            try_all(picture, Maker::Qt, |least, most, before, wanted| {
                // The two days of the shorter one are the same in both orders.
                let has_two_orders = least == most || (least, most) == ([2026, 1, 2], [2026, 2, 1]);
                // From February no single key leads to the 31st of January.
                has_two_orders || least[2] > 28 || !leads_to(before, wanted, least, most)
            });
        }
    }

    /// Dates and times that lie close together and far apart, in any order: as the limits, in the
    /// field and typed.
    #[test]
    fn no_limit_brings_another_date_and_time_into_a_field() {
        const CASES: usize = 12_000;
        let words = words("en-US");
        let days = [
            [2025, 11, 12],
            [2025, 12, 31],
            [2026, 1, 1],
            [2026, 2, 10],
            [2026, 2, 11],
            [2026, 2, 12],
            [2026, 3, 1],
            [2026, 3, 31],
            [2026, 12, 11],
            [2027, 2, 28],
        ];
        let times = [[0, 0], [7, 15], [11, 45], [13, 0], [20, 45], [23, 59]];
        let all: Vec<Now> = days
            .into_iter()
            .flat_map(|[y, m, d]| times.map(|[hour, minute]| [y, m, d, hour, minute]))
            .collect();
        // The same numbers each time.
        let mut seed = 1u64;
        let mut one_of = |count: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % count
        };
        for _ in 0..CASES {
            for maker in MAKERS {
                let picture = [
                    "M/d/yyyy HH:mm",
                    "d/M/yyyy H:mm",
                    "dd.MM.yyyy h:mm tt",
                    "yyyy-MM-dd",
                    "d/M/yyyy",
                    "dddd M/d/yyyy",
                    "M/d/yyyy hh:mm",
                ][one_of(if maker == Maker::Qt { 6 } else { 7 })];
                let first = one_of(all.len());
                let last = first + one_of((all.len() - first).min(20));
                let now = all[first + one_of(last - first + 1)];
                let wanted = all[one_of(all.len())];
                let [y, m, d, hour, minute] = wanted;
                let (shown, text) = match picture.contains("mm") {
                    true => (5, format!("{y}-{m:02}-{d:02}T{hour:02}:{minute:02}")),
                    false => (3, format!("{y}-{m:02}-{d:02}")),
                };
                let field = Played::new(maker, picture, now).within(all[first], all[last]);
                let answer = fill_in(&field, &text, &words);
                let limits = field.limits();
                let what =
                    format!("{maker:?} {picture} {now:?} in {limits:?} <- {text}: {answer:?}");
                match answer {
                    Ok(()) => assert_eq!(field.now()[..shown], wanted[..shown], "{what}"),
                    Err(why) if why.to_string().contains("could not be put back") => {}
                    Err(_) => assert_eq!(field.now()[..shown], now[..shown], "{what}"),
                }
            }
        }
    }

    /// The day of the week, 0 for a Monday.
    fn weekday([year, month, day, ..]: Now) -> u32 {
        let days = |year: u32| year * 365 + year / 4 - year / 100 + year / 400;
        let months: u32 = (1..month).map(|month| days_in(year, month)).sum();
        (days(year - 1) + months + day - 1) % 7
    }

    fn day_before([year, month, day, hour, minute]: Now) -> Now {
        let [year, month, day] = match (month, day) {
            (1, 1) => [year - 1, 12, 31],
            (_, 1) => [year, month - 1, days_in(year, month - 1)],
            _ => [year, month, day - 1],
        };
        [year, month, day, hour, minute]
    }

    /// What programs make of a date, with one that they take and what the field says at first.
    type Program = (OfDate, [u32; 3], [[u32; 3]; 2]);
    const PROGRAMS: [Program; 10] = [
        // The first of the month, as for a bill.
        (
            |[year, month, _, hour, minute], _| [year, month, 1, hour, minute],
            [2026, 3, 1],
            [[2026, 5, 1], [2025, 12, 1]],
        ),
        (
            |[year, month, _, hour, minute], _| [year, month, 5, hour, minute],
            [2026, 3, 5],
            [[2026, 11, 5], [2027, 1, 5]],
        ),
        // The Monday of the week.
        (
            |mut now, _| {
                while weekday(now) > 0 {
                    now = day_before(now);
                }
                now
            },
            [2026, 3, 2],
            [[2026, 5, 4], [2027, 1, 11]],
        ),
        // Nothing in the past.
        (
            |now, _| now.max([2026, 3, 5, 0, 0]),
            [2026, 3, 7],
            [[2026, 4, 3], [2027, 1, 2]],
        ),
        // No weekend: it says again what it said before.
        (
            |now, before| if weekday(now) > 4 { before } else { now },
            [2026, 9, 4],
            [[2026, 10, 8], [2026, 11, 3]],
        ),
        // It takes no other one at all.
        (
            |_, _| [2026, 3, 5, 0, 0],
            [2026, 3, 5],
            [[2026, 3, 5], [2026, 3, 5]],
        ),
        // Within a week, and otherwise today.
        (
            |now, _| match ([2026, 6, 5, 0, 0]..[2026, 6, 13, 0, 0]).contains(&now) {
                true => now,
                false => [2026, 6, 5, 0, 0],
            },
            [2026, 6, 5],
            [[2026, 6, 8], [2026, 6, 12]],
        ),
        // Up to the 12th of each month and on no weekend, and otherwise one that is free.
        (
            |now, _| match now[2] <= 12 && weekday(now) < 5 {
                true => now,
                false => [2026, 6, 3, 0, 0],
            },
            [2026, 6, 3],
            [[2026, 6, 4], [2026, 7, 3]],
        ),
        (
            |[year, month, _, hour, minute], _| [year, month, 12, hour, minute],
            [2026, 5, 12],
            [[2026, 7, 12], [2026, 12, 12]],
        ),
        // The first of the next month, as something that one pays for each month begins.
        (
            |[year, month, day, hour, minute], _| match (month, day) {
                (_, 1) => [year, month, day, hour, minute],
                (12, _) => [year + 1, 1, 1, hour, minute],
                _ => [year, month + 1, 1, hour, minute],
            },
            [2026, 5, 1],
            [[2026, 7, 1], [2026, 10, 1]],
        ),
    ];
    /// Dates that are others with the day and the month exchanged.
    const TWINS: [[u32; 3]; 12] = [
        [2026, 1, 5],
        [2026, 1, 6],
        [2026, 1, 7],
        [2026, 4, 6],
        [2026, 5, 6],
        [2026, 6, 1],
        [2026, 6, 10],
        [2026, 7, 6],
        [2026, 8, 6],
        [2026, 10, 6],
        [2026, 12, 3],
        [2026, 12, 6],
    ];

    /// Type dates into a field whose program corrects them. The first two of them it takes.
    fn try_a_program(n: usize, maker: Maker, picture: &str, limits: (Now, Now), has_box: bool) {
        let (program, [year, month, day], taken) = PROGRAMS[n];
        if !(limits.0..=limits.1).contains(&[year, month, day, 0, 0]) {
            return;
        }
        // In Qt each digit goes to a Monday of its own. And a date that never changes does not tell
        // the month from the day.
        let can_be_taken = limits == ENDLESS && n < 5 && (maker == Maker::Windows || n != 2);
        for language in ["en-US", "en-GB"] {
            for wanted in taken.into_iter().chain(DAYS).chain(TWINS) {
                let field = Played::new(maker, picture, [year, month, day, 0, 0])
                    .within(limits.0, limits.1)
                    .corrected_by(program);
                let field = if has_box { field.with_box(true) } else { field };
                let is_taken = takes(&field, wanted, &words(language));
                let what = format!(
                    "{n} {maker:?} {picture} {has_box} {language} {limits:?} <- {wanted:?}"
                );
                let has_to_be = can_be_taken && taken.contains(&wanted);
                assert!(is_taken || !has_to_be, "{what}");
                let (keys, changes) = (field.keys(), field.changes());
                assert!(keys < 130 && changes < 70, "{what}: {keys} {changes}");
            }
        }
    }

    #[test]
    fn a_program_that_corrects_the_date_gets_no_other_one() {
        let from = |year, month| [year, month, 1, 0, 0];
        for n in 0..PROGRAMS.len() {
            for maker in MAKERS {
                if (n, maker) == (4, Maker::Qt) {
                    // It would take back each digit by itself.
                    continue;
                }
                for picture in ["M/d/yyyy", "d/M/yyyy", "yyyy-MM-dd", "yyyy/dd/MM"] {
                    for limits in [
                        ENDLESS,
                        (from(2026, 1), ENDLESS.1),
                        // The year cannot change.
                        (from(2026, 1), [2026, 12, 31, 0, 0]),
                        (from(2026, 3), [2026, 9, 30, 0, 0]),
                        (from(2026, 2), [2026, 10, 31, 0, 0]),
                        (ENDLESS.0, [2026, 3, 31, 0, 0]),
                    ] {
                        try_a_program(n, maker, picture, limits, false);
                        if maker == Maker::Windows {
                            try_a_program(n, maker, picture, limits, true);
                        }
                    }
                }
            }
            // The usual long date of Windows Forms, where the cursor has to be found first.
            for picture in ["dddd, MMMM d, yyyy", "dddd M/d/yyyy", "dddd d/M/yyyy"] {
                try_a_program(n, Maker::Windows, picture, ENDLESS, false);
            }
        }
    }

    #[test]
    fn the_order_of_a_field_is_found_out_once() {
        let words = words("en-US");
        for maker in MAKERS {
            for picture in ["M/d/yyyy", "d/M/yyyy"] {
                let field = Played::new(maker, picture, [2026, 3, 5, 0, 0]);
                assert!(takes(&field, [2026, 4, 3], &words));
                let (before, clicks) = (field.changes(), field.clicks());
                // Only in a field with a box it is clicked for each part.
                assert_eq!(clicks, 1, "{maker:?} {picture}");
                assert!(takes(&field, [2026, 4, 7], &words));
                assert_eq!(field.changes(), before + 1, "{maker:?} {picture}");
                // Another text can stand in another order.
                field.keep_order("4/5/2026", picture.starts_with('d'));
                assert!(takes(&field, [2026, 5, 4], &words));
            }
            // Where the day and the month are the same number, nothing has to be found out.
            let field = Played::new(maker, "d/M/yyyy", [2026, 3, 5, 0, 0]);
            assert!(takes(&field, [2026, 4, 4], &words));
            assert!(field.changes() < 4, "{maker:?}");
        }
    }

    #[test]
    fn a_few_days_of_one_month_tell_which_number_is_the_day() {
        let words = words("en-US");
        for maker in MAKERS {
            for picture in ["M/d/yyyy", "d/M/yyyy", "yyyy-MM-dd"] {
                for month in 1..=12 {
                    let at = |day| [2026, month, day, 0, 0];
                    let field = Played::new(maker, picture, at(5)).within(at(2), at(9));
                    for day in [2, 9, 7] {
                        assert!(
                            takes(&field, [2026, month, day], &words),
                            "{maker:?} {month}"
                        );
                    }
                    assert!(!takes(&field, [2026, month, 10], &words));
                }
            }
        }
    }

    #[test]
    fn the_time_that_a_date_does_not_show_is_not_in_its_way() {
        let words = words("en-US");
        for picture in ["M/d/yyyy", "d. MMMM yyyy", "dddd M/d/yyyy"] {
            for (least, most) in [([2025, 3, 5], [2026, 8, 10]), ([2026, 3, 1], [2026, 3, 31])] {
                let [start, end] = [(least, 12), (most, 0)]
                    .map(|([year, month, day], hour)| [year, month, day, hour, 0]);
                let field = Played::new(Maker::Windows, picture, [2026, 3, 4, 10, 15]);
                let field = field.within(start, end);
                // At 10:15 the last day is over already, and the first one has not begun.
                assert!(takes(&field, most, &words), "{picture}");
                let field = Played::new(Maker::Windows, picture, [2026, 3, 4, 10, 15]);
                let field = field.within(start, end);
                assert!(takes(&field, least, &words), "{picture}");
            }
        }
    }

    #[test]
    fn every_part_of_a_date_and_a_time_gets_its_number() {
        let words = words("en-US");
        for maker in MAKERS {
            for picture in [
                "dd/MM/yyyy HH:mm",
                "M/d/yyyy h:mm tt",
                "yyyy-MM-dd'T'HH:mm",
                "dddd, d. MMMM yyyy HH:mm",
                "MMMM d, yyyy hh:mm tt",
                "tt h:mm yyyy/MM/dd",
                "H:mm 'on' M/d/yyyy",
            ] {
                let field = Played::new(maker, picture, [2026, 3, 5, 10, 15]);
                for (text, now) in [
                    ("2027-11-08T22:45", [2027, 11, 8, 22, 45]),
                    ("2028-02-29 07:05", [2028, 2, 29, 7, 5]),
                    ("2026-01-31T00:30", [2026, 1, 31, 0, 30]),
                    ("2026-04-03T12:00", [2026, 4, 3, 12, 0]),
                    ("2026-02-28T12:59", [2026, 2, 28, 12, 59]),
                    ("2026-03-04T11:59 PM", [2026, 3, 4, 23, 59]),
                ] {
                    fill_in(&field, text, &words)
                        .unwrap_or_else(|why| panic!("{maker:?} {picture} <- {text}: {why}"));
                    assert_eq!(field.now(), now, "{maker:?} {picture} <- {text}");
                }
                // Only the date, and no date at all. Both are seen before anything is touched.
                for text in ["2027-11-08", "03/04/2026 10:15", "2026-02-30T10:15", ""] {
                    let before = field.keys();
                    let why = fill_in(&field, text, &words).unwrap_err().to_string();
                    assert!(why.ends_with("Nothing was typed."), "{text}: {why}");
                    assert_eq!(field.keys(), before, "{text}");
                }
            }
        }
    }

    #[test]
    fn a_time_is_never_half_a_day_off() {
        for (language, halves) in [
            ("en-US", ["AM", "PM"]),
            ("es-MX", ["a. m.", "p. m."]),
            ("ko-KR", ["오전", "오후"]),
            ("ja-JP", ["午前", "午後"]),
            ("zh-CN", ["上午", "下午"]),
            ("hu-HU", ["de.", "du."]),
            ("fa-IR", ["ق.ظ", "ب.ظ"]),
        ] {
            let words = words(language);
            for maker in MAKERS {
                for picture in ["h:mm tt", "hh:mm tt", "tt h:mm", "tth:mm", "HH:mm tt"] {
                    for before in [0, 5, 10, 12, 18, 23] {
                        let now = [2026, 3, 5, before, 15];
                        let field = Played::new(maker, picture, now).with_halves(halves);
                        for (text, hour) in
                            [("18:05", 18), ("07:05", 7), ("12:05", 12), ("00:05", 0)]
                        {
                            fill_in(&field, text, &words).unwrap();
                            let now = [2026, 3, 5, hour, 5];
                            assert_eq!(field.now(), now, "{language} {maker:?} {picture} {text}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_time_that_does_not_tell_its_half_of_the_day_is_left_as_it_is() {
        let words = words("en-US");
        for now in [
            [2026, 3, 5, 10, 15],
            [2026, 3, 5, 22, 15],
            [2026, 3, 5, 0, 15],
        ] {
            for text in ["18:05", "07:05"] {
                // It counts to 12, and nothing says which half it is, or a word that nobody knows.
                for picture in ["hh:mm", "hh:mm tt", "tt hh:mm"] {
                    let halves = ["xx", "yy"];
                    let field = Played::new(Maker::Windows, picture, now).with_halves(halves);
                    let why = fill_in(&field, text, &words).unwrap_err().to_string();
                    assert!(why.contains("before or after noon"), "{picture}: {why}");
                    assert_eq!(field.now(), now, "{picture} <- {text}");
                }
                // The same on a field that counts to 24.
                for maker in MAKERS {
                    for picture in ["HH:mm", "H:mm 'Uhr'"] {
                        let field = Played::new(maker, picture, now);
                        fill_in(&field, text, &words).unwrap();
                        assert_eq!(
                            field.now()[3..],
                            if text == "18:05" { [18, 5] } else { [7, 5] }
                        );
                    }
                }
            }
        }
        // In Qt the word can be a part of its own, so not even its place is known.
        let field = Played::new(Maker::Qt, "tt hh:mm", [2026, 3, 5, 10, 15]);
        let field = field.with_halves(["xx", "yy"]);
        assert!(fill_in(&field, "18:05", &words).is_err());
        assert_eq!(field.keys(), 0);
    }

    #[test]
    fn a_limit_does_not_move_the_half_of_the_day_that_is_not_shown() {
        let words = words("en-US");
        let at = |hour, minute| [2026, 3, 5, hour, minute];
        for (least, most) in [
            (at(9, 0), at(23, 59)),
            (at(9, 0), at(23, 0)),
            (at(0, 0), at(23, 0)),
            (at(10, 10), at(22, 20)),
            (at(22, 10), at(22, 20)),
            (at(22, 0), at(23, 30)),
            (at(8, 0), at(12, 0)),
            (at(10, 0), at(11, 30)),
            (at(12, 0), at(22, 30)),
            (at(11, 20), at(23, 59)),
            (at(0, 5), at(12, 40)),
            (at(1, 0), at(13, 10)),
            (at(23, 0), at(23, 50)),
        ] {
            for hour in 0..24 {
                for minute in [0, 15, 45] {
                    let now = at(hour, minute);
                    if !(least..=most).contains(&now) {
                        continue;
                    }
                    for picture in ["hh:mm", "MM/dd/yyyy hh:mm"] {
                        let field = Played::new(Maker::Windows, picture, now).within(least, most);
                        let text = ["18:05", "2026-04-03T18:05"][usize::from(picture.len() > 5)];
                        let why = fill_in(&field, text, &words).unwrap_err().to_string();
                        let what = format!("{picture} {now:?} in {least:?}..={most:?}: {why}");
                        // Within one day no other date helps, and going there can lose the half.
                        let is_lost = picture.len() > 5 && why.contains("could not be put back");
                        assert!(is_lost || field.now() == now, "{what}");
                        assert!(is_lost || why.contains("before or after noon"), "{what}");
                        assert!(field.changes() < 160, "{what}");
                    }
                }
            }
        }
    }

    /// What programs make of a time.
    const TIME_PROGRAMS: [(&str, OfTime); 9] = [
        ("no lunch", |hour, minute, _| match hour {
            12 => (13, 0),
            _ => (hour, minute),
        }),
        ("a longer lunch", |hour, minute, _| match hour {
            12 | 13 => (14, 0),
            _ => (hour, minute),
        }),
        ("lunch before noon", |hour, minute, _| match hour {
            11 => (12, 30),
            _ => (hour, minute),
        }),
        (
            "the old time instead of lunch",
            |hour, minute, before| match hour {
                12 => before,
                _ => (hour, minute),
            },
        ),
        ("the last time before lunch", |hour, minute, _| match hour {
            12 => (11, 30),
            _ => (hour, minute),
        }),
        ("only in the office", |hour, minute, _| match hour {
            8..=17 => (hour, minute),
            _ => (8, 0),
        }),
        ("only in the morning", |hour, minute, _| match hour {
            8..=11 => (hour, minute),
            _ => (8, 0),
        }),
        ("each quarter of an hour", |hour, minute, _| {
            (hour, minute / 15 * 15)
        }),
        ("not at night", |hour, minute, _| match hour {
            0..=5 => (6, 0),
            22.. => (21, 45),
            _ => (hour, minute),
        }),
    ];

    #[test]
    fn a_program_that_corrects_the_time_moves_no_hidden_half_of_the_day() {
        let words = words("en-US");
        let try_one =
            |name: &str, picture: &str, field: &Played, to: (u32, u32), takes_it: bool| {
                let now = field.now();
                let date = ["", "2026-03-25T"][usize::from(picture.contains('y'))];
                let text = format!("{date}{:02}:{:02}", to.0, to.1);
                let answer = fill_in(field, &text, &words);
                let what = format!("{name}: {picture} {now:?} <- {text}: {answer:?}");
                let has_moved = field.now() != now;
                let Err(why) = answer else {
                    assert_eq!(field.now()[3..], [to.0, to.1], "{what}");
                    return;
                };
                // Nothing tells the hours of a morning from those of an evening, or it is not certain
                // what they were.
                let (why, never_past_noon) = (why.to_string(), name == "only in the morning");
                assert!(
                    !takes_it || picture.contains("hh") || never_past_noon,
                    "{what}"
                );
                match why.contains("could not be put back") {
                    true => assert!(never_past_noon || name == "a longer lunch", "{what}"),
                    false => assert!(!has_moved, "{what}: {:?}", field.now()),
                }
            };
        for (name, program) in TIME_PROGRAMS {
            for picture in [
                "HH:mm",
                "H:mm",
                "hh:mm",
                "h:mm tt",
                "dd/MM/yyyy HH:mm",
                "dd/MM/yyyy hh:mm",
            ] {
                for (hour, minute) in (0..24).flat_map(|hour| [0, 15, 45].map(|it| (hour, it))) {
                    let before = ((hour + 1) % 24, minute);
                    let stays = |time: (u32, u32)| program(time.0, time.1, before) == time;
                    if !stays((hour, minute)) {
                        continue;
                    }
                    for to in [(16, 5), (7, 15), (11, 30), (12, 30), (0, 45), (10, 0)] {
                        let field =
                            Played::new(Maker::Windows, picture, [2026, 3, 25, hour, minute]);
                        let field = field.corrected_time_by(program);
                        try_one(name, picture, &field, to, stays(to));
                    }
                }
            }
        }
    }

    #[test]
    fn a_program_that_rounds_a_time_does_not_lead_it_from_day_to_day() {
        let words = words("en-US");
        let nearest_quarter = |[year, month, day, hour, minute]: Now, _: Now| {
            let minutes = hour * 60 + (minute + 7) / 15 * 15;
            // No month ends in this test.
            let day = day + minutes / 1440;
            [year, month, day, minutes / 60 % 24, minutes % 60]
        };
        let late = [2026, 5, 13, 22, 30];
        for picture in ["HH:mm", "h:mm tt"] {
            for (least, text, now) in [
                (22, "13:57", late),
                // Here it is midnight with the first try. The field says the same on the next day.
                (8, "23:53", [2026, 5, 14, 22, 30]),
            ] {
                let field = Played::new(Maker::Windows, picture, late)
                    .within([2026, 5, 13, least, 0], ENDLESS.1)
                    .corrected_by(nearest_quarter);
                let why = fill_in(&field, text, &words).unwrap_err().to_string();
                let what = format!("{picture} <- {text}: {why} {:?}", field.now());
                let is_back = !why.contains("could not be put back");
                assert_eq!(is_back, field.now() == late, "{what}");
                if picture == "HH:mm" {
                    assert_eq!(field.now(), now, "{what}");
                    assert!(field.changes() < 8, "{what}");
                }
            }
        }
    }

    #[test]
    fn the_latest_time_is_not_in_the_way_of_the_hour() {
        let words = words("en-US");
        for now in [
            [2026, 3, 5, 10, 15],
            [2026, 1, 1, 10, 15],
            [2026, 1, 1, 1, 0],
            [2026, 3, 1, 12, 15],
        ] {
            for (picture, hours) in [
                ("d/M/yyyy HH:mm", [9, 23]),
                ("dddd M/d/yyyy HH:mm", [23, 9]),
                ("d/M/yyyy hh:mm", [0, 0]),
            ] {
                for least in [ENDLESS.0, [2025, 12, 31, 9, 0]] {
                    // Within one day the other two do not tell enough.
                    if !picture.starts_with("d/M/yyyy HH") && least != ENDLESS.0 {
                        continue;
                    }
                    let field = Played::new(Maker::Windows, picture, now).within(least, now);
                    for hour in hours.into_iter().filter(|hour| *hour > 0) {
                        fill_in(&field, &format!("2025-12-31T{hour:02}:30"), &words)
                            .unwrap_or_else(|why| panic!("{picture} {now:?} {least:?}: {why}"));
                        assert_eq!(field.now(), [2025, 12, 31, hour, 30]);
                    }
                    if hours[0] == 0 {
                        let why = fill_in(&field, "2025-12-31T09:30", &words).unwrap_err();
                        assert!(why.to_string().contains("before or after noon"), "{why}");
                        assert_eq!(field.now(), now);
                    }
                }
            }
        }
    }

    #[test]
    fn the_hours_of_qt_go_to_24_unless_it_says_the_half_of_the_day() {
        let words = words("en-US");
        let at = |hour, minute| [2026, 3, 5, hour, minute];
        let field = Played::new(Maker::Qt, "HH:mm", at(10, 15)).within(at(8, 0), at(12, 0));
        for (text, now) in [
            ("11:30", at(11, 30)),
            ("08:00", at(8, 0)),
            ("12:00", at(12, 0)),
        ] {
            fill_in(&field, text, &words).unwrap();
            assert_eq!(field.now(), now);
        }
        // The cursor to the first part, two numbers, and the cursor again to end the second one.
        let field = Played::new(Maker::Qt, "HH:mm", at(1, 15));
        fill_in(&field, "18:05", &words).unwrap();
        assert_eq!(field.now(), at(18, 5));
        assert!(field.keys() < 8, "{}", field.keys());
        assert!(field.changes() < 5, "{}", field.changes());
    }

    #[test]
    fn a_time_stays_within_its_limits() {
        let words = words("en-US");
        for maker in MAKERS {
            for picture in ["HH:mm", "H:mm", "h:mm tt", "hh:mm tt"] {
                let (least, most) = ([2026, 3, 5, 9, 0], [2026, 3, 5, 17, 0]);
                let field = Played::new(maker, picture, [2026, 3, 5, 10, 15]).within(least, most);
                for (text, now) in [("16:30", [16, 30]), ("09:05", [9, 5]), ("17:00", [17, 0])] {
                    fill_in(&field, text, &words).unwrap();
                    assert_eq!(field.now()[3..], now, "{maker:?} {picture} <- {text}");
                }
                for text in ["18:05", "08:59", "05:00", "17:30"] {
                    assert!(fill_in(&field, text, &words).is_err(), "{text}");
                    assert_eq!(field.now()[3..], [17, 0], "{maker:?} {picture} <- {text}");
                }
            }
        }
    }

    #[test]
    fn no_limit_brings_another_time_into_a_field() {
        let words = words("en-US");
        let at = |(hour, minute): (u32, u32)| [2026, 3, 5, hour, minute];
        let times = [
            (0, 5),
            (0, 45),
            (3, 20),
            (9, 10),
            (11, 50),
            (12, 45),
            (13, 30),
            (20, 0),
            (23, 10),
            (23, 55),
        ];
        let mut refused = 0;
        for picture in ["HH:mm", "h:mm tt"] {
            for (first, least) in times.into_iter().enumerate() {
                for (last, most) in times.into_iter().enumerate().skip(first) {
                    for before in &times[first..=last] {
                        for (n, to) in times.into_iter().enumerate() {
                            let field = Played::new(Maker::Windows, picture, at(*before));
                            let field = field.within(at(least), at(most));
                            let text = format!("{:02}:{:02}", to.0, to.1);
                            let answer = fill_in(&field, &text, &words);
                            let what =
                                format!("{picture} {before:?} in {least:?}..={most:?} <- {to:?}");
                            let is_taken = answer.is_ok();
                            let now = if is_taken { to } else { *before };
                            assert_eq!(field.now(), at(now), "{what}: {answer:?}");
                            let fits = (first..=last).contains(&n);
                            assert!(fits || !is_taken, "{what}");
                            refused += usize::from(fits && !is_taken);
                            // One of 24 cannot be told from one of 12 between some limits.
                            assert!(is_taken || !fits || picture == "HH:mm", "{what}");
                        }
                    }
                }
            }
        }
        assert!(refused < 95, "{refused}");
    }

    #[test]
    fn a_date_beyond_the_limit_where_the_field_stands_is_refused_soon() {
        let words = words("en-US");
        for (picture, now, least, most, text) in [
            (
                "d/M/yyyy h:mm tt",
                [2025, 11, 1, 22, 46],
                [2025, 10, 30, 0, 0],
                [2025, 11, 12, 0, 0],
                "2026-07-19T04:44",
            ),
            (
                "M/d/yyyy HH:mm",
                [2026, 2, 11, 19, 11],
                [2026, 2, 11, 13, 41],
                [2026, 2, 12, 0, 50],
                "2026-08-19T22:20",
            ),
            (
                "d/M/yyyy HH:mm",
                [2026, 5, 1, 10, 0],
                [2026, 4, 21, 0, 0],
                [2026, 7, 30, 0, 0],
                "2025-12-13T17:32",
            ),
            (
                "M/d/yyyy h:mm tt",
                [2026, 12, 23, 10, 0],
                [2026, 12, 23, 0, 0],
                [2027, 1, 23, 0, 0],
                "2027-03-04T10:00",
            ),
            (
                "M/d/yyyy",
                [2026, 5, 5, 0, 0],
                [2026, 5, 5, 0, 0],
                ENDLESS.1,
                "2025-12-05",
            ),
        ] {
            let field = Played::new(Maker::Windows, picture, now).within(least, most);
            let why = fill_in(&field, text, &words).unwrap_err().to_string();
            assert!(why.contains("says again"), "{picture} <- {text}: {why}");
            assert_eq!(field.now(), now, "{picture} <- {text}");
            let (waits, keys) = (field.waits(), field.keys());
            assert!(waits < 28 && keys < 95, "{picture}: {waits} {keys}");
        }
    }

    #[test]
    fn a_month_can_be_a_number_and_a_name() {
        let words = words("en-US");
        for maker in MAKERS {
            for picture in ["MMMM yyyy", "MM/yyyy", "yyyy-MM"] {
                let field = Played::new(maker, picture, [2026, 3, 31, 0, 0]);
                fill_in(&field, "2027-05", &words).unwrap();
                assert_eq!(field.now()[..2], [2027, 5], "{maker:?} {picture}");
                assert!(fill_in(&field, "2027-02-05", &words).is_err());
            }
            // Its name is in a language that is not known here.
            let field = Played::new(maker, "MMMM d, yyyy", [2026, 3, 31, 0, 0]);
            let mut other = words.clone();
            other.months.clear();
            assert!(!takes(&field, [2026, 4, 3], &other));
            assert_eq!(field.keys(), 0);
        }
    }

    #[test]
    fn a_month_without_the_hidden_day_is_not_left_empty() {
        let words = words("en-US");
        for picture in ["MMMM yyyy", "MM/yyyy", "yyyy-MM"] {
            for (before, text) in [
                ([2026, 1, 31], "2026-02"),
                ([2026, 3, 31], "2027-04"),
                ([2028, 2, 29], "2027-02"),
            ] {
                let now = [before[0], before[1], before[2], 0, 0];
                let field = Played::new(Maker::Windows, picture, now);
                let why = fill_in(&field, text, &words).unwrap_err().to_string();
                assert!(why.contains("says again"), "{picture} <- {text}: {why}");
                assert_eq!(field.now(), now, "{picture} <- {text}");
                assert!(field.changes() < 5, "{picture} <- {text}");
                // Qt takes the last day that there is.
                let field = Played::new(Maker::Qt, picture, now);
                fill_in(&field, text, &words).unwrap();
            }
            // The way there leads over one that does not exist, but not the date itself.
            for (before, text) in [
                ([2028, 2, 29], "2027-03"),
                ([2027, 3, 29], "2028-02"),
                ([2026, 1, 31], "2027-12"),
            ] {
                let now = [before[0], before[1], before[2], 0, 0];
                let field = Played::new(Maker::Windows, picture, now);
                fill_in(&field, text, &words).unwrap();
                assert_eq!(field.now()[2], before[2], "{picture} <- {text}");
            }
            // The limit has a day of its own.
            let field = Played::new(Maker::Windows, picture, [2026, 1, 31, 0, 0]);
            let field = field.within(ENDLESS.0, [2027, 2, 10, 0, 0]);
            fill_in(&field, "2027-02", &words).unwrap();
            assert_eq!(field.now()[..3], [2027, 2, 10], "{picture}");
        }
    }

    #[test]
    fn a_line_that_nobody_can_read_is_not_touched() {
        let words = words("en-US");
        for maker in MAKERS {
            for picture in ["dd.MM.yy", "d. MMMM", "yyyy", "HH", "'never'", "mm:HH"] {
                let field = Played::new(maker, picture, [2026, 3, 5, 10, 45]);
                assert!(fill_in(&field, "2027-11-08", &words).is_err(), "{picture}");
                assert_eq!(field.keys(), 0, "{maker:?} {picture}");
            }
        }
    }

    #[test]
    fn years_of_another_calendar_are_not_taken_for_ours() {
        let thai = words("th-TH");
        // The year 2026 there is 1483 here.
        let field = Played::new(Maker::Windows, "d/M/yyyy", [2569, 3, 5, 0, 0]);
        assert!(!takes(&field, [2026, 4, 3], &thai));
        assert_eq!(field.keys(), 0);
        // Programs can also show our years there, and Qt does.
        let field = Played::new(Maker::Windows, "d/M/yyyy", [2026, 3, 5, 0, 0]);
        assert!(takes(&field, [2027, 4, 3], &thai));
        let field = Played::new(Maker::Qt, "d/M/yyyy", [2569, 3, 5, 0, 0]);
        assert!(takes(&field, [2027, 4, 3], &thai));
    }

    #[test]
    fn a_box_in_front_of_a_date_is_ticked_when_it_was_not() {
        let words = words("en-US");
        for was_ticked in [true, false] {
            for wanted in [[2026, 4, 3], [2026, 3, 5]] {
                let field = Played::new(Maker::Windows, "M/d/yyyy", [2026, 3, 5, 0, 0]);
                let field = field.with_box(was_ticked);
                assert!(takes(&field, wanted, &words));
                assert_eq!(field.is_ticked(), Some(true));
            }
            // The way to the first part is long there, and does not count as a try.
            let field = Played::new(
                Maker::Windows,
                "dddd, d MMMM yyyy h:mm tt",
                [2026, 3, 5, 9, 0],
            );
            let field = field.with_box(was_ticked);
            fill_in(&field, "2027-11-08T22:45", &words).unwrap();
            assert_eq!(field.now(), [2027, 11, 8, 22, 45]);
            // One that is refused leaves the box as it was.
            let field = Played::new(Maker::Windows, "M/d/yyyy", [2026, 3, 5, 0, 0]);
            let field = field
                .within([2026, 1, 1, 0, 0], [2026, 8, 10, 0, 0])
                .with_box(was_ticked);
            assert!(!takes(&field, [2027, 4, 3], &words));
            assert_eq!(field.is_ticked(), Some(was_ticked));
        }
    }

    #[test]
    fn a_key_that_gets_lost_leads_to_no_other_field() {
        let words = words("en-US");
        for every in 2..12 {
            for picture in ["dd/MM/yyyy HH:mm", "dddd, MMMM d, yyyy h:mm tt"] {
                let field = Played::new(Maker::Qt, picture, [2026, 3, 5, 10, 15]);
                let field = field.losing_ctrl_every(every);
                match fill_in(&field, "2027-11-08T22:45", &words) {
                    Ok(()) => assert_eq!(field.now(), [2027, 11, 8, 22, 45]),
                    // Too many are lost to get to the last part.
                    Err(why) => assert!(every < 6, "{picture} {every}: {why}"),
                }
            }
        }
    }

    #[test]
    fn a_stop_of_the_person_ends_it_at_once() {
        let words = words("en-US");
        let now: Now = [2026, 3, 5, 10, 15];
        for allowed in [0, 1, 4, 9] {
            let field = Played::new(Maker::Windows, "M/d/yyyy h:mm tt", now).stopped_after(allowed);
            let why = fill_in(&field, "2027-11-08T22:45", &words).unwrap_err();
            assert_eq!(why.code(), "HUMAN_TAKEOVER");
            assert_eq!(field.keys(), allowed);
        }
    }
}
