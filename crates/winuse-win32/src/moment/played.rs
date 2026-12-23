//! Fields that exist only in tests. They do with keys what the picker of Windows and
//! `QDateTimeEdit` do; that was tried out with the real ones.

use std::cell::{Cell, RefCell};

use winuse_common::{WinUseError, WinUseResult};

use super::line::{InLine, Maker};
use super::{days_in, hour_of_twelve, Hands};

/// Year, month, day, hour and minute.
pub(super) type Now = [u32; 5];
/// What a program makes of a value, when it knows the one before.
pub(super) type OfDate = fn(Now, Now) -> Now;
/// The same for an hour and a minute.
pub(super) type OfTime = fn(u32, u32, (u32, u32)) -> (u32, u32);

const YEAR: usize = 0;
const MONTH: usize = 1;
const DAY: usize = 2;
const HOUR: usize = 3;
const MINUTE: usize = 4;

pub(super) const ENDLESS: (Now, Now) = ([1753, 1, 1, 0, 0], [9998, 12, 31, 23, 59]);

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

pub(super) struct Played {
    maker: Maker,
    /// As programs write it: "dd/MM/yyyy h:mm tt".
    picture: Vec<String>,
    halves: [&'static str; 2],
    limits: (Now, Now),
    /// What the program makes of each value that it hears of.
    program: Option<OfDate>,
    time_program: Option<OfTime>,
    /// `None` when it has no box in front.
    is_ticked: Cell<Option<bool>>,
    /// So often Ctrl is up again before the program looks at it. Then only the arrow key is left.
    loses_ctrl_every: usize,
    /// How many keys and texts it got, and after how many the person stops it.
    keys: Cell<usize>,
    stops_after: usize,
    /// How often somebody has waited for it.
    waits: Cell<usize>,
    /// How often it was clicked.
    clicks: Cell<usize>,
    /// How often the program has heard of another value.
    changes: Cell<usize>,
    order: RefCell<Option<(String, bool)>>,
    state: RefCell<State>,
}

struct State {
    now: Now,
    cursor: usize,
    /// In Qt keys replace a part only when it is selected.
    is_selected: bool,
    typed: String,
    /// Whether the last part of a field of Qt has all of its digits. It takes no more of them.
    is_full: bool,
    /// The parts that go on to show the zero that was typed in front of their number.
    padded: Vec<usize>,
    /// The day that a shorter month has taken away, which Qt gives back to a longer one.
    longest_day: u32,
}

impl Played {
    pub fn new(maker: Maker, picture: &str, now: Now) -> Self {
        let mut parts: Vec<String> = Vec::new();
        let mut in_quotes = false;
        for sign in picture.chars() {
            if sign == '\'' {
                in_quotes = !in_quotes;
                continue;
            }
            // What is no part keeps its quotes.
            let is_letter = !in_quotes && sign.is_ascii_alphabetic();
            match parts.last_mut() {
                Some(last) if is_letter && last.starts_with(sign) => last.push(sign),
                _ if is_letter => parts.push(sign.into()),
                _ => parts.push(format!("'{sign}")),
            }
        }
        Self {
            maker,
            picture: parts,
            halves: ["AM", "PM"],
            limits: ENDLESS,
            program: None,
            time_program: None,
            is_ticked: Cell::new(None),
            loses_ctrl_every: usize::MAX,
            keys: Cell::new(0),
            waits: Cell::new(0),
            stops_after: usize::MAX,
            clicks: Cell::new(0),
            changes: Cell::new(0),
            order: RefCell::new(None),
            state: RefCell::new(State {
                now,
                cursor: 1,
                is_selected: false,
                typed: String::new(),
                is_full: false,
                padded: Vec::new(),
                longest_day: 0,
            }),
        }
    }

