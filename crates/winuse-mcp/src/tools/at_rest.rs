//! Whether what the last action has set going stands still, so that the next one meets what it is
//! aimed at.
//!
//! A menu slides open, a dialog comes in from above. A browser tells late where their controls
//! have gone, and while they are on their way nobody but the picture of the window knows that. So
//! a control of a page that is used right after an action is looked for until it stays in its
//! place. Mostly that is known already: the last action was waited for just now and has changed
//! nothing around the control, or it was long enough ago.
//!
//! What an action opens can come later than anybody waits for it, when another computer has to be
//! asked first. A control that has come while it was looked for is as new as if it had been opened
//! just then.

use super::aim::{Aimed, At, Care, Spot};
use super::*;
use tokio::task::JoinHandle;
use winuse_win32::{uia_told_anew, ToldAnew};

/// How long something may slide or grow that an action has opened.
const MOVES_FOR: Duration = Duration::from_millis(900);
/// How long a browser may take to tell where it has come to rest.
const TELLS_WITHIN: Duration = Duration::from_millis(600);
/// The end of an animation moves nothing that can be seen, and the page itself hears a little later
/// that it is over.
const HEARS_WITHIN: Duration = Duration::from_millis(100);
/// So shortly after everything stood still hardly anything else has come.
const STILL_FOR: Duration = Duration::from_millis(150);

/// When everything stood still after an action, and what had changed on the screen by then.
#[derive(Debug, Clone)]
pub(super) struct Rested {
    at: Instant,
    changed: Option<Rect>,
    /// What the window looked like then, when the action was one in the background.
    sketch: Option<Sketch>,
}

/// What is known of the places of things after the last action.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Places {
    /// They are where they are told to be.
    Told,
    /// They stand still. In this part of the screen it can be told where they were before.
    ToldLate(Rect),
    /// Something may still be on its way.
    Unknown,
}

/// `has_come` says whether something looks different since everything stood still, `None` when
/// nobody has seen that.
fn places(
    acted: Option<Instant>,
    rested: Option<&Rested>,
    has_come: Option<bool>,
    now: Instant,
) -> Places {
    const ANYWHERE: Rect = Rect {
        left: i32::MIN / 4,
        top: i32::MIN / 4,
        right: i32::MAX / 4,
        bottom: i32::MAX / 4,
    };
    let since = |at: Instant| now.saturating_duration_since(at);
    let Some(acted) = acted.filter(|&acted| since(acted) < find::LAST_EFFECTS) else {
        return Places::Told;
    };
    let told_late = |rested: &Rested| rested.changed.map_or(Places::Told, Places::ToldLate);
    match (rested.filter(|rested| rested.at >= acted), has_come) {
        (Some(_), Some(true)) => Places::Unknown,
        (Some(rested), Some(false)) if since(rested.at) < TELLS_WITHIN => told_late(rested),
        (Some(_), Some(false)) => Places::Told,
        (Some(rested), None) if since(rested.at) < STILL_FOR => told_late(rested),
        _ if since(acted) < MOVES_FOR => Places::Unknown,
        _ => Places::ToldLate(ANYWHERE),
    }
}

/// Whether a control that is told to be at `place` can have come from there with what has changed.
/// Nothing slides farther than it is long.
fn may_have_moved(place: Rect, changed: Rect) -> bool {
    let (across, down) = (changed.width(), changed.height());
    let around = Rect::new(
        changed.left - across,
        changed.top - down,
        changed.right + across,
        changed.bottom + down,
    );
    around.intersects(&place)
}

/// Whether two places are the same for a page that is asked what is there: it does not know a
/// control by a place that is farther off.
fn is_same_place(a: Rect, b: Rect) -> bool {
    const NEAR: i32 = 2;
    let off = [
        a.left - b.left,
        a.top - b.top,
        a.right - b.right,
        a.bottom - b.bottom,
    ];
    off.iter().all(|off| off.abs() <= NEAR)
}

/// What a window looks like, twice: every pixel, and what is quick to compare.
type Seen = (Look, Option<Sketch>);

/// What was seen of the target of one call so far.
#[derive(Default)]
pub(super) struct Watched {
    /// The window while the control was looked for in it the first time.
    first: Option<JoinHandle<Seen>>,
    last: Option<Seen>,
    /// When the control was found the first time.
    since: Option<Instant>,
    /// When something was seen moving there.
    moved: Option<Instant>,
    /// It was drawn while this call looked for it.
    is_new: bool,
    found: Option<Found>,
    /// The page has begun to find out what is at the place of the control.
    pub(super) is_page_asked: bool,
}

