//! The list that a field opens: whether it is open, what its entries say, and the way to one that
//! cannot be seen. Only entries of this list are told, whatever other lists the window has.
//!
//! No two kinds of programs are alike in this. A list of Windows knows all of its lines and is
//! asked with messages. Chromium tells all options of a page, but not where they are once their
//! list has been scrolled. WPF and most pages scroll when they are asked to, and may make their
//! entries only then. Qt tells of nothing but what can be seen, and its lists take only the wheel.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use windows::core::{BSTR, HRESULT, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, CB_FINDSTRINGEXACT, CB_GETDROPPEDSTATE, CB_SHOWDROPDOWN,
    SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};
use winuse_common::{ElementNode, Rect, RuntimeState, WinUseError, WinUseResult};

use super::by_place::{self, distance};
use super::collect::{describe, name_by_words, Questions};
use super::fields::said_by;
use super::lists::{ask as send, List};
use super::options::has_window_for_options;
use super::parts::find_all;
use super::told_anew::tell_places;
use super::{
    find_in_window, pattern, try_cancel_before_start, try_claim_uia_start, worker, ControlAt,
    ProbeError, UiaCommand, UIA_STATE_PENDING,
};
use crate::behind::{
    child_at, class_of, is_qt, is_wpf, let_it_take_keys, post_click, post_keys, post_wheel,
    style_of, surface_at, wait_until_read,
};
use crate::dpi::floating_popups;
use crate::page::{is_page, place_of_page};

/// How long one look at a list may take. One of WPF with some hundred entries needs its time.
pub(super) const LOOK_LIMIT: Duration = Duration::from_millis(1_500);
/// How long reading all lines of a list of Windows may take. Some have ten thousand.
const READ_LIMIT: Duration = Duration::from_secs(8);
/// How long a program may take to tell of the entries that its list shows after it was asked to
/// scroll. A page does it when it has nothing else to do.
pub(super) const TELLS_WITHIN: Duration = Duration::from_millis(900);
/// The same for a page on a PC that has something else to do.
const BUSY_FOR: Duration = Duration::from_millis(2_700);
/// How long a list may take to move with the wheel, or to close.
pub(super) const MOVES_WITHIN: Duration = Duration::from_millis(350);
/// The same for a list of Qt, which has moved when it has heard the wheel.
const QT_MOVES_WITHIN: Duration = Duration::from_millis(120);
/// The time between two looks while something is on its way.
pub(super) const PAUSE: Duration = Duration::from_millis(12);
/// How long a list of WPF may take to tell what all of its entries are called.
const NAMES_LIMIT: Duration = Duration::from_secs(5);
/// A list of Windows with more lines than this is asked for one of them first.
const MANY_LINES: usize = 300;

/// An entry of a list.
#[derive(Debug, Clone, PartialEq)]
pub struct ListEntry {
    /// Its `runtime_id` tells it from others that say the same.
    pub node: ElementNode,
    /// Its middle can be seen, so that a click reaches it.
    pub in_view: bool,
}

/// What one look at a list has seen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListLook {
    /// `None` when the field does not say.
    pub is_open: Option<bool>,
    pub entries: Vec<ListEntry>,
    /// None is missing.
    pub is_all: bool,
    /// The list has more, none of which says the text that it was asked for.
    has_more: bool,
    /// The entries are not clicked by whoever looks but taken with [`FieldList::take`]: nobody can
    /// tell where they are, or they hear no click that is only sent, or it is quicker.
    pub is_taken: bool,
}

/// What came of looking through a list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListPassed {
    /// The one that was looked for. It can be seen now.
    pub found: Option<ElementNode>,
    /// All that were seen until then.
    pub entries: Vec<ElementNode>,
    /// None is missing in `entries`.
    pub is_all: bool,
}

/// The list of one field, for as long as an entry of it is chosen.
#[derive(Debug, Clone)]
pub struct FieldList {
    /// Tells the fields apart that the thread of UI Automation remembers.
    id: u64,
    field: ControlAt,
    /// What the field is called.
    name: String,
    /// Its window stays behind others, so that no real mouse can click in it.
    is_behind: bool,
    /// A drop-down list of Windows, and the list that it opens.
    of_windows: Option<(isize, List)>,
    /// The entries that the window had before the list was opened, by their ids. Pages, and some
    /// programs, do not always say which list belongs to a field. `None` when that is not known.
    before: Option<Arc<Vec<Vec<i32>>>>,
}

/// Whether a window is a combo box of Windows that takes nothing but one of its entries.
pub(super) fn is_drop_down_list(hwnd: isize) -> bool {
    const CBS_DROPDOWNLIST: u32 = 3;
    class_of(hwnd).to_ascii_lowercase().contains("combobox")
        && style_of(hwnd) & 3 == CBS_DROPDOWNLIST
}

/// Whether a field tells of a list that is a part of it.
pub(super) unsafe fn tells_a_list(uia: &IUIAutomation, field: &IUIAutomationElement) -> bool {
    list_in(uia, field, TreeScope_Children).is_some()
}

/// Where a list is moved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum To {
    Top,
    End,
    /// Nearly as far as can be seen of it, so that nothing is passed unseen. So many entries can
    /// be seen.
    NextPage(usize),
}

/// How a list is moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Its program does it when it is asked to.
    Asked,
    /// It takes only the wheel.
    Wheel,
    /// There is nothing to scroll, and its program tells of everything.
    None,
}

/// How a list closes from which nothing is chosen.
enum Closes {
    /// It was asked to.
    WhenAsked,
    WithAKey,
    /// The page has hidden the field from UI Automation, as some do with everything but the list
    /// while that is open.
    WithItsPage,
}

/// What came of moving a list.
enum Moved {
    /// This is what it shows now.
    Yes(ListLook),
    /// It stood there already.
    WasThere,
    /// It does not move, for whatever reason.
    Refused,
}

