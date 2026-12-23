//! Finds a control of an observation again when the window has several with its name: the box in
//! each row of a list, "Delete" beside each file.
//!
//! The number of a control stands for the one that was seen, and not for its place. A new mail at
//! the top moves every row down by one, and then the box of another mail is where this one was.
//! What stands beside it tells them apart, as it does for a person.

use super::behind::stays;
use super::*;

/// Whether two controls can only be told apart by their places.
fn is_alike(a: &ElementNode, b: &ElementNode) -> bool {
    (&a.control_type, a.is_password, &a.name) == (&b.control_type, b.is_password, &b.name)
}

/// Whether an observation shows more than one control like this one.
pub(super) fn has_twins(el: &ElementNode, seen: &[ElementNode]) -> bool {
    seen.iter().filter(|other| is_alike(el, other)).count() > 1
}

/// What stands in the same row as a control: the names of all other things in it.
fn beside<'a>(el: &ElementNode, all: &'a [ElementNode]) -> Vec<&'a str> {
    /// What is so much higher holds more than one row.
    const MUCH: i32 = 10;
    let (_, middle) = el.rect.center();
    let within = |y: i32, rect: Rect| (rect.top..rect.bottom).contains(&y);
    let in_the_row = all.iter().filter(|other| {
        let (_, y) = other.rect.center();
        (within(y, el.rect) || within(middle, other.rect))
            && other.rect.height() <= MUCH * el.rect.height()
            && !(is_alike(el, other) && stays(el.rect, other.rect))
    });
    let names = in_the_row.map(|other| other.name.as_str());
    names.filter(|name| !name.is_empty()).collect()
}

/// How many of these names are among the others.
fn shared(before: &[&str], mut now: Vec<&str>) -> usize {
    let found = before.iter().filter(|name| {
        let at = now.iter().position(|other| other == *name);
        at.map(|at| now.swap_remove(at)).is_some()
    });
    found.count()
}

/// What stands beside a control and beside none of its twins. That all mails are from today says
/// nothing about which one it is.
fn only_beside<'a>(el: &ElementNode, seen: &'a [ElementNode]) -> Vec<&'a str> {
    let twins = seen
        .iter()
        .filter(|other| is_alike(el, other) && other.rect != el.rect);
    let elsewhere: Vec<&str> = twins.flat_map(|twin| beside(twin, seen)).collect();
    let mut own = beside(el, seen);
    own.retain(|name| !elsewhere.contains(name));
    own
}

