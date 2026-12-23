//! Looks for an entry of a list that shows only a part of what is in it.
//!
//! A program often knows only the entries that can be seen, and makes the others when they are
//! scrolled into view. So the view has to be moved, and looked at every time. Two things
//! matter: no entry may be passed unseen, and nobody waits for ten thousand of them when they
//! stand in an order. This part decides where to go next. How a view is moved, and what can be
//! seen in it, is the business of others.

use std::cmp::Ordering;

use winuse_common::{ElementNode, Rect};

/// An entry that can be seen, along the way that the view moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub from: i32,
    pub to: i32,
    /// Where it begins across that way: a table has several entries side by side.
    pub column: i32,
}

impl Row {
    /// Those of these controls that say something. A cell of some tables is called by its row, and
    /// what is in it is its value.
    pub fn all_of(controls: &[ElementNode], across: bool) -> Vec<Self> {
        let mut rows: Vec<Self> = Vec::with_capacity(controls.len());
        for el in controls {
            let Rect {
                left,
                top,
                right,
                bottom,
            } = el.rect;
            let (from, to, column) = match across {
                true => (left, right, top),
                false => (top, bottom, left),
            };
            let value = el.value.as_deref().filter(|value| *value != el.name);
            for (n, name) in (0..).zip([Some(el.name.as_str()), value]) {
                rows.extend(
                    name.filter(|name| !name.trim().is_empty())
                        .map(|name| Self {
                            name: name.to_string(),
                            from,
                            to,
                            column: column + n,
                        }),
                );
            }
        }
        rows.sort_by_key(|row| (row.from, row.column));
        // An entry and the text in it say the same at about the same place.
        let mut once: Vec<Self> = Vec::with_capacity(rows.len());
        for row in rows {
            let near = |other: &&Self| other.name == row.name && other.to > row.from;
            if once.iter().rev().take(24).find(near).is_none() {
                once.push(row);
            }
        }
        once
    }
}

/// How far what is in the view has moved between two looks: up or to the left when the view went
/// on. `None` when nothing that was there before is there still, apart from what never moves.
pub fn shift_between(before: &[Row], now: &[Row]) -> Option<i32> {
    // Many entries of a table say the same.
    let once = |rows: &[Row], name: &str| rows.iter().filter(|r| r.name == name).count() == 1;
    let mut shifts: Vec<i32> = before
        .iter()
        .filter_map(|was| {
            let is = now.iter().find(|is| is.name == was.name)?;
            let by = was.from - is.from;
            (by != 0 && once(before, &was.name) && once(now, &was.name)).then_some(by)
        })
        .collect();
    shifts.sort_unstable();
    // The one that most of them agree on, within the pixel by which programs round.
    let agree = |by: i32| {
        shifts
            .iter()
            .filter(|other| (*other - by).abs() <= 1)
            .count()
    };
    shifts.iter().copied().max_by_key(|by| agree(*by))
}

/// What to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Move the view by so many pixels, back when it is less than nothing, and look again.
    By(i32),
    /// Everything has been shown.
    End,
}

/// Compares two names in the way in which lists are put into order.
type Order = fn(&str, &str) -> Ordering;

/// After so many good steps a longer one is tried again.
const TRIES_AGAIN: u32 = 10;

/// So many times a view is moved at most to come near to where an entry has to be.
const JUMPS: u32 = 40;

