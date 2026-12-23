//! Finds a control by what it says, the way a person would: "the Save button", "Delete in
//! the row of invoice 42".
//!
//! A call that names its target needs no picture first, which saves the model a whole turn.
//! The names on the screen are not always what one would write, so they are compared without
//! what only decorates them: capitals, an ellipsis at the end, the underlined letter of a
//! menu, a shortcut behind it.

use super::*;

/// Longest text a call may look for.
const WANTED_MAX_CHARS: usize = 200;
/// Most controls that are listed when a name is not enough.
const LISTED_MAX: usize = 20;
/// Most controls of a window that are looked at.
const LOOKED_AT_MAX: usize = 3_000;

/// Longest search through the rows of lists for one that is out of sight. A list can have some
/// ten thousand of them.
pub(super) const IN_ALL_ROWS: Duration = Duration::from_secs(3);
/// The first search while the last action may still have effects. What is looked for may just as
/// well come up by itself, so only the next ones take longer.
const IN_SOME_ROWS: Duration = Duration::from_millis(250);

/// So long something may still come of an action.
pub(super) const LAST_EFFECTS: Duration = Duration::from_millis(2_500);

/// A program that needs longer for an empty message is busy with something else.
pub(super) const ANSWERS_WITHIN: Duration = Duration::from_millis(150);
/// How long a program that does not answer is waited for before a call gives up.
const BUSY_FOR: Duration = Duration::from_millis(2_500);

/// Controls that text is typed into.
const FIELDS: [&str; 5] = ["Edit", "ComboBox", "Document", "Spinner", "DatePicker"];

/// Whether a control takes what is typed. A slider takes a number.
fn takes_text(kind: &str) -> bool {
    FIELDS.contains(&kind) || kind == "Slider"
}

/// What a call looks for.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Wanted {
    pub text: String,
    /// Types of control, empty for any.
    role: Vec<&'static str>,
    /// Only controls that say exactly this.
    exact: bool,
    /// Which one of several, from 1.
    nth: Option<usize>,
    /// The one that is closest to this text.
    near: Option<String>,
    /// Text is going to be typed: a field goes before the label next to it.
    for_text: bool,
    /// The window stays behind others. Without the mouse some words do nothing when they are
    /// clicked, only the row or the button around them.
    behind: bool,
    /// What stands in front of the parameters: `start_` and `end_` for a drag.
    prefix: String,
}

impl Wanted {
    /// `find`, `role`, `exact`, `nth` and `near` of a call, all with `prefix` in front. `None`
    /// when it does not look for anything. The start of a drag also takes the last four
    /// without it; for the end they would mean something else.
    pub fn of(args: &Value, prefix: &str) -> WinUseResult<Option<Self>> {
        let own = |key: &str| args.get(format!("{prefix}{key}")).filter(|v| !v.is_null());
        let Some(text) = own("find") else {
            return Ok(None);
        };
        let get = |key: &str| {
            let bare = args.get(key).filter(|v| !v.is_null() && prefix != "end_");
            own(key).or(bare)
        };
        let text = |v: &Value, name: &str| -> WinUseResult<String> {
            let text = v.as_str().unwrap_or("").trim();
            if text.is_empty() || text.chars().count() > WANTED_MAX_CHARS {
                return Err(WinUseError::InvalidParams(format!(
                    "'{name}' needs a text of at most {WANTED_MAX_CHARS} characters"
                )));
            }
            Ok(text.to_string())
        }(text, "find")?;
        let near = match get("near") {
            Some(near) => match near.as_str().map(str::trim) {
                Some(near) if !near.is_empty() => Some(truncate(near, WANTED_MAX_CHARS)),
                _ => {
                    return Err(WinUseError::InvalidParams(
                        "'near' needs a text that is on the screen".into(),
                    ))
                }
            },
            None => None,
        };
        let role = match get("role").and_then(Value::as_str).map(str::trim) {
            None | Some("") => Vec::new(),
            Some(role) => kinds(role).ok_or_else(|| {
                WinUseError::InvalidParams(format!(
                    "unknown role '{}' (one of: button, link, field, checkbox, radio, combobox, tab, menuitem, item, header, slider, text)",
                    truncate(role, 40)
                ))
            })?,
        };
        Ok(Some(Self {
            text,
            role,
            near,
            exact: get("exact").and_then(Value::as_bool).unwrap_or(false),
            nth: get("nth")
                .and_then(Value::as_u64)
                .filter(|&n| n > 0)
                .map(|n| n as usize),
            for_text: false,
            behind: args.get("background").and_then(Value::as_bool) == Some(true),
            prefix: prefix.to_string(),
        }))
    }

    /// The same call, for typing.
    pub fn for_text(mut self) -> Self {
        self.for_text = true;
        self
    }

    /// For messages: `'Save' (Button)`.
    pub fn describe(&self) -> String {
        let mut out = format!("'{}'", self.text);
        if !self.role.is_empty() {
            out.push_str(&format!(" ({})", self.role.join("/")));
        }
        if let Some(near) = &self.near {
            out.push_str(&format!(" near '{near}'"));
        }
        out
    }

    /// Whether an entry of a menu can be meant.
    pub fn may_be_in_a_menu(&self) -> bool {
        self.near.is_none() && (self.role.is_empty() || self.role.contains(&"MenuItem"))
    }

    /// Whether UI Automation may not find what has just this name. It compares the signs as they
    /// are, and many programs set a nice dash or apostrophe where a person types the plain one.
    fn may_be_set_nicely(&self) -> bool {
        self.text.contains(['-', '\'', '"'])
    }

    /// Whether text that was read from pixels can be meant: it has no type.
    fn may_be_text(&self) -> bool {
        self.role.is_empty() || self.role.contains(&"Text")
    }

    /// The controls that fit, the best first. `nth` counts in this list.
    pub fn fits(&self, controls: &[ElementNode]) -> Fits {
        self.fits_with(controls, page_in(controls))
    }

    /// The same, when a browser shows its page at this place.
    fn fits_with(&self, controls: &[ElementNode], page: Option<Rect>) -> Fits {
        let text = plain(&self.text);
        let anchors: Option<Vec<Rect>> = self.near.as_deref().map(|near| {
            let near = plain(near);
            let said: Vec<(u8, Rect)> = controls
                .iter()
                .filter_map(|el| Some((likeness(&near, false, el)?, el.rect)))
                .collect();
            let best = said.iter().map(|(how, _)| *how).min();
            said.into_iter()
                .filter(|(how, _)| Some(*how) == best)
                .map(|(_, rect)| rect)
                .collect()
        });
        let fits: Vec<(Rank, &ElementNode)> = controls
            .iter()
            .filter(|el| self.role.is_empty() || self.role.contains(&el.control_type.as_str()))
            .filter_map(|el| {
                let far = match &anchors {
                    None => 0,
                    // Nothing says what it has to be near to: nothing fits.
                    Some(anchors) => anchors.iter().map(|a| distance(*a, el.rect)).min()?,
                };
                let (likeness, by_words) = likeness_by(&text, self.exact, el)?;
                if is_the_next_one(&self.text, &el.label()) {
                    return None;
                }
                let (x, y) = el.rect.center();
                let rank = Rank {
                    field: match (self.for_text, takes_text(&el.control_type), likeness) {
                        (false, ..) => 0,
                        (true, true, PART_OF_A_WORD) => 2,
                        (true, false, PART_OF_A_WORD) => 3,
                        (true, true, _) => 0,
                        (true, false, _) => 1,
                    },
                    likeness,
                    // With the mouse the words themselves are the better place, and text goes into
                    // the cell in which they are, not into the row.
                    by_words: by_words && (!self.behind || self.for_text),
                    // What can be used goes before a plain text next to it, what is enabled
                    // before what is not.
                    only_text: !el.is_interactive,
                    in_the_frame: page.is_some_and(|page| !page.contains(x, y))
                        && el.source != OUT_OF_SIGHT,
                    disabled: !el.is_enabled,
                    far,
                    written_otherwise: likeness == 0 && el.label() != self.text,
                };
                Some((rank, el))
            })
            .collect();
        let fits = match page {
            Some(_) => without_the_page(fits, self.for_text),
            None => fits,
        };
        let mut fits = without_what_holds_it(fits);
        fits.sort_by_key(|(rank, _)| *rank);
        reading_order(&mut fits);
        let fits = without_doubles(fits);
        let missing = match fits.is_empty() {
            true => self.of_another_kind(controls),
            false => None,
        };
        Fits {
            equals: fits.iter().take_while(|(r, _)| *r == fits[0].0).count(),
            all: fits.into_iter().map(|(_, el)| el.clone()).collect(),
            sure: false,
            missing: missing.unwrap_or_default(),
        }
    }

    /// Whether there is something with this name that only has another role: the text next to a
    /// box, when the program does not tell of the box.
    fn of_another_kind(&self, controls: &[ElementNode]) -> Option<Missing> {
        if self.role.is_empty() {
            return None;
        }
        let text = plain(&self.text);
        let named = controls.iter().filter_map(|el| {
            let how = likeness(&text, self.exact, el)?;
            // Whole words of the name. That the same letters are somewhere says nothing.
            (how < PART_OF_A_WORD).then_some((how, !el.is_enabled, el.control_type.as_str()))
        });
        let (_, _, kind) = named.min()?;
        Some(Missing::OtherKind(kind.to_string()))
    }