/// The control `el` of an observation that has `seen` all of this, among those that are there
/// `now`. `None` when it is gone, or nobody can tell which one it is.
pub(super) fn find_again<'a>(
    el: &ElementNode,
    seen: &[ElementNode],
    now: &'a [ElementNode],
) -> Option<&'a ElementNode> {
    let alike = now.iter().filter(|other| is_alike(el, other));
    let is_at_its_place = |other: &ElementNode| stays(el.rect, other.rect);
    let before = only_beside(el, seen);
    if before.is_empty() {
        return alike.into_iter().find(|other| is_at_its_place(other));
    }
    let rated: Vec<(usize, &ElementNode)> = alike
        .map(|other| (shared(&before, beside(other, now)), other))
        .collect();
    let best = rated.iter().map(|(how_much, _)| *how_much).max()?;
    let mut best_ones = rated
        .iter()
        .filter(|(how_much, _)| *how_much == best)
        .map(|(_, other)| *other);
    // The amount in the row may be another one now, and its price, too. In another place more has
    // to be as it was.
    if 2 * best >= before.len() {
        if let Some(there) = best_ones.clone().find(|other| is_at_its_place(other)) {
            return Some(there);
        }
    }
    let one = best_ones.next().filter(|_| 2 * best > before.len());
    one.filter(|_| best_ones.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list of mails, each with a box, from this line downwards.
    fn inbox(top: i32, mails: &[(&str, &str)]) -> Vec<ElementNode> {
        let part = |kind: &str, name: &str, left: i32, y: i32| ElementNode {
            control_type: kind.into(),
            name: name.into(),
            rect: Rect::new(left, y, left + 60, y + 16),
            ..ElementNode::default()
        };
        let rows = mails.iter().enumerate().flat_map(|(n, (mail, time))| {
            let y = top + 30 * n as i32;
            [
                part("CheckBox", "Select", 10, y),
                part("Text", mail, 100, y),
                part("Text", time, 300, y),
            ]
        });
        let around = ElementNode {
            control_type: "Document".into(),
            name: "Inbox".into(),
            rect: Rect::new(0, 0, 800, 600),
            ..ElementNode::default()
        };
        std::iter::once(around).chain(rows).collect()
    }

    /// The row in which the box is found that stood beside `mail`.
    fn row_of(mail: &str, seen: &[ElementNode], now: &[ElementNode]) -> Option<String> {
        let name = |rows: &[ElementNode], y: i32| {
            let mut texts = rows.iter().filter(|el| el.control_type == "Text");
            texts.find(|el| el.rect.top == y).map(|el| el.name.clone())
        };
        let mut boxes = seen.iter().filter(|el| el.control_type == "CheckBox");
        let own = boxes.find(|el| name(seen, el.rect.top).as_deref() == Some(mail))?;
        assert!(has_twins(own, seen));
        find_again(own, seen, now).and_then(|el| name(now, el.rect.top))
    }

    /// The box of "Mail C" was asked for by its number. "Mail B" had come to its place.
    #[test]
    fn a_new_row_at_the_top_does_not_change_which_one_is_meant() {
        let seen = inbox(
            100,
            &[("Mail A", "9:01"), ("Mail B", "9:00"), ("Mail C", "8:55")],
        );
        let same = Some("Mail C".to_string());
        assert_eq!(row_of("Mail C", &seen, &seen), same);
        let now = inbox(
            100,
            &[
                ("New", "9:05"),
                ("Mail A", "9:01"),
                ("Mail B", "9:00"),
                ("Mail C", "8:55"),
            ],
        );
        assert_eq!(row_of("Mail C", &seen, &now), same);
        // Scrolled, or a line was added above the list.
        assert_eq!(
            row_of("Mail C", &seen, &inbox(114, &[("Mail C", "8:55")])),
            same
        );
        // It was deleted, and the next one has come up.
        let now = inbox(
            100,
            &[("Mail A", "9:01"), ("Mail B", "9:00"), ("Mail D", "8:50")],
        );
        assert_eq!(row_of("Mail C", &seen, &now), None);
    }

    /// What is the same in every row says nothing.
    #[test]
    fn only_what_is_in_no_other_row_counts() {
        let today = |mails: &[&'static str]| -> Vec<ElementNode> {
            let mails: Vec<(&str, &str)> = mails.iter().map(|mail| (*mail, "today")).collect();
            inbox(100, &mails)
        };
        let seen = today(&["Mail A", "Mail B", "Mail C"]);
        let now = today(&["Mail A", "Mail B", "Mail D"]);
        assert_eq!(row_of("Mail C", &seen, &now), None);
        assert_eq!(row_of("Mail B", &seen, &now), Some("Mail B".into()));
    }

    /// "+" was pressed twice by its number: the amount and the price were other ones by then.
    #[test]
    fn a_row_may_change_a_little() {
        let boxes = |rows: &[ElementNode]| -> Vec<ElementNode> {
            let all = rows.iter().filter(|el| el.control_type == "CheckBox");
            all.cloned().collect()
        };
        let seen = inbox(100, &[("Bolts", "3.00"), ("Nails", "5.00")]);
        let now = inbox(100, &[("Bolts", "3.00"), ("Nails", "10.00")]);
        let own = &boxes(&seen)[1];
        let found = |now: &[ElementNode]| find_again(own, &seen, now).map(|el| el.rect.top);
        assert_eq!(found(&now), Some(130));
        // In another place that is not enough.
        let moved = inbox(160, &[("Bolts", "3.00"), ("Nails", "10.00")]);
        assert_eq!(found(&moved), None);
        let more = |rows: Vec<ElementNode>, y: i32| [&rows[..], &[named("Steel", y)]].concat();
        let (seen, moved) = (more(seen.clone(), 130), more(moved, 190));
        let found = find_again(own, &seen, &moved).map(|el| el.rect.top);
        assert_eq!(found, Some(190));
        // Nothing stands beside it.
        let alone = boxes(&seen);
        let found = find_again(&alone[1], &alone, &alone).map(|el| el.rect.top);
        assert_eq!(found, Some(130));
    }

    fn named(name: &str, y: i32) -> ElementNode {
        ElementNode {
            control_type: "Text".into(),
            name: name.into(),
            rect: Rect::new(400, y, 460, y + 16),
            ..ElementNode::default()
        }
    }
}
