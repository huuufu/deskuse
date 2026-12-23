//! `scroll` with `find`: looks for something that is not in view, the way a person goes through
//! a list.
//!
//! Three ways, from the quickest to the one that always works: the program brings it into view
//! when it knows it; the program moves its views when it is asked to; and the wheel is turned.
//! Where to go next is decided by [`Seek`], so that nothing goes by unseen.

use super::aim::{Aimed, Care, Spot};
use super::desktop::{arg_str, Done};
use super::find::{shown_names, Missing, Wanted};
use super::*;

const LABEL: &str = "desktop_scroll";
/// Longest search.
const LONGEST: Duration = Duration::from_secs(20);
/// So much of it is spent on asking the rows of lists before the wheel is turned. That goes
/// through ten times as many of them in the same time.
const IN_ROWS: Duration = Duration::from_secs(10);
/// Notches of the wheel that are sent at once.
const AT_ONCE: i32 = 20;
/// How long a program may take to show the effect of the wheel.
const TURNS_WITHIN: Duration = Duration::from_millis(250);
/// The same for one that has not told everything yet.
const TELLS_WITHIN: Duration = Duration::from_millis(1_500);
/// How long a list may take that gets more entries when it has come to its end.
const LOADS_MORE: Duration = Duration::from_millis(600);
/// It has come to rest when two looks this far apart see the same.
const BETWEEN_LOOKS: Duration = Duration::from_millis(15);
/// So long a program that has stopped answering is waited for. Windows calls it hung after that.
const ANSWERS_AGAIN: Duration = Duration::from_secs(5);

/// Where the wheel is turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Round {
    /// Over one list after the other.
    Lists,
    /// At the place that the call names in a page, as long as the page stays where it is: a list
    /// of which the page tells nothing can be there.
    InPage,
    /// On at the end of a page. It may get longer then, and does not always tell.
    AtTheEnd,
}

/// How a call wants to have it searched.
#[derive(Debug, Clone)]
struct Way {
    /// Where the call says to scroll.
    place: Option<(i32, i32)>,
    direction: String,
    /// The call has not named a direction.
    either: bool,
    /// Most notches at a time, when the call says so.
    most: Option<i32>,
    behind: bool,
    /// The places of lists that have told all of their rows. The wheel would bring nothing new.
    looked_through: Vec<Rect>,
    until: Instant,
}

impl Way {
    fn across(&self) -> bool {
        matches!(self.direction.as_str(), "left" | "right")
    }

    fn back(&self) -> bool {
        matches!(self.direction.as_str(), "up" | "left")
    }

    fn opposite(&self) -> &'static str {
        match self.direction.as_str() {
            "up" => "down",
            "left" => "right",
            "right" => "left",
            _ => "up",
        }
    }

    /// The direction in which `by` pixels lead.
    fn towards(&self, by: i32) -> &'static str {
        match (self.across(), by < 0) {
            (false, false) => "down",
            (false, true) => "up",
            (true, false) => "right",
            (true, true) => "left",
        }
    }
}

/// What a window shows now.
#[derive(Debug, Clone, Default)]
struct Shows {
    controls: Vec<ElementNode>,
    /// What can be read, when the program tells next to nothing.
    lines: Option<Vec<TextLine>>,
    /// The program has told everything it knows.
    complete: bool,
}

impl Shows {
    /// Everything that says something, with its place.
    fn all(&self) -> Vec<ElementNode> {
        let words = self.lines.iter().flatten().map(|line| ElementNode {
            name: line.text.clone(),
            rect: line.rect,
            ..ElementNode::default()
        });
        self.controls.iter().cloned().chain(words).collect()
    }

    fn is_the_same_as(&self, other: &Self) -> bool {
        let places = |shows: &Self| -> Vec<(Rect, String)> {
            let all = shows.all().into_iter();
            all.map(|el| (el.rect, el.name)).collect()
        };
        places(self) == places(other)
    }
}

/// What has come of turning the wheel.
enum Effect {
    Nothing,
    /// The program shows something else.
    Shows(Shows),
    /// It is drawn differently, and the program tells nothing of it. From now on it is read.
    IsDrawn(Shows),
}

fn is_entry(el: &ElementNode) -> bool {
    matches!(
        el.control_type.as_str(),
        "ListItem" | "DataItem" | "TreeItem"
    )
}

/// Whether the wheel does something else over a control than to scroll: it takes another entry of
/// its list, another number, or the next tab.
fn is_chosen_by_the_wheel(el: &ElementNode) -> bool {
    matches!(
        el.control_type.as_str(),
        "ComboBox" | "Slider" | "Spinner" | "TabItem"
    )
}

