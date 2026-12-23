//! Looks through the parts of a window that scroll, by asking their program to move them. That is
//! exact, needs neither the pointer nor the front, and goes on as soon as the program is ready.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::VARIANT;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::*;
use winuse_common::{ElementNode, Rect};

use super::collect::{describe, tells_all_from, Questions};
use super::parts::find_all;
use super::{pattern, Passage, Quest};
use crate::dpi::is_window_answering;
use crate::page::is_page;
use crate::seek::{Row, Seek, Step};

/// How long one question about a view may take.
const ANSWER_LIMIT: Duration = Duration::from_millis(1_200);
/// How long a program may take to bring new entries.
const BRINGS_THEM: Duration = Duration::from_millis(400);
/// How long it may take to say that its view has moved.
const MOVES_WITHIN: Duration = Duration::from_millis(500);
/// It has done so when nothing changes any more for this long.
const PAUSE: Duration = Duration::from_millis(8);
/// How long a list that gets its entries from somewhere else may take for more of them.
const LOADS_MORE: Duration = Duration::from_millis(700);
/// The same for a page, which gets them over the network.
const PAGE_LOADS_MORE: Duration = Duration::from_millis(1_200);
/// So long a program that has stopped answering is waited for. Windows calls it hung after that.
const ANSWERS_AGAIN: Duration = Duration::from_secs(5);

/// Chooses one of several controls by its position in the list.
type Pick<'a> = &'a dyn Fn(&[ElementNode]) -> Option<usize>;

/// A part of a window that scrolls, as it was told.
pub(super) struct Told {
    pub el: IUIAutomationElement,
    pub rect: Rect,
    /// It is a page or a text as a whole, and may have parts that scroll in it.
    is_page: bool,
}

/// One that is moved.
pub(super) struct View<'a> {
    questions: &'a Questions,
    hwnd: isize,
    el: IUIAutomationElement,
    scrolls: IUIAutomationScrollPattern,
    rect: Rect,
    across: bool,
    /// What its entries leave free at its ends, in pixels, because more is between them than their
    /// texts.
    free: Cell<i32>,
}

/// One in which it was not.
struct Looked<'a> {
    view: View<'a>,
    is_page: bool,
    /// Where the view has stood before, in percent.
    stood: f64,
    has_moved: bool,
}

/// What asking a list for the names of its entries has brought.
enum Named {
    /// This one says it.
    Says(IUIAutomationElement),
    /// None of them does, or the list does not know its entries.
    Nobody,
    /// The time was up at this one.
    NotYet(Option<IUIAutomationElement>),
}

unsafe fn that_scrolls(
    uia: &IUIAutomation,
    across: bool,
) -> windows::core::Result<IUIAutomationCondition> {
    let property = match across {
        true => UIA_ScrollHorizontallyScrollablePropertyId,
        false => UIA_ScrollVerticallyScrollablePropertyId,
    };
    uia.CreatePropertyCondition(property, &VARIANT::from(true))
}

/// All parts of a window that scroll in this direction, the smallest first. The lists that know
/// all of their rows are not among them, see `lists`.
pub(super) unsafe fn views_of(
    uia: &IUIAutomation,
    hwnd: isize,
    across: bool,
) -> windows::core::Result<Vec<Told>> {
    let known = uia.CreateCacheRequest()?;
    known.AddProperty(UIA_BoundingRectanglePropertyId)?;
    known.AddProperty(UIA_FrameworkIdPropertyId)?;
    known.AddProperty(UIA_ControlTypePropertyId)?;
    let scrolls = that_scrolls(uia, across)?;
    let mut views = Vec::new();
    for el in find_all(uia, hwnd, &scrolls, &known)? {
        let at = el.CachedBoundingRectangle()?;
        let rect = Rect::new(at.left, at.top, at.right, at.bottom);
        let is_page = el.CachedControlType()? == UIA_DocumentControlTypeId;
        if rect.is_valid() {
            views.push(Told { el, rect, is_page });
        }
    }
    views.sort_by_key(|view| view.rect.area());
    Ok(views)
}

/// Where the page in a window stands as a whole, in percent of the way it can go. `None` when it
/// does not scroll in this direction.
pub(super) unsafe fn page_stands_at(uia: &IUIAutomation, hwnd: isize, across: bool) -> Option<f64> {
    let root = uia.ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void));
    let is_page = VARIANT::from(UIA_DocumentControlTypeId.0);
    let is_page = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &is_page);
    let page = uia.CreateAndCondition(&that_scrolls(uia, across).ok()?, &is_page.ok()?);
    let page = root.ok()?.FindFirst(TreeScope_Subtree, &page.ok()?).ok()?;
    let scrolls: IUIAutomationScrollPattern = pattern(&page, UIA_ScrollPatternId)?;
    match across {
        true => scrolls.CurrentHorizontalScrollPercent().ok(),
        false => scrolls.CurrentVerticalScrollPercent().ok(),
    }
}