impl FieldList {
    /// `is_behind`: the window of the field stays where it is, behind others.
    pub fn of(field: &ElementNode, is_behind: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let at = ControlAt::behind(field);
        let window = match field.native_hwnd {
            0 => child_at(at.hwnd, field.rect.center()),
            own => own,
        };
        let is_one = is_drop_down_list(window);
        let of_windows = is_one.then(|| List::of_combo_box(window)).flatten();
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            field: at,
            name: field.name.clone(),
            is_behind,
            of_windows: of_windows.map(|list| (window, list)),
            before: None,
        }
    }

    /// Whether it is a list of Windows. Messages to it never bring its window to the front.
    pub fn is_of_windows(&self) -> bool {
        self.of_windows.is_some()
    }

    /// Whether its program always tells the list as a part of the field. A page does not.
    fn is_told_with_the_field(&self) -> bool {
        self.is_of_windows() || is_qt(self.field.hwnd) || is_wpf(self.field.hwnd)
    }

    /// Close the list of another field. Qt gives every click to the list that is open, wherever it
    /// goes, and the entry at that place would be chosen.
    pub fn clear_the_way(&self, runtime: &RuntimeState) -> WinUseResult<()> {
        let window = self.field.hwnd;
        if !is_qt(window) {
            return Ok(());
        }
        for (above, _) in floating_popups(window) {
            // What it calls so closes with this key, and nothing else hears it.
            if class_of(above).contains("QWindowPopup") {
                post_keys(runtime, above, &["esc".to_string()], 1)?;
                wait_until_read(above);
            }
        }
        Ok(())
    }

    /// What the field says now, wherever it is: one that is as wide as its text has another place
    /// when it says something else. `None` when it does not tell.
    pub fn said(&self) -> Option<String> {
        let this = self.clone();
        let said = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: this runs on the thread that made `uia`.
            let field = this.itself(uia)?;
            let is_there = field.CurrentBoundingRectangle().is_ok();
            let now = match said_by(&field) {
                None if !is_there => this.made_anew(uia)?.and_then(|field| said_by(&field)),
                said => said,
            };
            Ok(now)
        });
        said.ok().flatten()
    }

    /// Look at the list before it is opened.
    pub fn look_first(&mut self) -> Result<ListLook, ProbeError> {
        let now = self.look(None, &[])?;
        let window = self.field.hwnd;
        if now.is_open != Some(true) && !self.is_told_with_the_field() {
            let ids = ask(LOOK_LIMIT, move |uia| unsafe {
                // SAFETY: this runs on the thread that made `uia`.
                let nothing_more = uia.CreateCacheRequest()?;
                let all = find_all(uia, window, &is_entry(uia)?, &nothing_more)?;
                all.iter().map(|entry| id_of(entry)).collect()
            });
            self.before = Some(Arc::new(ids?));
        }
        Ok(now)
    }

    /// Look at the list. One that makes only the entries that can be seen, or has a great many of
    /// them, is asked for `text` first. `popups` are the windows above the one with the field.
    pub fn look(&self, text: Option<&str>, popups: &[isize]) -> Result<ListLook, ProbeError> {
        if let Some((field, list)) = self.of_windows {
            let look = look_with_messages(field, list, text)?;
            return Ok(ListLook {
                is_taken: self.is_behind,
                ..look
            });
        }
        let (this, popups) = (self.clone(), popups.to_vec());
        let text = text.map(str::to_string);
        ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            this.told(uia, text.as_deref(), &popups)
        })
    }

    fn look_again(&self, text: Option<&str>) -> WinUseResult<ListLook> {
        self.look(text, &[]).map_err(does_not_answer)
    }

    /// Whether the list can have more entries than a look has seen that has not seen all of them. One
    /// of Windows finds every line that says a text by itself.
    pub fn may_go_on(&self) -> bool {
        let this = self.clone();
        self.of_windows.is_none()
            && ask(LOOK_LIMIT, move |uia| unsafe {
                // SAFETY: this runs on the thread that made `uia`.
                this.way(uia)
            }) != Ok(Way::None)
    }

    /// Look through the whole list for the entry that `is_it` accepts, and bring that into view.
    /// It ends early when more than one entry of a look fits.
    pub fn look_through(
        &self,
        runtime: &RuntimeState,
        text: &str,
        until: Instant,
        is_it: &dyn Fn(&ElementNode) -> bool,
    ) -> WinUseResult<ListPassed> {
        let mut now = self.look_again(Some(text))?;
        if let Some(done) = self.pick(&now, is_it)? {
            return Ok(done);
        }
        if self.of_windows.is_some() && !now.is_all {
            now = self.look_again(None)?;
            if let Some(done) = self.pick(&now, is_it)? {
                return Ok(done);
            }
        }
        if now.is_all || self.of_windows.is_some() {
            return Ok(ListPassed::of(&now));
        }
        let this = self.clone();
        let way = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            this.way(uia)
        });
        match way.map_err(does_not_answer)? {
            Way::None => {
                now.is_all = true;
                Ok(ListPassed::of(&now))
            }
            way => self.go_through(runtime, way, now, until, is_it),
        }
    }

    /// Look at one part of the list after the other, from its top to its end.
    fn go_through(
        &self,
        runtime: &RuntimeState,
        way: Way,
        mut now: ListLook,
        until: Instant,
        is_it: &dyn Fn(&ElementNode) -> bool,
    ) -> WinUseResult<ListPassed> {
        // WPF tells how many entries there are, and mostly what they say, without moving the list.
        let has_more = self.has_more_than(now.entries.len())?;
        if has_more == Some(false) {
            now.is_all = true;
            return Ok(ListPassed::of(&now));
        }
        if has_more == Some(true) {
            if let Some(done) = self.by_name(&now, is_it)? {
                return Ok(done);
            }
        }
        let mut passed = ListPassed::default();
        // One that does not move may have more entries, and only not hear the wheel. Qt does.
        let mut has_moved = way == Way::Asked || is_qt(self.field.hwnd);
        let mut is_sure = true;
        match self.go(runtime, way, &now, To::Top)? {
            Moved::Yes(top) => (now, has_moved) = (top, true),
            Moved::WasThere => {}
            // A page can still tell where the list stood when it was open before.
            Moved::Refused => is_sure = false,
        }
        if way == Way::Asked && has_more.is_none() {
            let view = self.view_now()?;
            let end = match self.go(runtime, way, &now, To::End)? {
                Moved::Yes(end) if !end.shows_the_same(&now) => Some(end),
                _ => None,
            };
            if let Some(end) = end {
                if let Some(done) = self.pick(&end, is_it)? {
                    return Ok(done);
                }
                let tells_all = end.entries.iter().all(|entry| now.has(entry));
                if tells_all && !self.gets_longer(view)? {
                    // It tells of all its entries, wherever it stands.
                    now.is_all = true;
                    return Ok(ListPassed::of(&now));
                }
                is_sure = match self.go(runtime, way, &end, To::Top)? {
                    Moved::Yes(top) => {
                        now = top;
                        true
                    }
                    _ => false,
                };
            }
        }
        loop {
            if let Some(done) = self.pick(&now, is_it)? {
                return Ok(done);
            }
            // When it shows nothing of what it showed before, something may lie between.
            is_sure &= passed.add(&now);
            if Instant::now() >= until {
                return Ok(passed);
            }
            let page = To::NextPage(now.shown().len());
            match self.go(runtime, way, &now, page)? {
                Moved::Yes(next) => (now, has_moved) = (next, true),
                Moved::WasThere if way == Way::Asked && self.gets_longer(self.view_now()?)? => {}
                Moved::WasThere => {
                    passed.is_all = is_sure && has_moved;
                    return Ok(passed);
                }
                Moved::Refused => return Ok(passed),
            }
        }
    }

    fn view_now(&self) -> WinUseResult<f64> {
        let this = self.clone();
        // SAFETY: as above.
        let view = ask(LOOK_LIMIT, move |uia| unsafe { this.view(uia) });
        view.map_err(does_not_answer)
    }

    /// Whether a list that has come to its end gets more entries, as those of some pages do. So much
    /// of it could be seen `before` it was there.
    fn gets_longer(&self, before: f64) -> WinUseResult<bool> {
        /// They can come from another computer.
        const COMES_WITHIN: Duration = Duration::from_millis(900);
        let asked = Instant::now();
        loop {
            self.tell_places();
            if self.view_now()? < before * 0.999 {
                return Ok(true);
            }
            if asked.elapsed() >= COMES_WITHIN {
                return Ok(false);
            }
            std::thread::sleep(PAUSE * 4);
        }
    }

    /// Whether a list that makes only some of its entries has more than so many. `None` when it
    /// cannot be asked that.
    fn has_more_than(&self, count: usize) -> WinUseResult<Option<bool>> {
        let this = self.clone();
        let names = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            this.names(uia, count)
        });
        let names = names.map_err(does_not_answer)?;
        Ok(names.map(|names| names.len() > count))
    }

    /// The same list knows the names of the entries that it has not made. `None` when they are not
    /// what a person reads.
    fn by_name(
        &self,
        now: &ListLook,
        is_it: &dyn Fn(&ElementNode) -> bool,
    ) -> WinUseResult<Option<ListPassed>> {
        let mut nodes = now.entries.iter().map(|entry| &entry.node);
        if !nodes.all(|node| node.label() == node.name) {
            return Ok(None);
        }
        let this = self.clone();
        let names = ask(NAMES_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            this.names(uia, usize::MAX)
        });
        let Some(names) = names.map_err(does_not_answer)? else {
            return Ok(None);
        };
        let entries: Vec<ElementNode> = names.into_iter().map(named).collect();
        let mut fits = entries.iter().filter(|entry| is_it(entry));
        if let (Some(meant), None) = (fits.next(), fits.next()) {
            // The list makes it when it is asked for it.
            let look = self.look_again(Some(&meant.name))?;
            return self.pick(&look, is_it);
        }
        Ok(Some(ListPassed {
            found: None,
            entries,
            is_all: true,
        }))
    }

    /// The one entry of a look that is meant, brought into view.
    fn pick(
        &self,
        look: &ListLook,
        is_it: &dyn Fn(&ElementNode) -> bool,
    ) -> WinUseResult<Option<ListPassed>> {
        let mut fits = look.entries.iter().filter(|entry| is_it(&entry.node));
        let Some(first) = fits.next() else {
            return Ok(None);
        };
        let mut passed = ListPassed::of(look);
        passed.is_all = false;
        if fits.next().is_none() {
            passed.found = Some(self.show(look, first)?);
        }
        Ok(Some(passed))
    }

    /// Bring an entry into view, and tell where it is then.
    fn show(&self, look: &ListLook, entry: &ListEntry) -> WinUseResult<ElementNode> {
        if entry.in_view || look.is_taken {
            return Ok(entry.node.clone());
        }
        let id = entry.node.runtime_id.clone();
        let shown = match self.of_windows {
            Some((_, list)) => Ok(bring_line(list, &id)),
            None => {
                let (this, meant) = (self.clone(), entry.node.clone());
                ask(LOOK_LIMIT, move |uia| unsafe {
                    // SAFETY: as above.
                    this.scroll_to(uia, &meant)
                })
            }
        };
        shown.map_err(does_not_answer)?.ok_or_else(|| {
            WinUseError::StaleElement(
                "This entry is there, but its list did not scroll to it, so nothing was chosen. Open the list with a click, scroll in it, and click the entry."
                    .into(),
            )
        })
    }

    /// Move the list, and wait until it shows something else.
    fn go(&self, runtime: &RuntimeState, way: Way, now: &ListLook, to: To) -> WinUseResult<Moved> {
        runtime.ensure_may_go_on()?;
        if way == Way::Wheel {
            self.turn_the_wheel(runtime, now, to)?;
            let within = match is_qt(self.field.hwnd) {
                true => QT_MOVES_WITHIN,
                false => MOVES_WITHIN,
            };
            let next = self.when_moved(now, within)?;
            return Ok(next.map_or(Moved::WasThere, Moved::Yes));
        }
        let this = self.clone();
        let target = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            this.scroll(uia, to)
        });
        let target = target.map_err(does_not_answer)?;
        tracing::debug!(
            "a list is moved to its {to:?}: {target:?} (percent, and what shows of it)"
        );
        let Some((target, view)) = target else {
            return Ok(Moved::WasThere);
        };
        // A page that is busy moves it later. What it has told until then is no longer true when the
        // click comes, and another entry would be at that place.
        let within = match is_page(self.field.hwnd) {
            true => BUSY_FOR,
            false => TELLS_WITHIN,
        };
        let asked = Instant::now();
        loop {
            if let Some(next) = self.when_moved(now, TELLS_WITHIN)? {
                return Ok(Moved::Yes(next));
            }
            // Where it stands counts only now: a page tells of it as late as of its entries.
            let this = self.clone();
            let is_there = ask(LOOK_LIMIT, move |uia| unsafe {
                // SAFETY: as above.
                Ok(this.stands_at(uia, target)? || this.view(uia)? < view * 0.999)
            });
            if is_there.map_err(does_not_answer)? {
                // It has moved by less than one entry, and can have got longer at its end.
                return Ok(Moved::Yes(self.look_again(None)?));
            }
            if asked.elapsed() >= within {
                return Ok(Moved::Refused);
            }
        }
    }

    /// Send the wheel to the place where the list shows its entries.
    fn turn_the_wheel(&self, runtime: &RuntimeState, now: &ListLook, to: To) -> WinUseResult<()> {
        /// So many notches at once, and so many times. That is some thousand entries.
        const MOST: i32 = 20;
        const TIMES: usize = 60;
        let Some(place) = now.shown().first().map(|entry| entry.rect) else {
            return Ok(());
        };
        let list = surface_at(self.field.hwnd, place.center());
        let turn = |way: &str, notches: i32| {
            post_wheel(runtime, list, place.center(), way, notches.clamp(1, MOST))?;
            wait_until_read(list);
            WinUseResult::Ok(())
        };
        if let To::NextPage(count) = to {
            return turn("down", (count as i32 - 1) / entries_of_a_notch());
        }
        let way = if to == To::Top { "up" } else { "down" };
        let mut last = now.clone();
        for _ in 0..TIMES {
            turn(way, MOST)?;
            let next = self.look_again(None)?;
            if next.shows_the_same(&last) {
                break;
            }
            last = next;
        }
        Ok(())
    }

    /// The list once it shows something else than before, and has come to rest. `None` when it
    /// stays as it is.
    fn when_moved(&self, before: &ListLook, within: Duration) -> WinUseResult<Option<ListLook>> {
        /// Then a browser is not going to tell it by itself. Before that it can tell where the list
        /// is while the page has not filled it yet.
        const SILENT_FOR: Duration = Duration::from_millis(120);
        let asked = Instant::now();
        let mut last: Option<ListLook> = None;
        loop {
            let looked = Instant::now();
            if last.is_none() && asked.elapsed() >= SILENT_FOR {
                self.tell_places();
            }
            let now = self.look_again(None)?;
            // A program that takes its time to answer has drawn everything meanwhile.
            let is_slow = looked.elapsed() >= PAUSE * 4;
            if !now.entries.is_empty() && !now.shows_the_same(before) {
                let is_at_rest =
                    is_slow || last.as_ref().is_some_and(|last| last.shows_the_same(&now));
                if is_at_rest && !now.shown().is_empty() {
                    return Ok(Some(now));
                }
                last = Some(now);
            }
            if asked.elapsed() >= within {
                return Ok(last);
            }
            std::thread::sleep(PAUSE);
        }
    }

    /// Let a browser tell where the entries are now. It takes its time for that otherwise, and
    /// after some have come it can say nothing at all.
    fn tell_places(&self) {
        let window = self.field.hwnd;
        if !is_page(window) {
            return;
        }
        let this = self.clone();
        let is_asked = ask(LOOK_LIMIT, move |_| unsafe {
            // SAFETY: as above.
            let list = this.holder();
            Ok(list.is_some_and(|list| tell_places(window, &list.control)))
        });
        if is_asked != Ok(true) {
            tracing::debug!("the page is not asked where its entries are: {is_asked:?}");
        }
    }

    /// Take an entry without a look at the window, see [`ListLook::is_taken`]. Returns how, and
    /// `None` when the entry is gone or the list does not take it. The list can still be open then.
    pub fn take(
        &self,
        runtime: &RuntimeState,
        entry: &ElementNode,
    ) -> WinUseResult<Option<&'static str>> {
        runtime.ensure_may_go_on()?;
        if let Some((field, list)) = self.of_windows {
            return click_line(runtime, field, list, entry);
        }
        let (this, meant) = (self.clone(), entry.clone());
        let there = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            let is_it = |entry: &IUIAutomationElement| {
                let name = entry.CurrentName();
                name.is_ok_and(|name| name.to_string().trim() == meant.name)
            };
            if this.control(&meant.runtime_id).filter(is_it).is_none() {
                this.told(uia, None, &[])?;
            }
            Ok(this.control(&meant.runtime_id).filter(is_it).is_some())
        });
        if !there.map_err(does_not_answer)? {
            return Ok(None);
        }
        let (this, id) = (self.clone(), entry.runtime_id.clone());
        act(move |_, begin| unsafe {
            // SAFETY: as above.
            let way = this.control(&id).and_then(|entry| {
                pattern::<IUIAutomationSelectionItemPattern>(&entry, UIA_SelectionItemPatternId)
            });
            let Some(way) = way else {
                return Ok(None);
            };
            if !begin() {
                return Err(windows::core::Error::empty());
            }
            way.Select()?;
            Ok(Some("uia_select"))
        })
    }

    /// Close the list if it is open. No key is pressed where there is another way: a dialog around
    /// the field would close, too. False when it is still open then.
    pub fn close(&self, runtime: &RuntimeState) -> WinUseResult<bool> {
        let now = self.look_again(None)?;
        if now.is_closed() {
            return Ok(true);
        }
        runtime.ensure_may_go_on()?;
        match self.of_windows {
            Some((field, _)) => _ = send(field, CB_SHOWDROPDOWN, 0, 0),
            // A page that draws the list of options itself hears nothing but the mouse. When it is
            // closing the list just now, the click would open it again.
            None if now.is_all && !has_window_for_options(self.field.hwnd) => {
                if self.closes_within(MOVES_WITHIN)? {
                    return Ok(true);
                }
                post_click(runtime, self.field.hwnd, self.field.rect.center(), 1)?;
            }
            None => self.collapse(runtime, &now)?,
        }
        // A page tells late that it has closed one. Whoever clicked the field too soon would open it
        // again.
        let within = match self.is_told_with_the_field() {
            true => MOVES_WITHIN,
            false => TELLS_WITHIN,
        };
        self.closes_within(within)
    }

    fn closes_within(&self, within: Duration) -> WinUseResult<bool> {
        let asked = Instant::now();
        while !self.look_again(None)?.is_closed() {
            if asked.elapsed() >= within {
                return Ok(false);
            }
            std::thread::sleep(PAUSE);
        }
        Ok(true)
    }

    fn collapse(&self, runtime: &RuntimeState, now: &ListLook) -> WinUseResult<()> {
        let this = self.clone();
        let asked = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            let mut field = this.itself(uia)?;
            let kind = field.CurrentControlType();
            if kind.is_err_and(|why| why.code() == GONE) {
                let Some(there) = this.made_anew(uia).ok().flatten() else {
                    return Ok(Closes::WithItsPage);
                };
                this.remember(|known| known.field = there.clone());
                field = there;
            }
            let way = UIA_ExpandCollapsePatternId;
            match pattern::<IUIAutomationExpandCollapsePattern>(&field, way) {
                Some(way) => way.Collapse().map(|()| Closes::WhenAsked),
                None => Ok(Closes::WithAKey),
            }
        });
        if let Ok(Closes::WithItsPage) = asked {
            return self.leave_hidden_page(runtime, now);
        }
        // Qt 5 does not know this way. The key goes to the window that the list is, and never to the
        // one with the field.
        let shown = now.entries.iter().find(|entry| entry.in_view);
        let above = shown.map(|entry| surface_at(self.field.hwnd, entry.node.rect.center()));
        let above = above.filter(|&above| above != self.field.hwnd);
        if let (Ok(Closes::WithAKey), Some(above)) = (asked, above) {
            post_keys(runtime, above, &["esc".to_string()], 1)?;
            wait_until_read(above);
        }
        Ok(())
    }

    /// Close a list for which the page has hidden everything else. The page is locked for as long,
    /// so the key goes to the list and to no dialog around the field. Where that does nothing, a
    /// click beside the list closes it, and the place of the field is one where a click is meant.
    fn leave_hidden_page(&self, runtime: &RuntimeState, now: &ListLook) -> WinUseResult<()> {
        let (window, place) = (self.field.hwnd, self.field.rect.center());
        let shown = now.shown().into_iter().map(|entry| entry.rect);
        let list = shown.reduce(|all, rect| all.union(rect));
        let this = self.clone();
        let is_hidden = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            this.is_all_there_is(uia, list)
        });
        // A page that tells more than the list can have a dialog, and the key would close that.
        if is_hidden.unwrap_or(false) {
            let_it_take_keys(window);
            post_keys(runtime, window, &["esc".to_string()], 1)?;
            if self.closes_within(MOVES_WITHIN)? {
                return Ok(());
            }
        }
        if !list.is_some_and(|list| list.contains(place.0, place.1)) {
            post_click(runtime, window, place, 1)?;
        }
        Ok(())
    }
}