/// A control of a page where nothing moves.
#[derive(Debug, Clone, PartialEq)]
struct Found {
    name: String,
    place: Rect,
    /// What the browser has said about it after that. `None` for words that were read from the
    /// pixels: it knows nothing of them.
    told: Option<ToldAnew>,
}

impl Found {
    /// Whether it is where it was found. `before` is what was found the last time, and `shown`
    /// makes of a name what an answer shows of it.
    fn is_there(&self, before: Option<&Self>, shown: impl Fn(&str) -> String) -> bool {
        let is_told = match &self.told {
            Some(ToldAnew::Busy) => return false,
            Some(ToldAnew::There(name, place)) => {
                is_same_place(self.place, *place) && shown(name) == self.name
            }
            _ => false,
        };
        // Some have another name in the answer each time: a field is called by its label.
        is_told
            || before.is_some_and(|before| {
                (&before.name, &before.told) == (&self.name, &self.told)
                    && is_same_place(before.place, self.place)
            })
    }
}

fn look_at(hwnd: isize) -> JoinHandle<Seen> {
    tokio::task::spawn_blocking(move || {
        let look = Look::at(hwnd);
        let sketch = look.sketch();
        (look, sketch)
    })
}

/// Whether nothing has moved at the place of a control between two looks at its window.
fn is_still(place: Rect, before: &Seen, now: &Seen) -> bool {
    before.0.is_same_at(&now.0, place)
}

/// The same for the control and what it can be a part of. A menu that slides has left the place of
/// its first entry, where nothing moves any more, and goes on beside it.
fn is_still_around(place: Rect, before: &Seen, now: &Seen) -> bool {
    let both = before.1.as_ref().zip(now.1.as_ref());
    let changed = both.and_then(|(before, now)| before.changed_in(now));
    is_still(place, before, now) && !changed.is_some_and(|it| may_have_moved(place, it))
}

/// Look at the window of a control once more. Returns when that was, and whether it looks as it
/// did the last time, `None` when there is nothing to compare with.
async fn look_again(
    el: &ElementNode,
    watched: &mut Watched,
    is_as_before: fn(Rect, &Seen, &Seen) -> bool,
) -> (Instant, Option<bool>) {
    let before = watched.last.take();
    let looked = Instant::now();
    watched.last = look_at(el.hwnd).await.ok();
    let both = before.zip(watched.last.as_ref());
    let is_same = both.map(|(before, now)| is_as_before(el.rect, &before, now));
    (looked, is_same)
}

/// Whether nothing moves at the place of a control, from pictures of its window: the last one, or
/// the one that was taken before the control was found, and one that is taken now.
async fn nothing_moves_at(el: &ElementNode, watched: &mut Watched) -> bool {
    if let Some(first) = watched.first.take().filter(|_| watched.last.is_none()) {
        let first = first.await.ok();
        watched.last = first.filter(|(look, _)| look.is_of(el.hwnd));
    }
    let has_moved = watched.moved.is_some();
    // An effect on the control beside it is nothing to wait for.
    let is_as_before = if has_moved { is_still_around } else { is_still };
    let (mut looked, mut is_same) = look_again(el, watched, is_as_before).await;
    if is_same != Some(true) && !has_moved {
        // It can have been drawn meanwhile, and stand still.
        watched.is_new = true;
        (looked, is_same) = look_again(el, watched, is_still_around).await;
    }
    if is_same != Some(false) {
        return true;
    }
    watched.moved = Some(looked);
    // What moves much longer does so all the time.
    (watched.since).is_some_and(|since| since.elapsed() >= MOVES_FOR)
}

impl ToolRegistry {
    /// Remember how the wait for the last action has ended.
    pub(super) fn note_rest(&self, settled: Option<&Settled>, sketch: Option<Sketch>) {
        let mut rested = self.rested.lock();
        let is_told_by_now = |before: &Rested| before.at.elapsed() >= TELLS_WITHIN;
        let before = rested.take().filter(|before| !is_told_by_now(before));
        let settled = settled.filter(|settled| settled.at_rest);
        *rested = settled.map(|settled| {
            let changes = before.and_then(|before| before.changed);
            Rested {
                at: Instant::now(),
                changed: changes
                    .into_iter()
                    .chain(settled.changed)
                    .reduce(|a, b| a.union(b)),
                sketch,
            }
        });
    }