    pub fn with_halves(self, halves: [&'static str; 2]) -> Self {
        Self { halves, ..self }
    }

    pub fn within(self, least: Now, most: Now) -> Self {
        let limits = (least, most);
        Self { limits, ..self }
    }

    pub fn corrected_by(self, program: OfDate) -> Self {
        let program = Some(program);
        Self { program, ..self }
    }

    pub fn corrected_time_by(self, program: OfTime) -> Self {
        let time_program = Some(program);
        Self {
            time_program,
            ..self
        }
    }

    pub fn with_box(self, is_ticked: bool) -> Self {
        self.is_ticked.set(Some(is_ticked));
        self
    }

    pub fn losing_ctrl_every(self, loses_ctrl_every: usize) -> Self {
        Self {
            loses_ctrl_every,
            ..self
        }
    }

    pub fn stopped_after(self, stops_after: usize) -> Self {
        Self {
            stops_after,
            ..self
        }
    }

    pub fn limits(&self) -> (Now, Now) {
        self.limits
    }

    pub fn is_ticked(&self) -> Option<bool> {
        self.is_ticked.get()
    }

    pub fn keys(&self) -> usize {
        self.keys.get()
    }

    pub fn waits(&self) -> usize {
        self.waits.get()
    }

    pub fn clicks(&self) -> usize {
        self.clicks.get()
    }

    pub fn changes(&self) -> usize {
        self.changes.get()
    }

    /// Whether something reaches it. That is not so while its box is not ticked.
    fn hears(&self) -> WinUseResult<bool> {
        if self.keys.get() == self.stops_after {
            return Err(WinUseError::HumanTakeoverActive);
        }
        self.keys.set(self.keys.get() + 1);
        Ok(self.is_ticked.get() != Some(false))
    }

    pub fn now(&self) -> Now {
        self.state.borrow().now
    }

    /// The parts that the cursor goes to.
    fn stops(&self) -> Vec<&str> {
        let is_stop = |part: &&str| {
            let is_weekday = part.starts_with("ddd");
            !part.starts_with('\'') && (!is_weekday || self.maker == Maker::Qt)
        };
        self.picture
            .iter()
            .map(String::as_str)
            .filter(is_stop)
            .collect()
    }

    /// The day of a shorter month, when it has no such day. Windows does that only where the day is
    /// shown.
    fn fit_the_day(&self, now: &mut Now) {
        let shows_it = self.picture.iter().any(|it| matches!(&it[..], "d" | "dd"));
        if shows_it || self.maker == Maker::Qt {
            now[DAY] = now[DAY].min(days_in(now[YEAR], now[MONTH]));
        }
    }

    /// Whether it says a date that does not exist. It shows nothing then.
    fn is_blank(now: Now) -> bool {
        now[DAY] > days_in(now[YEAR], now[MONTH])
    }

    /// Take a value that is allowed, as the program wants it. True when that is another one.
    fn set(&self, state: &mut State, now: Now) -> bool {
        let before = state.now;
        if before == now {
            return false;
        }
        state.now = now;
        // The program hears of no date that does not exist.
        if Self::is_blank(now) {
            return false;
        }
        self.changes.set(self.changes.get() + 1);
        let mut wanted = self.program.map_or(now, |program| program(now, before));
        if let Some(program) = self.time_program {
            let before = (before[HOUR], before[MINUTE]);
            (wanted[HOUR], wanted[MINUTE]) = program(now[HOUR], now[MINUTE], before);
        }
        if !self.is_allowed(wanted) {
            // The limits hold for the program, too.
            wanted = match self.maker {
                Maker::Windows => now,
                Maker::Qt => wanted.clamp(self.limits.0, self.limits.1),
            };
        }
        if wanted != now {
            self.changes.set(self.changes.get() + 1);
            state.now = wanted;
            if self.has_box() && self.maker == Maker::Windows {
                // The cursor goes to the box then.
                state.cursor = self.stops().len();
            }
        }
        wanted != now
    }

    fn is_allowed(&self, now: Now) -> bool {
        (1..=12).contains(&now[MONTH])
            && (1..=31).contains(&now[DAY])
            && now[HOUR] < 24
            && now[MINUTE] < 60
            && (self.limits.0..=self.limits.1).contains(&now)
    }

    fn part_of(stop: &str) -> usize {
        match &stop[..1] {
            "y" => YEAR,
            "M" => MONTH,
            "d" => DAY,
            "H" | "h" | "t" => HOUR,
            _ => MINUTE,
        }
    }

    /// The number that was typed goes into the part, when the field allows it.
    fn commit(&self, state: &mut State) {
        let Ok(number) = std::mem::take(&mut state.typed).parse::<u32>() else {
            return;
        };
        if let Some(now) = self.with_number(state, number) {
            self.set(state, now);
        }
    }

    /// What a field of Windows says with another number in the part with the cursor, when it allows
    /// that.
    fn with_number(&self, state: &State, mut number: u32) -> Option<Now> {
        // Without one it is on the box.
        let &stop = self.stops().get(state.cursor)?;
        let mut now = state.now;
        if stop.starts_with('h') && number < 12 && now[HOUR] >= 12 {
            number += 12;
        }
        now[Self::part_of(stop)] = number;
        if (1..=12).contains(&now[MONTH]) && !stop.starts_with('d') {
            self.fit_the_day(&mut now);
        }
        let is_no_day = stop.starts_with('d') && Self::is_blank(now);
        (self.is_allowed(now) && !is_no_day).then_some(now)
    }

    fn step(&self, state: &mut State, up: bool, times: u32) {
        let Some(&stop) = self.stops().get(state.cursor) else {
            return;
        };
        if self.maker == Maker::Windows {
            self.set(state, self.beside(stop, state.now, up));
            return;
        }
        let part = Self::part_of(stop);
        let is_day = part == DAY;
        let mut now = state.now;
        if stop.starts_with("ddd") {
            return;
        }
        let (least, most) = Self::ends_of(part, now);
        now[part] = match (stop.starts_with('t'), up) {
            (true, true) => now[HOUR] % 12 + 12,
            (true, false) => now[HOUR] % 12,
            (false, true) => (now[part] + times).min(most),
            (false, false) => now[part].saturating_sub(times).max(least),
        };
        let fitted = |mut now: Now| {
            if !is_day {
                now[DAY] = state.now[DAY].max(state.longest_day);
                self.fit_the_day(&mut now);
            }
            now
        };
        now = fitted(now);
        if !self.is_allowed(now) && !stop.starts_with('t') {
            // This part goes as far as that of the limit. Often that is too far, too.
            let limit = if up { self.limits.1 } else { self.limits.0 };
            now[part] = limit[part];
            now = fitted(now);
        }
        if !self.is_allowed(now) {
            return;
        }
        state.longest_day = match is_day {
            true => 0,
            false => state.longest_day.max(state.now[DAY]),
        };
        if now != state.now {
            // Otherwise it goes on to show what was typed.
            state.typed.clear();
            state.padded.clear();
            state.is_selected = true;
        }
        self.set(state, now);
    }

    /// The first and the last number of a part, whatever the limits are.
    fn ends_of(part: usize, now: Now) -> (u32, u32) {
        match part {
            YEAR => (1, 9999),
            MONTH => (1, 12),
            DAY => (1, days_in(now[YEAR], now[MONTH])),
            HOUR => (0, 23),
            _ => (0, 59),
        }
    }

    /// Where one step leads from a value in a field of Windows.
    fn beside(&self, stop: &str, before: Now, up: bool) -> Now {
        let part = Self::part_of(stop);
        let mut now = before;
        // The year stops at its limits, and the others begin again.
        let (least, most) = match part {
            YEAR => (self.limits.0[YEAR], self.limits.1[YEAR]),
            _ => Self::ends_of(part, now),
        };
        now[part] = match (up, now[part]) {
            (_, hour) if stop.starts_with('t') => (hour + 12) % 24,
            (true, it) if it >= most => {
                if part == YEAR {
                    most
                } else {
                    least
                }
            }
            (false, it) if it <= least => {
                if part == YEAR {
                    least
                } else {
                    most
                }
            }
            (true, it) => it + 1,
            (false, it) => it - 1,
        };
        self.fit_the_day(&mut now);
        match self.is_allowed(now) {
            true => now,
            false if now < self.limits.0 => self.limits.0,
            false => self.limits.1,
        }
    }

    /// What it shows for a part.
    fn written(&self, part: &str, state: &State) -> String {
        let [year, month, day, hour, minute] = state.now;
        let stop = self
            .stops()
            .iter()
            .position(|it| it.as_ptr() == part.as_ptr());
        let has_cursor = stop == Some(state.cursor);
        let is_padded = stop.is_some_and(|stop| state.padded.contains(&stop));
        // The day of the week after Zeller.
        let (y, m) = match month < 3 {
            true => (year - 1, month + 12),
            false => (year, month),
        };
        let weekday = (day + 13 * (m + 1) / 5 + y + y / 4 - y / 100 + y / 400 + 6) % 7;
        match part {
            text if text.starts_with('\'') => text[1..].into(),
            _ if Self::is_blank(state.now) => String::new(),
            _ if has_cursor && self.maker == Maker::Qt && !state.typed.is_empty() => {
                state.typed.clone()
            }
            "MMMM" => MONTHS[month as usize - 1].into(),
            "dddd" => WEEKDAYS[weekday as usize].into(),
            "yyyy" => format!("{year:04}"),
            "yy" => format!("{:02}", year % 100),
            "tt" => self.halves[(hour / 12) as usize].into(),
            part => {
                let numbers = [year, month, day, hour, minute];
                let number = match part.starts_with('h') {
                    true => hour_of_twelve(hour),
                    false => numbers[Self::part_of(part)],
                };
                let width = if is_padded { 2 } else { part.len() };
                format!("{number:0width$}")
            }
        }
    }

    /// A digit for Qt. It takes no more of them than can be right, and one that it does not take
    /// leaves the part selected.
    fn take(&self, state: &mut State, digit: char) {
        if state.is_full {
            return;
        }
        if !state.is_selected && state.typed.is_empty() {
            assert!(self.program.is_some(), "it would go beside what is there");
            return;
        }
        let stops = self.stops();
        let stop = stops[state.cursor];
        if stop.len() > 2 && !stop.starts_with('y') || stop.starts_with('t') {
            return;
        }
        let part = Self::part_of(stop);
        let typed = format!("{}{digit}", state.typed);
        let is_whole = typed.len() == if part == YEAR { 4 } else { 2 };
        let number: u32 = typed.parse().expect("only digits");
        let Some(now) = Self::with_digits(stop, state.now, number) else {
            return;
        };
        let (least, most) = self.limits;
        // What lies before the lower limit can still become right, but only in a part that has two
        // digits always.
        let is_no_month = number == 0 && part == MONTH;
        let is_early = now < least && !is_no_month;
        if now > most || is_early && (is_whole || stop.len() < 2) {
            return;
        }
        let (mut first, mut last) = Self::ends_of(part, now);
        if stop.starts_with('h') {
            last = 12;
        }
        let with = |number: u32| Self::with_digits(stop, now, number);
        if is_early || with(first).is_none_or(|it| it < least) {
            first = self.shown_number(stop, least);
        }
        if with(last).is_none_or(|it| it > most) {
            last = self.shown_number(stop, most);
        }
        let room = if part == YEAR {
            10u32.pow(4 - typed.len() as u32)
        } else {
            10
        };
        let can_grow = !is_whole && number * room <= last && number * room + room > first;
        if is_early && !can_grow {
            return;
        }
        // The zero before a number.
        let is_nothing = number == 0 && matches!(part, MONTH | DAY);
        if is_nothing && is_whole {
            return;
        }
        let can_grow = can_grow || is_nothing;
        let counts = is_whole || !can_grow || !is_nothing && stop.len() < 2;
        let is_shorter = part == DAY && now[DAY] < number;
        state.longest_day = if is_shorter { number } else { 0 };
        state.is_selected = false;
        let weekday = self.weekday_in(state);
        if counts && self.set(state, now) {
            state.typed.clear();
        } else if can_grow && self.weekday_in(state).len() != weekday.len() {
            // The cursor stays where it was, but the number has moved.
            state.typed.clear();
            state.is_full = true;
        } else if can_grow {
            state.typed = typed;
        } else {
            state.typed.clear();
            let is_padded = typed.starts_with('0') && self.weekday_in(state) == weekday;
            state.padded.extend(is_padded.then_some(state.cursor));
            state.is_full = state.cursor + 1 == stops.len();
            state.is_selected = !state.is_full;
            state.cursor = (state.cursor + 1).min(stops.len() - 1);
        }
    }

    /// The day of the week as it shows it, if it does.
    fn weekday_in(&self, state: &State) -> String {
        let mut parts = self.picture.iter();
        let part = parts.find(|it| it.starts_with("ddd"));
        part.map_or(String::new(), |part| self.written(part, state))
    }

    fn shown_number(&self, stop: &str, now: Now) -> u32 {
        match stop.starts_with('h') {
            true => hour_of_twelve(now[HOUR]),
            false => now[Self::part_of(stop)],
        }
    }

    /// What digits in a part of a field of Qt mean, whatever the limits are. A day that the month
    /// does not have is its last one.
    fn with_digits(stop: &str, mut now: Now, number: u32) -> Option<Now> {
        let part = Self::part_of(stop);
        let most = match part {
            YEAR => 9999,
            MONTH => 12,
            DAY => 31,
            HOUR if stop.starts_with('h') => 12,
            HOUR => 23,
            _ => 59,
        };
        if number > most {
            return None;
        }
        now[part] = match part {
            HOUR if stop.starts_with('h') => number % 12 + now[HOUR] / 12 * 12,
            YEAR | MONTH | DAY => number.max(1),
            _ => number,
        };
        now[DAY] = now[DAY].min(days_in(now[YEAR], now[MONTH]));
        Some(now)
    }
}

impl Hands for Played {
    fn click(&self, _: (i32, i32)) -> WinUseResult<()> {
        unreachable!("only the field knows where it is")
    }