/// Whether what is at this place can be a part of an open list: a field to search in it, a button
/// below its entries. Something that has no size cannot be seen.
fn can_belong_to(list: Option<Rect>, place: Rect) -> bool {
    const AROUND: i32 = 120;
    let near = |list: Rect| {
        let (left, top) = (list.left - AROUND, list.top - AROUND);
        let near = Rect::new(left, top, list.right + AROUND, list.bottom + AROUND);
        place.intersection(near) == Some(place)
    };
    place.width() <= 0 || place.height() <= 0 || list.is_some_and(near)
}

impl ListLook {
    /// Whether the list is open and has something in it, also when the look has not seen what.
    pub fn has_entries(&self) -> bool {
        self.is_open != Some(false) && (!self.entries.is_empty() || self.has_more)
    }

    /// Whether nothing of the list can be seen, also when the field does not say that it is closed.
    pub fn is_closed(&self) -> bool {
        match self.is_open {
            Some(is_open) => !is_open,
            None => !self.entries.iter().any(|entry| entry.in_view),
        }
    }

    fn has(&self, entry: &ListEntry) -> bool {
        let mut known = self.entries.iter();
        known.any(|known| is_same(&known.node, &entry.node))
    }

    /// The entries that can be seen, from the top.
    fn shown(&self) -> Vec<&ElementNode> {
        let shown = self.entries.iter().filter(|entry| entry.in_view);
        let mut shown: Vec<&ElementNode> = shown.map(|entry| &entry.node).collect();
        shown.sort_by_key(|entry| entry.rect.top);
        shown
    }

