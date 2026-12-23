//! What a scrolled part of a Qt window does not show.
//!
//! Qt tells of everything that is in such a part as if it could be seen, with the place where it
//! would be. That place can be far below the part, on top of other controls. The part is a group
//! that is smaller than the one in it.

use windows::core::VARIANT;
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
    TreeScope_Subtree, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId,
    UIA_GroupControlTypeId,
};
use winuse_common::{ElementNode, Rect};

/// Less than this of a control is no more than its edge.
const NOTHING: i32 = 3;

/// A part that shows only some of what is in it.
struct Opening {
    shows: Rect,
    inside: IUIAutomationElement,
}

fn is_shown(control: Rect, shows: Rect) -> bool {
    let seen = control.intersection(shows);
    seen.is_some_and(|seen| seen.width() >= NOTHING && seen.height() >= NOTHING)
}

/// Whether a group can be the content that another one shows a part of: it begins there, or above
/// it when it was scrolled, and is larger.
fn is_larger(inside: Rect, shows: Rect) -> bool {
    inside.intersection(shows).is_some()
        && (inside.height() > shows.height() || inside.width() > shows.width())
        && inside.intersection(shows) != Some(inside)
}

unsafe fn place_of(el: &IUIAutomationElement) -> Option<Rect> {
    let at = el.CachedBoundingRectangle().ok()?;
    Some(Rect::new(at.left, at.top, at.right, at.bottom))
}

unsafe fn all_in(
    root: &IUIAutomationElement,
    question: &IUIAutomationCondition,
    details: &IUIAutomationCacheRequest,
) -> Option<Vec<IUIAutomationElement>> {
    let all = root.FindAllBuildCache(TreeScope_Subtree, question, details);
    let all = all.ok()?;
    (0..all.Length().ok()?)
        .map(|n| all.GetElement(n).ok())
        .collect()
}

/// Leave out of `nodes`, which were found in `root` with `question`, what cannot be seen.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn leave_out(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    question: &IUIAutomationCondition,
    nodes: &mut Vec<ElementNode>,
) {
    let openings = openings_in(uia, root).unwrap_or_default();
    for Opening { shows, inside } in openings {
        let hidden = || {
            let places = uia.CreateCacheRequest().ok()?;
            places.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
            let all = all_in(&inside, question, &places)?;
            let mut all: Vec<Rect> = all.iter().filter_map(|el| place_of(el)).collect();
            all.retain(|control| !is_shown(*control, shows));
            Some(all)
        };
        for control in hidden().unwrap_or_default() {
            // Something else can really be at this place.
            let at = nodes.iter().position(|node| node.rect == control);
            if let Some(at) = at {
                nodes.remove(at);
            }
        }
    }
}

/// The parts of a window that show only some of what is in them.
unsafe fn openings_in(uia: &IUIAutomation, root: &IUIAutomationElement) -> Option<Vec<Opening>> {
    let is_group = VARIANT::from(UIA_GroupControlTypeId.0);
    let is_group = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &is_group);
    let places = uia.CreateCacheRequest().ok()?;
    places.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
    let groups = all_in(root, &is_group.ok()?, &places)?;
    let walker = uia.ControlViewWalker().ok()?;
    // They come in the order of the tree, so the first one inside of a group follows it.
    let pairs = groups.windows(2).filter_map(|pair| {
        let (shows, inside) = (place_of(&pair[0])?, place_of(&pair[1])?);
        let holds_it = || {
            let around = walker.GetParentElement(&pair[1]).ok()?;
            Some(uia.CompareElements(&around, &pair[0]).ok()?.as_bool())
        };
        (is_larger(inside, shows) && holds_it() == Some(true)).then(|| Opening {
            shows,
            inside: pair[1].clone(),
        })
    });
    Some(pairs.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_seen_counts() {
        let shows = Rect::new(161, 131, 827, 237);
        let content = Rect::new(161, 131, 289, 484);
        assert!(is_larger(content, shows));
        assert!(is_larger(Rect::new(161, 40, 289, 237), shows), "scrolled");
        assert!(!is_larger(Rect::new(161, 131, 289, 200), shows), "it fits");
        assert!(
            !is_larger(Rect::new(161, 300, 289, 900), shows),
            "elsewhere"
        );
        let row = |top: i32| Rect::new(170, top, 280, top + 25);
        assert!(is_shown(row(202), shows));
        assert!(is_shown(row(233), shows), "a part of it");
        assert!(!is_shown(row(235), shows), "its edge");
        assert!(!is_shown(row(264), shows));
    }
}