/// The part of a window that scrolls in this direction and has a control in it, the innermost one.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn moves_around<'a>(
    uia: &IUIAutomation,
    questions: &'a Questions,
    hwnd: isize,
    control: &IUIAutomationElement,
    across: bool,
) -> Option<View<'a>> {
    let walker = uia
        .CreateTreeWalker(&that_scrolls(uia, across).ok()?)
        .ok()?;
    let el = walker.GetParentElement(control).ok()?;
    let at = el.CurrentBoundingRectangle().ok()?;
    Some(View {
        questions,
        hwnd,
        scrolls: pattern(&el, UIA_ScrollPatternId)?,
        el,
        rect: Rect::new(at.left, at.top, at.right, at.bottom),
        across,
        free: Cell::new(0),
    })
}

/// Look through the views of a window until `pick` chooses one of the controls in them.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn look_through(
    uia: &IUIAutomation,
    questions: &Questions,
    quest: &Quest,
    pick: Pick,
    cancel: &AtomicBool,
) -> Result<Passage, String> {
    let failed = |e: windows::core::Error| format!("UI Automation failed (0x{:08X})", e.code().0);
    let until = Instant::now() + quest.limit;
    questions.limit(ANSWER_LIMIT);
    // Else the view would get the keyboard focus first, and its window the front.
    questions.focus_first(false);
    let across = quest.goes_across();
    let mut looked_at: Vec<Looked> = Vec::new();
    loop {
        if let Some(wrong) = looked_at.last() {
            // The others are where they were told only when this one is where it was.
            wrong.view.go_back_to(wrong.stood);
        }
        // A page that was not asked before tells some of its parts late.
        let all_told = tells_all_from(quest.hwnd).is_none_or(|from| Instant::now() >= from);
        let told = views_of(uia, quest.hwnd, across).map_err(failed)?;
        let is_new = |told: &Told| {
            let same = |known: &Looked| uia.CompareElements(&known.view.el, &told.el);
            let mut known = looked_at.iter();
            !known.any(|known| same(known).is_ok_and(|same| same.as_bool()))
        };
        let next = in_the_order_to_look(told, quest).into_iter().find(is_new);
        // At a place it is the innermost one, which may be among them.
        let next = next.filter(|_| all_told || quest.place.is_none());
        let Some(Told { el, rect, is_page }) = next else {
            if all_told {
                break;
            }
            if cancel.load(Ordering::Acquire) || Instant::now() >= until {
                return Ok(Passage::NotYet);
            }
            std::thread::sleep(PAUSE * 5);
            continue;
        };
        let mut view = View {
            questions,
            hwnd: quest.hwnd,
            scrolls: pattern(&el, UIA_ScrollPatternId).ok_or("a view has gone")?,
            el,
            rect,
            across,
            free: Cell::new(0),
        };
        let stood = view.at();
        let ended = match view.comes_in_sight() {
            true => view.look_through(uia, quest, pick, until, cancel),
            false => Passage::NoView,
        };
        let has_moved = ended == Passage::End;
        match ended {
            // The call says that it is this one.
            Passage::End if quest.place.is_some() => return Ok(ended),
            Passage::End | Passage::NoView => {}
            found_or_late => return Ok(found_or_late),
        }
        looked_at.push(Looked {
            view,
            is_page,
            stood,
            has_moved,
        });
    }
    // The last one stays at its end. A page may get longer now that it has come there.
    let mut moved = looked_at.iter().rev().filter(|looked| looked.has_moved);
    let page = moved.clone().find(|looked| looked.is_page);
    let Some(last) = page.or_else(|| moved.next()) else {
        return Ok(Passage::NoView);
    };
    last.view
        .go_back_to(if quest.goes_back() { 0.0 } else { 100.0 });
    Ok(Passage::End)
}

/// The views that lie at the place the call names, the innermost first. Without a place those in
/// the middle of the window, and then the others, the largest first.
///
/// The lists of Windows itself are not among them: they know all their entries, so there is
/// nothing to look through, and asking them for all that they show takes seconds.
unsafe fn in_the_order_to_look(mut views: Vec<Told>, quest: &Quest) -> Vec<Told> {
    views.retain(|view| {
        let told_by = view.el.CachedFrameworkId().map(|id| id.to_string());
        let is_classic = matches!(told_by.as_deref(), Ok("Win32" | "WinForm" | ""));
        !is_classic && (quest.with_page || !view.is_page)
    });
    let (x, y) = quest.place.unwrap_or_else(|| {
        crate::dpi::get_window_info(quest.hwnd).map_or((0, 0), |w| w.rect.center())
    });
    let (mut there, mut others): (Vec<_>, Vec<_>) =
        views.into_iter().partition(|view| view.rect.contains(x, y));
    if quest.place.is_none() {
        others.reverse();
        there.append(&mut others);
    }
    there
}

