//! Finds a control by going down to its place.
//!
//! WPF makes the tree of its controls anew for each question. A question about all of them takes a
//! fifth of a second in a small window and half a second in one with a table, and an action asks
//! several. On the way down only what is around the place is asked, which takes a tenth of that.

use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement, TreeScope_Children,
};
use winuse_common::Rect;

/// Deeper than the controls of any window.
const DEEPEST: usize = 48;

/// How far two places are apart, by the edge that is off the most.
pub(super) fn distance(a: Rect, b: Rect) -> i32 {
    let off = [
        a.left - b.left,
        a.top - b.top,
        a.right - b.right,
        a.bottom - b.bottom,
    ];
    off.into_iter().map(i32::abs).max().unwrap_or(0)
}

pub(super) unsafe fn place_of(el: &IUIAutomationElement) -> windows::core::Result<Rect> {
    let at = el.CachedBoundingRectangle()?;
    Ok(Rect::new(at.left, at.top, at.right, at.bottom))
}

/// Whether something at this place can have the control in it.
fn may_hold(outer: Rect, control: Rect, near: i32) -> bool {
    outer.left - near <= control.left
        && outer.top - near <= control.top
        && outer.right + near >= control.right
        && outer.bottom + near >= control.bottom
}

/// The control of type `kind` (0 for any) below `root` that is no more than `near` pixels off this
/// place; of several the closest one, and the innermost of those. `None` when there is none, or
/// something around it says that it is elsewhere. `places` has to ask for the place and the type.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn go_down(
    uia: &IUIAutomation,
    root: IUIAutomationElement,
    (control, kind): (Rect, i32),
    near: i32,
    places: &IUIAutomationCacheRequest,
) -> windows::core::Result<Option<IUIAutomationElement>> {
    let controls = uia.ControlViewCondition()?;
    let mut best: Option<(i32, IUIAutomationElement)> = None;
    let mut around = vec![root];
    for _ in 0..DEEPEST {
        let mut next = Vec::new();
        for outer in &around {
            let inside = outer.FindAllBuildCache(TreeScope_Children, &controls, places)?;
            for n in 0..inside.Length()? {
                let el = inside.GetElement(n)?;
                let at = place_of(&el)?;
                let off = distance(at, control);
                let fits = off <= near && (kind == 0 || el.CachedControlType()?.0 == kind);
                if fits && best.as_ref().is_none_or(|(so_far, _)| off <= *so_far) {
                    best = Some((off, el.clone()));
                }
                if may_hold(at, control, near) {
                    next.push(el);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        around = next;
    }
    Ok(best.map(|(_, control)| control))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_around_the_place_is_on_the_way() {
        let cell = Rect::new(218, 174, 371, 190);
        let row = Rect::new(209, 173, 891, 192);
        assert!(may_hold(row, cell, 4));
        assert!(may_hold(cell, cell, 4), "a panel of the same size");
        assert!(may_hold(Rect::new(220, 172, 372, 192), cell, 4), "rounded");
        assert!(
            !may_hold(Rect::new(209, 192, 891, 211), cell, 4),
            "the next row"
        );
        assert_eq!(distance(cell, Rect::new(216, 174, 374, 189)), 3);
    }
}