    /// Whether the same entries can be seen in both.
    fn shows_the_same(&self, other: &Self) -> bool {
        let (one, other) = (self.shown(), other.shown());
        one.len() == other.len() && one.iter().zip(&other).all(|(a, b)| is_same(a, b))
    }
}

impl ListPassed {
    fn of(look: &ListLook) -> Self {
        Self {
            found: None,
            entries: look.entries.iter().map(|it| it.node.clone()).collect(),
            is_all: look.is_all,
        }
    }

    /// Add the next entries that can be seen. They begin with the last ones that were seen before,
    /// as far as their texts tell: some programs make each entry anew whenever it comes into view.
    /// False when they do not.
    fn add(&mut self, look: &ListLook) -> bool {
        let next = look.shown();
        let says = |entry: &ElementNode| entry.label().into_owned();
        let known: Vec<String> = self.entries.iter().map(says).collect();
        let shown: Vec<String> = next.iter().map(|entry| says(entry)).collect();
        let most = known.len().min(shown.len());
        let both = (1..=most)
            .rev()
            .find(|&both| known[known.len() - both..] == shown[..both]);
        let new = next.into_iter().skip(both.unwrap_or(0));
        self.entries.extend(new.cloned());
        known.is_empty() || both.is_some()
    }
}

/// Whether two looks have seen the same entry. A program can give the id of one that has gone out
/// of view to the next one.
fn is_same(a: &ElementNode, b: &ElementNode) -> bool {
    a.runtime_id == b.runtime_id && a.name == b.name && a.words == b.words
}

pub(super) fn does_not_answer(why: ProbeError) -> WinUseError {
    tracing::debug!("a list does not tell of its entries: {why}");
    WinUseError::Timeout(
        "The program does not answer, so it is not known what its list has. Nothing was chosen. Wait a moment and try again."
            .into(),
    )
}

/// How many entries one notch of the wheel moves a list by.
fn entries_of_a_notch() -> i32 {
    let mut lines: u32 = 3;
    // SAFETY: fills in the number.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some(std::ptr::from_mut(&mut lines).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    lines.clamp(1, 100) as i32
}

/// A list of Windows tells what its lines say, one after the other. One of them it finds by itself.
fn look_with_messages(
    field: isize,
    list: List,
    text: Option<&str>,
) -> Result<ListLook, ProbeError> {
    let silent = || ProbeError::TimedOut("the list has not answered".into());
    let is_open = send(field, CB_GETDROPPEDSTATE, 0, 0).ok_or_else(silent)? != 0;
    let mut look = ListLook {
        is_open: Some(is_open),
        ..ListLook::default()
    };
    if !is_open {
        return Ok(look);
    }
    let count = list.count_lines().ok_or_else(silent)?;
    let entry = |(line, name): (usize, String)| ListEntry {
        node: ElementNode {
            runtime_id: vec![line as i32],
            ..named(name)
        },
        in_view: false,
    };
    if let Some(text) = text.filter(|_| count > MANY_LINES) {
        let lines = lines_that_say(field, text);
        for &line in &lines {
            let name = list.lines(line, line + 1, READ_LIMIT).ok_or_else(silent)?;
            look.entries
                .extend(name.into_iter().map(|name| entry((line, name))));
        }
        look.has_more = lines.is_empty();
        return Ok(look);
    }
    let lines = list.lines(0, count, READ_LIMIT).ok_or_else(silent)?;
    look.is_all = lines.len() == count && are_all_read(&lines, style_of(field));
    look.entries = lines.into_iter().enumerate().map(entry).collect();
    Ok(look)
}

/// The lines of a combo box of Windows that say just `text`, in capitals or not. It finds them
/// itself, one after the other, and begins again at the top after the last one.
fn lines_that_say(field: isize, text: &str) -> Vec<usize> {
    /// More lines that say the same help nobody.
    const MOST: usize = 20;
    let text: Vec<u16> = text.trim().encode_utf16().chain(Some(0)).collect();
    let next = |after: Option<&usize>| {
        let after = after.map_or(usize::MAX, |line| *line);
        // Windows carries the text to the other program. It is there until the answer comes.
        let line = send(field, CB_FINDSTRINGEXACT, after, text.as_ptr() as isize);
        let line = usize::try_from(line? as i32).ok();
        line.filter(|&line| after == usize::MAX || line > after)
    };
    let mut lines = Vec::new();
    while let Some(line) = next(lines.last()).filter(|_| lines.len() < MOST) {
        lines.push(line);
    }
    lines
}

/// Whether the lines of a combo box say all that a person reads there. A blank one mostly stands for
/// no choice at all. Only where the program draws the lines and Windows does not know their texts
/// can it be one that shows something.
fn are_all_read(lines: &[String], style: u32) -> bool {
    const IS_DRAWN_BY_PROGRAM: u32 = 0x10 | 0x20; // CBS_OWNERDRAWFIXED, CBS_OWNERDRAWVARIABLE
    const HAS_TEXTS: u32 = 0x200; // CBS_HASSTRINGS
    let is_told = style & IS_DRAWN_BY_PROGRAM == 0 || style & HAS_TEXTS != 0;
    is_told || !lines.iter().any(String::is_empty)
}

fn bring_line(list: List, id: &[i32]) -> Option<ElementNode> {
    let line = *id.first()? as usize;
    let node = list.bring(line, LOOK_LIMIT)?;
    Some(ElementNode {
        runtime_id: id.to_vec(),
        ..node
    })
}