    /// What is known without a look at the window.
    fn places(&self) -> Places {
        let rested = self.rested.lock();
        places(*self.acted.lock(), rested.as_ref(), None, Instant::now())
    }

    /// The same for a control in front. The screen itself tells whether something has changed there
    /// since everything stood still.
    async fn places_in_front(&self, el: &ElementNode) -> Places {
        /// What a page tells of is drawn with the next picture of the screen.
        const DRAWN_WITHIN: Duration = Duration::from_millis(20);
        /// What slides is about there where the control is.
        const AROUND: i32 = 400;
        let acted = *self.acted.lock();
        let rested = self.rested.lock().clone();
        let Some(rested) = rested.filter(|rested| Some(rested.at) >= acted) else {
            return self.places();
        };
        let (hwnd, at) = (el.hwnd, el.rect);
        let around = Rect::new(
            at.left - AROUND,
            at.top - AROUND,
            at.right + AROUND,
            at.bottom + AROUND,
        );
        let around = around
            .intersection(self.region_of(Some(hwnd)))
            .unwrap_or(at);
        let looked = tokio::task::spawn_blocking(move || {
            wait_for_change(around, Some(hwnd), DRAWN_WITHIN, || true)
        });
        let has_come = looked.await.ok().flatten();
        places(acted, Some(&rested), has_come, Instant::now())
    }

    /// The same for a control in a window that stays in the background. An action there needs a
    /// picture of the window anyway, and that shows whether something has come since everything
    /// stood still.
    async fn places_around(
        &self,
        el: &ElementNode,
        aimed: &Aimed,
        watched: &mut Watched,
    ) -> Places {
        let acted = *self.acted.lock();
        let rested = self.rested.lock().clone();
        let rested = rested.filter(|rested| Some(rested.at) >= acted);
        let before = rested.as_ref().and_then(|rested| rested.sketch.as_ref());
        let Some(before) = before.filter(|sketch| sketch.is_of(el.hwnd)) else {
            return self.places();
        };
        self.ask_page_early(aimed);
        watched.is_page_asked = true;
        watched.last = look_at(el.hwnd).await.ok();
        let now = watched.last.as_ref().and_then(|(_, now)| now.as_ref());
        let Some(now) = now else {
            return self.places();
        };
        let came = before.changed_in(now);
        let has_come = came.is_some_and(|came| may_have_moved(el.rect, came));
        places(acted, rested.as_ref(), Some(has_come), Instant::now())
    }

    /// Something has come into a window that was not there before. What a page has opened may still
    /// be on its way, and it may not be complete.
    pub(super) fn note_arrival(&self, window: &WindowInfo) {
        if is_page(window.hwnd) {
            *self.acted.lock() = Some(Instant::now());
        }
    }

    /// Call this before the target of a call is looked for. When it may still move, it takes a
    /// picture meanwhile, to compare the next one with.
    pub(super) fn watch(&self, spot: &Spot<'_>) -> Watched {
        let is_control = matches!(spot.at, At::Known(_) | At::Named(_) | At::Element(_));
        let page = spot.hwnd.filter(|_| is_control && self.is_host_desktop());
        let page = page.filter(|&hwnd| is_page(hwnd) && self.places() == Places::Unknown);
        Watched {
            first: page.map(look_at),
            ..Watched::default()
        }
    }

    /// Call this before words are read from the pixels of a window. That takes long, and in a page
    /// they can be somewhere else when it is done.
    pub(super) async fn look_before_reading(&self, window: &WindowInfo) {
        if is_page(window.hwnd) && self.places() != Places::Told {
            let look = look_at(window.hwnd).await.ok();
            *self.seen.lock() = look.map(|(look, _)| (Instant::now(), look));
        }
    }

