//! The calendar that a field of a page opens. In many pages a click on the field is enough for
//! that, and then the calendar gets all keys until it is closed again.

use std::cell::Cell;
use std::time::{Duration, Instant};

use winuse_common::{WinUseError, WinUseResult};

use super::{covered, InParts};
use crate::behind::{children_of, class_of};
use crate::dpi::{floating_popups, get_root_window_hwnd};
use crate::page::is_page;
use crate::uia::{NumberPart, PlaceOfPart};

const PAUSE: Duration = Duration::from_millis(5);
/// How long a click takes to open one. It was never more than 50 ms.
const OPENS_WITHIN: Duration = Duration::from_millis(120);
/// The first one of a browser takes longer, and the page tells nothing until it is there.
pub(super) const FIRST_OPENS_WITHIN: Duration = Duration::from_millis(1_500);

/// What a page has open over the window that `inside` is in: the calendar of a field, a list. The
/// tool tips and menus that a browser draws itself have no page in them.
pub(super) fn open_over(inside: isize) -> Vec<isize> {
    let shows_a_page = |popup: isize| {
        let mut inside = children_of(popup);
        is_page(popup) && inside.any(|child| class_of(child) == "Chrome_RenderWidgetHostHWND")
    };
    let popups = floating_popups(get_root_window_hwnd(inside));
    let popups = popups.into_iter().map(|(popup, _)| popup);
    popups.filter(|&popup| shows_a_page(popup)).collect()
}

/// Closes what a field opens while it is filled in, and nothing else. Escape goes to an open
/// calendar, but without one it can close the dialog that the field is in.
pub(super) struct Pickers {
    /// These have nothing to do with the field.
    others: Vec<isize>,
    has_closed_one: bool,
    /// How long a click may take to open one. Only one that may do it is waited for.
    opens_within: Cell<Duration>,
    /// The first one of a covered page has had its time.
    has_waited: Cell<bool>,
    /// One has opened without a click: the page does that when the field says a date, mostly with
    /// the calendar of the next field.
    opens_by_itself: Cell<bool>,
}

impl Pickers {
    /// Close one that is open already with a click on the field, which has these `parts`. Unlike
    /// Escape, that leaves what a person has chosen in it.
    pub fn close_those_before(field: &impl InParts, parts: &[NumberPart]) -> WinUseResult<Self> {
        let open = field.open_pickers();
        let all = Self {
            others: open.clone(),
            has_closed_one: false,
            opens_within: Cell::new(Duration::ZERO),
            has_waited: Cell::new(false),
            opens_by_itself: Cell::new(false),
        };
        if open.is_empty() {
            return Ok(all);
        }
        let Some((place, is_on_the_button)) = place_to_click(parts) else {
            return Ok(all);
        };
        if field.is_covered(place) {
            return Err(covered());
        }
        all.opens_within.set(OPENS_WITHIN);
        if is_on_the_button {
            all.expect_one();
        }
        field.click(place)?;
        is_soon(|| !field.open_pickers().iter().any(|it| open.contains(it)));
        all.close_after_click(field)?;
        Ok(Self {
            others: field.open_pickers(),
            has_closed_one: true,
            ..all
        })
    }

    /// Whether one was open before.
    pub fn has_closed_one(&self) -> bool {
        self.has_closed_one
    }

    /// The next click is one on the button that opens it.
    pub fn expect_one(&self) {
        self.opens_within.set(FIRST_OPENS_WITHIN);
    }

    /// Close what a click on the field has opened. True when there was something.
    pub fn close_after_click(&self, field: &impl InParts) -> WinUseResult<bool> {
        let (clicked, within) = (Instant::now(), self.opens_within.take());
        while !self.is_open(field) && clicked.elapsed() < within {
            std::thread::sleep(PAUSE);
        }
        self.close(field)
    }

    /// Close one that has opened while the field was filled in. True when there was one: it may have
    /// got some of the keys.
    pub fn close_after_keys(&self, field: &impl InParts) -> WinUseResult<bool> {
        let has_opened = self.close(field)?;
        self.opens_by_itself
            .set(has_opened || self.opens_by_itself.get());
        Ok(has_opened)
    }

    /// Whether one opens after a key, and would get the next one.
    pub fn opens_by_itself(&self) -> bool {
        self.opens_by_itself.get()
    }

    /// Close what the last key has opened, in a page that is known to do that.
    pub fn close_after_key(&self, field: &impl InParts) -> WinUseResult<()> {
        if self.opens_by_itself() {
            self.opens_within.set(OPENS_WITHIN);
            self.close_after_click(field)?;
        }
        Ok(())
    }

    /// The same in a page that another window covers. It shows no calendar, but one opens for a
    /// moment all the same, and takes the keys. Only the first one of a browser is slow.
    pub fn let_an_unseen_one_go(&self, field: &impl InParts) {
        /// The first one was there for up to 200 ms.
        const GOES_WITHIN: Duration = Duration::from_millis(500);
        if !self.has_waited.replace(true) {
            field.wait(GOES_WITHIN);
        }
    }

    /// Close what the field has opened. True when there was something.
    pub fn close(&self, field: &impl InParts) -> WinUseResult<bool> {
        /// When something was chosen in it, the first Escape only takes that back.
        const TIMES: usize = 2;
        if !self.is_open(field) {
            return Ok(false);
        }
        // The next click may do the same.
        self.opens_within.set(OPENS_WITHIN);
        for _ in 0..TIMES {
            field.press(&["escape"])?;
            if is_soon(|| !self.is_open(field)) {
                return Ok(true);
            }
        }
        Err(WinUseError::NotSupported(
            "The calendar of this field is open and does not close. Look at the field (observe) before you go on."
                .into(),
        ))
    }

    pub fn is_open(&self, field: &impl InParts) -> bool {
        let open = field.open_pickers();
        open.iter().any(|picker| !self.others.contains(picker))
    }
}

/// Where a click puts the cursor into a field with these parts: into one of them, or on its
/// button, which is told with it.
pub(super) fn place_to_click(parts: &[NumberPart]) -> Option<((i32, i32), bool)> {
    let enabled = || parts.iter().filter(|part| part.is_enabled);
    let free = enabled().find_map(|part| match part.place {
        PlaceOfPart::Free(place) => Some((place, false)),
        _ => None,
    });
    let on_the_button = || {
        enabled().find_map(|part| match part.place {
            PlaceOfPart::UnderTheButton(place) => Some((place, true)),
            _ => None,
        })
    };
    free.or_else(on_the_button)
}

/// Wait until something is so. False when that takes too long.
fn is_soon(is_so: impl Fn() -> bool) -> bool {
    const WITHIN: Duration = Duration::from_millis(400);
    let began = Instant::now();
    while !is_so() {
        if began.elapsed() >= WITHIN {
            return false;
        }
        std::thread::sleep(PAUSE);
    }
    true
}