/// The parts of a window that may be lists, the most likely one first: those with entries, then
/// those in which several things stand under each other, and at last the window as a whole. With
/// `place` only the one that is there. `across`: lists that go from left to right.
fn lists_in(
    controls: &[ElementNode],
    place: Option<(i32, i32)>,
    window: Rect,
    across: bool,
) -> Vec<Rect> {
    /// Nobody waits until the wheel was turned everywhere.
    const MOST: usize = 4;
    // As if every list went down.
    let turned = |r: Rect| match across {
        true => Rect::new(r.top, r.left, r.bottom, r.right),
        false => r,
    };
    let whole = turned(window);
    let (entries, others): (Vec<_>, Vec<_>) = controls.iter().partition(|el| is_entry(el));
    let mut lists: Vec<Rect> = Vec::new();
    for at in entries.into_iter().map(|el| turned(el.rect)) {
        let beside = |list: &Rect| at.left < list.right && at.right > list.left;
        match lists.iter_mut().find(|list| beside(list)) {
            Some(list) => *list = list.union(at),
            None => lists.push(at),
        }
    }
    // A page can have a list of which it says nothing but the texts in it. Fields under each
    // other are a form, and tabs lead to other pages of the window.
    let is_field = |el: &&ElementNode| {
        let kind = el.control_type.as_str();
        is_chosen_by_the_wheel(el) || matches!(kind, "Edit" | "Document" | "MenuItem")
    };
    let others = others.into_iter().filter(|el| !is_field(el));
    let mut others: Vec<Rect> = others.map(|el| turned(el.rect)).collect();
    others.retain(|at| at.height() * 4 <= whole.height());
    others.sort_by_key(|at| at.top);
    let mut columns: Vec<(usize, Rect)> = Vec::new();
    for at in others {
        let under = |(_, column): &&mut (usize, Rect)| {
            let gap = at.top - column.bottom;
            (at.left - column.left).abs() <= 2 && gap * 5 <= whole.height()
        };
        match columns.iter_mut().find(under) {
            Some((rows, column)) => {
                *rows += 1;
                *column = column.union(at);
            }
            None => columns.push((1, at)),
        }
    }
    let apart = |column: &Rect| !lists.iter().any(|list| list.intersects(column));
    let mut columns: Vec<Rect> = columns
        .into_iter()
        .filter(|(rows, _)| *rows >= 3)
        .map(|(_, column)| column)
        .filter(apart)
        .collect();
    for some in [&mut lists, &mut columns] {
        some.sort_by_key(|list| std::cmp::Reverse(list.area()));
    }
    lists.append(&mut columns);
    let mut lists: Vec<Rect> = lists.into_iter().map(turned).collect();
    match place {
        Some((x, y)) => {
            lists.retain(|list| list.contains(x, y));
            lists.push(window);
            lists.truncate(1);
        }
        None => {
            lists.truncate(MOST - 1);
            lists.push(window);
        }
    }
    lists
}

/// A place in a list where the wheel does nothing but scroll it.
fn place_in(list: Rect, controls: &[ElementNode]) -> Option<(i32, i32)> {
    let is_changed = |x: i32, y: i32| {
        let mut there = controls.iter().filter(|el| el.rect.contains(x, y));
        there.any(is_chosen_by_the_wheel)
    };
    let at = |x: i32, y: i32| {
        let (w, h) = (list.width() * x / 8, list.height() * y / 8);
        (list.left + w, list.top + h)
    };
    let places = [4, 2, 6, 1, 7].into_iter();
    let mut places = places.flat_map(|y| [4, 2, 6, 1, 7].map(|x| at(x, y)));
    places.find(|&(x, y)| !is_changed(x, y))
}

/// What goes by in the part `list` of a window.
fn rows_in(shows: &Shows, list: Rect, across: bool) -> Vec<Row> {
    let goes_by = |el: &&ElementNode| {
        let (x, y) = el.rect.center();
        let (length, whole) = match across {
            true => (el.rect.width(), list.width()),
            false => (el.rect.height(), list.height()),
        };
        list.contains(x, y) && length * 2 <= whole
    };
    let rows: Vec<ElementNode> = shows.all().into_iter().filter(|el| goes_by(&el)).collect();
    Row::all_of(&rows, across)
}

/// How many notches of the wheel go `by` pixels at most, and one at least.
fn notches_for(by: i32, one_moves: Option<i32>, list: i32, most: Option<i32>) -> i32 {
    let Some(one_moves) = one_moves.filter(|&moves| moves > 0) else {
        // Nobody knows yet how far it goes.
        return 1;
    };
    let notches = (by.unsigned_abs() as i32 / one_moves).max(1);
    // What the call says is about looking through a list, not about going to a place in it.
    match most.filter(|_| by.abs() <= list) {
        Some(most) => notches.min(most.max(1)),
        None => notches,
    }
}

/// The wheel over one list, and what is known about it by now.
struct Turns {
    seek: Seek,
    place: Option<(i32, i32)>,
    /// How long the list is at most.
    length: i32,
    /// How far one notch goes.
    one_moves: Option<i32>,
    /// How far the last turn has moved the list.
    moved: i32,
    has_moved: bool,
    /// It had time to load more since it has moved.
    waited: bool,
}

impl Turns {
    fn over(
        list: Rect,
        wanted: &Wanted,
        way: &Way,
        round: Round,
        place: Option<(i32, i32)>,
    ) -> Self {
        let length = match way.across() {
            true => list.width(),
            false => list.height(),
        };
        let seek = Seek::new(&wanted.text, length, way.back(), way.either).with_a_guessed_view();
        Self {
            // Far beyond the end of a list the page would go along.
            seek: match round {
                Round::Lists => seek,
                Round::InPage | Round::AtTheEnd => seek.without_jumps(),
            },
            place,
            length,
            one_moves: None,
            moved: 0,
            has_moved: false,
            waited: false,
        }
    }