/// The search for one entry in one view.
#[derive(Debug)]
pub struct Seek {
    wanted: String,
    /// It goes up, or to the left.
    back: bool,
    /// Nobody has said in which direction to look.
    either_way: bool,
    /// How long the view is, and whether that is only what it is taken for.
    view: i32,
    is_guessed: bool,
    /// How far one step goes.
    step: i32,
    /// A longer one has passed entries unseen. That can have been the program, which was late, so
    /// it is tried again after some steps.
    longest: i32,
    good_steps: u32,
    /// Go where the entry has to be when they stand in an order.
    jumps: bool,
    /// What could be seen when everything up to there had been shown.
    seen: Vec<Row>,
    plan: Plan,
    /// The last step went back because the one before had gone too far.
    turned_back: bool,
    /// A shorter one than the last cannot be made.
    is_shortest: bool,
    order: Order,
    /// Where it stands, counted from where it began.
    at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// Nothing was looked at yet.
    New,
    /// Go where it has to be when the entries stand in an order. It is behind `low` and, when
    /// that is known, before `high`, both counted along the way.
    Jump {
        low: i64,
        high: Option<i64>,
        far: i64,
        left: u32,
    },
    /// The order was none: begin again.
    Return,
    /// Step by step, so that nothing is passed unseen.
    Walk,
}

/// Where a name stands among the entries that can be seen, in the order they are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Above,
    Here,
    Below,
}

impl Seek {
    pub fn new(wanted: &str, view: i32, back: bool, either_way: bool) -> Self {
        Self {
            wanted: wanted.to_string(),
            back,
            either_way,
            view: view.max(1),
            is_guessed: false,
            step: view.max(1),
            longest: i32::MAX,
            good_steps: 0,
            jumps: true,
            seen: Vec::new(),
            plan: Plan::New,
            turned_back: false,
            is_shortest: false,
            order: in_order,
            at: 0,
        }
    }

    /// Nobody knows how long the view really is: at most as long as it is said to be.
    pub fn with_a_guessed_view(self) -> Self {
        Self {
            is_guessed: true,
            ..self
        }
    }

    /// Only go step by step: something else than the list could move when it is sent far.
    pub fn without_jumps(self) -> Self {
        Self {
            jumps: false,
            ..self
        }
    }

    /// Whether it goes step by step now, because nothing tells where the entry has to be.
    pub fn is_walking(&self) -> bool {
        self.plan == Plan::Walk
    }

    /// The program cannot move its view by less than it did.
    pub fn takes_no_shorter_step(&mut self) {
        self.is_shortest = true;
    }

    /// Where to go after these entries were seen and what is wanted was not one of them. `moved`
    /// says how far the last step has moved the view, 0 when it did not.
    pub fn next(&mut self, rows: Vec<Row>, moved: i32) -> Step {
        self.at += i64::from(moved);
        let stuck = moved == 0;
        match self.plan {
            Plan::New => {
                self.step = self.longest_step(&rows);
                let place = self.place_among(&rows);
                self.seen = rows;
                let ahead = if self.back {
                    Place::Above
                } else {
                    Place::Below
                };
                let sorted = place
                    .filter(|&place| place == ahead || (self.either_way && place != Place::Here))
                    .filter(|_| self.jumps);
                if let Some(place) = sorted {
                    let far = i64::from(self.view) * if place == Place::Above { -4 } else { 4 };
                    self.plan = Plan::Jump {
                        low: 0,
                        high: None,
                        far,
                        left: JUMPS,
                    };
                    return Self::by(far);
                }
                self.plan = Plan::Walk;
                self.walk_on()
            }
            Plan::Jump {
                low,
                high,
                far,
                left,
            } => self.jump(&rows, stuck, (low, high, far, left)),
            Plan::Return => {
                self.plan = Plan::Walk;
                self.seen = rows;
                self.walk_on()
            }
            Plan::Walk => self.go_on_walking(rows, moved),
        }
    }