    /// The control that is meant, among those that fit.
    pub fn choose(&self, fits: Fits) -> Found {
        let n = match self.nth {
            Some(nth) => nth - 1,
            None if fits.equals > 1 => return Found::Several(fits.all),
            None => 0,
        };
        match fits.all.get(n) {
            Some(el) => Found::One(Box::new(el.clone())),
            None if fits.all.is_empty() => Found::Nothing,
            // There are not as many.
            None => Found::Several(fits.all),
        }
    }
}

/// The controls that fit, the best first.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Fits {
    pub all: Vec<ElementNode>,
    /// So many of them fit equally well as the first.
    pub equals: usize,
    /// Everything was looked at: what is not in the list is not there. Otherwise the program
    /// did not answer, or its text could not be seen.
    pub sure: bool,
    /// When nothing fits: what is known about the reason.
    pub missing: Missing,
}

/// Why nothing in a window fits.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum Missing {
    /// It is not among what the program shows.
    #[default]
    NotShown,
    /// A control of this type has the name.
    OtherKind(String),
    /// The program answers, but has not told everything in time.
    Unfinished,
    /// The program does not answer.
    Busy,
    /// Other windows cover a browser, and it has told nothing of its page.
    PageUnseen,
}

impl Missing {
    /// Whether the same question can have another answer in a moment.
    fn may_pass(&self) -> bool {
        matches!(self, Self::Unfinished | Self::Busy)
    }

    /// What to do about it, as a sentence with a space in front.
    pub fn advice(&self, prefix: &str) -> String {
        match self {
            Self::NotShown => " It may be scrolled out of sight: scroll with the same 'find' looks further.".into(),
            Self::OtherKind(kind) => format!(
                " There is a {kind} with this name: look for it without '{prefix}role'."
            ),
            Self::Unfinished => " The program has not told of everything in time, so it may be there: call again.".into(),
            Self::Busy => " The program does not answer: wait until it does.".into(),
            Self::PageUnseen => " Other windows cover this browser completely, and it tells nothing of a page that was not in view before: call again with background=false, or ask the person to leave a strip of the window visible. What the picture shows can be clicked with 'x' and 'y'.".into(),
        }
    }
}

impl Fits {
    pub fn none(&self) -> bool {
        self.all.is_empty()
    }
}

/// The likeness of a name in which the text is only a part of a word.
const PART_OF_A_WORD: u8 = 4;

/// How well a control fits; smaller is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    /// When text is going to be typed: a field goes before everything else, unless its name only
    /// has the same letters somewhere. "Ask" is no field with the name "Mask".
    field: u8,
    likeness: u8,
    by_words: bool,
    only_text: bool,
    /// The tab of a browser is called like its page, and often so is a button in it.
    in_the_frame: bool,
    disabled: bool,
    far: i64,
    /// Two names can be the same but for a sign or the capitals. The one that is written like the
    /// text is meant then.
    written_otherwise: bool,
}

/// What was found for a name.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Found {
    One(Box<ElementNode>),
    /// More than one fits equally well. All that fit, the best first.
    Several(Vec<ElementNode>),
    Nothing,
}

/// The types an observation uses for what a call calls a role.
fn kinds(role: &str) -> Option<Vec<&'static str>> {
    let role = role.to_ascii_lowercase().replace([' ', '_', '-'], "");
    Some(match role.as_str() {
        "button" => vec!["Button", "SplitButton"],
        "splitbutton" => vec!["SplitButton"],
        "link" | "hyperlink" => vec!["Link"],
        "field" | "edit" | "textbox" | "textfield" | "input" | "searchbox" => FIELDS.to_vec(),
        "document" | "editor" => vec!["Document", "Edit"],
        "menuitem" | "menu" => vec!["MenuItem"],
        "tab" | "tabitem" => vec!["TabItem"],
        "item" | "listitem" | "option" | "row" => vec!["ListItem", "DataItem", "TreeItem"],
        "treeitem" => vec!["TreeItem"],
        "dataitem" | "cell" => vec!["DataItem"],
        "header" | "columnheader" | "column" => vec!["Header"],
        // A switch is a button with two states in many programs.
        "checkbox" | "switch" | "toggle" => vec!["CheckBox", "Button"],
        "radio" | "radiobutton" => vec!["RadioButton"],
        "combobox" | "dropdown" | "select" => vec!["ComboBox"],
        "slider" => vec!["Slider"],
        "spinner" => vec!["Spinner"],
        "text" | "label" => vec!["Text", "OcrText"],
        _ => return None,
    })
}

/// A name without what only decorates it.
pub(super) fn plain(name: &str) -> String {
    undecorated(name, true)
}

/// The same for an entry of a drop-down list. A letter or a number in brackets at its end is no
/// key to press with Alt there, but what tells it from the next one: "Report (1)", "Report (2)".
pub(super) fn plain_entry(name: &str) -> String {
    undecorated(name, false)
}

fn undecorated(name: &str, may_have_a_key: bool) -> String {
    // A shortcut behind a menu entry is separated by a tab.
    let name = name.split('\t').next().unwrap_or("");
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let c = match c {
            // "&File" underlines a letter, "&&" is a real one.
            '&' if chars.peek() == Some(&'&') => {
                chars.next();
                '&'
            }
            '&' if chars.peek().is_some_and(|n| n.is_alphanumeric()) => continue,
            // Full-width letters and signs, as East Asian programs like to use them.
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            // The signs that a program sets nicely, and that everybody else types plain.
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{2018}'..='\u{201B}' | '\u{2032}' => '\'',
            '\u{201C}'..='\u{201F}' | '\u{2033}' => '"',
            // Marks for the direction of the text, which nobody sees.
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{FEFF}' => continue,
            c => c,
        };
        if c.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.extend(c.to_lowercase());
        }
    }
    let mut rest = out.trim();
    loop {
        let before = rest;
        rest = rest
            .trim_end_matches("...")
            .trim_end_matches('\u{2026}')
            .trim_end_matches(':')
            .trim_end();
        // "(S)" at the end is the letter to press with Alt.
        if let [.., b'(', letter, b')'] = rest.as_bytes() {
            if may_have_a_key && letter.is_ascii_alphanumeric() && rest.len() > 3 {
                rest = rest[..rest.len() - 3].trim_end();
            }
        }
        if rest == before {
            return rest.to_string();
        }
    }
}

/// Whether two names differ in the letter or the number in brackets at their end: "Report (1)" and
/// "Report (2)". It is a key to press with Alt only where one of them has none.
fn is_the_next_one(one: &str, other: &str) -> bool {
    let in_brackets = |name: &str| {
        let whole = plain_entry(name);
        let rest = whole.strip_prefix(&plain(name))?.trim_start();
        (!rest.is_empty()).then(|| rest.to_string())
    };
    let both = in_brackets(one).zip(in_brackets(other));
    both.is_some_and(|(one, other)| one != other)
}

/// How much a name is like `wanted` (without decoration); smaller is better.
pub(super) fn likeness_of_text(wanted: &str, name: &str) -> Option<u8> {
    let name = plain(name);
    if !name.is_empty() && name == wanted {
        return Some(0);
    }
    if wanted.is_empty() {
        return None;
    }
    let mut best = None;
    for (at, part) in name.match_indices(wanted) {
        let before = name[..at].chars().next_back();
        let after = name[at + part.len()..].chars().next();
        let joins = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        let how = match (at, joins(before) || joins(after)) {
            (0, false) => 2,
            (_, false) => 3,
            (_, true) => PART_OF_A_WORD,
        };
        best = Some(best.map_or(how, |b: u8| b.min(how)));
    }
    best
}

/// How much what a control says is like `wanted` (without decoration); smaller is better.
fn likeness(wanted: &str, exact: bool, el: &ElementNode) -> Option<u8> {
    likeness_by(wanted, exact, el).map(|(how, _)| how)
}

/// The same, and whether that is because of the words in it, which its program does not tell as
/// its name.
fn likeness_by(wanted: &str, exact: bool, el: &ElementNode) -> Option<(u8, bool)> {
    let by_name = likeness_of_name(wanted, exact, el);
    let words = el
        .words
        .iter()
        .filter_map(|word| likeness_of_text(wanted, word));
    let by_words = words.filter(|&how| how == 0 || !exact).min();
    match (by_name, by_words) {
        (Some(name), Some(words)) if words < name => Some((words, true)),
        (None, Some(words)) => Some((words, true)),
        (name, _) => name.map(|how| (how, false)),
    }
}

fn likeness_of_name(wanted: &str, exact: bool, el: &ElementNode) -> Option<u8> {
    let name = likeness_of_text(wanted, &el.name);
    if name == Some(0) {
        return name;
    }
    if !el.automation_id.is_empty() && el.automation_id.to_lowercase() == wanted {
        return Some(1);
    }
    // A cell in a table of Windows Forms is called after its column and its row. A person calls it
    // by what stands in it.
    let in_it = el.value.as_deref().filter(|_| el.class_name == OF_A_TABLE);
    let cells = el.cells.iter().map(|cell| cell.text.as_str()).chain(in_it);
    let cell = cells
        .filter_map(|text| likeness_of_text(wanted, text))
        .min();
    if cell == Some(0) {
        return Some(1);
    }
    if exact || wanted.is_empty() {
        return None;
    }
    if name.is_some() {
        return name;
    }
    // What an answer shows of a row, "Size: 10 KB", can be looked for as well.
    let shown = |with_heads: bool| with_heads.then(|| el.shown_value()).flatten();
    let value = shown(!el.cells.is_empty() && wanted.contains(": "));
    let value = plain(value.as_deref().or(el.value.as_deref()).unwrap_or(""));
    (cell.is_some() || value.contains(wanted)).then_some(5)
}