/// Click a line of a list of Windows. The list closes when it has taken it.
fn click_line(
    runtime: &RuntimeState,
    field: isize,
    list: List,
    entry: &ElementNode,
) -> WinUseResult<Option<&'static str>> {
    /// It reads the click late when it fetches every message slowly.
    const TAKES_IT_WITHIN: Duration = Duration::from_secs(2);
    let line = bring_line(list, &entry.runtime_id);
    let Some(line) = line.filter(|line| line.name == entry.name) else {
        return Ok(None);
    };
    if !post_click(runtime, list.hwnd, line.rect.center(), 1)? {
        return Ok(None);
    }
    // From here on nobody may say that nothing was chosen, or choose once more.
    let clicked = Instant::now();
    loop {
        match send(field, CB_GETDROPPEDSTATE, 0, 0) {
            Some(0) => return Ok(Some("bg_postmessage")),
            Some(_) if clicked.elapsed() >= TAKES_IT_WITHIN => {
                return Err(WinUseError::NotSupported(
                    "The entry was clicked, but its list is still open, so it may not have been chosen. Look at the field with observe before you choose again, or use the arrow keys and Enter (hotkey)."
                        .into(),
                ));
            }
            // The choice has closed the window that the field was in.
            None if class_of(field).is_empty() => return Ok(Some("bg_postmessage")),
            None if clicked.elapsed() >= IS_BUSY_FOR => return Err(is_busy_with_it()),
            _ => std::thread::sleep(PAUSE),
        }
    }
}

/// How long a program may be busy with a choice. Some fetch other data for it.
const IS_BUSY_FOR: Duration = Duration::from_secs(5);

/// The error for an entry that its program was told to choose, and that has said nothing since.
fn is_busy_with_it() -> WinUseError {
    WinUseError::Timeout(
        "The program was told to choose the entry and is still busy, so it is not known what came of it. Wait a moment, and look at the field with observe before you choose again."
            .into(),
    )
}

/// An entry of which only the name is known.
fn named(name: String) -> ElementNode {
    ElementNode {
        name,
        control_type: "ListItem".into(),
        is_enabled: true,
        is_interactive: true,
        source: "uia".into(),
        ..ElementNode::default()
    }
}

/// Ask a question on the thread of UI Automation, with a limit of its own.
pub(super) fn ask<T: Send + 'static>(
    limit: Duration,
    question: impl FnOnce(&IUIAutomation) -> windows::core::Result<T> + Send + 'static,
) -> Result<T, ProbeError> {
    let (tell, told) = mpsc::channel();
    let question = Box::new(move |uia: &IUIAutomation, questions: &Questions| {
        questions.limit(limit);
        let _ = tell.send(question(uia));
    });
    let sent = worker().tx.send(UiaCommand::Ask(question));
    sent.map_err(|_| ProbeError::Failed("UIA worker channel closed".into()))?;
    match told.recv_timeout(limit + Duration::from_millis(100)) {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(e)) => Err(ProbeError::Failed(format!(
            "UI Automation failed (0x{:08X})",
            e.code().0
        ))),
        Err(_) => Err(ProbeError::TimedOut("the list has not answered".into())),
    }
}

/// Ask a program to choose an entry. `question` calls what it is given right before that, and does
/// nothing when it says that nobody waits any more. An error tells whether it can have been chosen.
pub(super) fn act<T: Send + 'static>(
    question: impl FnOnce(&IUIAutomation, &dyn Fn() -> bool) -> windows::core::Result<T>
        + Send
        + 'static,
) -> WinUseResult<T> {
    let state = Arc::new(AtomicU8::new(UIA_STATE_PENDING));
    let begins = Arc::clone(&state);
    let done = ask(IS_BUSY_FOR, move |uia| {
        question(uia, &|| try_claim_uia_start(&begins))
    });
    done.map_err(|why| match try_cancel_before_start(&state) {
        true => does_not_answer(why),
        false => {
            tracing::debug!("a list does not say whether it has taken an entry: {why}");
            is_busy_with_it()
        }
    })
}

/// What the thread of UI Automation remembers of a field, which it would otherwise look for in its
/// whole window again and again.
struct Known {
    id: u64,
    /// It can be gone while its list is open: a page can hide everything else from UI Automation
    /// for that time.
    field: IUIAutomationElement,
    /// What has made it: "Chrome", "WPF", "Qt".
    framework: String,
    list: Option<Holder>,
    /// Since when there are new entries of which nothing says that they are for choosing.
    others_since: Option<Instant>,
    /// The entries of the last look, by their ids.
    controls: Vec<(Vec<i32>, IUIAutomationElement)>,
    /// The names of its entries are what a person reads. The rows of WPF can be named after their
    /// class, and then only the texts in them say more.
    has_names: bool,
}

/// What has the entries of a list in it.
#[derive(Clone)]
struct Holder {
    control: IUIAutomationElement,
    /// It is the field, and no list of its own.
    is_field: bool,
}

thread_local! {
    static KNOWN: RefCell<Option<Known>> = const { RefCell::new(None) };
}

/// What a control answers that is not there any more.
const GONE: HRESULT = HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32);

// All of these run on the thread that made `uia`.
impl FieldList {
    unsafe fn itself(&self, uia: &IUIAutomation) -> windows::core::Result<IUIAutomationElement> {
        if let Some(field) = self.known(|known| Some(known.field.clone())) {
            return Ok(field);
        }
        let field = find_in_window(uia, self.field)?;
        let field = field.ok_or_else(|| windows::core::Error::from(GONE))?;
        KNOWN.set(Some(Known {
            id: self.id,
            framework: field.CurrentFrameworkId()?.to_string(),
            field: field.clone(),
            others_since: None,
            list: None,
            controls: Vec::new(),
            has_names: false,
        }));
        Ok(field)
    }