    fn go_on_walking(&mut self, rows: Vec<Row>, moved: i32) -> Step {
        let turned_back = std::mem::take(&mut self.turned_back);
        let is_shortest = std::mem::take(&mut self.is_shortest);
        if moved == 0 && !turned_back {
            return Step::End;
        }
        if rows == self.seen {
            // Back where it was: it goes on in smaller steps.
            return self.walk_on();
        }
        // Everything has gone by: something may have been in between. Some programs move by a
        // whole page at least.
        let passed = !rows.is_empty() && self.has_passed_all(&rows, moved);
        if passed && !is_shortest && self.step / 2 >= (self.view / 6).max(1) {
            self.step /= 2;
            (self.longest, self.good_steps) = (self.step, 0);
            self.turned_back = true;
            return Self::by(self.towards(-self.step));
        }
        self.good_steps += 1;
        if self.good_steps >= TRIES_AGAIN {
            (self.longest, self.good_steps) = (self.longest.saturating_mul(2), 0);
        }
        if !rows.is_empty() {
            self.look_closer(&rows);
            self.seen = rows;
        }
        self.walk_on()
    }

    /// Whether nothing that was there before is there still, after the view has moved so far.
    fn has_passed_all(&self, now: &[Row], moved: i32) -> bool {
        if self.seen.is_empty() || shift_between(&self.seen, now).is_some() {
            return false;
        }
        // Where many entries say the same, one of them has to be where the movement has brought it.
        !self.seen.iter().any(|was| {
            let near = (was.to - was.from) / 2;
            let is_it =
                |is: &Row| is.name == was.name && (was.from - moved - is.from).abs() <= near;
            now.iter().any(is_it)
        })
    }

    /// What has moved shows how long a view is that was only guessed: for a program that draws its
    /// list and tells nothing of it. A step that was too long for the guess need not be so for the
    /// view.
    fn look_closer(&mut self, rows: &[Row]) {
        let stays = |row: &&Row| {
            let mut before = self.seen.iter();
            before.any(|was| was.name == row.name && was.from == row.from)
        };
        let moves: Vec<Row> = rows.iter().filter(|row| !stays(row)).cloned().collect();
        let begin = moves.iter().map(|row| row.from).min();
        let end = moves.iter().map(|row| row.to).max();
        if let Some((begin, end)) = begin.zip(end).filter(|_| moves.len() >= 3) {
            let view = (end - begin).clamp(1, self.view);
            if self.is_guessed && view < self.view - self.view / 4 {
                self.longest = i32::MAX;
            }
            if self.is_guessed {
                self.view = view;
            }
            self.step = self.longest_step(&moves).min(self.longest);
        }
    }

    fn jump(
        &mut self,
        rows: &[Row],
        stuck: bool,
        (mut low, mut high, mut far, left): (i64, Option<i64>, i64, u32),
    ) -> Step {
        let down = far > 0;
        match self.place_among(rows) {
            Some(Place::Here) | None => return self.give_up_jumping(),
            Some(place) if (place == Place::Below) == down => low = self.at,
            Some(_) => high = Some(self.at),
        }
        let next = match high {
            Some(high) if (high - low).abs() <= i64::from(self.view / 4) => None,
            Some(high) => Some((low + high) / 2 - self.at),
            // It ends before the entry comes.
            None if stuck => None,
            None => {
                far = far.saturating_mul(4);
                Some(far)
            }
        };
        match next.filter(|_| left > 0) {
            Some(by) => {
                self.plan = Plan::Jump {
                    low,
                    high,
                    far,
                    left: left - 1,
                };
                Self::by(by)
            }
            None => self.give_up_jumping(),
        }
    }

    fn give_up_jumping(&mut self) -> Step {
        if self.at == 0 {
            self.plan = Plan::Walk;
            return self.walk_on();
        }
        self.plan = Plan::Return;
        Self::by(-self.at)
    }

    fn walk_on(&self) -> Step {
        Self::by(self.towards(self.step))
    }

    fn by(by: impl Into<i64>) -> Step {
        const MOST: i64 = i32::MAX as i64;
        Step::By(by.into().clamp(-MOST, MOST) as i32)
    }

    fn towards(&self, by: i32) -> i32 {
        if self.back {
            -by
        } else {
            by
        }
    }