impl View<'_> {
    /// Whether only a part of a control in it can be seen, or nothing.
    pub fn cuts_off(&self, control: Rect) -> bool {
        let window = crate::dpi::get_window_info(self.hwnd).map(|window| window.rect);
        let shown = window.and_then(|window| self.rect.intersection(window));
        shown.is_none_or(|shown| shown.intersection(control) != Some(control))
    }

    /// How many pixels a control in it is from its middle, along the way it moves.
    fn beside_its_middle(&self, control: Rect) -> i32 {
        let (control, middle) = (control.center(), self.rect.center());
        match self.across {
            true => control.0 - middle.0,
            false => control.1 - middle.1,
        }
    }

    /// The same in parts of its length.
    pub fn to_its_middle(&self, control: Rect) -> f64 {
        f64::from(self.beside_its_middle(control).abs()) / f64::from(self.length().max(1))
    }

    /// Move it until a control in it is in its middle, or as far as that goes. False when it has
    /// not moved.
    pub fn brings_to_its_middle(&self, control: Rect) -> bool {
        self.moves_by(self.beside_its_middle(control))
    }

    /// Move it by so many pixels. False when it has not moved.
    pub fn moves_by(&self, pixels: i32) -> bool {
        self.go(pixels, &AtomicBool::new(false)) != 0
    }

    fn look_through(
        &self,
        uia: &IUIAutomation,
        quest: &Quest,
        pick: Pick,
        until: Instant,
        cancel: &AtomicBool,
    ) -> Passage {
        let time_is_up = || cancel.load(Ordering::Acquire) || Instant::now() >= until;
        let found = |el| Passage::Found(Box::new(el));
        // SAFETY: on the thread that made `uia`, as for the caller.
        if let Some(ended) = unsafe { self.follow(uia, quest, pick, until, cancel) } {
            return ended;
        }
        let mut seen = self.shown();
        // A program that knows where it is can go there at once.
        // SAFETY: as above.
        if let Err(el) = unsafe { self.go_right_to_it(uia, &quest.text, pick, &mut seen, cancel) } {
            return found(*el);
        }
        let back = quest.goes_back();
        let mut seek = Seek::new(&quest.text, self.length(), back, quest.either_way);
        let (mut moved, mut has_moved, mut has_asked) = (0, false, false);
        loop {
            if let Some(el) = self.choose(&seen, pick) {
                return found(el);
            }
            // Asking for one name after the other is quicker than to show all entries.
            if seek.is_walking() && !std::mem::replace(&mut has_asked, true) {
                // SAFETY: as above.
                let ended =
                    unsafe { self.ask_for_names(uia, quest, pick, &mut seen, until, cancel) };
                tracing::debug!("the names have led to {ended:?}");
                if let Some(ended) = ended {
                    return ended;
                }
            }
            if time_is_up() {
                return Passage::NotYet;
            }
            let by = match seek.next(Row::all_of(&seen, self.across), moved) {
                Step::By(by) => by,
                Step::End if has_moved || self.is_at_the_end(back) => return Passage::End,
                Step::End => return Passage::NoView,
            };
            let length = self.content();
            moved = self.go(by, cancel);
            while moved == 0 && !self.is_answering() {
                if !self.answers_again(until, cancel) {
                    return Passage::NoAnswer;
                }
                // It may have moved before it stopped.
                seen = self.shown();
                if let Some(el) = self.choose(&seen, pick) {
                    return found(el);
                }
                moved = self.go(by, cancel);
            }
            if moved == 0 && has_moved && self.gets_longer(length, cancel) {
                moved = self.go(by, cancel);
            }
            if moved != 0 {
                has_moved = true;
                seen = self.when_new_ones_are_there(&seen, cancel);
            }
            tracing::debug!("view moved by {moved} of {by}, shows {}", seen.len());
        }
    }

    /// A list can lie in a part of a page that is out of sight, and tells nothing there. False when
    /// it cannot be brought into view.
    fn comes_in_sight(&mut self) -> bool {
        let Some(window) = crate::dpi::get_window_info(self.hwnd) else {
            return false;
        };
        let is_seen = |rect: Rect| {
            let part = rect.intersection(window.rect).map_or(0, |part| part.area());
            part * 2 >= rect.area().min(window.rect.area() / 2)
        };
        if is_seen(self.rect) {
            return true;
        }
        let until = Instant::now() + MOVES_WITHIN;
        // SAFETY: asks the program; a view that is gone is an error.
        unsafe { show(&self.el) };
        // A page glides there, and tells of it a moment later.
        while Instant::now() < until {
            std::thread::sleep(PAUSE * 5);
            // SAFETY: as above.
            let Ok(at) = (unsafe { self.el.CurrentBoundingRectangle() }) else {
                return false;
            };
            let at = Rect::new(at.left, at.top, at.right, at.bottom);
            if at == std::mem::replace(&mut self.rect, at) && is_seen(at) {
                return true;
            }
        }
        false
    }

    fn is_answering(&self) -> bool {
        is_window_answering(self.hwnd, Duration::from_millis(100))
    }

    /// Wait for a program that has stopped answering.
    fn answers_again(&self, until: Instant, cancel: &AtomicBool) -> bool {
        let until = until.min(Instant::now() + ANSWERS_AGAIN);
        while !self.is_answering() {
            if cancel.load(Ordering::Acquire) || Instant::now() >= until {
                return false;
            }
            std::thread::sleep(PAUSE);
        }
        true
    }

    /// How long it is, in pixels along the way it moves.
    fn length(&self) -> i32 {
        match self.across {
            true => self.rect.width(),
            false => self.rect.height(),
        }
    }

    /// How long all of it is, in the same pixels.
    fn content(&self) -> f64 {
        // SAFETY: asks the program; a view that is gone is an error.
        let part = unsafe {
            match self.across {
                true => self.scrolls.CurrentHorizontalViewSize(),
                false => self.scrolls.CurrentVerticalViewSize(),
            }
        };
        let part = part.unwrap_or(100.0).clamp(0.000_1, 100.0);
        f64::from(self.length()) * 100.0 / part
    }

    /// Where it stands, in percent of the way it can go.
    fn at(&self) -> f64 {
        // SAFETY: as above.
        let at = unsafe {
            match self.across {
                true => self.scrolls.CurrentHorizontalScrollPercent(),
                false => self.scrolls.CurrentVerticalScrollPercent(),
            }
        };
        at.unwrap_or(0.0).clamp(0.0, 100.0)
    }

    fn is_at_the_end(&self, back: bool) -> bool {
        match back {
            true => self.at() <= 0.1,
            false => self.at() >= 99.9,
        }
    }

    fn go_to(&self, percent: f64) -> bool {
        // SAFETY: as above.
        unsafe {
            // A page takes "not in this direction" for its beginning there.
            let stays = |at: windows::core::Result<f64>| {
                let at = at.ok().filter(|_| is_page(self.hwnd));
                at.unwrap_or(UIA_ScrollPatternNoScroll)
            };
            let (h, v) = match self.across {
                true => (percent, stays(self.scrolls.CurrentVerticalScrollPercent())),
                false => (
                    stays(self.scrolls.CurrentHorizontalScrollPercent()),
                    percent,
                ),
            };
            self.scrolls.SetScrollPercent(h, v).is_ok()
        }
    }

    /// Whether it says that it has gone away from there. Some programs move it only when they draw
    /// the next time.
    fn has_moved_from(&self, at: f64) -> bool {
        let until = Instant::now() + MOVES_WITHIN;
        while self.at() == at {
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(PAUSE);
        }
        true
    }

    /// Go to a place where it was before. False when it is there.
    fn go_back_to(&self, percent: f64) -> bool {
        let at = self.at();
        // Within a pixel of most views.
        (at - percent).abs() > 0.001 && self.go_to(percent) && self.has_moved_from(at)
    }

    /// Move it by so many pixels. Returns how far it has gone, 0 when it did not move.
    fn go(&self, by: i32, cancel: &AtomicBool) -> i32 {
        let way = || self.content() - f64::from(self.length());
        let (at, long) = (self.at(), way());
        if long < 1.0 {
            return 0;
        }
        let to = (at + f64::from(by) / long * 100.0).clamp(0.0, 100.0);
        if to == at || !self.go_to(to) {
            return 0;
        }
        let says_so = || !cancel.load(Ordering::Acquire) && self.has_moved_from(at);
        if !says_so() {
            // A page in which a list has just got longer may say nothing of it until the next time.
            let a_little = f64::from(by.signum()) * 200.0 / long;
            if !self.go_to((to - a_little).clamp(0.0, 100.0)) || !says_so() {
                return 0;
            }
        }
        // A list can have got longer meanwhile.
        let moved = (self.at() * way() - at * long) / 100.0;
        // Less than a pixel is a movement, too.
        moved.round() as i32 + i32::from(moved.abs() < 0.5) * by.signum()
    }

    /// Whether a list that has come to its end gets more entries, as many pages do.
    fn gets_longer(&self, length: f64, cancel: &AtomicBool) -> bool {
        let within = match is_page(self.hwnd) {
            true => PAGE_LOADS_MORE,
            false => LOADS_MORE,
        };
        let until = Instant::now() + within;
        while Instant::now() < until && !cancel.load(Ordering::Acquire) {
            if self.content() > length * 1.001 {
                return true;
            }
            std::thread::sleep(PAUSE * 4);
        }
        false
    }

    /// The controls in it that can be seen, at least in part. `None` while the program is
    /// making others.
    fn controls(&self) -> Option<Vec<ElementNode>> {
        // SAFETY: on the thread of the questions.
        let all = unsafe { self.told(self.questions.wanted()) }?;
        let is_shown = |el: &ElementNode| el.rect.is_valid() && el.rect.intersects(&self.rect);
        Some(all.into_iter().filter(is_shown).collect())
    }

    /// The controls in it that this question is about, in the order in which they are told.
    unsafe fn told(&self, question: &IUIAutomationCondition) -> Option<Vec<ElementNode>> {
        let details = &self.questions.details;
        let all = self
            .el
            .FindAllBuildCache(TreeScope_Descendants, question, details)
            .ok()?;
        (0..all.Length().ok()?)
            .map(|n| describe(&all.GetElement(n).ok()?, Some(self.hwnd)))
            .collect()
    }

    fn shown(&self) -> Vec<ElementNode> {
        self.when_new_ones_are_there(&[], &AtomicBool::new(false))
    }

    /// What can be seen after it was moved: when it is not what was there before, fills the
    /// view, and stays as it is.
    fn when_new_ones_are_there(
        &self,
        before: &[ElementNode],
        cancel: &AtomicBool,
    ) -> Vec<ElementNode> {
        let started = Instant::now();
        let mut last: Option<Vec<ElementNode>> = None;
        loop {
            let looked = Instant::now();
            let now = self.controls();
            let took = looked.elapsed();
            let is_new = now
                .as_ref()
                .is_some_and(|now| !now.is_empty() && !is_the_same(now, before));
            if let Some(now) = now.filter(|_| is_new) {
                // A program that takes its time to answer has drawn everything meanwhile.
                let stays =
                    took >= PAUSE * 4 || last.as_ref().is_some_and(|last| is_the_same(last, &now));
                let waited = started.elapsed();
                let free = self.free_at_the_ends(&now);
                if stays && (free <= self.free.get() || waited >= BRINGS_THEM / 2) {
                    self.free.set(self.free.get().max(free));
                    return now;
                }
                last = Some(now);
            }
            if started.elapsed() >= BRINGS_THEM || cancel.load(Ordering::Acquire) {
                return last.unwrap_or_else(|| before.to_vec());
            }
            std::thread::sleep(PAUSE);
        }
    }

    /// How many pixels the entries leave free at one end of the view, where a whole one has room.
    /// A page draws the new ones a moment after it has moved.
    fn free_at_the_ends(&self, controls: &[ElementNode]) -> i32 {
        let rows = Row::all_of(controls, self.across);
        let (begin, end) = match self.across {
            true => (self.rect.left, self.rect.right),
            false => (self.rect.top, self.rect.bottom),
        };
        let highest = rows.iter().map(|r| r.to - r.from).max().unwrap_or(0);
        let first = rows.iter().map(|r| r.from).min().unwrap_or(end);
        let last = rows.iter().map(|r| r.to).max().unwrap_or(begin);
        let free = (first - begin).max(end - last);
        free * i32::from(free > highest + highest / 2)
    }

    /// The control that is chosen among those whose middle can be seen.
    fn choose(&self, controls: &[ElementNode], pick: Pick) -> Option<ElementNode> {
        let reachable = |el: &&ElementNode| {
            let (x, y) = el.rect.center();
            self.rect.contains(x, y)
        };
        let shown: Vec<ElementNode> = controls.iter().filter(reachable).cloned().collect();
        let n = pick(&shown)?;
        shown.into_iter().nth(n)
    }

    /// Go through a page that tells all of its entries, also those that are out of sight: nothing has
    /// to be shown to know what is there. Its end may bring more of them. `None` when it tells only
    /// a part, as most programs do.
    unsafe fn follow(
        &self,
        uia: &IUIAutomation,
        quest: &Quest,
        pick: Pick,
        until: Instant,
        cancel: &AtomicBool,
    ) -> Option<Passage> {
        if !is_page(self.hwnd) {
            return None;
        }
        let questions = self.questions;
        let any = uia.CreateOrCondition(questions.wanted(), questions.out_of_sight());
        let any = any.ok()?;
        let mut tries = 3;
        while Instant::now() < until && !cancel.load(Ordering::Acquire) {
            let all = self.told(&any)?;
            let chosen = pick(&all).filter(|_| tries > 0);
            let to = match chosen {
                Some(n) => n,
                None => self.last_one(&all, quest.goes_back())?,
            };
            let before = self.shown();
            let entries = self.el.FindAll(TreeScope_Descendants, &any).ok()?;
            if !show(&entries.GetElement(to as i32).ok()?) {
                return None;
            }
            if chosen.is_some() {
                tries -= 1;
                let seen = self.when_new_ones_are_there(&before, cancel);
                if let Some(el) = self.choose(&seen, pick) {
                    return Some(Passage::Found(Box::new(el)));
                }
            } else if !self.gets_more(&any, all.len(), cancel) {
                return Some(Passage::End);
            }
        }
        Some(Passage::NotYet)
    }

    /// The last of these entries along the way. `None` when they do not reach to the end of what is
    /// in the view, or leave much out: the others are only made when they are shown.
    fn last_one(&self, all: &[ElementNode], back: bool) -> Option<usize> {
        let (length, begin) = match self.across {
            true => (self.length(), self.rect.left),
            false => (self.length(), self.rect.top),
        };
        // As if it went down.
        let along = |el: &ElementNode| {
            let (from, to) = match self.across {
                true => (el.rect.left - begin, el.rect.right - begin),
                false => (el.rect.top - begin, el.rect.bottom - begin),
            };
            if back {
                (length - to, length - from)
            } else {
                (from, to)
            }
        };
        let at = if back { 100.0 - self.at() } else { self.at() };
        let ahead = (self.content() - f64::from(length)) * (100.0 - at) / 100.0;
        let places: Vec<(i32, i32)> = all.iter().map(along).collect();
        last_without_a_gap(&places, length, length + ahead as i32)
    }

    /// Whether more entries come now that the last one of `there` was shown.
    unsafe fn gets_more(
        &self,
        any: &IUIAutomationCondition,
        there: usize,
        cancel: &AtomicBool,
    ) -> bool {
        let until = Instant::now() + PAGE_LOADS_MORE;
        while Instant::now() < until && !cancel.load(Ordering::Acquire) {
            std::thread::sleep(PAUSE * 5);
            let now = self.el.FindAll(TreeScope_Descendants, any);
            if now
                .and_then(|now| now.Length())
                .is_ok_and(|now| now as usize > there)
            {
                return true;
            }
        }
        false
    }

    /// Ask the program to go right to an entry that it knows. The control that `pick` chooses
    /// there is the error. Without one the view stands where it was, and `seen` is what it
    /// shows: an entry that has passed on the way there was not looked at.
    unsafe fn go_right_to_it(
        &self,
        uia: &IUIAutomation,
        text: &str,
        pick: Pick,
        seen: &mut Vec<ElementNode>,
        cancel: &AtomicBool,
    ) -> Result<(), Box<ElementNode>> {
        /// The program may only guess where an entry is that it has not made yet.
        const TRIES: usize = 3;
        let stood = self.at();
        let mut look = |has_moved: bool| {
            if !has_moved {
                return Ok(());
            }
            *seen = self.when_new_ones_are_there(seen, cancel);
            let el = self.choose(seen, pick);
            el.map_or(Ok(()), |el| Err(Box::new(el)))
        };
        let exact = self.entries().and_then(|entries| {
            let name = VARIANT::from(text);
            entries
                .FindItemByProperty(None, UIA_NamePropertyId, &name)
                .ok()
        });
        look(exact.is_some_and(|entry| show(&entry)))?;
        for _ in 0..TRIES {
            // The program tells it although it cannot be seen, and says where it is.
            let Some(by) = self.way_to(uia, text, pick) else {
                break;
            };
            let has_moved = self.go(by, cancel) != 0;
            look(has_moved)?;
            if !has_moved {
                break;
            }
        }
        self.show_again(stood, seen, cancel);
        Ok(())
    }

    /// How far it is to a control that cannot be seen, and that `pick` chooses.
    unsafe fn way_to(&self, uia: &IUIAutomation, text: &str, pick: Pick) -> Option<i32> {
        let all = self.known(uia, text)?.into_iter();
        let is_far = |el: &ElementNode| el.rect.is_valid() && !el.rect.intersects(&self.rect);
        let far: Vec<ElementNode> = all.filter(is_far).collect();
        let there = far.get(pick(&far)?)?;
        let ((x, y), (mx, my)) = (there.rect.center(), self.rect.center());
        Some(if self.across { x - mx } else { y - my })
    }

    fn show_again(&self, stood: f64, seen: &mut Vec<ElementNode>, cancel: &AtomicBool) {
        if self.go_back_to(stood) {
            *seen = self.when_new_ones_are_there(seen, cancel);
        }
    }

    /// All controls in it that say `text`, whether they can be seen or not.
    unsafe fn known(&self, uia: &IUIAutomation, text: &str) -> Option<Vec<ElementNode>> {
        let questions = self.questions;
        let any = uia.CreateOrCondition(questions.wanted(), questions.out_of_sight());
        let named = Questions::only(uia, &any.ok()?, text).ok()?;
        let all = self
            .el
            .FindAllBuildCache(TreeScope_Descendants, &named, &questions.details)
            .ok()?;
        let count = all.Length().ok()?;
        let told = (0..count).filter_map(|n| describe(&all.GetElement(n).ok()?, Some(self.hwnd)));
        Some(told.collect())
    }

    /// A list that makes only the entries that can be seen knows the names of the others as well.
    /// A page does not, although it says that it can be asked.
    unsafe fn entries(&self) -> Option<IUIAutomationItemContainerPattern> {
        match is_page(self.hwnd) {
            true => None,
            false => pattern(&self.el, UIA_ItemContainerPatternId),
        }
    }

    /// Ask the list for the names of its entries, and go to the first one that says what is
    /// wanted. `None` when that has not decided anything: the view stands where it was then, and
    /// `seen` is what it shows.
    unsafe fn ask_for_names(
        &self,
        uia: &IUIAutomation,
        quest: &Quest,
        pick: Pick,
        seen: &mut Vec<ElementNode>,
        until: Instant,
        cancel: &AtomicBool,
    ) -> Option<Passage> {
        let entries = self.entries()?;
        let (stood, back) = (self.at(), quest.goes_back());
        let ask = |from, until| self.next_named(&entries, &quest.text, from, until, cancel);
        // What can be in an entry besides its name is only found by looking.
        let for_names = Instant::now() + until.saturating_duration_since(Instant::now()) / 3;
        // Those before the first one that can be seen lie the other way.
        let here = self.first_shown(uia).filter(|_| !back);
        let is_first = here.is_none() || self.is_at_the_end(true);
        let mut named = ask(here, for_names);
        if matches!(named, Named::Nobody) && quest.either_way && !is_first {
            named = ask(None, for_names);
        }
        if let Named::NotYet(last) = &named {
            // Too many of them to look at each one.
            if !back && names_say_all(seen) {
                named = ask(last.clone(), until);
                match &named {
                    Named::NotYet(Some(last)) => {
                        show(last);
                        return Some(Passage::NotYet);
                    }
                    Named::Nobody => {
                        self.go_to(100.0);
                        return Some(Passage::End);
                    }
                    _ => {}
                }
            }
        }
        let Named::Says(entry) = named else {
            return None;
        };
        if !show(&entry) {
            return None;
        }
        let is_on_the_way = match back {
            true => self.at() <= stood,
            false => self.at() >= stood,
        };
        *seen = self.when_new_ones_are_there(seen, cancel);
        let chosen = self.choose(seen, pick);
        match chosen.filter(|_| is_on_the_way || quest.either_way) {
            Some(el) => Some(Passage::Found(Box::new(el))),
            None => {
                // Something else says it, too, and what is wanted may stand before that.
                self.show_again(stood, seen, cancel);
                None
            }
        }
    }

    /// The first entry that can be seen, to ask for those behind it.
    unsafe fn first_shown(&self, uia: &IUIAutomation) -> Option<IUIAutomationElement> {
        let is = |property, value: VARIANT| uia.CreatePropertyCondition(property, &value).ok();
        let kinds = [UIA_ListItemControlTypeId, UIA_DataItemControlTypeId];
        let kinds = kinds.map(|kind| is(UIA_ControlTypePropertyId, VARIANT::from(kind.0)));
        let kinds = uia.CreateOrConditionFromNativeArray(&kinds).ok()?;
        let shown = is(UIA_IsOffscreenPropertyId, VARIANT::from(false))?;
        let entry = uia.CreateAndCondition(&shown, &kinds).ok()?;
        self.el.FindFirst(TreeScope_Children, &entry).ok()
    }

    /// The first entry behind `from` with `text` in its name.
    unsafe fn next_named(
        &self,
        entries: &IUIAutomationItemContainerPattern,
        text: &str,
        from: Option<IUIAutomationElement>,
        until: Instant,
        cancel: &AtomicBool,
    ) -> Named {
        let (text, any) = (text.to_lowercase(), UIA_PROPERTY_ID(0));
        let mut last = from;
        while Instant::now() < until && !cancel.load(Ordering::Acquire) {
            let next = entries.FindItemByProperty(last.as_ref(), any, &VARIANT::default());
            let Ok(entry) = next else {
                return Named::Nobody;
            };
            let name = entry.CurrentName().unwrap_or_default().to_string();
            if name.to_lowercase().contains(&text) {
                return Named::Says(entry);
            }
            last = Some(entry);
        }
        Named::NotYet(last)
    }
}