    /// The field, when its page has made it anew since it was looked up, as many do whenever
    /// something in it changes: at its place, or under its name. `None` when the page does not tell
    /// of it any more.
    unsafe fn made_anew(
        &self,
        uia: &IUIAutomation,
    ) -> windows::core::Result<Option<IUIAutomationElement>> {
        let there = find_in_window(uia, self.field)?;
        if there.is_some() || self.name.is_empty() {
            return Ok(there);
        }
        let kind = VARIANT::from(self.field.kind);
        let kind = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)?;
        let details = uia.CreateCacheRequest()?;
        details.AddProperty(UIA_NamePropertyId)?;
        details.AddProperty(UIA_BoundingRectanglePropertyId)?;
        let is_called_so = |it: &IUIAutomationElement| {
            let name = it.CachedName();
            name.is_ok_and(|name| name.to_string().trim() == self.name)
        };
        let all = find_all(uia, self.field.hwnd, &kind, &details)?;
        let its = all.into_iter().filter(is_called_so);
        Ok(its.min_by_key(|it| {
            let place = by_place::place_of(it);
            place.map_or(i32::MAX, |place| distance(place, self.field.rect))
        }))
    }

    /// Whether the page tells of nothing that can be used but its list, which is at this place.
    unsafe fn is_all_there_is(
        &self,
        uia: &IUIAutomation,
        list: Option<Rect>,
    ) -> windows::core::Result<bool> {
        let is = |kind: UIA_CONTROLTYPE_ID| {
            let kind = VARIANT::from(kind.0);
            uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)
        };
        let mut kinds = Vec::new();
        for kind in [
            UIA_ButtonControlTypeId,
            UIA_CheckBoxControlTypeId,
            UIA_ComboBoxControlTypeId,
            UIA_EditControlTypeId,
            UIA_HyperlinkControlTypeId,
            UIA_RadioButtonControlTypeId,
            UIA_TabItemControlTypeId,
        ] {
            kinds.push(Some(is(kind)?));
        }
        let kinds = uia.CreateOrConditionFromNativeArray(&kinds)?;
        let places = uia.CreateCacheRequest()?;
        places.AddProperty(UIA_BoundingRectanglePropertyId)?;
        let window = self.field.hwnd;
        let whole = uia.ElementFromHandle(HWND(window as *mut std::ffi::c_void))?;
        let all = whole.FindAllBuildCache(TreeScope_Descendants, &kinds, &places)?;
        // Above the page are the buttons of the browser.
        let page = place_of_page(window);
        let is_in_page = |place: Rect| page.is_none_or(|page| page.intersection(place).is_some());
        for n in 0..all.Length()? {
            let place = by_place::place_of(&all.GetElement(n)?)?;
            if is_in_page(place) && !can_belong_to(list, place) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What has made the field, once that was found.
    fn framework(&self) -> String {
        let its = self.known(|known| Some(known.framework.clone()));
        its.unwrap_or_default()
    }

    /// Look up something that is remembered of this field.
    fn known<T>(&self, what: impl FnOnce(&Known) -> Option<T>) -> Option<T> {
        KNOWN.with_borrow(|known| what(known.as_ref().filter(|known| known.id == self.id)?))
    }

    fn remember(&self, what: impl FnOnce(&mut Known)) {
        KNOWN.with_borrow_mut(|known| {
            if let Some(known) = known.as_mut().filter(|known| known.id == self.id) {
                what(known);
            }
        });
    }

    /// What has the entries in it, as far as that is known by now.
    fn holder(&self) -> Option<Holder> {
        self.known(|known| known.list.clone())
    }

    /// An entry of the last look.
    fn control(&self, id: &[i32]) -> Option<IUIAutomationElement> {
        self.known(|known| {
            let mut controls = known.controls.iter();
            controls
                .find(|(its, _)| its == id)
                .map(|(_, it)| it.clone())
        })
    }

    unsafe fn told(
        &self,
        uia: &IUIAutomation,
        text: Option<&str>,
        popups: &[isize],
    ) -> windows::core::Result<ListLook> {
        let field = self.itself(uia)?;
        let mut look = ListLook {
            is_open: is_open(uia, &field),
            ..ListLook::default()
        };
        if look.is_open == Some(false) {
            return Ok(look);
        }
        let framework = self.framework();
        if let Some(list) = self.holder() {
            look.entries = self.entries_in(uia, &list, &framework)?;
        }
        if look.entries.is_empty() {
            for list in self.holders(uia, &field, &framework, popups)? {
                look.entries = self.entries_in(uia, &list, &framework)?;
                if !look.entries.is_empty() {
                    self.remember(|known| known.list = Some(list));
                    break;
                }
            }
        }
        // A list that comes up from the lower end of a page is told as out of sight long after it
        // has come.
        if look.entries.is_empty() && look.is_open == Some(true) && framework == "Chrome" {
            tell_places(self.field.hwnd, &field);
        }
        // The options of a page are told as parts of the field, and nothing says where they are
        // once their list has been scrolled.
        let is_field = self.holder().is_some_and(|list| list.is_field);
        look.is_all = framework == "Chrome" && is_field;
        look.is_taken = look.is_all || framework == "WPF" && self.is_behind;
        if let Some(text) = text.filter(|_| framework == "WPF") {
            let says = |entry: &ListEntry| entry.node.name == text;
            if !look.entries.iter().any(says) && self.make(text) {
                look.entries = self.when_made(uia, &look, &framework, &says)?;
            }
        }
        Ok(look)
    }

    /// Where the entries of a field can be, the surest first.
    unsafe fn holders(
        &self,
        uia: &IUIAutomation,
        field: &IUIAutomationElement,
        framework: &str,
        popups: &[isize],
    ) -> windows::core::Result<Vec<Holder>> {
        let list = |control| Holder {
            control,
            is_field: false,
        };
        let mut holders = Vec::new();
        // WPF has no list of its own in the field, and would look into every entry for one.
        if framework != "WPF" {
            holders.extend(list_in(uia, field, TreeScope_Descendants).map(list));
        }
        holders.push(Holder {
            control: field.clone(),
            is_field: true,
        });
        // A page can name the list that belongs to a field.
        for control in controlled_by(field) {
            let inside = list_in(uia, &control, TreeScope_Subtree);
            holders.push(list(inside.unwrap_or(control)));
        }
        holders.extend(self.new_list(uia, popups)?.map(list));
        Ok(holders)
    }

    /// The entries in a control.
    unsafe fn entries_in(
        &self,
        uia: &IUIAutomation,
        list: &Holder,
        framework: &str,
    ) -> windows::core::Result<Vec<ListEntry>> {
        let has_names =
            framework != "WPF" || self.known(|known| Some(known.has_names)) == Some(true);
        let question = match has_names {
            true => is_entry(uia)?,
            false => {
                uia.CreateOrCondition(&is_entry(uia)?, &is_kind(uia, UIA_TextControlTypeId)?)?
            }
        };
        let details = few_details(uia)?;
        let all = list
            .control
            .FindAllBuildCache(TreeScope_Descendants, &question, &details);
        let all = match all {
            // The field is hidden while its list is open, or the list has closed.
            Err(why) if why.code() == GONE => return Ok(Vec::new()),
            all => all?,
        };
        let (mut nodes, mut controls, mut hidden) = (Vec::new(), Vec::new(), Vec::new());
        for n in 0..all.Length()? {
            let control = all.GetElement(n)?;
            let Some(mut node) = describe(&control, Some(self.field.hwnd)) else {
                continue;
            };
            if node.control_type == "ListItem" {
                node.runtime_id = id_of(&control)?;
                hidden.push(control.CachedIsOffscreen().is_ok_and(|off| off.as_bool()));
                controls.push((node.runtime_id.clone(), control));
            }
            nodes.push(node);
        }
        if !has_names {
            name_by_words(&mut nodes, 0);
            nodes.retain(|node| node.control_type == "ListItem");
        }
        let says_all = |node: &ElementNode| node.label() == node.name;
        let has_names = has_names || !nodes.is_empty() && nodes.iter().all(says_all);
        self.remember(|known| (known.controls, known.has_names) = (controls, has_names));
        // A page tells also of the half that its list cuts off, and does not say so.
        let place = match list.is_field {
            true => None,
            false => place_of(&list.control),
        };
        let entries = nodes
            .into_iter()
            .zip(hidden)
            .map(|(node, is_hidden)| ListEntry {
                in_view: !is_hidden && node.rect.is_valid() && is_inside(node.rect, place),
                node,
            });
        Ok(entries.collect())
    }

    /// The list that has come since the look before it was opened, for a program that does not say
    /// where that of the field is.
    unsafe fn new_list(
        &self,
        uia: &IUIAutomation,
        popups: &[isize],
    ) -> windows::core::Result<Option<IUIAutomationElement>> {
        /// An entry that is not told as one for choosing can be of any list that has got longer
        /// just now: news, or messages. So the entries that are for choosing have this long to
        /// come.
        const OTHERS_AFTER: Duration = Duration::from_millis(250);
        let Some(before) = &self.before else {
            return Ok(None);
        };
        let shows = VARIANT::from(false);
        let shows = uia.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &shows)?;
        let question = uia.CreateAndCondition(&is_entry(uia)?, &shows)?;
        let details = uia.CreateCacheRequest()?;
        details.AddProperty(UIA_IsSelectionItemPatternAvailablePropertyId)?;
        details.AddProperty(UIA_AriaRolePropertyId)?;
        let mut another = None;
        for &window in popups.iter().chain([&self.field.hwnd]) {
            let all = find_all(uia, window, &question, &details);
            for entry in all.unwrap_or_default() {
                let is_known = another.is_some() && !is_for_choosing(&entry);
                if is_known || before.contains(&id_of(&entry)?) {
                    continue;
                }
                if is_for_choosing(&entry) {
                    return list_around(uia, &entry).map(Some);
                }
                another = Some(entry);
            }
        }
        let Some(another) = another else {
            return Ok(None);
        };
        let mut since = Instant::now();
        self.remember(|known| since = *known.others_since.get_or_insert(since));
        match since.elapsed() >= OTHERS_AFTER {
            true => list_around(uia, &another).map(Some),
            false => Ok(None),
        }
    }

    /// Let a list that makes only the entries that can be seen make the one that says `text`.
    unsafe fn make(&self, text: &str) -> bool {
        let knows = self.holder().and_then(|list| {
            let way = UIA_ItemContainerPatternId;
            pattern::<IUIAutomationItemContainerPattern>(&list.control, way)
        });
        let entry = knows.and_then(|list| {
            let text = VARIANT::from(text);
            list.FindItemByProperty(None, UIA_NamePropertyId, &text)
                .ok()
        });
        entry.is_some_and(|entry| bring(&entry))
    }

    /// The entries once one of them is what was made. For one that will be clicked the list has to
    /// come to rest.
    unsafe fn when_made(
        &self,
        uia: &IUIAutomation,
        look: &ListLook,
        framework: &str,
        is_it: &dyn Fn(&ListEntry) -> bool,
    ) -> windows::core::Result<Vec<ListEntry>> {
        let asked = Instant::now();
        let mut last: Option<Rect> = None;
        loop {
            let entries = match self.holder() {
                Some(list) => self.entries_in(uia, &list, framework)?,
                None => Vec::new(),
            };
            let made = entries.iter().find(|entry| is_it(entry));
            let is_there = made
                .is_some_and(|made| look.is_taken || made.in_view && last == Some(made.node.rect));
            last = made.map(|made| made.node.rect);
            if is_there || asked.elapsed() >= MOVES_WITHIN {
                return Ok(entries);
            }
            std::thread::sleep(PAUSE);
        }
    }

    /// Bring an entry into view. `None` when it is gone, or does not come.
    unsafe fn scroll_to(
        &self,
        uia: &IUIAutomation,
        meant: &ElementNode,
    ) -> windows::core::Result<Option<ElementNode>> {
        let Some(entry) = self.control(&meant.runtime_id).filter(|entry| bring(entry)) else {
            return Ok(None);
        };
        // It has come to rest when so many looks in a row see it at the same place. A page tells of
        // a list that glides there only now and then.
        let enough = if is_page(self.field.hwnd) { 4 } else { 2 };
        let asked = Instant::now();
        let (mut last, mut same): (Option<Rect>, usize) = (None, 0);
        loop {
            let mut entries = self.told(uia, None, &[])?.entries;
            entries.retain(|entry| entry.in_view);
            // Some pages keep their rows and write the next entries into them.
            let by_id = |entry: &ListEntry| is_same(&entry.node, meant);
            // Others make the entry anew.
            let by_text = |entry: &ListEntry| entry.node.label() == meant.label();
            let mut places = entries.iter();
            let n = places
                .position(by_id)
                .or_else(|| entries.iter().position(by_text));
            let now = n.map(|n| entries.swap_remove(n));
            let place = now.as_ref().map(|now| now.node.rect);
            same = if place.is_some() && place == last {
                same + 1
            } else {
                1
            };
            if same >= enough || asked.elapsed() >= TELLS_WITHIN {
                return Ok(now.map(|now| now.node));
            }
            last = place;
            std::thread::sleep(PAUSE);
            if place.is_none() {
                // A page tells of one that still slides in as out of sight, until it is asked again.
                bring(&entry);
            }
        }
    }

    /// What the first entries of a list of WPF are called, one more than `count` at most, also of
    /// those that it has not made yet. `None` for all others: a page says that it can be asked for
    /// this, and cannot.
    unsafe fn names(
        &self,
        uia: &IUIAutomation,
        count: usize,
    ) -> windows::core::Result<Option<Vec<String>>> {
        self.itself(uia)?;
        let is_wpf = self.framework() == "WPF";
        let list = self.holder().filter(|_| is_wpf).and_then(|list| {
            let way = UIA_ItemContainerPatternId;
            pattern::<IUIAutomationItemContainerPattern>(&list.control, way)
        });
        let Some(list) = list else {
            return Ok(None);
        };
        let until = Instant::now() + NAMES_LIMIT;
        let mut names = Vec::new();
        let mut last: Option<IUIAutomationElement> = None;
        while names.len() <= count {
            if Instant::now() >= until {
                return Ok(None);
            }
            let any = UIA_PROPERTY_ID(0);
            let next = list.FindItemByProperty(last.as_ref(), any, &VARIANT::default());
            let Ok(next) = next else {
                break;
            };
            names.push(next.CurrentName()?.to_string());
            last = Some(next);
        }
        Ok(Some(names))
    }

    unsafe fn way(&self, uia: &IUIAutomation) -> windows::core::Result<Way> {
        if self.scroller(uia).is_some() {
            return Ok(Way::Asked);
        }
        self.itself(uia)?;
        Ok(match self.framework().as_str() {
            "Chrome" | "WPF" | "XAML" => Way::None,
            _ => Way::Wheel,
        })
    }

    /// What scrolls the entries: the list, or something right around it. The whole page does not
    /// count.
    unsafe fn scroller(&self, uia: &IUIAutomation) -> Option<IUIAutomationScrollPattern> {
        const HIGHEST: usize = 2;
        let list = self.holder()?.control;
        let walker = uia.ControlViewWalker().ok()?;
        let around = std::iter::successors(Some(list), |at| walker.GetParentElement(at).ok());
        let is_small = |at: &IUIAutomationElement| {
            let large = [UIA_DocumentControlTypeId, UIA_WindowControlTypeId];
            at.CurrentControlType()
                .is_ok_and(|kind| !large.contains(&kind))
        };
        let around = around.take(HIGHEST + 1).take_while(is_small);
        let mut ways =
            around.filter_map(|at| pattern::<IUIAutomationScrollPattern>(&at, UIA_ScrollPatternId));
        ways.find(|way| {
            let scrolls = way.CurrentVerticallyScrollable();
            scrolls.is_ok_and(|scrolls| scrolls.as_bool())
        })
    }

    /// How much of the list can be seen, in percent.
    unsafe fn view(&self, uia: &IUIAutomation) -> windows::core::Result<f64> {
        match self.scroller(uia) {
            Some(way) => way.CurrentVerticalViewSize(),
            None => Ok(100.0),
        }
    }

    /// Ask for a place of the list. Returns it, and how much of the list can be seen, both in
    /// percent. `None` when the list is there.
    unsafe fn scroll(
        &self,
        uia: &IUIAutomation,
        to: To,
    ) -> windows::core::Result<Option<(f64, f64)>> {
        let way = self.scroller(uia).ok_or_else(windows::core::Error::empty)?;
        let at = way.CurrentVerticalScrollPercent()?;
        let view = way.CurrentVerticalViewSize()?;
        let target = match to {
            To::Top => 0.0,
            To::End => 100.0,
            To::NextPage(shown) => next_page(at, view, shown),
        };
        // What tells of the end is worth asking for twice, see `go_through`.
        if to != To::End && (target - at).abs() <= NEARLY_THERE {
            return Ok(None);
        }
        way.SetScrollPercent(UIA_ScrollPatternNoScroll, target)?;
        Ok(Some((target, view)))
    }

    unsafe fn stands_at(&self, uia: &IUIAutomation, target: f64) -> windows::core::Result<bool> {
        let way = self.scroller(uia).ok_or_else(windows::core::Error::empty)?;
        Ok((way.CurrentVerticalScrollPercent()? - target).abs() <= NEARLY_THERE)
    }
}