    /// One entry is seen twice, so that nobody has to guess whether another one was between two
    /// looks.
    fn longest_step(&self, rows: &[Row]) -> i32 {
        let highest = rows.iter().map(|row| row.to - row.from).max().unwrap_or(0);
        let twice = (highest + highest / 4).max(self.view / 12);
        (self.view - twice).max(self.view / 2).max(1)
    }

    /// Where what is wanted has to be, when the entries like it stand in an order.
    fn place_among(&self, rows: &[Row]) -> Option<Place> {
        let mut columns: Vec<(i32, Vec<&str>)> = Vec::new();
        for row in rows {
            match columns.iter_mut().find(|(at, _)| *at == row.column) {
                Some((_, names)) => names.push(&row.name),
                None => columns.push((row.column, vec![&row.name])),
            }
        }
        let alike = |name: &str| {
            let (a, b) = (name.to_lowercase(), self.wanted.to_lowercase());
            a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count()
        };
        // Of the columns of a table it is the one whose entries begin like what is wanted. An
        // order of others beside it says nothing.
        let like_it = |names: &[&str]| names.iter().map(|name| alike(name)).max().unwrap_or(0);
        columns.retain(|(_, names)| names.len() > 3);
        let most = columns.iter().map(|(_, names)| like_it(names)).max()?;
        let mut columns = columns.iter().filter(|(_, names)| like_it(names) == most);
        let (up, names) = columns.find_map(|(_, names)| {
            // The first one may be the head of a table, which stays where it is.
            let names = names.get(1..)?;
            Some((self.direction_of(names)?, names))
        })?;
        let (first, last) = (names.first()?, names.last()?);
        let (first, last) = if up { (first, last) } else { (last, first) };
        let before = (self.order)(&self.wanted, first) == Ordering::Less;
        let after = (self.order)(&self.wanted, last) == Ordering::Greater;
        Some(match (before, after) {
            (true, _) if up => Place::Above,
            (true, _) => Place::Below,
            (_, true) if up => Place::Below,
            (_, true) => Place::Above,
            _ => Place::Here,
        })
    }

    /// Whether names stand in an order: true when it goes up. Three that differ are the least
    /// that says so.
    fn direction_of(&self, names: &[&str]) -> Option<bool> {
        let steps = names.windows(2).map(|two| (self.order)(two[0], two[1]));
        let (mut up, mut down) = (0, 0);
        for step in steps {
            match step {
                Ordering::Less => up += 1,
                Ordering::Greater => down += 1,
                Ordering::Equal => {}
            }
        }
        let enough = up.max(down) >= 2.max(names.len() / 2);
        (enough && up.min(down) == 0).then_some(up > 0)
    }
}

/// The order of the person's language, in which 10 comes after 9.
#[cfg(windows)]
fn in_order(a: &str, b: &str) -> Ordering {
    use windows::Win32::Globalization::{
        CompareStringEx, COMPARE_STRING_FLAGS, CSTR_EQUAL, CSTR_LESS_THAN, NORM_IGNORECASE,
        SORT_DIGITSASNUMBERS,
    };
    let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    let how = COMPARE_STRING_FLAGS(NORM_IGNORECASE.0 | SORT_DIGITSASNUMBERS.0);
    // SAFETY: both texts live during the call, which knows how long they are.
    let result = unsafe {
        CompareStringEx(
            windows::core::PCWSTR::null(),
            how,
            &a,
            &b,
            None,
            None,
            windows::Win32::Foundation::LPARAM(0),
        )
    };
    match result {
        CSTR_LESS_THAN => Ordering::Less,
        CSTR_EQUAL => Ordering::Equal,
        _ => Ordering::Greater,
    }
}

