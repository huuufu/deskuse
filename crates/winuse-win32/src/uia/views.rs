//! Looks through the parts of a window that scroll, by asking their program to move them. That is
//! exact, needs neither the pointer nor the front, and goes on as soon as the program is ready.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::VARIANT;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::*;
use winuse_common::{ElementNode, Rect};

use super::collect::{describe, Questions};
use super::{pattern, Passage, Quest};
use crate::page::is_page;
use crate::seek::{Row, Seek, Step};

/// How long one question about a view may take.
const ANSWER_LIMIT: Duration = Duration::from_millis(1_200);
/// How long a program may take to bring new entries.
const BRINGS_THEM: Duration = Duration::from_millis(400);
/// It has done so when nothing changes any more for this long.
const PAUSE: Duration = Duration::from_millis(8);
/// How long a list that gets its entries from somewhere else may take for more of them.
const LOADS_MORE: Duration = Duration::from_millis(700);

/// Chooses one of several controls by its position in the list.
type Pick<'a> = &'a dyn Fn(&[ElementNode]) -> Option<usize>;

/// A part of a window that scrolls.
struct View<'a> {
    questions: &'a Questions,
    hwnd: isize,
    el: IUIAutomationElement,
    scrolls: IUIAutomationScrollPattern,
    rect: Rect,
    across: bool,
}

/// All parts of a window that scroll in this direction, with their places, the smallest first.
pub(super) unsafe fn views_of(
    uia: &IUIAutomation,
    hwnd: isize,
    across: bool,
) -> windows::core::Result<Vec<(IUIAutomationElement, Rect)>> {
    let property = match across {
        true => UIA_ScrollHorizontallyScrollablePropertyId,
        false => UIA_ScrollVerticallyScrollablePropertyId,
    };
    let root = uia.ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void))?;
    let scrolls = uia.CreatePropertyCondition(property, &VARIANT::from(true))?;
    let known = uia.CreateCacheRequest()?;
    known.AddProperty(UIA_BoundingRectanglePropertyId)?;
    known.AddProperty(UIA_FrameworkIdPropertyId)?;
    let all = root.FindAllBuildCache(TreeScope_Subtree, &scrolls, &known)?;
    let mut views = Vec::new();
    for n in 0..all.Length()? {
        let el = all.GetElement(n)?;
        let at = el.CachedBoundingRectangle()?;
        let at = Rect::new(at.left, at.top, at.right, at.bottom);
        if at.is_valid() {
            views.push((el, at));
        }
    }
    views.sort_by_key(|(_, at)| at.area());
    Ok(views)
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
    let across = matches!(quest.direction.as_str(), "left" | "right");
    let all = views_of(uia, quest.hwnd, across).map_err(failed)?;
    let mut views: Vec<View> = in_the_order_to_look(all, quest)
        .into_iter()
        .filter_map(|(el, rect)| {
            Some(View {
                questions,
                hwnd: quest.hwnd,
                scrolls: pattern(&el, UIA_ScrollPatternId)?,
                el,
                rect,
                across,
            })
        })
        .collect();
    let mut has_moved = false;
    let count = views.len();
    for (n, view) in views.drain(..).enumerate() {
        let began = view.at();
        match view.look_through(uia, quest, pick, until, cancel) {
            Passage::End => has_moved = true,
            Passage::NoView => {}
            found_or_late => return Ok(found_or_late),
        }
        if n + 1 < count {
            // It was the wrong one.
            view.go_to(began);
        }
    }
    Ok(match has_moved {
        true => Passage::End,
        false => Passage::NoView,
    })
}

/// The views that lie at the place the call names, the innermost first. Without a place those in
/// the middle of the window, and then the others, the largest first.
///
/// The lists of Windows itself are not among them: they know all their entries, so there is
/// nothing to look through, and asking them for all that they show takes seconds.
unsafe fn in_the_order_to_look(
    mut views: Vec<(IUIAutomationElement, Rect)>,
    quest: &Quest,
) -> Vec<(IUIAutomationElement, Rect)> {
    views.retain(|(el, _)| {
        let told_by = el.CachedFrameworkId().map(|id| id.to_string());
        !matches!(told_by.as_deref(), Ok("Win32" | "WinForm" | ""))
    });
    let (x, y) = quest.place.unwrap_or_else(|| {
        crate::dpi::get_window_info(quest.hwnd).map_or((0, 0), |w| w.rect.center())
    });
    let (mut there, mut others): (Vec<_>, Vec<_>) =
        views.into_iter().partition(|(_, at)| at.contains(x, y));
    if quest.place.is_none() {
        others.reverse();
        there.append(&mut others);
    }
    there
}