/// So many percent do not count. Some programs round, and are never quite at their end.
const NEARLY_THERE: f64 = 0.1;

/// Where a list stands after nearly a page. It stands at `at` now and shows `view`, both in percent:
/// of the way that it can go, and of what is in it. So many entries can be seen in it.
fn next_page(at: f64, view: f64, shown: usize) -> f64 {
    /// So much of the last page is seen again: one entry, and the part of another one.
    const AGAIN: f64 = 1.5;
    let shown = shown.max(1) as f64;
    let part = ((shown - AGAIN) / shown).clamp(0.3, 0.85);
    let view = view.clamp(0.001, 100.0);
    match 100.0 - view {
        way if way < 0.001 => 100.0,
        way => (at + part * view / way * 100.0).min(100.0),
    }
}

/// Whether the middle of an entry can be hit in a list at `place`.
fn is_inside(entry: Rect, place: Option<Rect>) -> bool {
    /// Right at its edge a click may miss it.
    const EDGE: i32 = 3;
    let (x, y) = entry.center();
    place.is_none_or(|place| place.contains(x, y - EDGE) && place.contains(x, y + EDGE))
}

/// Whether the list of a field is open. Qt 5 does not say it, but its list has no place then.
unsafe fn is_open(uia: &IUIAutomation, field: &IUIAutomationElement) -> Option<bool> {
    let way = UIA_ExpandCollapsePatternId;
    match pattern::<IUIAutomationExpandCollapsePattern>(field, way) {
        Some(way) => {
            let state = way.CurrentExpandCollapseState().ok()?;
            (state != ExpandCollapseState_LeafNode).then_some(state == ExpandCollapseState_Expanded)
        }
        None => {
            let list = list_in(uia, field, TreeScope_Children)?;
            Some(place_of(&list).is_some_and(|place| place.is_valid()))
        }
    }
}

/// Whether an entry says that it can be chosen. A plain point of a list on a page is told as an
/// entry, too.
unsafe fn is_for_choosing(entry: &IUIAutomationElement) -> bool {
    let is_chosen = entry.GetCachedPropertyValue(UIA_IsSelectionItemPatternAvailablePropertyId);
    let role = entry.GetCachedPropertyValue(UIA_AriaRolePropertyId).ok();
    let role = role.and_then(|role| BSTR::try_from(&role).ok());
    is_chosen.is_ok_and(|told| bool::try_from(&told) == Ok(true))
        // An option that does not say whether it is chosen cannot be asked to be.
        || role.is_some_and(|role| is_option(&role.to_string()))
}

/// Whether a role of a page is that of an option. A page can name more than one.
fn is_option(role: &str) -> bool {
    role.split_whitespace().next() == Some("option")
}