    fn ended(&self) -> Passage {
        match self.has_moved {
            true => Passage::End,
            false => Passage::NoView,
        }
    }

    /// Whether to wait once more: a list that does not move any longer may only be late, or get
    /// more entries in a moment.
    fn may_load_more(&mut self) -> bool {
        self.has_moved && !std::mem::replace(&mut self.waited, true)
    }

    /// Whether it has gone less far than so many notches go. They arrive one after the other.
    fn is_on_the_way(&self, shift: Option<i32>, notches: i32) -> bool {
        let whole = self.one_moves.map_or(0, |one| one.saturating_mul(notches));
        shift.is_some_and(|shift| shift.abs() < whole - whole / 10)
    }

    /// So many notches were turned to go `by`, and what is in the list has moved by `shift`.
    fn went(&mut self, shift: Option<i32>, by: i32, notches: i32) {
        if let Some(far) = shift.map(|shift| (shift.abs() / notches).max(1)) {
            // At the end of a list, or while it still glides, a turn goes less far.
            self.one_moves = Some(self.one_moves.map_or(far, |known| known.max(far)));
        }
        // When everything has gone by, it went at least as far as the list is long.
        let far = self
            .one_moves
            .map_or(self.length, |one| one.saturating_mul(notches));
        self.moved = shift.unwrap_or(far * by.signum());
        self.waited = false;
        if notches == 1 {
            self.seek.takes_no_shorter_step();
        }
    }
}