/// Whether the entries of a list say everything that is in them by their names.
fn names_say_all(controls: &[ElementNode]) -> bool {
    let is_entry = |el: &&ElementNode| matches!(el.control_type.as_str(), "ListItem" | "DataItem");
    let (entries, parts): (Vec<_>, Vec<_>) = controls.iter().partition(is_entry);
    let is_said = |part: &&ElementNode| {
        let (x, y) = part.rect.center();
        let mut around = entries.iter().filter(|entry| entry.rect.contains(x, y));
        around.all(|entry| entry.name.contains(&part.name))
    };
    !entries.is_empty() && parts.iter().all(is_said)
}

/// The last one of these places along a way, when nothing is left out between `from`, where the view
/// ends that is `from` long, and `end`.
fn last_without_a_gap(places: &[(i32, i32)], from: i32, end: i32) -> Option<usize> {
    // What is longer has other things in it, which it may tell nothing of.
    let most = from / 2;
    let mut ahead: Vec<(i32, i32, usize)> = (0..)
        .zip(places)
        .filter(|(_, (a, b))| b > a && b - a <= most)
        .map(|(n, (a, b))| (*a, *b, n))
        .collect();
    ahead.sort_unstable();
    let (mut reached, mut last) = (from, None);
    for (a, b, n) in ahead {
        if a - reached > most {
            return None;
        }
        if b >= reached || last.is_none() {
            (reached, last) = (reached.max(b), Some(n));
        }
    }
    last.filter(|_| end - reached <= most)
}