    fn write(&self, text: &str) -> WinUseResult<()> {
        if !self.hears()? {
            return Ok(());
        }
        let state = &mut *self.state.borrow_mut();
        for digit in text.chars() {
            if self.maker == Maker::Qt {
                self.take(state, digit);
                continue;
            }
            state.typed.push(digit);
            let stops = self.stops();
            let is_year = stops
                .get(state.cursor)
                .is_some_and(|it| it.starts_with('y'));
            if state.typed.len() == if is_year { 4 } else { 2 } {
                self.commit(state);
            }
        }
        Ok(())
    }

    fn press(&self, keys: &[&str]) -> WinUseResult<()> {
        if !self.hears()? {
            return Ok(());
        }
        let state = &mut *self.state.borrow_mut();
        let leaves_the_part = !(keys == ["home"] && state.cursor == 0);
        state.is_full = false;
        let is_arrow = matches!(keys, ["up" | "down" | "pageup" | "pagedown"]);
        match self.maker {
            Maker::Windows => self.commit(state),
            Maker::Qt if leaves_the_part && !is_arrow => {
                state.typed.clear();
                state.padded.clear();
            }
            Maker::Qt => {}
        }
        // The box is one of the parts.
        let count = self.stops().len() + usize::from(self.has_box());
        match (keys, self.maker) {
            (["right"], Maker::Windows) => state.cursor = (state.cursor + 1) % count,
            (["home"], Maker::Qt) => (state.cursor, state.is_selected) = (0, false),
            (["ctrl", _], Maker::Qt) if self.keys.get().is_multiple_of(self.loses_ctrl_every) => {
                state.is_selected = false;
            }
            (["ctrl", "right"], Maker::Qt) => {
                state.is_selected = true;
                state.cursor += 1;
                assert!(state.cursor < count, "the keys go to the next field");
            }
            (["ctrl", "left"], Maker::Qt) => {
                state.is_selected = true;
                let before = state.cursor.checked_sub(1);
                state.cursor = before.expect("the keys go to the field before");
            }
            (["up"], _) => self.step(state, true, 1),
            (["down"], _) => self.step(state, false, 1),
            (["pageup"], Maker::Qt) => self.step(state, true, 10),
            (["pagedown"], Maker::Qt) => self.step(state, false, 10),
            _ => panic!("nobody needs {keys:?} here"),
        }
        Ok(())
    }
}

impl InLine for Played {
    fn maker(&self) -> Maker {
        self.maker
    }