    /// Whether the control that was aimed at is where it was found, and nothing moves there. When
    /// it is not, it has to be looked for once more.
    pub(super) async fn stands_still(&self, aimed: &Aimed, watched: &mut Watched) -> bool {
        let Some(el) = aimed.known.as_ref().filter(|_| self.is_host_desktop()) else {
            return true;
        };
        let is_read = el.source == "ocr";
        // What floats above a page is a window of its own, and has come as a whole.
        let is_in_page = || {
            [0, el.hwnd].contains(&el.told_by)
                && page_at(el.hwnd, el.rect.center()).is_some()
                && (is_read || !may_be_an_option(el.hwnd, el))
        };
        let until = self.last_effects_until();
        let is_over = Instant::now() >= until
            || (watched.since).is_some_and(|since| since.elapsed() >= find::LAST_EFFECTS);
        if is_over || !is_in_page() {
            return true;
        }
        let _settling = phase("settle");
        let places = match watched.since {
            // It did not stand still the last time.
            Some(_) => Places::Unknown,
            None if aimed.behind => self.places_around(el, aimed, watched).await,
            None => self.places_in_front(el).await,
        };
        let may_move = match places {
            Places::Told => false,
            Places::ToldLate(changed) => may_have_moved(el.rect, changed),
            Places::Unknown => true,
        };
        if !may_move {
            self.keep_look(aimed, watched);
            return true;
        }
        watched.since.get_or_insert_with(Instant::now);
        let nothing_moves = match (is_read, places) {
            (true, _) => self.is_where_it_was_read(el, watched).await,
            (false, Places::Unknown) => nothing_moves_at(el, watched).await,
            (false, _) => true,
        };
        // A browser that is asked while something slides tells where it is by then, and can go on
        // to tell that for seconds after it has come to rest. So it is asked only once it has.
        if !nothing_moves && !is_read {
            watched.is_page_asked = false;
            return false;
        }
        let mut told = None;
        if !is_read {
            let moved = watched.moved.map_or(HEARS_WITHIN, |moved| moved.elapsed());
            tokio::time::sleep(HEARS_WITHIN.saturating_sub(moved)).await;
            if places == Places::Unknown || !watched.is_page_asked {
                self.ask_page_early(aimed);
                watched.is_page_asked = true;
            }
            let control = ControlAt::behind(el);
            let asked = tokio::task::spawn_blocking(move || uia_told_anew(control));
            // Some menus stand still for a moment before they begin to slide.
            if watched.is_new && watched.moved.is_none() {
                let (looked, is_same) = look_again(el, watched, is_still_around).await;
                if is_same == Some(false) {
                    watched.moved = Some(looked);
                    watched.is_page_asked = false;
                    return false;
                }
            }
            told = Some(asked.await.unwrap_or(ToldAnew::Busy));
        }
        let found = Found {
            name: el.name.clone(),
            place: el.rect,
            told,
        };
        let shown = |name: &str| self.policy.redact_text(name);
        let is_there = found.is_there(watched.found.as_ref(), shown);
        // Behind words can be something that moves all the time.
        let is_at_rest = is_there || is_read && nothing_moves;
        tracing::debug!("a control of a page is at rest: {is_at_rest}, {found:?}");
        watched.found = Some(found);
        if is_at_rest {
            self.keep_look(aimed, watched);
        }
        is_at_rest
    }

    /// Whether the window has stayed as it was around words that were read from its pixels.
    async fn is_where_it_was_read(&self, words: &ElementNode, watched: &mut Watched) -> bool {
        // The look before they were read, or the last one of the wait before that.
        let before = self.seen.lock().take().map(|(_, look)| look);
        let before = before.filter(|look| look.is_of(words.hwnd));
        watched.last = look_at(words.hwnd).await.ok();
        let both = before.zip(watched.last.as_ref());
        both.is_some_and(|(before, now)| {
            let sketch = before.sketch();
            is_still_around(words.rect, &(before, sketch), now)
        })
    }

    /// An action in the background compares what comes of it with the last look at its window.
    fn keep_look(&self, aimed: &Aimed, watched: &mut Watched) {
        if let Some((look, _)) = watched.last.take().filter(|_| aimed.behind) {
            *self.seen.lock() = Some((Instant::now(), look));
        }
    }

    /// Nothing was done, because something else is where a control was found. It can have gone on
    /// with its menu since then. `None` when it is still there, or not the same any more.
    pub(super) async fn where_it_went(
        &self,
        aimed: &Aimed,
        spot: &Spot<'_>,
        label: &str,
        shown: &Shown<'_>,
    ) -> Option<Aimed> {
        let before = aimed.known.as_ref().filter(|el| is_page(el.hwnd))?;
        let again = self.aim_again(aimed, spot, Care::Pointer, label, shown);
        let now = Box::pin(again).await.ok()?;
        let is_elsewhere = now.known.as_ref().is_some_and(|el| el.rect != before.rect);
        is_elsewhere.then_some(now)
    }