/// Bring an entry into view. One that has not been made yet has to be made first.
unsafe fn show(entry: &IUIAutomationElement) -> bool {
    if let Some(virtual_one) =
        pattern::<IUIAutomationVirtualizedItemPattern>(entry, UIA_VirtualizedItemPatternId)
    {
        let _ = virtual_one.Realize();
    }
    let scrolls = pattern::<IUIAutomationScrollItemPattern>(entry, UIA_ScrollItemPatternId);
    scrolls.is_some_and(|scrolls| scrolls.ScrollIntoView().is_ok())
}

/// Whether two looks have seen the same at the same places.
fn is_the_same(a: &[ElementNode], b: &[ElementNode]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.rect == b.rect && a.name == b.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list that makes only the entries that can be seen was taken for one that has no others.
    #[test]
    fn a_page_tells_all_of_its_entries_or_not() {
        let rows = |from: i32, to: i32| (from..to).map(|n| (n * 24, n * 24 + 20));
        let all: Vec<_> = rows(0, 100).collect();
        assert_eq!(last_without_a_gap(&all, 240, 2_400), Some(99));
        // The page has got longer, and has not told how long it is now.
        assert_eq!(last_without_a_gap(&all, 240, 1_200), Some(99));
        let some: Vec<_> = rows(0, 12).collect();
        assert_eq!(last_without_a_gap(&some, 240, 2_400), None);
        assert_eq!(last_without_a_gap(&some, 240, 288), Some(11));
        let gap: Vec<_> = rows(0, 12).chain(rows(90, 100)).collect();
        assert_eq!(last_without_a_gap(&gap, 240, 2_400), None);
        // A part of the page that says nothing of what is in it.
        let part: Vec<_> = rows(0, 12).chain([(300, 2_400)]).collect();
        assert_eq!(last_without_a_gap(&part, 240, 2_400), None);
        assert_eq!(last_without_a_gap(&[], 240, 240), None);
    }

    /// In a list with other things in its entries than their names, asking for the names finds
    /// not everything.
    #[test]
    fn the_names_of_entries_say_all_or_not() {
        let control = |name: &str, kind: &str, left: i32, top: i32| ElementNode {
            name: name.into(),
            control_type: kind.into(),
            rect: Rect::new(left, top, left + 100, top + 20),
            ..ElementNode::default()
        };
        let mut list = vec![
            control("Name", "Text", 0, 0),
            control("Order 1 of March", "ListItem", 0, 20),
            control("Order 1", "Text", 0, 20),
            control("Order 2 of March", "ListItem", 0, 40),
            control("", "Text", 0, 40),
        ];
        assert!(names_say_all(&list));
        list.push(control("Refund", "Button", 10, 40));
        assert!(!names_say_all(&list));
        assert!(!names_say_all(&list[..1]), "there are no entries");
    }
}