    fn shown(&self) -> Option<String> {
        let state = self.state.borrow();
        let write = |part: &String| self.written(part, &state);
        Some(self.picture.iter().map(write).collect())
    }

    fn selected(&self) -> Option<(usize, usize)> {
        let state = self.state.borrow();
        let stop = self.stops().get(state.cursor)?.as_ptr();
        let mut before = 0;
        for part in &self.picture {
            let length = self.written(part, &state).chars().count();
            if part.as_ptr() == stop {
                let length = if state.is_selected { length } else { 0 };
                return (self.maker == Maker::Qt).then_some((before, length));
            }
            before += length;
        }
        None
    }

    fn wait(&self) {
        self.waits.set(self.waits.get() + 1);
    }

    fn enter(&self) -> WinUseResult<()> {
        self.clicks.set(self.clicks.get() + 1);
        if self.is_ticked.get() == Some(false) {
            return Ok(());
        }
        let state = &mut *self.state.borrow_mut();
        if self.maker == Maker::Windows {
            self.commit(state);
            if self.picture[0] == self.stops()[0] {
                state.cursor = 0;
            }
        }
        Ok(())
    }

    fn known_order(&self, shown: &str) -> Option<bool> {
        let order = self.order.borrow();
        order.as_ref().filter(|it| it.0 == shown).map(|it| it.1)
    }

    fn keep_order(&self, shown: &str, month_is_first: bool) {
        self.order.replace(Some((shown.into(), month_is_first)));
    }

    fn has_box(&self) -> bool {
        self.is_ticked.get().is_some()
    }

    fn click_box(&self) -> WinUseResult<()> {
        self.is_ticked
            .set(self.is_ticked.get().map(|ticked| !ticked));
        Ok(())
    }
}