impl ToolRegistry {
    /// Scroll until something is in view.
    pub(super) async fn scroll_to(
        &self,
        args: &Value,
        wanted: &Wanted,
        shown: Shown<'_>,
    ) -> WinUseResult<Done> {
        // What else the call says is where to scroll.
        let mut place = args.clone();
        if let Some(place) = place.as_object_mut() {
            place.remove("find");
        }
        let aimed = self
            .aim(&Spot::of(&place)?, Care::Pointer, LABEL, &shown)
            .await?;
        self.refuse_sensitive(aimed.window.as_ref(), "Scrolling")?;
        let window = self.window_to_search(aimed.asked.as_ref().or(aimed.window.as_ref()))?;
        let direction = arg_str(args, "direction");
        let way = Way {
            place: aimed.point,
            direction: direction.unwrap_or("down").to_string(),
            either: direction.is_none(),
            most: args
                .get("amount")
                .and_then(Value::as_i64)
                .map(|n| n.clamp(1, i64::from(AT_ONCE)) as i32),
            behind: aimed.behind,
            looked_through: Vec::new(),
            until: Instant::now() + LONGEST,
        };
        let (el, how) = self.look_everywhere(&window, wanted, &way).await?;
        shown.aim(Some(el.rect.center()), Some(&el));
        let detail = format!("{} is in view: {how}", wanted.describe());
        let out = ActionOutcome::new("scroll_to", detail);
        let seen = Aimed {
            known: Some(el),
            ..Aimed::default()
        };
        // Nothing was done with it, so its state is still the one that it was found with.
        let mut payload = self.outcome(&out, &seen);
        for (key, value) in seen.known.iter().flat_map(ElementNode::state_json) {
            payload["hit"][key] = value;
        }
        let content = self
            .finalize_gui_result(
                args,
                payload,
                aimed.refocused.clone(),
                Some(window.hwnd),
                Some(Patience::AfterInput),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, RiskLevel::L1Low))
    }

    /// Find it in view, or bring it there. Returns also how that was done.
    async fn look_everywhere(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        way: &Way,
    ) -> WinUseResult<(ElementNode, String)> {
        let effects = self.last_effects_until();
        let mut has_scrolled = false;
        let mut way = way.clone();
        loop {
            let looked = Instant::now();
            let first = |fits: find::Fits| fits.all.into_iter().next();
            let mut fits = self.look_patiently(window, wanted).await?;
            let missing = std::mem::take(&mut fits.missing);
            if let Some(el) = first(fits) {
                return Ok((el, "it was in view already".into()));
            }
            if missing == Missing::Busy {
                return Err(self.nothing_fits(window, wanted, &missing));
            }
            let brought = self.look_out_of_sight(window, wanted, IN_ROWS).await?;
            if brought.control.is_some() {
                if let Some(el) = first(self.look_for(window, wanted).await?) {
                    return Ok((el, "scrolled right to it".into()));
                }
            }
            way.looked_through = brought.looked_through;
            let is_blind = way.behind && {
                let hwnd = window.hwnd;
                tokio::task::spawn_blocking(move || has_stopped_drawing(hwnd))
                    .await
                    .unwrap_or(false)
            };
            if is_blind {
                return Err(self.brings_nothing_new(window, wanted));
            }
            let ended = self
                .look_through(window, wanted, &way, &mut has_scrolled)
                .await?;
            match ended {
                Passage::Found(_) => {
                    let mut there = first(self.look_for(window, wanted).await?);
                    // A part of the list can lie outside of the window.
                    if there.is_none()
                        && self
                            .bring_into_view(window, wanted, find::IN_ALL_ROWS)
                            .await?
                    {
                        there = first(self.look_for(window, wanted).await?);
                    }
                    if let Some(el) = there {
                        return Ok((el, format!("looked through the list ({})", way.direction)));
                    }
                }
                Passage::End => has_scrolled = true,
                Passage::NotYet | Passage::NoAnswer => {
                    return Err(self.not_in_view(window, wanted, &way, &ended, &missing))
                }
                Passage::NoView => {}
            }
            // The view that the last action opens may not be there yet.
            if Instant::now() >= effects {
                let ended = if has_scrolled { Passage::End } else { ended };
                return Err(self.not_in_view(window, wanted, &way, &ended, &missing));
            }
            self.next_look_at(Some(window), looked, effects).await?;
        }
    }

    /// Look through what the call means: the program moves its views when it is asked to, and
    /// the wheel does the rest.
    async fn look_through(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        way: &Way,
        has_scrolled: &mut bool,
    ) -> WinUseResult<Passage> {
        let is_page = is_page(window.hwnd);
        if is_page && way.place.is_some() {
            // The place may lie in a list of the page or in the page itself, and a page does not
            // tell of every list.
            let mut ended = self.ask_to_look_through(window, wanted, way, false).await?;
            if ended == Passage::NoView {
                ended = self
                    .turn_the_wheel(window, wanted, way, Round::InPage)
                    .await?;
            }
            if ended != Passage::NoView {
                return Ok(ended);
            }
        }
        let ended = self.ask_to_look_through(window, wanted, way, true).await?;
        let round = match ended {
            Passage::End if is_page => Round::AtTheEnd,
            Passage::NoView => Round::Lists,
            ended => return Ok(ended),
        };
        *has_scrolled |= round == Round::AtTheEnd;
        self.turn_the_wheel(window, wanted, way, round).await
    }

    /// Why something did not come into view, and what to do about it.
    fn not_in_view(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        way: &Way,
        ended: &Passage,
        missing: &Missing,
    ) -> WinUseError {
        let (title, program) = (self.safe_window_title(window), &window.process_name);
        let (what, to, other) = (wanted.describe(), &way.direction, way.opposite());
        let which = match way.place {
            None => ", and 'x' and 'y' say which list is meant when there are several",
            Some(_) => "",
        };
        if *ended == Passage::NoAnswer {
            return WinUseError::Timeout(format!("The program of window '{title}' ({program}) does not answer at the moment, so the search for {what} has stopped on the way. It has not come up so far. Wait a moment, then the same call goes on from here."));
        }
        // That it may be out of sight is said better here.
        let advice = match missing {
            Missing::NotShown => String::new(),
            other => other.advice(""),
        };
        WinUseError::ElementNotFound(match ended {
            Passage::NotYet => format!(
                "{what} has not come up in window '{title}' ({program}) after {} s of scrolling {to}, and there is more to come. The same call goes on from here.",
                LONGEST.as_secs()
            ),
            Passage::NoView if !way.looked_through.is_empty() => format!(
                "Nothing in window '{title}' ({program}) says {what}, and none of the rows in its lists does, also of those that cannot be seen.{advice} Call observe to see what is there."
            ),
            Passage::NoView => {
                let real = match way.behind {
                    true => ", or call it again with background=false: some programs take only the real wheel",
                    false => "",
                };
                format!("Nothing in window '{title}' ({program}) says {what}, and nothing there scrolls {to}: neither the wheel nor asking the program has moved anything.{advice} A list may stand at its end already; direction='{other}' looks the other way. If there is another one to look through, say where it is with 'x' and 'y'{real}. observe shows what is there.")
            }
            _ => format!("Nothing in window '{title}' ({program}) says {what}. The view was scrolled {to} as far as it goes; direction='{other}' looks the other way{which}.{advice} Call observe to see what is there."),
        })
    }

    /// For a browser that nobody can see: it does not draw, and a list in it stays as it is.
    fn brings_nothing_new(&self, window: &WindowInfo, wanted: &Wanted) -> WinUseError {
        WinUseError::NotSupported(format!(
            "Nothing in window '{}' ({}) says {}. Other windows cover it completely. A browser does not draw then, so a list in it shows nothing new, and nothing was scrolled. Ask the person to leave a strip of the window visible, or call again with background=false.",
            self.safe_window_title(window),
            window.process_name,
            wanted.describe()
        ))
    }

    /// Ask the program to move its views, until one of them shows it.
    async fn ask_to_look_through(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        way: &Way,
        with_page: bool,
    ) -> WinUseResult<Passage> {
        if !self.is_host_desktop() {
            return Ok(Passage::NoView);
        }
        self.runtime.ensure_can_act()?;
        let hwnd = window.hwnd;
        if way.behind && is_held_by_a_dialog(hwnd) {
            return Err(behind::held_by_a_dialog());
        }
        let quest = Quest {
            hwnd,
            text: wanted.text.clone(),
            place: way.place,
            direction: way.direction.clone(),
            either_way: way.either,
            with_page,
            limit: way.until.saturating_duration_since(Instant::now()),
        };
        let point = way.place.unwrap_or_else(|| window.rect.center());
        self.show_the_wheel(point, &way.direction);
        let (policy, wanted) = (Arc::clone(&self.policy), wanted.clone());
        let pick = move |controls: &[ElementNode]| {
            let named = shown_names(&policy, controls.to_vec());
            let best = wanted.fits(&named).all.into_iter().next()?;
            named.iter().position(|el| *el == best)
        };
        let look = move |runtime: &RuntimeState| {
            let go_on = || runtime.ensure_may_go_on().is_ok();
            // One that does not know its views is left to the wheel.
            Ok(uia_look_through(quest, pick, &go_on).unwrap_or(Passage::NoView))
        };
        let ended = if way.behind {
            self.act_behind(hwnd, look).await?
        } else {
            self.runtime.ensure_may_touch()?;
            self.before_action().await;
            let runtime = Arc::clone(&self.runtime);
            tokio::task::spawn_blocking(move || look(&runtime))
                .await
                .map_err(|e| WinUseError::Internal(e.to_string()))??
        };
        // It has also ended when somebody stopped it.
        self.runtime.ensure_can_act()?;
        // What a program does not answer looks as if nothing there scrolled.
        match ended {
            Passage::NoView if !self.answers(window, ANSWERS_AGAIN).await => Ok(Passage::NoAnswer),
            ended => Ok(ended),
        }
    }

    /// Where the page around the place stands that the call names.
    async fn page_stands_at(&self, window: &WindowInfo, way: &Way) -> Option<f64> {
        let (hwnd, across) = (window.hwnd, way.across());
        tokio::task::spawn_blocking(move || uia_page_stands_at(hwnd, across))
            .await
            .ok()
            .flatten()
    }

    /// Turn the wheel until it comes up.
    async fn turn_the_wheel(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        way: &Way,
        round: Round,
    ) -> WinUseResult<Passage> {
        let until = Instant::now() + TELLS_WITHIN;
        let mut shows = self.what_shows(window, false).await?;
        while !shows.complete && Instant::now() < until {
            tokio::time::sleep(BETWEEN_LOOKS).await;
            shows = self.what_shows(window, false).await?;
        }
        let mut has_moved = false;
        let lists = match round {
            Round::AtTheEnd => vec![window.rect],
            _ => lists_in(&shows.all(), way.place, window.rect, way.across()),
        };
        for list in lists {
            let passage = self.turn_over(window, wanted, way, round, list, &mut shows);
            match passage.await? {
                Passage::End => has_moved = true,
                Passage::NoView => {}
                found_or_late => return Ok(found_or_late),
            }
        }
        Ok(match has_moved {
            true => Passage::End,
            false => Passage::NoView,
        })
    }

    /// The same over one of them. `shows` is what the window shows now.
    async fn turn_over(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        way: &Way,
        round: Round,
        list: Rect,
        shows: &mut Shows,
    ) -> WinUseResult<Passage> {
        let place = self.place_of_the_list(window, way, list, shows)?;
        let is_known = |(x, y): (i32, i32)| {
            let mut lists = way.looked_through.iter();
            lists.any(|list| list.contains(x, y))
        };
        if place.map_or(self.is_host_desktop(), is_known) {
            return Ok(Passage::NoView);
        }
        let page = match round {
            Round::InPage => self.page_stands_at(window, way).await,
            _ => None,
        };
        let mut turns = Turns::over(list, wanted, way, round, place);
        loop {
            let rows = rows_in(shows, list, way.across());
            if let Some(el) = self.found_in(window, wanted, shows).await {
                return Ok(Passage::Found(Box::new(el)));
            }
            if Instant::now() >= way.until {
                return Ok(Passage::NotYet);
            }
            let by = match turns.seek.next(rows.clone(), turns.moved) {
                Step::By(by) => by,
                Step::End => return Ok(turns.ended()),
            };
            let notches = notches_for(by, turns.one_moves, turns.length, way.most);
            let effect = self.turn(window, way, &mut turns, (by, notches), shows);
            let Some(effect) = effect.await? else {
                return Ok(turns.ended());
            };
            if page.is_some() && self.page_stands_at(window, way).await != page {
                // No list there has moved, or not any more.
                return Ok(turns.ended());
            }
            let mut now = match effect {
                Effect::Nothing if !self.answers(window, TURNS_WITHIN).await => {
                    return Ok(Passage::NoAnswer)
                }
                Effect::Nothing => {
                    turns.moved = 0;
                    continue;
                }
                Effect::Shows(now) => {
                    turns.has_moved = true;
                    now
                }
                Effect::IsDrawn(now) => now,
            };
            // Entries that have moved the other way were drawn a little differently.
            let shift_to = |now: &Shows| {
                let shift = shift_between(&rows, &rows_in(now, list, way.across()));
                shift.filter(|shift| shift.signum() == by.signum())
            };
            let mut shift = shift_to(&now);
            if now.lines.is_none() && turns.is_on_the_way(shift, notches) {
                let later = self.what_comes(window, way, &now, TURNS_WITHIN / 2).await?;
                if let Effect::Shows(later) = later {
                    shift = shift_to(&later);
                    now = later;
                }
            }
            turns.went(shift, by, notches);
            tracing::debug!(
                "{notches} notches of the wheel moved it by {} of {by}",
                turns.moved
            );
            *shows = now;
        }
    }

    /// Turn the wheel once, and see what comes of it. `None` when the window takes no wheel.
    async fn turn(
        &self,
        window: &WindowInfo,
        way: &Way,
        turns: &mut Turns,
        (by, notches): (i32, i32),
        shows: &Shows,
    ) -> WinUseResult<Option<Effect>> {
        let to = way.towards(by);
        if !way.behind {
            self.before_action().await;
        }
        if !self
            .send_notches(window, way, turns.place, to, notches)
            .await?
        {
            return Ok(None);
        }
        let mut effect = self.what_comes(window, way, shows, TURNS_WITHIN).await?;
        if matches!(effect, Effect::Nothing) {
            let asked = Instant::now();
            if self.answers(window, ANSWERS_AGAIN).await && asked.elapsed() > TURNS_WITHIN {
                // Now it can do what it was told.
                effect = self.what_comes(window, way, shows, TELLS_WITHIN).await?;
            }
        }
        if matches!(effect, Effect::Nothing) && turns.may_load_more() {
            tokio::time::sleep(LOADS_MORE).await;
            self.send_notches(window, way, turns.place, to, notches)
                .await?;
            effect = self.what_comes(window, way, shows, LOADS_MORE).await?;
        }
        Ok(Some(effect))
    }

    /// What is wanted, when a look has seen it. A program that tells no entries at all, because
    /// there are too many of them, is asked for this one.
    async fn found_in(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        shows: &Shows,
    ) -> Option<ElementNode> {
        let mut fits = wanted.fits(&shows.controls);
        if let Some(lines) = shows.lines.as_deref().filter(|_| fits.none()) {
            let read = find::places_in(lines, wanted, window.hwnd);
            fits = wanted.fits(&self.shown_names(read));
        } else if fits.none() && !shows.controls.iter().any(is_entry) {
            let named = Only::Named(wanted.text.clone());
            let told = self.controls_of(window, Some(named)).await.all;
            fits = wanted.fits(&self.shown_names(told));
        }
        fits.all.into_iter().next()
    }

    /// Where the wheel turns: at the place the call names, else about in the middle of the list.
    /// `None` when it would do something else there.
    fn place_of_the_list(
        &self,
        window: &WindowInfo,
        way: &Way,
        list: Rect,
        shows: &Shows,
    ) -> WinUseResult<Option<(i32, i32)>> {
        if way.place.is_some() {
            return Ok(way.place);
        }
        let Some(place) = place_in(list, &shows.controls) else {
            return Ok(None);
        };
        if way.behind {
            return Ok(Some(place));
        }
        let there = window_from_point(place.0, place.1);
        let is_there = self
            .verify_point_matches_target_window(place, there.as_ref(), Some(window.hwnd), LABEL)
            .is_ok();
        match self.is_host_desktop() && is_there {
            true => Ok(Some(place)),
            false => self.place_to_scroll(Some(window), LABEL),
        }
    }

    /// Turn the wheel by so many notches. False when the window takes none.
    async fn send_notches(
        &self,
        window: &WindowInfo,
        way: &Way,
        place: Option<(i32, i32)>,
        direction: &'static str,
        notches: i32,
    ) -> WinUseResult<bool> {
        self.runtime.ensure_can_act()?;
        let portions = |notches: i32| {
            let whole = std::iter::repeat_n(AT_ONCE, (notches / AT_ONCE) as usize);
            whole.chain(Some(notches % AT_ONCE).filter(|&rest| rest > 0))
        };
        if !way.behind {
            for amount in portions(notches) {
                let input = ScrollInput {
                    element: None,
                    screen_xy: place,
                    direction: direction.to_string(),
                    amount,
                    modifiers: Vec::new(),
                };
                self.isolation.active().scroll(&input).await?;
            }
            return Ok(true);
        }
        let hwnd = window.hwnd;
        let point = place.unwrap_or_else(|| window.rect.center());
        let surface = surface_at(hwnd, point);
        self.show_the_wheel(point, direction);
        let gets_it = get_root_window_hwnd(surface);
        if gets_it != hwnd {
            // A dialog of the program lies there. One that must not be seen gets nothing.
            let there = get_window_info(gets_it).ok_or(WinUseError::WindowNotFound(gets_it))?;
            self.window_to_search(Some(&there))?;
        }
        self.act_behind(hwnd, move |runtime| {
            if is_held_by_a_dialog(surface) {
                return Err(behind::held_by_a_dialog());
            }
            for amount in portions(notches) {
                if !post_wheel(runtime, surface, point, direction, amount)? {
                    return Ok(false);
                }
                // A window has room for some thousand messages.
                is_window_answering(surface, Duration::from_millis(500));
            }
            Ok(true)
        })
        .await
    }

    /// Show the person where something is scrolled. The real wheel does that by itself.
    fn show_the_wheel(&self, point: (i32, i32), direction: &str) {
        let input = ScrollInput {
            direction: direction.to_string(),
            ..ScrollInput::default()
        };
        let (dx, dy) = input.way();
        self.runtime.cue(LiveCue::Scroll {
            point: Some(point),
            dx,
            dy,
        });
    }

    /// What a window shows, by what its program tells. `read`, or when that is next to nothing:
    /// what its pixels say as well.
    async fn what_shows(&self, window: &WindowInfo, read: bool) -> WinUseResult<Shows> {
        if !self.is_host_desktop() {
            let driver = self.isolation.active();
            let seen = driver.observe(None, 0, true, None, false).await?;
            return Ok(Shows {
                controls: self.shown_names(seen.elements),
                lines: None,
                complete: true,
            });
        }
        let told = self.controls_of(window, None).await;
        let enough = self.cfg.capture.ocr_min_uia_elements.max(1);
        let tells = told.told >= enough || told.all.iter().any(is_entry);
        let lines = match read || !tells {
            true => Some(self.read_window(window).await.unwrap_or_default()),
            false => None,
        };
        Ok(Shows {
            controls: self.shown_names(told.all),
            lines,
            complete: told.complete,
        })
    }

    /// What a window shows after the wheel was turned, when that has come to rest. Something new
    /// has to come `within` this time.
    async fn what_comes(
        &self,
        window: &WindowInfo,
        way: &Way,
        before: &Shows,
        within: Duration,
    ) -> WinUseResult<Effect> {
        let at_rest = || async {
            match way.behind {
                true => self.settle_behind(Patience::BetweenSteps).await,
                false => {
                    let hwnd = Some(window.hwnd);
                    self.settle(hwnd, Patience::BetweenSteps).await
                }
            }
        };
        if before.lines.is_some() {
            // Reading is slow, so it waits until there is something to read.
            at_rest().await;
            let now = self.what_shows(window, true).await?;
            return Ok(match before.is_the_same_as(&now) {
                true => Effect::Nothing,
                false => Effect::Shows(now),
            });
        }
        // One that never tells everything is not waited for every time.
        let patience = match before.complete {
            true => TELLS_WITHIN,
            false => within,
        };
        let glides = is_page(window.hwnd);
        let started = Instant::now();
        let mut last: Option<Shows> = None;
        loop {
            let looked = Instant::now();
            let now = self.what_shows(window, false).await?;
            let is_new = !before.is_the_same_as(&now);
            let all_told = now.complete;
            // A program that takes its time to answer has drawn everything meanwhile, but for a
            // page, which glides to where it goes.
            let stays = (!glides && looked.elapsed() >= 2 * BETWEEN_LOOKS)
                || last.as_ref().is_some_and(|last| last.is_the_same_as(&now));
            if is_new && all_told && stays {
                return Ok(Effect::Shows(now));
            }
            last = is_new.then_some(now);
            let limit = if all_told { within } else { patience };
            if started.elapsed() >= limit {
                break;
            }
            tokio::time::sleep(BETWEEN_LOOKS).await;
        }
        if let Some(last) = last {
            return Ok(Effect::Shows(last));
        }
        let looks_different = at_rest().await.is_some_and(|s| s.changed.is_some());
        Ok(match looks_different && self.is_host_desktop() {
            true => Effect::IsDrawn(self.what_shows(window, true).await?),
            false => Effect::Nothing,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(name: &str, kind: &str, at: [i32; 4]) -> ElementNode {
        ElementNode {
            name: name.into(),
            control_type: kind.into(),
            rect: Rect::new(at[0], at[1], at[2], at[3]),
            ..ElementNode::default()
        }
    }

    /// The middle of the window was not on the list, and the wheel turned over a label.
    #[test]
    fn the_wheel_turns_over_the_list_and_not_beside_it() {
        let row = |kind: &str, x: i32, n: i32| {
            control(
                &format!("{x} {n}"),
                kind,
                [x, 40 + n * 20, x + 100, 60 + n * 20],
            )
        };
        let window = Rect::new(0, 0, 1000, 800);
        let mut all: Vec<ElementNode> = (0..4).map(|n| row("ListItem", 0, n)).collect();
        all.extend((0..10).map(|n| row("ListItem", 300, n)));
        all.extend((0..10).map(|n| row("Text", 310, n)));
        all.extend((0..5).map(|n| row("Text", 600, n)));
        all.push(control("All files", "Text", [120, 100, 280, 120]));
        let (small, large) = (Rect::new(0, 40, 100, 120), Rect::new(300, 40, 400, 240));
        let texts = Rect::new(600, 40, 700, 140);
        let lists = |all: &[ElementNode], place| lists_in(all, place, window, false);
        // The texts of the entries are no list of their own.
        assert_eq!(lists(&all, None), [large, small, texts, window]);
        assert_eq!(lists(&all, Some((50, 50))), [small]);
        assert_eq!(lists(&all, Some((900, 700))), [window]);
        assert_eq!(lists(&all[29..], None), [window]);
        // Pictures side by side.
        let strip: Vec<ElementNode> = (0..5)
            .map(|n| control(&n.to_string(), "Text", [n * 110, 90, n * 110 + 100, 120]))
            .collect();
        let whole = Rect::new(0, 90, 540, 120);
        assert_eq!(lists_in(&strip, None, window, true), [whole, window]);
        assert_eq!(lists(&strip, None), [window]);
        // Only what moves with it is looked at.
        let shows = Shows {
            controls: all,
            ..Shows::default()
        };
        assert_eq!(rows_in(&shows, small, false).len(), 4);
    }

    /// A list to choose from takes another entry when the wheel is turned over it.
    #[test]
    fn the_wheel_changes_no_value() {
        let form = Rect::new(0, 0, 800, 400);
        assert_eq!(place_in(form, &[]), Some((400, 200)));
        let city = control("City", "ComboBox", [50, 180, 750, 220]);
        let size = control("Size", "Slider", [0, 90, 800, 110]);
        assert_eq!(place_in(form, &[city.clone(), size]), Some((400, 300)));
        let tab = control("Colours", "TabItem", [390, 0, 410, 400]);
        assert_eq!(place_in(form, &[tab]), Some((200, 200)));
        let label = control("City", "Text", [380, 190, 420, 210]);
        assert_eq!(place_in(form, &[label]), Some((400, 200)));
        assert_eq!(place_in(city.rect, &[city]), None);
        // The tabs at the side of a window are no list, and the wheel leads through them all.
        let tab = |n: i32| control("Tab", "TabItem", [0, n * 90, 30, n * 90 + 80]);
        let tabs = [tab(0), tab(1), tab(2), tab(3)];
        assert_eq!(lists_in(&tabs, None, form, false), [form]);
    }

    /// Two notches arrive one after the other, and the first was taken for all there is.
    #[test]
    fn the_wheel_learns_how_far_a_notch_goes() {
        let wanted = Wanted::of(&json!({"find": "Miller"}), "").unwrap().unwrap();
        let way = Way {
            place: None,
            direction: "down".into(),
            either: true,
            most: None,
            behind: true,
            looked_through: Vec::new(),
            until: Instant::now(),
        };
        let list = Rect::new(0, 0, 300, 260);
        let mut turns = Turns::over(list, &wanted, &way, Round::Lists, None);
        assert_eq!(turns.ended(), Passage::NoView);
        turns.has_moved = true;
        turns.went(None, 230, 1);
        assert_eq!((turns.moved, turns.one_moves), (260, None));
        assert!(!turns.is_on_the_way(Some(5), 1), "nothing is known yet");
        turns.went(Some(100), 230, 1);
        assert_eq!((turns.moved, turns.one_moves), (100, Some(100)));
        assert!(turns.is_on_the_way(Some(100), 2) && !turns.is_on_the_way(Some(198), 2));
        turns.went(None, -230, 2);
        assert_eq!(turns.moved, -200);
        assert!(turns.may_load_more() && !turns.may_load_more());
        turns.went(Some(200), 230, 2);
        assert!(turns.may_load_more(), "it went on");
        assert_eq!(turns.ended(), Passage::End);
    }

    #[test]
    fn a_turn_of_the_wheel_goes_no_further_than_it_may() {
        // The first one tells how far one notch goes.
        assert_eq!(notches_for(227, None, 260, None), 1);
        assert_eq!(notches_for(227, Some(100), 260, None), 2);
        assert_eq!(notches_for(-227, Some(48), 260, None), 4);
        assert_eq!(notches_for(50, Some(100), 260, None), 1);
        assert_eq!(notches_for(26_000, Some(100), 260, Some(2)), 260);
        assert_eq!(notches_for(800, Some(100), 900, Some(2)), 2);
    }

    /// The errors said that a list had come to its end when nothing had moved at all, and that
    /// larger steps would help where they did the harm.
    #[tokio::test]
    async fn the_answer_says_what_was_done_and_what_helps() {
        let (reg, _) = super::super::tests::make_registry();
        let window = WindowInfo {
            title: "Orders".into(),
            process_name: "orders.exe".into(),
            ..WindowInfo::default()
        };
        let wanted = Wanted::of(&json!({"find": "Miller"}), "").unwrap().unwrap();
        let mut way = Way {
            place: None,
            direction: "down".into(),
            either: true,
            most: None,
            behind: true,
            looked_through: Vec::new(),
            until: Instant::now(),
        };
        let why = |way: &Way, ended, missing| {
            let why = reg.not_in_view(&window, &wanted, way, &ended, &missing);
            why.to_string()
        };
        let said = |way: &Way, ended| why(way, ended, Missing::NotShown);
        let nothing = said(&way, Passage::NoView);
        assert!(nothing.contains("nothing there scrolls down"), "{nothing}");
        assert!(nothing.contains("background=false") && !nothing.contains("as far as"));
        let end = said(&way, Passage::End);
        assert!(end.contains("as far as it goes") && end.contains("direction='up'"));
        assert!(said(&way, Passage::NotYet).contains("The same call goes on from here"));
        way.behind = false;
        way.direction = "left".into();
        assert!(!said(&way, Passage::NoView).contains("background"));
        assert!(said(&way, Passage::End).contains("direction='right'"));
        for ended in [Passage::NoView, Passage::End, Passage::NotYet] {
            assert!(!said(&way, ended).contains("amount"));
        }
        // A program that hung was said to have shown all of its list.
        let hangs = said(&way, Passage::NoAnswer);
        assert!(hangs.contains("TIMEOUT") && hangs.contains("does not answer"));
        assert!(!hangs.contains("as far as it goes") && hangs.contains("goes on from here"));
        let button = why(&way, Passage::End, Missing::OtherKind("Button".into()));
        assert!(button.contains("without 'role'"), "{button}");
    }
}