    /// The picture of a window for an action in the background: the one that was taken to see
    /// whether its target stands still, if that was right before.
    pub(super) fn seen_just_now(&self, hwnd: isize) -> Option<Look> {
        const JUST_NOW: Duration = Duration::from_millis(80);
        let (at, look) = self.seen.lock().take()?;
        (at.elapsed() < JUST_NOW && look.is_of(hwnd)).then_some(look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_waited_for_when_it_is_known_where_things_are() {
        let now = Instant::now();
        let ago = |ms: u64| now - Duration::from_millis(ms);
        let menu = Rect::new(100, 100, 300, 400);
        let rested = |ms: u64, changed| {
            Some(Rested {
                at: ago(ms),
                changed,
                sketch: None,
            })
        };
        let seen =
            |acted, rested: Option<Rested>, has_come| places(acted, rested.as_ref(), has_come, now);
        let of = |acted, rested| seen(acted, rested, None);
        let is_anywhere =
            |places| matches!(places, Places::ToldLate(all) if all.contains(0, 0) && all != menu);
        assert_eq!(of(None, None), Places::Told);
        // It was waited for just now, and has opened a menu.
        let acted = Some(ago(700));
        assert_eq!(of(acted, rested(100, Some(menu))), Places::ToldLate(menu));
        assert_eq!(of(acted, rested(100, None)), Places::Told);
        // Something else can have come since then.
        assert_eq!(of(acted, rested(300, Some(menu))), Places::Unknown);
        let long_ago = Some(ago(1_200));
        assert!(is_anywhere(of(long_ago, rested(300, Some(menu)))));
        assert!(is_anywhere(of(long_ago, rested(300, None))));
        assert_eq!(of(Some(ago(2_600)), rested(300, None)), Places::Told);
        // The window was looked at again.
        let nothing = Some(false);
        let menu_opened = seen(acted, rested(300, Some(menu)), nothing);
        assert_eq!(menu_opened, Places::ToldLate(menu));
        assert_eq!(seen(acted, rested(300, None), nothing), Places::Told);
        let told_by_now = seen(long_ago, rested(650, Some(menu)), nothing);
        assert_eq!(told_by_now, Places::Told);
        assert_eq!(seen(acted, rested(50, None), Some(true)), Places::Unknown);
        // Nobody has waited for it, only for one before it.
        assert_eq!(of(Some(ago(200)), None), Places::Unknown);
        assert_eq!(of(Some(ago(200)), rested(300, None)), Places::Unknown);
        assert!(is_anywhere(of(Some(ago(1_000)), None)));
        assert_eq!(of(Some(ago(2_600)), None), Places::Told);
    }

    #[test]
    fn a_control_is_there_when_the_browser_says_so_or_it_is_found_again() {
        let place = |top: i32| Rect::new(100, top, 300, top + 28);
        let there = |name: &str, top| Some(ToldAnew::There(name.into(), place(top)));
        let found = |top, told| Found {
            name: "Large".into(),
            place: place(top),
            told,
        };
        let is_there = |now: &Found, before: Option<&Found>| now.is_there(before, str::to_string);
        assert!(is_there(&found(100, there("Large", 101)), None));
        // It has gone on, or another one is there by now.
        assert!(!is_there(&found(100, there("Large", 140)), None));
        assert!(!is_there(&found(100, there("Small", 100)), None));
        assert!(!is_there(&found(100, Some(ToldAnew::NotThere)), None));
        // A field is called by its label.
        let labelled = found(100, there("Size", 100));
        assert!(!is_there(&labelled, None) && is_there(&labelled, Some(&labelled)));
        let was_below = found(130, there("Size", 100));
        assert!(!is_there(&labelled, Some(&was_below)));
        // A page that is busy says nothing, however often it is asked.
        let busy = found(100, Some(ToldAnew::Busy));
        assert!(!is_there(&busy, Some(&busy)));
        // Words from the pixels.
        let read = found(100, None);
        assert!(!is_there(&read, None) && is_there(&read, Some(&read)));
    }

    #[test]
    fn only_what_is_near_a_change_can_have_moved_with_it() {
        let menu = Rect::new(100, 200, 300, 400);
        // It has come down by its whole height, and its first entry is still told to be above.
        assert!(may_have_moved(Rect::new(100, 10, 300, 38), menu));
        assert!(may_have_moved(Rect::new(110, 250, 290, 278), menu));
        // A field that was filled in, and one two lines below.
        let field = Rect::new(100, 200, 300, 220);
        assert!(!may_have_moved(Rect::new(100, 260, 300, 280), field));
    }
}