#[cfg(not(windows))]
fn in_order(a: &str, b: &str) -> Ordering {
    a.cmp(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list of which only a part can be seen, as a program shows it.
    struct List {
        names: Vec<String>,
        row: i32,
        view: i32,
        at: i64,
        looks: u32,
        shown: Vec<bool>,
    }

    impl List {
        fn new(names: impl IntoIterator<Item = String>, row: i32, view: i32) -> Self {
            let names: Vec<String> = names.into_iter().collect();
            Self {
                shown: vec![false; names.len()],
                names,
                row,
                view,
                at: 0,
                looks: 0,
            }
        }

        fn rows(&mut self) -> Vec<Row> {
            self.looks += 1;
            let mut rows = vec![Row {
                name: "Name".into(),
                from: -20,
                to: 0,
                column: 0,
            }];
            for (n, name) in self.names.iter().enumerate() {
                let from = n as i64 * i64::from(self.row) - self.at;
                let to = from + i64::from(self.row);
                if to > 0 && from < i64::from(self.view) {
                    // What is cut off in the middle cannot be clicked.
                    let middle = (from + to) / 2;
                    self.shown[n] |= middle >= 0 && middle < i64::from(self.view);
                    rows.push(Row {
                        name: name.clone(),
                        from: from as i32,
                        to: to as i32,
                        column: 0,
                    });
                }
            }
            rows
        }

        /// Move it as its program does, in steps of `grain` pixels. Returns how far it went.
        fn go(&mut self, by: i32, grain: i32) -> i32 {
            let end = self.names.len() as i64 * i64::from(self.row) - i64::from(self.view);
            let by = match by / grain {
                0 => grain * by.signum(),
                steps => steps * grain,
            };
            let to = (self.at + i64::from(by)).clamp(0, end.max(0));
            (to - std::mem::replace(&mut self.at, to)) as i32
        }

        /// How the search for `wanted` ends: whether it is there, after so many looks.
        fn seek(&mut self, wanted: &str, back: bool, either: bool, grain: i32) -> (bool, u32) {
            let mut seek = Seek::new(wanted, self.view, back, either);
            let mut moved = 0;
            loop {
                let rows = self.rows();
                let view = self.view;
                let is_it = |row: &&Row| {
                    let middle = (row.from + row.to) / 2;
                    row.name.contains(wanted) && (0..view).contains(&middle)
                };
                if rows.iter().any(|row| is_it(&row)) {
                    return (true, self.looks);
                }
                match seek.next(rows, moved) {
                    Step::By(by) => moved = self.go(by, grain),
                    Step::End => return (false, self.looks),
                }
                assert!(self.looks < 60_000, "never ends");
            }
        }
    }

    fn mixed(n: usize) -> impl Iterator<Item = String> {
        (0..n).map(move |i| format!("Contact {} Smith", (i * 7_919) % n + 1))
    }

    /// Four notches of the wheel moved a small list by more than it shows, and the entry that
    /// was looked for went by unseen.
    #[test]
    fn no_entry_is_passed_unseen_however_little_a_list_shows() {
        for (row, view, grain) in [
            (26, 260, 100),
            (26, 260, 1),
            (18, 60, 54),
            (40, 90, 40),
            (30, 30, 30),
        ] {
            let mut list = List::new(mixed(300), row, view);
            assert!(!list.seek("nobody", false, false, grain).0);
            let missed = list.shown.iter().filter(|shown| !**shown).count();
            assert_eq!(missed, 0, "row {row}, view {view}, grain {grain}");
        }
        // A program that moves by whole pages, whatever it is asked for, and shows a page of ten.
        let mut list = List::new(mixed(300), 26, 260);
        list.seek("nobody", false, false, 260);
        assert!(list.shown.iter().all(|shown| *shown));
        // Upwards from the end as well.
        let mut list = List::new(mixed(300), 26, 260);
        list.at = 300 * 26 - 260;
        assert!(!list.seek("nobody", true, false, 1).0);
        assert!(list.shown.iter().all(|shown| *shown));
    }

    #[test]
    fn entries_in_an_order_are_found_with_a_few_looks() {
        let numbered = || (1..=10_000).map(|n| format!("Contact {n} Smith"));
        for wanted in [
            "Contact 30 Smith",
            "Contact 4711",
            "Contact 9999 Smith",
            "Contact 10000",
        ] {
            for grain in [1, 78, 100] {
                let mut list = List::new(numbered(), 26, 260);
                let (found, looks) = list.seek(wanted, false, false, grain);
                assert!(found && looks < 40, "{wanted} {grain}: {found} {looks}");
            }
        }
        // From the largest to the smallest, and upwards.
        let mut list = List::new(numbered().collect::<Vec<_>>().into_iter().rev(), 26, 260);
        assert!(list.seek("Contact 77 Smith", false, false, 1).1 < 40);
        let mut list = List::new(numbered(), 26, 260);
        list.at = 5_000 * 26;
        assert!(list.seek("Contact 77 Smith", true, false, 1).1 < 40);
        // Nobody has said that it is further down.
        list.at = 5_000 * 26;
        list.looks = 0;
        assert!(list.seek("Contact 78 Smith", false, true, 1).1 < 40);
    }

    /// The window of a program that draws everything itself is longer than the list in it.
    #[test]
    fn the_view_is_as_long_as_what_moves_in_it() {
        let mut list = List::new(mixed(300), 26, 260);
        let mut seek = Seek::new("nobody", 600, false, false).with_a_guessed_view();
        let mut moved = 0;
        let mut steps = Vec::new();
        while let Step::By(by) = seek.next(list.rows(), moved) {
            steps.push(by);
            moved = list.go(by, 1);
        }
        assert!(list.shown.iter().all(|shown| *shown));
        assert!(steps[5..].iter().all(|by| *by > 200), "{steps:?}");
        assert!(list.looks < 45, "{}", list.looks);
    }

    /// Every page of a list in which all entries say the same was looked at five times, back and
    /// forth, because no name showed how far it had moved.
    #[test]
    fn a_list_of_equal_names_is_looked_through_once() {
        let names = |of: &[&str], n: usize| -> Vec<String> {
            (0..n).map(|i| of[i % of.len()].to_string()).collect()
        };
        for of in [
            &["Untitled"][..],
            &["Anna", "Boris", "Clara"],
            &["Anna", "Anna", "Boris"],
        ] {
            let mut list = List::new(names(of, 400), 27, 260);
            assert!(!list.seek("Target", false, false, 1).0);
            assert!(list.shown.iter().all(|shown| *shown), "{of:?}");
            assert!(list.looks < 60, "{of:?}: {}", list.looks);
        }
        // Where a program goes further than it is asked to, that is so every time.
        let mut list = List::new(mixed(300), 26, 260);
        list.seek("nobody", false, false, 260);
        assert!(list.looks < 45, "{}", list.looks);
    }

    /// The texts beside a list stand in an order, and the list itself does not.
    #[test]
    fn an_order_beside_the_list_says_nothing() {
        let row = |name: String, column: i32, n: i32| Row {
            name,
            from: n * 26,
            to: n * 26 + 26,
            column,
        };
        let posts = [5, 2, 9, 1, 7].into_iter().zip(0..);
        let posts = posts.map(|(k, n)| row(format!("Post {k} of all"), 0, n));
        let words = (0..5).map(|n| row(format!("Words number {n}"), 300, n));
        let rows: Vec<Row> = posts.chain(words).collect();
        let seek = |wanted| Seek::new(wanted, 260, false, false);
        assert_eq!(seek("Post 151 of").place_among(&rows), None);
        assert_eq!(
            seek("Words number 30").place_among(&rows),
            Some(Place::Below)
        );
        // Where nothing begins like it, any order may be the one.
        assert_eq!(seek("Zoe").place_among(&rows), Some(Place::Below));
        assert_eq!(
            seek("Words number 30").without_jumps().next(rows, 0),
            Step::By(228)
        );
    }

    /// The wheel cannot go less far than a notch, so it does not go back for that.
    #[test]
    fn the_shortest_step_is_not_made_shorter() {
        let row = |name: &str| Row {
            name: name.into(),
            from: 0,
            to: 26,
            column: 0,
        };
        let mut seek = Seek::new("nobody", 100, false, false);
        assert_eq!(seek.next(vec![row("Anna")], 0), Step::By(68));
        seek.takes_no_shorter_step();
        assert_eq!(seek.next(vec![row("Boris")], 100), Step::By(68));
        // Else it would have.
        assert_eq!(seek.next(vec![row("Clara")], 100), Step::By(-34));
    }

    /// What looks like an order at first need not be one.
    #[test]
    fn a_wrong_guess_costs_a_few_looks_and_nothing_else() {
        let names = (0..400).map(|n| match n {
            0..=40 => format!("Row {n}"),
            n => format!("Row {}", (n * 7) % 360 + 41),
        });
        let mut list = List::new(names, 26, 260);
        let (found, looks) = list.seek("Row 399", false, false, 1);
        assert!(found, "{looks}");
        let names = (0..400).map(|n| format!("Row {n}"));
        let mut list = List::new(names, 26, 260);
        assert!(!list.seek("Row 17b", false, false, 1).0);
        assert!(
            list.shown.iter().all(|shown| *shown),
            "it is said to be nowhere"
        );
        assert!(list.looks < 100, "{}", list.looks);
    }

    #[test]
    fn how_far_a_list_has_moved_is_seen_by_its_entries() {
        let row = |name: &str, from: i32| Row {
            name: name.into(),
            from,
            to: from + 20,
            column: 0,
        };
        let before = [
            row("Name", 0),
            row("Anna", 20),
            row("Boris", 40),
            row("Open", 41),
            row("Clara", 60),
        ];
        let after = [
            row("Name", 0),
            row("Boris", 20),
            row("Clara", 41),
            row("Open", 81),
            row("Dora", 60),
        ];
        assert_eq!(shift_between(&before, &after), Some(20));
        // Only the head of the table is still there.
        let gone = [row("Name", 0), row("Xaver", 20)];
        assert_eq!(shift_between(&before, &gone), None);
        assert_eq!(shift_between(&before, &before), None);
    }

    /// The entries of a list view have a text inside of them that says the same. Each name was
    /// there twice then, and nobody could tell how far the list had moved.
    #[test]
    fn an_entry_and_its_text_are_one() {
        let control = |name: &str, at: [i32; 4]| ElementNode {
            name: name.into(),
            rect: Rect::new(at[0], at[1], at[2], at[3]),
            ..ElementNode::default()
        };
        let all = [
            control("Anna", [0, 20, 200, 40]),
            control("Anna", [4, 22, 60, 38]),
            control(" ", [60, 22, 80, 38]),
            control("Berlin", [80, 22, 140, 38]),
            control("Anna", [0, 40, 200, 60]),
            ElementNode {
                value: Some("Paris".into()),
                ..control("City, row 2", [80, 42, 140, 58])
            },
        ];
        let rows = Row::all_of(&all, false);
        let told: Vec<_> = rows
            .iter()
            .map(|r| (r.name.as_str(), r.from, r.column))
            .collect();
        assert_eq!(
            told,
            [
                ("Anna", 20, 0),
                ("Berlin", 22, 80),
                ("Anna", 40, 0),
                ("City, row 2", 42, 80),
                ("Paris", 42, 81)
            ]
        );
        assert_eq!(Row::all_of(&all[..1], true)[0].to, 200);
    }

    #[test]
    fn numbers_stand_in_the_order_of_their_size() {
        assert_eq!(in_order("Row 9", "row 10"), Ordering::Less);
        assert_eq!(in_order("b", "A"), Ordering::Greater);
        assert_eq!(in_order("Same", "same"), Ordering::Equal);
    }
}
