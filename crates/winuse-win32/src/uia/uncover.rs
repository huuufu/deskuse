//! Brings a control to where it can be hit: out of the end of its list, or out from under
//! something that stays where it is while the page moves, such as a header or a banner.

use std::time::{Duration, Instant};

use windows::Win32::UI::Accessibility::{
    IUIAutomationElement, IUIAutomationScrollItemPattern, UIA_ScrollItemPatternId,
};
use winuse_common::Rect;

use super::fields::ask_for;
use super::views::moves_around;
use super::{find_control, pattern, ControlAt};

/// How long all of one way may take.
const TAKES: Duration = Duration::from_millis(1_500);
/// How long a program may need to begin with it.
const BEGINS_WITHIN: Duration = Duration::from_millis(250);
/// Some pages glide to the place.
const GLIDES_FOR: Duration = Duration::from_millis(800);
/// What lies over the middle of a view is not at its edge. In parts of its length.
const FROM_THE_MIDDLE: f64 = 0.12;
/// It is there when two looks see it at the same place.
const BETWEEN_LOOKS: Duration = Duration::from_millis(15);

/// A way to bring a control to where it can be hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// Its program shows all of it. This is for one that is cut off.
    IntoView,
    /// What is around it moves up or down until the control is in the middle. This is for one
    /// under a header, or under a banner at the lower end.
    UpOrDown,
    /// The same for one under a column that stays where it is.
    Sideways,
}

/// Bring a control to another place, in the first way that moves it and is not among the `tried`
/// ones. Returns the way and the new place, and `None` when it stays where it is.
pub(crate) fn uncover(control: ControlAt, tried: Vec<Way>) -> Option<(Way, Rect)> {
    let answer = ask_for(TAKES, move |uia, questions| unsafe {
        // SAFETY: this runs on the thread that made `uia`.
        let el = find_control(uia, control).ok()?;
        let before = place_of(&el)?;
        let around = |across| moves_around(uia, questions, control.hwnd, &el, across);
        let (down, across) = (around(false), around(true));
        // The program would do nothing for one that is not cut off, and that could only be
        // waited for.
        let views = || [&down, &across].into_iter().flatten();
        if !tried.contains(&Way::IntoView) && views().any(|view| view.cuts_off(before)) {
            let scrolls = pattern::<IUIAutomationScrollItemPattern>(&el, UIA_ScrollItemPatternId);
            let has_moved = scrolls.filter(|scrolls| scrolls.ScrollIntoView().is_ok());
            if let Some(now) = has_moved.and_then(|_| comes_to_rest(&el, before)) {
                return Some((Way::IntoView, now));
            }
        }
        let mut ways = [(Way::UpOrDown, down), (Way::Sideways, across)].map(|(way, view)| {
            let way_to_go = view.as_ref().map_or(0.0, |view| view.to_its_middle(before));
            (way, view, way_to_go)
        });
        // What stays in its place is at an edge, most of the time at the closest one.
        ways.sort_by(|a, b| b.2.total_cmp(&a.2));
        ways.into_iter().find_map(|(way, view, way_to_go)| {
            let is_new = way_to_go >= FROM_THE_MIDDLE && !tried.contains(&way);
            let has_moved = is_new && view?.brings_to_its_middle(before);
            Some((way, has_moved.then(|| comes_to_rest(&el, before))??))
        })
    });
    answer.flatten()
}

/// Move what is around a control so that it is at `place` again, where it was before.
pub(crate) fn put_back(control: ControlAt, place: Rect) {
    let _ = ask_for(TAKES, move |uia, questions| unsafe {
        // SAFETY: as above.
        let el = find_control(uia, control).ok()?;
        let now = place_of(&el)?;
        for (across, by) in [(false, now.top - place.top), (true, now.left - place.left)] {
            if by != 0 {
                moves_around(uia, questions, control.hwnd, &el, across)?.moves_by(by);
            }
        }
        Some(())
    });
}

unsafe fn place_of(el: &IUIAutomationElement) -> Option<Rect> {
    let at = el.CurrentBoundingRectangle().ok()?;
    Some(Rect::new(at.left, at.top, at.right, at.bottom))
}

/// Wait until a control has moved away from a place, and stands still.
unsafe fn comes_to_rest(el: &IUIAutomationElement, before: Rect) -> Option<Rect> {
    let (asked, mut last) = (Instant::now(), before);
    loop {
        std::thread::sleep(BETWEEN_LOOKS);
        let now = place_of(el)?;
        let limit = match now == before {
            true => BEGINS_WITHIN,
            false => GLIDES_FOR,
        };
        if (now == last && now != before) || asked.elapsed() >= limit {
            return Some(now).filter(|now| *now != before);
        }
        last = now;
    }
}