/// How far two controls are apart. The row counts more than the column: "Delete" in the row
/// of an invoice is closer to it than "Delete" in the row below.
fn distance(a: Rect, b: Rect) -> i64 {
    let gap = |a0: i32, a1: i32, b0: i32, b1: i32| i64::from((b0 - a1).max(a0 - b1).max(0));
    let (ay, by) = (a.center().1, b.center().1);
    let in_row = (by >= a.top && by < a.bottom) || (ay >= b.top && ay < b.bottom);
    let across = gap(a.left, a.right, b.left, b.right);
    let down = gap(a.top, a.bottom, b.top, b.bottom);
    if in_row {
        across
    } else {
        across + 4 * down + 1_000
    }
}

/// Put those with the same rank into the order in which a person reads.
fn reading_order(fits: &mut Vec<(Rank, &ElementNode)>) {
    let mut ordered = Vec::with_capacity(fits.len());
    while let Some((rank, _)) = fits.first().copied() {
        let same = fits.iter().take_while(|(r, _)| *r == rank).count();
        let group = fits.drain(..same).map(|(_, el)| el).collect();
        ordered.extend(rows(group).into_iter().flatten().map(|el| (rank, el)));
    }
    *fits = ordered;
}

/// Controls row by row, each row from left to right. What begins above the lower edge of the
/// first one in a row, and has its middle there, stands in that row.
pub(super) fn rows(mut controls: Vec<&ElementNode>) -> Vec<Vec<&ElementNode>> {
    controls.sort_by_key(|el| (el.rect.top, el.rect.left));
    let mut rows: Vec<Vec<&ElementNode>> = Vec::new();
    for el in controls {
        match rows.last_mut() {
            Some(row) if el.rect.center().1 < row[0].rect.bottom => row.push(el),
            _ => rows.push(vec![el]),
        }
    }
    for row in &mut rows {
        row.sort_by_key(|el| el.rect.left);
    }
    rows
}

/// Where the window of a browser, or of a program that is built on one, shows its page.
fn page_in(controls: &[ElementNode]) -> Option<Rect> {
    let documents = controls.iter().filter(|el| el.control_type == "Document");
    match documents.max_by_key(|el| el.rect.area()) {
        Some(page) => is_page(page.hwnd).then_some(page.rect),
        // Among those that were asked for by name the page itself mostly is missing.
        None => place_of_page(controls.first()?.hwnd),
    }
}

/// Without the page itself. Its title often is the name of a button in it, and a click on the page
/// hits what is in its middle. An editor can be a page of its own, but goes behind every field.
fn without_the_page(fits: Vec<(Rank, &ElementNode)>, for_text: bool) -> Vec<(Rank, &ElementNode)> {
    let is_the_page = |el: &ElementNode| el.control_type == "Document";
    let another = fits
        .iter()
        .any(|(_, el)| !is_the_page(el) && takes_text(&el.control_type));
    let keeps_it = for_text && !another;
    let fits = fits.into_iter();
    fits.filter(|(_, el)| keeps_it || !is_the_page(el))
        .collect()
}

/// Without the entries and cells that hold a link, a button or a box that says the same. It is
/// that which a person clicks when they click the words: beside it, nothing opens.
fn without_what_holds_it(fits: Vec<(Rank, &ElementNode)>) -> Vec<(Rank, &ElementNode)> {
    let is_entry = |el: &ElementNode| {
        matches!(
            el.control_type.as_str(),
            "ListItem" | "DataItem" | "TreeItem"
        )
    };
    let holds = |(rank, outer): &(Rank, &ElementNode)| {
        is_entry(outer)
            && fits.iter().any(|(inner_rank, inner)| {
                let (x, y) = inner.rect.center();
                inner.is_interactive
                    && inner.is_enabled
                    && !is_entry(inner)
                    && inner.control_type != "Document"
                    && inner_rank.likeness <= rank.likeness
                    && outer.rect.contains(x, y)
                    && inner.rect.area() <= outer.rect.area()
            })
    };
    fits.iter().filter(|fit| !holds(fit)).copied().collect()
}