/// The list that an entry is in.
unsafe fn list_around(
    uia: &IUIAutomation,
    entry: &IUIAutomationElement,
) -> windows::core::Result<IUIAutomationElement> {
    /// An entry can be in a group of its list.
    const HIGHEST: usize = 3;
    let walker = uia.ControlViewWalker()?;
    let nearest = walker.GetParentElement(entry)?;
    let mut at = nearest.clone();
    for _ in 0..HIGHEST {
        if at.CurrentControlType()? == UIA_ListControlTypeId {
            return Ok(at);
        }
        let Ok(next) = walker.GetParentElement(&at) else {
            break;
        };
        at = next;
    }
    Ok(nearest)
}

/// The controls that a page says a field controls.
unsafe fn controlled_by(field: &IUIAutomationElement) -> Vec<IUIAutomationElement> {
    let Ok(all) = field.CurrentControllerFor() else {
        return Vec::new();
    };
    let count = all.Length().unwrap_or(0);
    (0..count).filter_map(|n| all.GetElement(n).ok()).collect()
}

/// Scroll to an entry. One that has not been made yet has to be made first.
unsafe fn bring(entry: &IUIAutomationElement) -> bool {
    let made = pattern::<IUIAutomationVirtualizedItemPattern>(entry, UIA_VirtualizedItemPatternId);
    if let Some(made) = made {
        let _ = made.Realize();
    }
    let way = pattern::<IUIAutomationScrollItemPattern>(entry, UIA_ScrollItemPatternId);
    way.is_some_and(|way| way.ScrollIntoView().is_ok())
}

/// What has to be known about an entry. All that is asked about other controls would take a program
/// with some hundred entries too long.
pub(super) unsafe fn few_details(
    uia: &IUIAutomation,
) -> windows::core::Result<IUIAutomationCacheRequest> {
    let details = uia.CreateCacheRequest()?;
    for property in [
        UIA_NamePropertyId,
        UIA_ControlTypePropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_IsPasswordPropertyId,
        UIA_IsEnabledPropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_NativeWindowHandlePropertyId,
        UIA_SelectionItemIsSelectedPropertyId,
        UIA_ToggleToggleStatePropertyId,
    ] {
        details.AddProperty(property)?;
    }
    Ok(details)
}

unsafe fn place_of(control: &IUIAutomationElement) -> Option<Rect> {
    let at = control.CurrentBoundingRectangle().ok()?;
    Some(Rect::new(at.left, at.top, at.right, at.bottom))
}

pub(super) unsafe fn is_kind(
    uia: &IUIAutomation,
    kind: UIA_CONTROLTYPE_ID,
) -> windows::core::Result<IUIAutomationCondition> {
    uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))
}

pub(super) unsafe fn is_entry(
    uia: &IUIAutomation,
) -> windows::core::Result<IUIAutomationCondition> {
    is_kind(uia, UIA_ListItemControlTypeId)
}

unsafe fn list_in(
    uia: &IUIAutomation,
    control: &IUIAutomationElement,
    scope: TreeScope,
) -> Option<IUIAutomationElement> {
    let list = is_kind(uia, UIA_ListControlTypeId).ok()?;
    control.FindFirst(scope, &list).ok()
}

/// What tells a control from all others for as long as it is there.
unsafe fn id_of(control: &IUIAutomationElement) -> windows::core::Result<Vec<i32>> {
    let id: *mut SAFEARRAY = control.GetRuntimeId()?;
    let numbers = || {
        let (first, last) = (SafeArrayGetLBound(id, 1)?, SafeArrayGetUBound(id, 1)?);
        (first..=last)
            .map(|n| {
                let mut number = 0i32;
                SafeArrayGetElement(id, &n, std::ptr::from_mut(&mut number).cast())?;
                Ok(number)
            })
            .collect()
    };
    let numbers = numbers();
    SafeArrayDestroy(id)?;
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: i32, name: &str, in_view: bool) -> ListEntry {
        ListEntry {
            node: ElementNode {
                name: name.into(),
                runtime_id: vec![id],
                ..ElementNode::default()
            },
            in_view,
        }
    }

    fn look(entries: Vec<ListEntry>) -> ListLook {
        ListLook {
            entries,
            ..ListLook::default()
        }
    }

    #[test]
    fn a_field_to_search_in_belongs_to_the_list_and_the_form_does_not() {
        let list = Some(Rect::new(400, 300, 600, 500));
        assert!(can_belong_to(list, Rect::new(405, 260, 595, 290)), "search");
        assert!(can_belong_to(list, Rect::new(500, 510, 590, 540)), "button");
        assert!(can_belong_to(list, Rect::default()), "nobody can see it");
        assert!(!can_belong_to(list, Rect::new(100, 260, 300, 290)), "form");
        assert!(!can_belong_to(None, Rect::new(405, 260, 595, 290)));
    }

    #[test]
    fn a_list_is_passed_page_by_page() {
        // Ten of a hundred entries can be seen: 90 are the whole way.
        let mut at = 0.0;
        let mut pages = 0;
        while at < 100.0 {
            let next = next_page(at, 10.0, 10);
            // In entries: never farther than what can be seen.
            assert!(next > at && (next - at) * 0.9 < 9.0, "{at} {next}");
            (at, pages) = (next, pages + 1);
        }
        assert_eq!(pages, 11);
        // Of three entries one stays in view.
        assert!((next_page(0.0, 3.0, 3) * 0.97 - 1.5).abs() < 0.01);
        // Everything can be seen, or next to nothing.
        assert_eq!(next_page(0.0, 100.0, 5), 100.0);
        assert!(next_page(0.0, 0.0, 0) > 0.0);
    }

    #[test]
    fn what_was_seen_before_is_counted_once() {
        let page = |first: i32, names: &[&str]| {
            let entries = (first..).zip(names).map(|(id, name)| entry(id, name, true));
            look(entries.collect())
        };
        let mut passed = ListPassed::default();
        assert!(passed.add(&page(1, &["Ohio", "Utah", "Iowa"])));
        // The last two come again, and one of them was made anew.
        assert!(passed.add(&page(20, &["Utah", "Iowa", "Ohio"])));
        let names = |passed: &ListPassed| -> Vec<String> {
            passed.entries.iter().map(|it| it.name.clone()).collect()
        };
        // Two that say the same are two.
        assert_eq!(names(&passed), ["Ohio", "Utah", "Iowa", "Ohio"]);
        assert!(!passed.add(&page(40, &["Maine"])), "something lies between");
        assert_eq!(passed.entries.len(), 5);
    }

    #[test]
    fn only_what_can_be_seen_tells_that_a_list_has_moved() {
        let first = look(vec![entry(1, "Ohio", true), entry(2, "Utah", true)]);
        let mut next = look(vec![entry(2, "Utah", true), entry(3, "Ohio", true)]);
        assert!(next.has(&first.entries[1]) && !next.has(&first.entries[0]));
        assert!(!next.shows_the_same(&first));
        next.entries.push(entry(4, "Iowa", false));
        let shown = look(next.entries[..2].to_vec());
        assert!(next.shows_the_same(&shown));
        // The id of an entry that is out of view goes to another one.
        assert!(!is_same(
            &entry(1, "Ohio", true).node,
            &entry(1, "Iowa", true).node
        ));
    }

    #[test]
    fn an_entry_that_is_cut_off_is_scrolled_to_first() {
        let list = Some(Rect::new(0, 100, 200, 200));
        let at = |top: i32| is_inside(Rect::new(0, top, 200, top + 22), list);
        assert!(at(100) && at(178) && at(185));
        assert!(!at(188) && !at(189) && !at(200) && !at(80));
        assert!(is_inside(Rect::new(0, 900, 200, 922), None));
    }

    #[test]
    fn a_blank_line_is_missing_only_where_the_program_draws_it() {
        let lines = ["", "Germany (+49)"].map(String::from);
        let (drawn, has_texts) = (0x13, 0x200);
        assert!(are_all_read(&lines, 0x3), "a line for no choice");
        assert!(are_all_read(&lines, drawn | has_texts));
        assert!(!are_all_read(&lines, drawn) && !are_all_read(&lines, 0x23));
        assert!(are_all_read(&lines[1..], drawn));
    }

    #[test]
    fn a_point_of_a_list_is_no_option() {
        assert!(is_option("option") && is_option("option listitem"));
        assert!(!is_option("listitem") && !is_option("") && !is_option("optional"));
    }

    #[test]
    fn a_list_without_a_state_is_closed_when_nothing_shows() {
        let with = |is_open, in_view| ListLook {
            is_open,
            ..look(vec![entry(1, "Ohio", in_view)])
        };
        assert!(with(None, false).is_closed() && !with(None, true).is_closed());
        assert!(with(Some(false), true).is_closed() && !with(Some(true), false).is_closed());
    }
}