impl View<'_> {
    fn look_through(
        &self,
        uia: &IUIAutomation,
        quest: &Quest,
        pick: Pick,
        until: Instant,
        cancel: &AtomicBool,
    ) -> Passage {
        let time_is_up = || cancel.load(Ordering::Acquire) || Instant::now() >= until;
        let mut seen = self.shown();
        // A program that knows where it is can go there at once.
        // SAFETY: on the thread that made `uia`, as for the caller.
        if unsafe { self.bring(uia, &quest.text, pick, cancel) } {
            seen = self.when_new_ones_are_there(&seen, cancel);
        }
        let back = matches!(quest.direction.as_str(), "up" | "left");
        let mut seek = Seek::new(&quest.text, self.length(), back, quest.either_way);
        let (mut moved, mut has_moved, mut has_asked) = (0, false, false);
        loop {
            if let Some(found) = self.choose(&seen, pick) {
                return Passage::Found(Box::new(found));
            }
            // Asking for one name after the other is quicker than to show all entries.
            if seek.is_walking() && !std::mem::replace(&mut has_asked, true) {
                // SAFETY: as above.
                if unsafe { self.bring_by_a_part(&quest.text, until, cancel) } {
                    has_moved = true;
                    seen = self.when_new_ones_are_there(&seen, cancel);
                    if let Some(found) = self.choose(&seen, pick) {
                        return Passage::Found(Box::new(found));
                    }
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

    /// Move it by so many pixels. Returns how far it has gone, 0 when it did not move.
    fn go(&self, by: i32, cancel: &AtomicBool) -> i32 {
        let way = self.content() - f64::from(self.length());
        let at = self.at();
        if way < 1.0 {
            return 0;
        }
        let to = (at + f64::from(by) / way * 100.0).clamp(0.0, 100.0);
        if to == at || !self.go_to(to) {
            return 0;
        }
        // Some programs move it only when they draw the next time.
        let until = Instant::now() + BRINGS_THEM;
        while self.at() == at {
            if cancel.load(Ordering::Acquire) || Instant::now() >= until {
                return 0;
            }
            std::thread::sleep(PAUSE);
        }
        let moved = (self.at() - at) / 100.0 * way;
        // Less than a pixel is a movement, too.
        moved.round() as i32 + i32::from(moved.abs() < 0.5) * by.signum()
    }

    /// Whether a list that has come to its end gets more entries, as many pages do.
    fn gets_longer(&self, length: f64, cancel: &AtomicBool) -> bool {
        let until = Instant::now() + LOADS_MORE;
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
        let (all, details) = (self.questions.wanted(), &self.questions.details);
        // SAFETY: asks the program; the answer is complete.
        let found = unsafe {
            let all = self
                .el
                .FindAllBuildCache(TreeScope_Descendants, all, details)
                .ok()?;
            (0..all.Length().ok()?)
                .map(|n| describe(&all.GetElement(n).ok()?, Some(self.hwnd)))
                .collect::<Option<Vec<_>>>()?
        };
        let is_shown = |el: &ElementNode| el.rect.is_valid() && el.rect.intersects(&self.rect);
        Some(found.into_iter().filter(is_shown).collect())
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
                if stays && (self.is_filled(&now) || waited >= BRINGS_THEM / 2) {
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

    /// Whether the entries reach to the end of the view. A page draws the new ones a moment after
    /// it has moved.
    fn is_filled(&self, controls: &[ElementNode]) -> bool {
        let rows = Row::all_of(controls, self.across);
        let (begin, end) = match self.across {
            true => (self.rect.left, self.rect.right),
            false => (self.rect.top, self.rect.bottom),
        };
        let highest = rows.iter().map(|r| r.to - r.from).max().unwrap_or(0);
        let room = highest + highest / 2;
        let first = rows.iter().map(|r| r.from).min().unwrap_or(end);
        let last = rows.iter().map(|r| r.to).max().unwrap_or(begin);
        first <= begin + room && last >= end - room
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

    /// Ask the program to go right to an entry that it knows. False when it knows none.
    unsafe fn bring(
        &self,
        uia: &IUIAutomation,
        text: &str,
        pick: Pick,
        cancel: &AtomicBool,
    ) -> bool {
        let exact = self.entries().and_then(|entries| {
            let name = VARIANT::from(text);
            entries
                .FindItemByProperty(None, UIA_NamePropertyId, &name)
                .ok()
        });
        if let Some(entry) = exact {
            return show(&entry);
        }
        // The program tells it although it cannot be seen, and says where it is.
        let Some(all) = self.known(uia, text) else {
            return false;
        };
        let far: Vec<ElementNode> = all
            .into_iter()
            .filter(|el| el.rect.is_valid() && !el.rect.intersects(&self.rect))
            .collect();
        let Some(there) = pick(&far).and_then(|n| far.get(n)) else {
            return false;
        };
        let ((x, y), (mx, my)) = (there.rect.center(), self.rect.center());
        let by = if self.across { x - mx } else { y - my };
        self.go(by, cancel) != 0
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

    /// Go to the first entry with `text` in its name.
    unsafe fn bring_by_a_part(&self, text: &str, until: Instant, cancel: &AtomicBool) -> bool {
        let Some(entries) = self.entries() else {
            return false;
        };
        let (text, any) = (text.to_lowercase(), UIA_PROPERTY_ID(0));
        let mut last: Option<IUIAutomationElement> = None;
        while Instant::now() < until && !cancel.load(Ordering::Acquire) {
            let next = entries.FindItemByProperty(last.as_ref(), any, &VARIANT::default());
            let Ok(entry) = next else {
                return false;
            };
            let name = entry.CurrentName().unwrap_or_default().to_string();
            if name.to_lowercase().contains(&text) {
                return show(&entry);
            }
            last = Some(entry);
        }
        false
    }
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