/// A list entry and the text inside of it are one thing for a person: keep the better one.
fn without_doubles<'a>(fits: Vec<(Rank, &'a ElementNode)>) -> Vec<(Rank, &'a ElementNode)> {
    let mut kept: Vec<(Rank, &'a ElementNode)> = Vec::new();
    for (rank, el) in fits {
        let (x, y) = el.rect.center();
        let name = plain(&el.label());
        let double = kept.iter().any(|(_, k)| {
            let r = k.rect;
            let inside = r.contains(x, y);
            let other = plain(&k.label());
            inside && (other == name || other.contains(&name) || name.contains(&other))
        });
        if !double {
            kept.push((rank, el));
        }
    }
    kept
}

/// The place of a window together with what floats above it.
fn with_popups(window: &WindowInfo, popups: &[(isize, Rect)]) -> Rect {
    let all = popups.iter().map(|(_, rect)| *rect);
    all.fold(window.rect, |all, rect| all.union(rect))
}

/// What floats above a window: menus, lists and dialogs, with their places.
pub(super) struct Floating {
    /// What the AI may look into.
    pub open: Vec<(isize, Rect)>,
    /// What it must not see anything of: the dialog "Recovery key" of a program whose window
    /// has a harmless title.
    closed: Vec<(isize, Rect)>,
}

impl Floating {
    /// Whether a control belongs to something that must not be seen. One without a window of
    /// its own is reported with the window that was asked, so its place counts as well.
    fn hides(&self, el: &ElementNode) -> bool {
        let (x, y) = el.rect.center();
        self.closed
            .iter()
            .any(|(hwnd, r)| el.hwnd == *hwnd || r.contains(x, y))
    }
}

/// Controls that were found, and whether these are all there are.
#[derive(Default)]
pub(super) struct Controls {
    pub all: Vec<ElementNode>,
    /// How much the program has told, see `UiaCollectResponse`.
    pub told: usize,
    pub complete: bool,
}

/// The places in the text of a window where `wanted` is written, or what it has to be near to.
pub(super) fn places_in(lines: &[TextLine], wanted: &Wanted, hwnd: isize) -> Vec<ElementNode> {
    // Words that are nowhere as they are written are looked for as they may have been read.
    let sought: Vec<(&String, bool)> = [Some(&wanted.text), wanted.near.as_ref()]
        .into_iter()
        .flatten()
        .map(|words| (words, !lines.iter().any(|l| l.part(words, false).is_some())))
        .collect();
    lines
        .iter()
        .filter_map(|line| {
            // Whatever says more than the text is shown whole, so that "Save" and "Save as" can
            // be told apart, but only its own words are hit.
            let mut parts = sought.iter();
            let (part, name) = parts.find_map(|(words, loosely)| line.part(words, *loosely))?;
            Some(ElementNode {
                name,
                control_type: "OcrText".into(),
                rect: part.rect,
                is_enabled: true,
                source: "ocr".into(),
                hwnd,
                ..ElementNode::default()
            })
        })
        .collect()
}

/// Controls with the names an observation would show, secrets removed: what is hidden everywhere
/// else cannot be guessed by looking for it.
pub(super) fn shown_names(
    policy: &PolicyEngine,
    mut controls: Vec<ElementNode>,
) -> Vec<ElementNode> {
    for el in &mut controls {
        // A password field can be found like any other control, so that an action on it is
        // refused by the policy. What is in it is never known here.
        el.redact(|text| policy.redact_text(text));
    }
    controls
}

impl ToolRegistry {
    /// Look for a control in a window: among those with such a name, then among all of them
    /// (names that are written in an unusual way, and what fields contain), and then in the
    /// text that can be read from the pixels.
    pub(super) async fn look_for(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
    ) -> WinUseResult<Fits> {
        let _looking = phase("find");
        if !self.is_host_desktop() {
            let seen = self
                .isolation
                .active()
                .observe(None, 0, true, None, false)
                .await?;
            let mut fits = wanted.fits(&self.shown_names(seen.elements));
            fits.sure = true;
            return Ok(fits);
        }
        let options = self.options_out_of_sight(window).await;
        let mut is_busy = false;
        // What is asked for by its neighbour needs all of them.
        if wanted.near.is_none() {
            // A mere text is not enough for one that means a row, or may not use the mouse.
            let named = match wanted.behind || !wanted.may_be_text() {
                true => Only::Around(wanted.text.clone()),
                false => Only::Named(wanted.text.clone()),
            };
            let mut some = self.controls_now(window, Some(named)).await;
            some.all.extend(options.iter().cloned());
            let fits = wanted.fits(&self.shown_names(some.all));
            let says_it = |el: &ElementNode| likeness_of_text(&plain(&wanted.text), &el.label());
            let is_it = fits.all.first().and_then(says_it) == Some(0);
            if !fits.none() && (is_it || !wanted.may_be_set_nicely()) {
                return Ok(fits);
            }
            is_busy = !some.complete && !self.answers(window, ANSWERS_WITHIN).await;
        }
        let found = match is_busy {
            // It would only be waited for once more.
            true => Controls::default(),
            false => self.controls_now(window, None).await,
        };
        let all = self.shown_names([found.all, options].concat());
        let mut fits = wanted.fits(&all);
        fits.sure = found.complete;
        if !fits.none() {
            return Ok(fits);
        }
        let reason = self.why_missing(window, &all, found.complete).await;
        if reason == Some(Missing::PageUnseen) {
            fits.sure = false;
        }
        let reason = reason.unwrap_or(std::mem::take(&mut fits.missing));
        if !wanted.may_be_text() {
            fits.missing = reason;
            return Ok(fits);
        }
        // A program that tells its controls tells its text, too. Where it tells next to
        // nothing, only the pixels can say what is there.
        let tells = found.told >= self.cfg.capture.ocr_min_uia_elements;
        // In the pixels of a menu there is "Large" in "Extra large", too.
        if tells && self.is_told_soon(window) {
            fits.missing = reason;
            return Ok(fits);
        }
        self.look_before_reading(window).await;
        let read = self.text_in_pixels(window, wanted).await;
        let sure = fits.sure && (tells || read.is_some());
        let mut read = self.shown_names(read.unwrap_or_default());
        if wanted.near.is_some() {
            read.extend(all);
        }
        let mut fits = wanted.fits(&read);
        fits.sure = sure;
        fits.missing = reason;
        Ok(fits)
    }

    /// The options of a drop-down list of a page that is open, as far as the browser tells them as
    /// out of sight. A person can see some of them, and they are chosen without a place.
    async fn options_out_of_sight(&self, window: &WindowInfo) -> Vec<ElementNode> {
        let hwnd = window.hwnd;
        let is_open = || floating_popups(hwnd).iter().any(|(list, _)| is_page(*list));
        if !is_page(hwnd) || !is_open() {
            return Vec::new();
        }
        tokio::task::spawn_blocking(move || uia_options_out_of_sight(hwnd))
            .await
            .unwrap_or_default()
    }

    /// The same, but a program that does not answer is waited for a little.
    pub(super) async fn look_patiently(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
    ) -> WinUseResult<Fits> {
        let until = Instant::now() + BUSY_FOR;
        loop {
            let looked = Instant::now();
            let fits = self.look_for(window, wanted).await?;
            if !fits.none() || fits.missing != Missing::Busy || Instant::now() >= until {
                return Ok(fits);
            }
            self.next_look_at(Some(window), looked, until).await?;
        }
    }

    /// Why something may be missing among `told`, apart from its not being there.
    async fn why_missing(
        &self,
        window: &WindowInfo,
        told: &[ElementNode],
        complete: bool,
    ) -> Option<Missing> {
        let has_page = told.iter().any(|el| el.control_type == "Document");
        if !complete && !self.answers(window, ANSWERS_WITHIN).await {
            return Some(Missing::Busy);
        }
        let hwnd = window.hwnd;
        let is_unseen = tokio::task::spawn_blocking(move || has_stopped_drawing(hwnd));
        if !has_page && is_unseen.await.unwrap_or(false) {
            return Some(Missing::PageUnseen);
        }
        (!complete).then_some(Missing::Unfinished)
    }

    /// What floats above a window, and which part of it the AI may see.
    pub(super) fn floating_above(&self, window: &WindowInfo) -> Floating {
        let (open, closed) = floating_popups(window.hwnd)
            .into_iter()
            .partition(|(hwnd, _)| {
                get_window_info(*hwnd).is_some_and(|w| self.ensure_may_look_into(&w).is_ok())
            });
        Floating { open, closed }
    }

    /// Refuses the windows whose content the AI never gets: password managers, and DeskUse's
    /// own console and dialogs.
    fn ensure_may_look_into(&self, window: &WindowInfo) -> WinUseResult<()> {
        self.ensure_not_self_or_control_window(window, "find")?;
        if self.policy.is_sensitive_window(window) {
            return Err(WinUseError::PolicyDenied(format!(
                "Looking into the blocked/sensitive window '{}' ({}) is forbidden.",
                self.safe_window_title(window),
                window.process_name
            )));
        }
        Ok(())
    }

    /// Refuses the text of a window as a whole while a dialog of it is open that must not be
    /// seen: UI Automation counts the dialog as a part of the window.
    pub(super) fn ensure_nothing_hidden_above(&self, window: &WindowInfo) -> WinUseResult<()> {
        if self.floating_above(window).closed.is_empty() {
            return Ok(());
        }
        Err(WinUseError::PolicyDenied(format!(
            "A blocked/sensitive dialog of '{}' is open, so the text of this window cannot be read as a whole. Read one control of it with 'find'.",
            self.safe_window_title(window)
        )))
    }

    /// The controls of a window and of what floats above it: all of them, or `only` some. A
    /// program that is busy is waited for: what it does not tell is not gone.
    pub(super) async fn controls_of(&self, window: &WindowInfo, only: Option<Only>) -> Controls {
        let until = Instant::now() + BUSY_FOR;
        loop {
            let found = self.controls_now(window, only.clone()).await;
            if found.complete || Instant::now() >= until || self.runtime.ensure_can_act().is_err() {
                return found;
            }
            if self.answers(window, ANSWERS_WITHIN).await {
                return found;
            }
        }
    }

    /// Whether the program of a window answers at all just now, or does so `within` this time.
    pub(super) async fn answers(&self, window: &WindowInfo, within: Duration) -> bool {
        if !self.is_host_desktop() {
            return true;
        }
        let hwnd = window.hwnd;
        tokio::task::spawn_blocking(move || is_window_answering(hwnd, within))
            .await
            .unwrap_or(true)
    }

    /// The controls that the program tells of now, without waiting for it.
    async fn controls_now(&self, window: &WindowInfo, only: Option<Only>) -> Controls {
        let floating = self.floating_above(window);
        let request = UiaCollectRequest {
            hwnd: Some(window.hwnd),
            popups: floating.open.iter().map(|(h, _)| *h).collect(),
            capture_rect: with_popups(window, &floating.open),
            max_elements: LOOKED_AT_MAX,
            max_depth: self.cfg.capture.uia_max_depth,
            // A page with some ten thousand controls needs longer than other windows.
            timeout_ms: if is_page(window.hwnd) { 2_500 } else { 1_500 },
            only,
        };
        let found = tokio::task::spawn_blocking(move || collect_uia_elements(request)).await;
        let Ok(mut found) = found else {
            return Controls::default();
        };
        found.elements.retain(|el| !floating.hides(el));
        Controls {
            all: found.elements,
            told: found.told,
            complete: found.complete,
        }
    }

    /// The places in a window where `wanted` is written, read from the pixels. `None` when they
    /// cannot be read.
    async fn text_in_pixels(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
    ) -> Option<Vec<ElementNode>> {
        let lines = self.read_window(window).await?;
        Some(places_in(&lines, wanted, window.hwnd))
    }

    /// The text in the visible part of a window and what floats above it, from its pixels: those
    /// on the screen, or those of the window itself when it is not in front.
    pub(super) async fn read_window(&self, window: &WindowInfo) -> Option<Vec<TextLine>> {
        if !self.is_in_front(window) {
            let (policy, window) = (Arc::clone(&self.policy), window.clone());
            return tokio::task::spawn_blocking(move || read_behind(&window, &policy))
                .await
                .ok()?
                .ok();
        }
        let place = with_popups(window, &self.floating_above(window).open);
        let place = place.intersection(virtual_screen_rect())?;
        let (policy, hwnd) = (Arc::clone(&self.policy), window.hwnd);
        tokio::task::spawn_blocking(move || read_place(place, hwnd, &policy))
            .await
            .ok()?
            .ok()
    }

    /// Controls with the names an observation would show; see [`shown_names`].
    pub(super) fn shown_names(&self, controls: Vec<ElementNode>) -> Vec<ElementNode> {
        shown_names(&self.policy, controls)
    }

    /// The window in which a call looks for something: the one it asked for, or the one in
    /// front. Never one the AI must not see, and always the whole window: the page in a
    /// browser is a window of its own with another title, and so is a dialog of a password
    /// manager. In a guest mode it is what the last picture showed in front there, as far as
    /// that is known.
    pub(super) fn window_to_search(&self, asked: Option<&WindowInfo>) -> WinUseResult<WindowInfo> {
        if !self.is_host_desktop() {
            let seen = || {
                let last = self.runtime.latest_observation()?;
                last.active_window.clone()
            };
            return Ok(asked.cloned().or_else(seen).unwrap_or_default());
        }
        let hwnd = match asked {
            Some(window) => window.hwnd,
            None => {
                let front = get_foreground_window_info().ok_or_else(|| {
                    WinUseError::FocusFailed(
                        "No window is in front; pass target_window or hwnd to say where to look."
                            .into(),
                    )
                })?;
                front.hwnd
            }
        };
        let root = get_root_window_hwnd(hwnd);
        let owner = get_root_owner_window_hwnd(hwnd);
        let subjects = desktop::window_control_subjects(hwnd, root, owner, get_window_info)?;
        for window in &subjects {
            self.ensure_may_look_into(window)?;
        }
        subjects
            .into_iter()
            .find(|w| w.hwnd == root)
            .ok_or(WinUseError::WindowNotFound(hwnd))
    }

    /// Until when something may still come of the last action: a menu that opens, a page that
    /// loads, a button that can be used at last. In the past when nothing was done lately.
    pub(super) fn last_effects_until(&self) -> Instant {
        let acted = *self.acted.lock();
        acted.map_or_else(Instant::now, |at| at + LAST_EFFECTS)
    }

    /// Whether an action was carried out so shortly before that a page may not have told yet what
    /// it has opened. A menu is told a moment after it is drawn.
    pub(super) fn is_told_soon(&self, window: &WindowInfo) -> bool {
        const TELLS_WITHIN: Duration = Duration::from_millis(250);
        let acted = *self.acted.lock();
        is_page(window.hwnd) && acted.is_some_and(|at| at.elapsed() < TELLS_WITHIN)
    }

    /// The one control a call names, and its window. When it is not there yet, or cannot be
    /// used yet, because the last action has not had all its effects, it is waited for. `to_use`:
    /// when it is scrolled out of sight, it is brought into view.
    pub(super) async fn find_one(
        &self,
        asked: Option<&WindowInfo>,
        wanted: &Wanted,
        to_use: bool,
    ) -> WinUseResult<(WindowInfo, ElementNode)> {
        let mut until = self.last_effects_until();
        let give_up = Instant::now() + BUSY_FOR;
        let mut watching = false;
        let mut search = IN_SOME_ROWS;
        let mut was_missing = false;
        let mut has_come = false;
        loop {
            let looked = Instant::now();
            let is_last = looked >= until;
            if is_last {
                search = IN_ALL_ROWS;
            }
            // The window in front may be another one by now: a dialog has opened.
            let mut window = None;
            let found = match self.window_to_search(asked) {
                Ok(there) => {
                    let there = window.insert(there);
                    let mut fits = self.look_for(there, wanted).await?;
                    if fits.none() && fits.missing.may_pass() {
                        until = until.max(give_up);
                    }
                    let is_known = !matches!(fits.missing, Missing::Busy | Missing::PageUnseen);
                    if to_use
                        && fits.none()
                        && is_known
                        && self.bring_into_view(there, wanted, search).await?
                    {
                        fits = self.look_for(there, wanted).await?;
                    }
                    self.the_one(there, wanted, fits)
                }
                Err(e) => Err(e),
            };
            let page = window.as_ref().filter(|window| is_page(window.hwnd));
            let comes_now = was_missing && !has_come && found.is_ok() && page.is_some();
            // Right after an action it can be there all the same, and nobody was told.
            was_missing = found.is_err() && !page.is_some_and(|page| self.is_told_soon(page));
            if let Some(page) = page.filter(|_| comes_now) {
                has_come = true;
                self.note_arrival(page);
                until = until.max(self.last_effects_until());
            }
            let not_yet = match &found {
                // It is drawn a moment before the page tells of it, and what it tells goes before
                // words from the pixels.
                Ok(el) if comes_now && el.source == "ocr" => true,
                Ok(el) => to_use && !el.is_enabled,
                // For a moment no window is in front while one closes and another one opens.
                Err(
                    WinUseError::ElementNotFound(_)
                    | WinUseError::FocusFailed(_)
                    | WinUseError::Timeout(_),
                ) => true,
                Err(_) => false,
            };
            if !not_yet || !self.is_host_desktop() || (is_last && looked >= until) {
                return match found {
                    Ok(el) => Ok((window.unwrap_or_default(), el)),
                    Err(why) => Err(self.or_in_a_menu(why, window.as_ref(), wanted)),
                };
            }
            if !std::mem::replace(&mut watching, true) {
                self.before_action().await;
            }
            search = (search * 2).min(IN_ALL_ROWS);
            self.next_look_at(window.as_ref(), looked, until).await?;
        }
    }

    /// The control that is meant, or an error that says why there is not exactly one.
    fn the_one(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        fits: Fits,
    ) -> WinUseResult<ElementNode> {
        let missing = fits.missing.clone();
        match wanted.choose(fits) {
            // Its number is one of this look, and nothing that the call knows of.
            Found::One(el) => Ok(ElementNode {
                element_id: 0,
                ..*el
            }),
            Found::Several(all) => {
                let p = &wanted.prefix;
                let (what, title) = (wanted.describe(), self.safe_window_title(window));
                let why = match wanted.nth {
                    // There are not as many.
                    Some(nth) => format!(
                        "'{p}nth' is {nth}, and only {} {what} in window '{title}'. These can be meant:",
                        match all.len() {
                            1 => "one control fits".to_string(),
                            many => format!("{many} controls fit"),
                        }
                    ),
                    None => format!(
                        "{} controls fit {what} in window '{title}'. Say which one: with '{p}nth', with '{p}near' (a text next to it), with '{p}role', or with more of its name.",
                        all.len()
                    ),
                };
                let why = WinUseError::Ambiguous(why);
                Err(why.with_screen_text(self.listed(&all)))
            }
            Found::Nothing => Err(self.nothing_fits(window, wanted, &missing)),
        }
    }

    /// The error for something that was not found.
    pub(super) fn nothing_fits(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        missing: &Missing,
    ) -> WinUseError {
        let (title, program) = (self.safe_window_title(window), &window.process_name);
        let what = wanted.describe();
        if *missing == Missing::Busy {
            return WinUseError::Timeout(format!(
                "Window '{title}' ({program}) does not answer, so it is not known whether anything there says {what}. Nothing was done. Its program is busy: wait with 'find', which goes on as soon as it is there."
            ));
        }
        WinUseError::ElementNotFound(format!(
            "Nothing in window '{title}' ({program}) says {what}.{} Call observe to see what is there.",
            missing.advice(&wanted.prefix)
        ))
    }

    /// Scroll a control into view that its program knows but does not show. False when there
    /// is none. The rows of lists are looked through for no longer than `search`.
    pub(super) async fn bring_into_view(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        search: Duration,
    ) -> WinUseResult<bool> {
        let brought = self.look_out_of_sight(window, wanted, search).await?;
        Ok(brought.control.is_some())
    }

    /// The same, with the lists that have told all of their rows.
    pub(super) async fn look_out_of_sight(
        &self,
        window: &WindowInfo,
        wanted: &Wanted,
        search: Duration,
    ) -> WinUseResult<Brought> {
        if !self.is_host_desktop() || self.runtime.ensure_may_touch().is_err() {
            return Ok(Brought::default());
        }
        self.runtime.ensure_can_act()?;
        self.before_action().await;
        let (hwnd, text, wanted) = (window.hwnd, wanted.text.clone(), wanted.clone());
        let floating = self.floating_above(window);
        let brought = tokio::task::spawn_blocking(move || {
            uia_scroll_into_view(hwnd, &text, search, move |hidden| {
                let mut fits = wanted.fits(hidden).all.into_iter();
                let best = fits.find(|el| !floating.hides(el))?;
                hidden.iter().position(|el| *el == best)
            })
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))?;
        let brought = brought.unwrap_or_default();
        if brought.control.is_some() {
            self.settle(Some(hwnd), Patience::AfterInput).await;
        }
        Ok(brought)
    }

    /// Controls as a list for the model: `1. Button 'Delete' [10, 20, 90, 44]; ...`.
    fn listed(&self, all: &[ElementNode]) -> String {
        let mut out = String::new();
        for (n, el) in all.iter().take(LISTED_MAX).enumerate() {
            out.push_str(&format!(
                "{}nth={}: {} '{}'",
                if n > 0 { "; " } else { "" },
                n + 1,
                el.control_type,
                truncate(&el.label(), 80)
            ));
            if let Some([left, top, right, bottom]) = self.in_picture(el.rect) {
                out.push_str(&format!(" at [{left}, {top}, {right}, {bottom}]"));
            }
        }
        if all.len() > LISTED_MAX {
            out.push_str(&format!("; and {} more", all.len() - LISTED_MAX));
        }
        out
    }

    /// A place on the screen in the coordinates that `x` and `y` of a call have now: those of
    /// the last picture, or of the screen when there was none. `None` when the last picture,
    /// an enlarged part of the screen for example, does not show it: any number would be read
    /// as another place then.
    fn in_picture(&self, r: Rect) -> Option<[i32; 4]> {
        let Some(o) = self.resolve_observation_for_coords(None).ok().flatten() else {
            return Some([r.left, r.top, r.right, r.bottom]);
        };
        let (x, y) = r.center();
        let shown = o.capture_rect;
        if x < shown.left || x >= shown.right || y < shown.top || y >= shown.bottom {
            return None;
        }
        let x = |v: i32| (f64::from(v - shown.left) / o.scale_x).round() as i32;
        let y = |v: i32| (f64::from(v - shown.top) / o.scale_y).round() as i32;
        Some([x(r.left), y(r.top), x(r.right), y(r.bottom)])
    }

    /// Whether the pixels at the place of a window are its own.
    pub(super) fn is_in_front(&self, window: &WindowInfo) -> bool {
        !self.is_host_desktop()
            || get_foreground_window_info().is_some_and(|w| w.hwnd == window.hwnd)
    }

    /// The action `find`: what fits, without touching anything.
    pub(super) async fn find(&self, args: &Value) -> WinUseResult<desktop::Done> {
        let behind = self.stays_behind(args);
        let shown = Shown::start_where(&self.runtime, LiveAction::Look, behind);
        let wanted = Wanted::of(args, "")?.ok_or_else(|| {
            WinUseError::InvalidParams("find needs 'find': what the control says".into())
        })?;
        let asked = self.window_of_call(args).await?;
        let mut until = self.last_effects_until();
        let give_up = Instant::now() + BUSY_FOR;
        let mut was_missing = false;
        let (window, all, missing) = loop {
            let looked = Instant::now();
            let window = self.window_to_search(asked.as_ref())?;
            let fits = self.look_for(&window, &wanted).await?;
            if std::mem::replace(&mut was_missing, fits.none()) && !fits.none() {
                self.note_arrival(&window);
            }
            let is_over = match fits.missing.may_pass() {
                // The program may have become free in the middle of this look.
                true => {
                    until = until.max(give_up);
                    looked >= until
                }
                false => Instant::now() >= until,
            };
            // What the last action opens may still come.
            if !fits.none() || !self.is_host_desktop() || is_over {
                break (window, fits.all, fits.missing);
            }
            self.next_look_at(Some(&window), looked, until).await?;
        };
        if all.is_empty() && missing == Missing::Busy {
            return Err(self.nothing_fits(&window, &wanted, &missing));
        }
        let mut elsewhere = false;
        let elements: Vec<Value> = all
            .iter()
            .take(LISTED_MAX)
            .enumerate()
            .map(|(n, el)| {
                let mut out = json!({
                    "nth": n + 1,
                    "type": el.control_type,
                    "name": truncate(&el.label(), 200)
                });
                // An option of an open list is seen at another place than the one that is told.
                let place = self.in_picture(el.rect);
                match place.filter(|_| el.source != OUT_OF_SIGHT) {
                    Some(place) => out["bbox"] = json!(place),
                    None => elsewhere = true,
                }
                if let Some(value) = el.shown_value() {
                    out["value"] = json!(value);
                }
                for (key, value) in el.state_json() {
                    out[key] = value;
                }
                if !el.is_enabled {
                    out["enabled"] = json!(false);
                }
                out
            })
            .collect();
        let mut payload = json!({ "found": all.len(), "elements": elements });
        if window.hwnd != 0 {
            payload["window"] = json!({
                "hwnd": window.hwnd,
                "title": self.safe_window_title(&window),
                "process_name": window.process_name
            });
        }
        let in_menus = match all.is_empty() {
            true => self.ways_in_menus(&window, &wanted),
            false => Vec::new(),
        };
        if !in_menus.is_empty() {
            payload["in_menus"] = json!(in_menus);
            payload["note"] = json!(
                "Not on the screen, but in a menu of the window: click with 'menu' and this way chooses it, without opening the menu."
            );
        } else if all.is_empty() && behind && self.is_drawn_no_more(Some(&window)).await {
            payload["note"] = json!(behind::OLD_PICTURE);
        } else if all.is_empty() {
            payload["note"] = json!(format!("Nothing on the screen fits.{}", missing.advice("")));
        } else if elsewhere {
            payload["note"] = json!(
                "What has no 'bbox' has no known place in the last picture. Use it with 'find' and 'nth'."
            );
        }
        let summary = format!("found {} for {}", all.len(), wanted.describe());
        shown.done();
        let text = serde_json::to_string(&payload).unwrap_or_default();
        Ok((
            vec![raw_text_content(wrap_untrusted_screen_text(&text))],
            summary,
            RiskLevel::L0ReadOnly,
        ))
    }

    /// The window a call names, looked up without bringing it to the front.
    pub(super) async fn window_of_call(&self, args: &Value) -> WinUseResult<Option<WindowInfo>> {
        if let Some(query) = args.get("target_window").and_then(Value::as_str) {
            if !query.trim().is_empty() {
                return self.resolve_target_window_unique(query).await.map(Some);
            }
        }
        match arg_hwnd(args).or_else(|| self.runtime.locked_hwnd()) {
            Some(hwnd) if self.is_host_desktop() => get_window_info(hwnd)
                .map(Some)
                .ok_or(WinUseError::WindowNotFound(hwnd)),
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::RowCell;

    fn control(name: &str, kind: &str, x: i32) -> ElementNode {
        placed(name, kind, Rect::new(x, 10, x + 60, 34))
    }

    fn placed(name: &str, kind: &str, rect: Rect) -> ElementNode {
        ElementNode {
            name: name.into(),
            control_type: kind.into(),
            is_interactive: kind != "Text",
            is_enabled: true,
            rect,
            source: "uia".into(),
            ..Default::default()
        }
    }

    fn wanted(args: Value) -> Wanted {
        Wanted::of(&args, "").unwrap().unwrap()
    }

    /// The left edges of what is chosen.
    fn found(args: Value, controls: &[ElementNode]) -> Vec<i32> {
        let wanted = wanted(args);
        match wanted.choose(wanted.fits(controls)) {
            Found::One(el) => vec![el.rect.left],
            Found::Several(all) => all.iter().map(|el| el.rect.left).collect(),
            Found::Nothing => Vec::new(),
        }
    }

    const NOTHING: [i32; 0] = [];

    #[test]
    fn names_are_compared_without_their_decoration() {
        for (shown, meant) in [
            ("&File", "file"),
            ("Save &As...", "save as"),
            ("Save As\u{2026}\tCtrl+Shift+S", "save as"),
            ("\u{4fdd}\u{5b58}(S)", "\u{4fdd}\u{5b58}"),
            ("\u{6587}\u{4ef6}(&F)...", "\u{6587}\u{4ef6}"),
            ("  Two \u{3000} words: ", "two words"),
            ("R&&D", "r&d"),
            ("Tom & Jerry", "tom & jerry"),
            ("\u{ff2f}\u{ff2b}", "ok"),
            ("Report \u{2013} 2026", "report - 2026"),
            ("Don\u{2019}t \u{201c}save\u{201d}", "don't \"save\""),
            ("(S)", "(s)"),
            ("", ""),
        ] {
            assert_eq!(plain(shown), meant, "{shown}");
        }
        assert_eq!(plain_entry("Report (2)..."), "report (2)");
        assert!(is_the_next_one("Report (2)", "report (1)"));
        assert!(!is_the_next_one("Report (2)", "Report (2)") && !is_the_next_one("(1)", "(2)"));
        // The key can be missing in one of them.
        assert!(!is_the_next_one(
            "\u{4fdd}\u{5b58}",
            "\u{4fdd}\u{5b58}(&S)..."
        ));
        assert!(!is_the_next_one(
            "\u{4fdd}\u{5b58}(S)",
            "\u{4fdd}\u{5b58}(&S)"
        ));
        assert_eq!(plain_entry("  Two \u{3000} words: "), "two words");
    }

    #[test]
    fn a_number_in_brackets_is_a_part_of_the_name() {
        let first = control("Report (1)", "ListItem", 1);
        let both = [first.clone(), control("Report (2)", "ListItem", 100)];
        assert_eq!(found(json!({"find": "report (2)"}), &both), [100]);
        assert_eq!(found(json!({"find": "Report"}), &both), [1, 100]);
        assert_eq!(found(json!({"find": "Report (2)"}), &[first]), NOTHING);
        let save = [control("\u{4fdd}\u{5b58}(&S)", "Button", 3)];
        assert_eq!(found(json!({"find": "\u{4fdd}\u{5b58}"}), &save), [3]);
    }

    #[test]
    fn of_two_names_that_differ_only_in_signs_the_written_one_is_meant() {
        let nice = "Don\u{2019}t ask \u{2013} ever";
        let all = [
            control(nice, "CheckBox", 0),
            control("Don't ask - ever", "CheckBox", 100),
            control("Save", "Button", 200),
            control("SAVE", "Button", 300),
        ];
        assert_eq!(found(json!({"find": "Don't ask - ever"}), &all), [100]);
        assert_eq!(found(json!({"find": nice}), &all), [0]);
        assert_eq!(found(json!({"find": "SAVE", "exact": true}), &all), [300]);
        // Neither is written like this.
        assert_eq!(found(json!({"find": "save"}), &all), [200, 300]);
    }

    #[test]
    fn the_best_fit_wins_and_equals_are_reported() {
        let all = [
            control("Save as\u{2026}", "MenuItem", 0),
            control("Save", "Button", 100),
            control("Autosave", "CheckBox", 200),
            control("Do not save", "Button", 300),
            control("Save", "Text", 400),
        ];
        // The exact name, and the button rather than the text beside it.
        assert_eq!(found(json!({"find": "save"}), &all), [100]);
        assert_eq!(found(json!({"find": "SAVE AS"}), &all), [0]);
        // Whole words before parts of words.
        assert_eq!(found(json!({"find": "not"}), &all), [300]);
        assert_eq!(found(json!({"find": "auto"}), &all), [200]);
        assert_eq!(found(json!({"find": "print"}), &all), NOTHING);
        assert_eq!(found(json!({"find": "sav", "exact": true}), &all), NOTHING);
        // `find` lists everything that fits in this order, and `nth` counts in it.
        let order: Vec<i32> = wanted(json!({"find": "save"}))
            .fits(&all)
            .all
            .iter()
            .map(|el| el.rect.left)
            .collect();
        assert_eq!(order, [100, 400, 0, 300, 200]);
        assert_eq!(found(json!({"find": "save", "nth": 3}), &all), [0]);
    }

    /// After `zoom` the last picture is a small part of the screen. The numbers of a control
    /// outside of it were given in screen pixels, and a click with them hit something else.
    #[tokio::test]
    async fn a_place_that_the_last_picture_does_not_show_has_no_coordinates() {
        let (reg, runtime) = crate::tools::tests::make_registry();
        let button = Rect::new(1460, 880, 1540, 920);
        assert_eq!(reg.in_picture(button), Some([1460, 880, 1540, 920]));
        let picture = |capture_rect: Rect, scale: f64| {
            Arc::new(ObservationResult {
                observation_id: "picture".into(),
                timestamp: winuse_common::UtcTimestamp::now(),
                mode: IsolationMode::Host,
                target_hwnd: None,
                active_window: None,
                capture_rect,
                image_width: 1_000,
                image_height: 1_000,
                scale_x: scale,
                scale_y: scale,
                mime_type: "image/jpeg".into(),
                image_bytes: Vec::new(),
                elements: Vec::new(),
                redacted_regions: 0,
                ocr_used: false,
                timing_ms: Default::default(),
            })
        };
        runtime.record_visual_observation(picture(Rect::new(0, 0, 1920, 1080), 1.5));
        assert_eq!(reg.in_picture(button), Some([973, 587, 1027, 613]));
        runtime.record_visual_observation(picture(Rect::new(1400, 800, 1600, 1000), 0.25));
        assert_eq!(reg.in_picture(button), Some([240, 320, 560, 480]));
        runtime.record_visual_observation(picture(Rect::new(0, 0, 300, 200), 0.25));
        assert_eq!(reg.in_picture(button), None);
        let listed = reg.listed(&[placed("Submit", "Button", button)]);
        assert_eq!(listed, "nth=1: Button 'Submit'");
    }

    #[test]
    fn several_are_counted_in_reading_order() {
        // Two rows whose cells do not begin at exactly the same height.
        let all = [
            placed("Delete", "Button", Rect::new(300, 52, 360, 70)),
            placed("Delete", "Button", Rect::new(20, 50, 80, 70)),
            placed("Delete", "Button", Rect::new(10, 12, 70, 30)),
            placed("Delete", "Button", Rect::new(200, 10, 260, 30)),
        ];
        assert_eq!(
            found(json!({"find": "delete"}), &all),
            [10, 200, 20, 300],
            "row by row"
        );
        assert_eq!(found(json!({"find": "delete", "nth": 3}), &all), [20]);
        // More than there are: they are listed instead of taking any.
        assert_eq!(found(json!({"find": "delete", "nth": 9}), &all).len(), 4);
    }

    #[test]
    fn a_neighbour_tells_twins_apart() {
        let row = |n: i32, name: &str| {
            let y = 100 + n * 24;
            [
                placed(name, "Text", Rect::new(10, y, 200, y + 20)),
                placed("Delete", "Button", Rect::new(700 + n, y + 1, 760, y + 19)),
            ]
        };
        let all = [
            row(0, "Invoice 41"),
            row(1, "Invoice 42"),
            row(2, "Invoice 420"),
        ]
        .concat();
        let near = |text: &str| found(json!({"find": "Delete", "near": text}), &all);
        assert_eq!(near("invoice 42"), [701], "the exact name goes first");
        assert_eq!(near("420"), [702]);
        assert_eq!(near("invoice 43"), NOTHING);
        // A label above a field is near it too.
        let form = [
            placed("Name", "Text", Rect::new(10, 10, 60, 26)),
            placed("", "Edit", Rect::new(10, 30, 300, 54)),
            placed("Edit", "Button", Rect::new(10, 60, 60, 80)),
            placed("City", "Text", Rect::new(10, 90, 60, 106)),
            placed("Edit", "Button", Rect::new(12, 110, 60, 130)),
        ];
        assert_eq!(found(json!({"find": "edit", "near": "city"}), &form), [12]);
    }

    #[test]
    fn a_role_narrows_the_choice_and_a_disabled_twin_does_not_count() {
        let mut gray = control("OK", "Button", 0);
        gray.is_enabled = false;
        let all = [
            gray,
            control("OK", "Button", 100),
            control("OK", "Link", 200),
        ];
        assert_eq!(found(json!({"find": "ok"}), &all), [100, 200, 0]);
        let button = json!({"find": "ok", "role": "button"});
        assert_eq!(found(button, &all), [100]);
        let field = json!({"find": "ok", "role": "text box"});
        assert_eq!(found(field, &all), NOTHING);
        let odd = Wanted::of(&json!({"find": "ok", "role": "gizmo"}), "");
        assert!(odd
            .unwrap_err()
            .to_string()
            .contains("unknown role 'gizmo'"));
    }

    /// Typing into "Password" went to the label of that name, because password fields were left
    /// out: the label was clicked, and the text landed in whatever had the focus.
    #[test]
    fn a_password_field_is_what_its_name_means() {
        let mut secret = control("Password", "Edit", 100);
        secret.is_password = true;
        let all = [control("Password", "Text", 0), secret];
        let typing = wanted(json!({"find": "password"})).for_text();
        let Found::One(el) = typing.choose(typing.fits(&all)) else {
            panic!("the field");
        };
        assert!(el.is_password);
    }

    /// The page "Sign in" was clicked in its middle, where the button "Forget this device" was.
    #[test]
    fn a_page_is_not_the_button_with_its_name() {
        let page = Rect::new(0, 80, 800, 600);
        let all = [
            placed("Sign in - Browser", "TabItem", Rect::new(10, 5, 200, 30)),
            placed("Sign in", "Document", page),
            placed("Sign in", "Button", Rect::new(300, 400, 380, 424)),
            placed("Sign in", "Edit", Rect::new(300, 300, 500, 324)),
        ];
        let kinds = |fits: Fits| -> Vec<String> {
            let all = fits.all.into_iter().map(|el| el.control_type);
            all.collect()
        };
        let click = wanted(json!({"find": "Sign in"}));
        let fits = click.fits_with(&all[..3], Some(page));
        assert_eq!(
            (fits.equals, kinds(fits)),
            (1, vec!["Button".into(), "TabItem".into()])
        );
        let typing = wanted(json!({"find": "Sign in"})).for_text();
        assert_eq!(kinds(typing.fits_with(&all, Some(page)))[0], "Edit");
        // An editor can be a page of its own.
        assert_eq!(
            kinds(typing.fits_with(&all[1..2], Some(page))),
            ["Document"]
        );
        assert!(click.fits_with(&all[1..2], Some(page)).none());
        // In a text editor the document is what is worked with.
        assert_eq!(kinds(click.fits_with(&all[1..2], None)), ["Document"]);
        // The tab is called just like its page.
        let tab = placed("Sign in", "TabItem", Rect::new(10, 5, 200, 30));
        let fits = click.fits_with(&[tab, all[2].clone()], Some(page));
        assert_eq!((fits.equals, kinds(fits)[0].as_str()), (1, "Button"));
    }

    /// The browser tells the places of the options in an open list as if it had not been scrolled.
    #[test]
    fn an_option_that_is_told_as_out_of_sight_counts_like_the_others() {
        let page = Rect::new(0, 80, 800, 600);
        let option = |name: &str, top: i32| {
            let option = placed(name, "ListItem", Rect::new(10, top, 200, top + 20));
            let source = if top < 600 { "uia" } else { OUT_OF_SIGHT };
            ElementNode {
                source: source.into(),
                ..option
            }
        };
        let all = [option("Dark green", 100), option("Light green", 4000)];
        let click = wanted(json!({"find": "green"}));
        assert_eq!(click.fits_with(&all, Some(page)).equals, 2, "either");
        let all = [option("Dark green", 100), option("Green", 4000)];
        let fits = click.fits_with(&all, Some(page));
        assert_eq!((fits.equals, fits.all[0].name.as_str()), (1, "Green"));
    }

    /// "zz" for "Ask" went into the field "Mask".
    #[test]
    fn a_field_is_not_meant_by_some_of_its_letters() {
        let all = [control("Mask", "Edit", 100), control("Ask", "Button", 10)];
        let typing = wanted(json!({"find": "ask"})).for_text();
        assert_eq!(typing.fits(&all).all[0].name, "Ask");
        assert_eq!(typing.fits(&all[..1]).all[0].name, "Mask", "nothing else");
        let all = [
            control("Phone number", "Edit", 100),
            control("Phone", "Text", 10),
        ];
        let typing = wanted(json!({"find": "phone"})).for_text();
        assert_eq!(typing.fits(&all).all[0].control_type, "Edit");
        // There are no spaces between Chinese words.
        let all = [
            control("用户名称", "Edit", 100),
            control("名称", "Text", 10),
        ];
        let typing = wanted(json!({"find": "名称"})).for_text();
        assert_eq!(typing.fits(&all).all[0].control_type, "Edit");
    }

    #[test]
    fn text_goes_into_the_field_and_not_into_its_label() {
        let all = [
            control("E-mail", "Text", 0),
            control("E-mail address", "Edit", 100),
            control("Send e-mail", "Button", 200),
        ];
        assert_eq!(found(json!({"find": "e-mail"}), &all), [0]);
        let typing = wanted(json!({"find": "e-mail"})).for_text();
        let first = |controls: &[ElementNode]| typing.fits(controls).all[0].rect.left;
        assert_eq!(first(&all), 100);
        // A program that does not say what its fields are is still typed into.
        assert_eq!(first(&all[..1]), 0);
    }

    #[test]
    fn a_control_and_the_text_inside_of_it_are_one() {
        let entry = control("Documents", "ListItem", 0);
        let inside = placed("Documents", "ListItem", Rect::new(20, 14, 50, 30));
        assert_eq!(found(json!({"find": "documents"}), &[entry, inside]), [0]);
        // By its id, or by what is in it, when the name says something else.
        let mut field = control("Search", "Edit", 5);
        field.automation_id = "TxtQuery".into();
        field.value = Some("invoice 2026".into());
        assert_eq!(found(json!({"find": "txtquery"}), &[field.clone()]), [5]);
        assert_eq!(found(json!({"find": "invoice"}), &[field]), [5]);
    }

    /// All columns of a row were one text, and that ended after 200 letters. An exact name found
    /// none of them, and what stood in the last ones was said to be gone.
    #[test]
    fn each_column_of_a_row_is_looked_for_on_its_own() {
        let row = |name: &str, x: i32, cells: &[(&str, &str)]| {
            let cell = |&(head, text): &(&str, &str)| RowCell {
                head: head.into(),
                text: text.into(),
            };
            let mut row = control(name, "ListItem", x);
            row.cells = cells.iter().map(cell).collect();
            row
        };
        let path = format!("{}final\\invoice-4711.pdf", "folder\\".repeat(60));
        let all = [
            row("Order 12", 0, &[("Pieces", "7"), ("File", &path)]),
            row("Order 7", 100, &[("Pieces", "12"), ("Note", "Pieces")]),
        ];
        let look = |text: &str, exact: bool| found(json!({"find": text, "exact": exact}), &all);
        assert_eq!(look("12", true), [100]);
        assert_eq!(
            look("Pieces", true),
            [100],
            "and not every row that has the column"
        );
        assert_eq!(look("pieces: 7", false), [0]);
        assert_eq!(look("invoice-4711", false), [0]);
        assert_eq!(look("Order 7", true), [100]);
        assert_eq!(look("folder", true), NOTHING);
        // The name of a row goes before a column of another one.
        assert_eq!(look("order 12", false), [0]);
    }

    /// The link in an entry of a side bar was missed: the entry was clicked in its middle, beside
    /// the link. In a grid the row was chosen instead of the button in it.
    #[test]
    fn what_can_be_pressed_goes_before_the_entry_that_holds_it() {
        let inside = |kind: &str| {
            let entry = placed("Inbox", "ListItem", Rect::new(0, 0, 300, 20));
            let held = placed("Inbox", kind, Rect::new(4, 2, 50, 18));
            [
                entry,
                held,
                placed("Inbox", "DataItem", Rect::new(0, 40, 300, 60)),
            ]
        };
        for kind in ["Link", "Button", "CheckBox", "Edit"] {
            // The cell further down is another one, and still counts.
            assert_eq!(
                found(json!({"find": "inbox"}), &inside(kind)),
                [4, 0],
                "{kind}"
            );
            let item = json!({"find": "inbox", "role": "item", "nth": 1});
            assert_eq!(found(item, &inside(kind)[..2]), [0], "asked for");
        }
        assert_eq!(found(json!({"find": "inbox"}), &inside("Text")[..2]), [0]);
        // One that says less, or is gray, does not take the place of its entry.
        let mut other = inside("Button");
        other[1].name = "Inbox settings".into();
        assert_eq!(found(json!({"find": "inbox"}), &other[..2]), [0]);
        let mut gray = inside("Button");
        gray[1].is_enabled = false;
        assert_eq!(found(json!({"find": "inbox"}), &gray[..2]), [0]);
    }

    /// The words of a row did nothing when they were clicked behind other windows. With the mouse
    /// they are the better place: in the middle of the row there can be a button.
    #[test]
    fn words_stand_for_the_row_that_they_are_in() {
        let mut row = placed("Shop.Plain", "ListItem", Rect::new(0, 0, 300, 20));
        row.words = vec!["File 3".into(), "9 KB".into()];
        let words = placed("File 3", "Text", Rect::new(10, 2, 60, 18));
        let first = |args: Value| {
            let wanted = wanted(args);
            let fits = wanted.fits(&[row.clone(), words.clone()]);
            assert_eq!(fits.equals, 1, "{}", wanted.describe());
            fits.all[0].control_type.clone()
        };
        assert_eq!(first(json!({"find": "file 3"})), "Text");
        assert_eq!(
            first(json!({"find": "file 3", "background": true})),
            "ListItem"
        );
        assert_eq!(
            first(json!({"find": "file 3", "exact": true, "background": true})),
            "ListItem"
        );
        // Text goes into the cell in which the words are.
        let typing = wanted(json!({"find": "file 3", "background": true})).for_text();
        let fits = typing.fits(&[row.clone(), words.clone()]);
        assert_eq!(fits.all[0].control_type, "Text");
        assert_eq!(first(json!({"find": "file 3", "role": "item"})), "ListItem");
        assert_eq!(first(json!({"find": "9 kb", "exact": true})), "ListItem");
        // Each word is compared, not all of them together.
        assert_eq!(found(json!({"find": "3, 9"}), &[row.clone()]), NOTHING);
    }

    /// "No 1" was in the cell of a table and in nine others, and none of them was called so.
    #[test]
    fn a_cell_of_a_table_is_called_by_what_stands_in_it() {
        let cell = |row: i32, text: &str| ElementNode {
            value: Some(text.into()),
            class_name: OF_A_TABLE.into(),
            ..placed(
                &format!("Number Row {row}, Not sorted."),
                "Edit",
                Rect::new(0, row * 20, 90, row * 20 + 18),
            )
        };
        let all = [cell(10, "No 10"), cell(1, "No 1"), cell(11, "no 11")];
        for args in [
            json!({"find": "No 1"}),
            json!({"find": "no 1", "exact": true}),
        ] {
            let fits = wanted(args).fits(&all);
            assert_eq!((fits.equals, fits.all[0].rect.top), (1, 20));
        }
        // What is in a field of its own is no name.
        let field = ElementNode {
            class_name: "Edit".into(),
            ..cell(1, "No 1")
        };
        assert!(wanted(json!({"find": "No 1", "exact": true}))
            .fits(&[field])
            .none());
    }

    /// The box itself was hidden behind its label, and "nothing says" it led to other names
    /// instead of to the same one without the role.
    #[test]
    fn it_is_said_that_another_kind_has_the_name() {
        let all = [
            control("Send newsletter", "Text", 0),
            control("Subset", "Button", 100),
        ];
        let missing = |args: Value| wanted(args).fits(&all).missing;
        let text = Missing::OtherKind("Text".into());
        assert_eq!(
            missing(json!({"find": "send newsletter", "role": "checkbox"})),
            text
        );
        assert_eq!(
            missing(json!({"find": "Newsletter", "role": "radio"})),
            text
        );
        for nothing in [
            // Letters inside of a word are no name.
            json!({"find": "set", "role": "link"}),
            json!({"find": "Newsletter", "role": "radio", "exact": true}),
            json!({"find": "Send it"}),
        ] {
            assert_eq!(missing(nothing), Missing::NotShown);
        }
        assert!(text.advice("start_").contains("'start_role'"));
    }

    /// A program that worked for four seconds had no "Save" button all the while.
    #[tokio::test]
    async fn a_busy_program_is_no_reason_to_look_for_another_name() {
        let (tools, _) = crate::tools::tests::make_registry();
        let window = WindowInfo {
            title: "Orders".into(),
            process_name: "shop.exe".into(),
            ..Default::default()
        };
        let said = |missing: Missing| {
            let why = tools.nothing_fits(&window, &wanted(json!({"find": "Save"})), &missing);
            why.to_string()
        };
        let busy = said(Missing::Busy);
        assert!(
            busy.starts_with("TIMEOUT") && !busy.contains("Nothing in"),
            "{busy}"
        );
        for (missing, advice) in [
            (Missing::NotShown, "scrolled out of sight"),
            (Missing::Unfinished, "call again"),
            (Missing::PageUnseen, "background=false"),
            (Missing::OtherKind("Text".into()), "a Text with this name"),
        ] {
            let why = said(missing);
            assert!(
                why.starts_with("ELEMENT_NOT_FOUND") && why.contains(advice),
                "{why}"
            );
        }
    }

    #[test]
    fn the_head_of_a_column_and_a_date_have_their_roles() {
        let all = [
            control("Sum", "Header", 0),
            control("Sum", "DatePicker", 100),
            control("Sum", "DataItem", 200),
        ];
        assert_eq!(found(json!({"find": "sum", "role": "header"}), &all), [0]);
        assert_eq!(found(json!({"find": "sum", "role": "field"}), &all), [100]);
        let typing = wanted(json!({"find": "sum"})).for_text();
        assert_eq!(typing.fits(&all).all[0].rect.left, 100);
    }

    #[test]
    fn the_arguments_are_checked() {
        let of = |args: Value| Wanted::of(&args, "");
        assert_eq!(of(json!({"x": 1})).unwrap(), None);
        assert_eq!(of(json!({"find": null})).unwrap(), None);
        assert!(of(json!({"find": "  "})).is_err());
        assert!(of(json!({"find": 7})).is_err());
        assert!(of(json!({"find": "x".repeat(201)})).is_err());
        assert!(of(json!({"find": "x", "near": " "})).is_err());
        let w = of(json!({"find": "Save", "role": "button", "nth": 0, "near": "Draft"}));
        let w = w.unwrap().unwrap();
        assert_eq!(w.nth, None);
        assert_eq!(w.describe(), "'Save' (Button/SplitButton) near 'Draft'");
        let end = Wanted::of(&json!({"end_find": "Done"}), "end_").unwrap();
        assert_eq!(end.unwrap().text, "Done");
    }
}
