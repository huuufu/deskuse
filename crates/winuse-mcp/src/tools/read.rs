//! Reads what is on the screen more closely than a screenshot shows it: the text of a window
//! or a control, and a part of the picture enlarged.

use winuse_common::Checked;

use super::aim::{At, Spot};
use super::desktop::Done;
use super::*;

/// Fewer characters are a few buttons and no text.
const ENOUGH: usize = 40;
/// How much text one call returns.
const CHARS_DEFAULT: usize = 8_000;
const CHARS_MAX: usize = 40_000;
/// How much text is asked for, so that a later part can be returned.
const CHARS_ASKED: usize = 400_000;
/// The smallest part of the screen that is enlarged.
const ZOOM_MIN: i32 = 24;
/// The longest text of a field that is written next to its name.
const SHORT: usize = 200;

/// Said about a browser whose page tells nothing.
const SILENT_PAGE: &str = "The page in this window has told no text, so this is only what is around it. Read it again in a moment. A page that other windows cover completely may tell nothing until a part of it can be seen.";
/// The same when its pixels were read.
const DRAWN_PAGE: &str = "The page in this window has told no text, so this was read from its pixels: characters can be wrong, and what is scrolled out of sight is missing.";

/// The text that UI Automation tells of a control or a selection.
async fn told(source: TextOf) -> WinUseResult<Option<String>> {
    // A password field, or a program that does not answer: pixels are not a way around the first,
    // and the second shows nothing current.
    tokio::task::spawn_blocking(move || uia_read_text(source, CHARS_ASKED))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|why| WinUseError::NotSupported(format!("The text cannot be read: {why}.")))
}

/// Programs that write at the end of their text: there the end is what one wants to read.
fn writes_at_the_end(window: &WindowInfo) -> bool {
    matches!(
        window.class_name.as_str(),
        "CASCADIA_HOSTING_WINDOW_CLASS" | "ConsoleWindowClass" | "mintty" | "PseudoConsoleWindow"
    )
}

/// The part of `text` that a call gets: `most` characters from `offset` on, which counts from
/// the end when it is negative. Returns the part and where it begins.
fn part_of(text: &str, offset: i64, most: usize) -> (String, usize) {
    let whole = text.chars().count();
    let back = usize::try_from(offset.unsigned_abs()).unwrap_or(usize::MAX);
    let from = if offset < 0 {
        whole.saturating_sub(back)
    } else {
        back.min(whole)
    };
    (text.chars().skip(from).take(most).collect(), from)
}

/// `region`: the edges of a part of the picture, `[left, top, right, bottom]`.
fn region_arg(args: &Value) -> WinUseResult<Option<[f64; 4]>> {
    let Some(region) = args.get("region").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let edges: Vec<f64> = region
        .as_array()
        .map(|all| all.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    match edges.as_slice() {
        &[left, top, right, bottom] if right > left && bottom > top => {
            Ok(Some([left, top, right, bottom]))
        }
        _ => Err(WinUseError::InvalidParams(
            "'region' must be [left, top, right, bottom] in the pixels of the picture".into(),
        )),
    }
}

/// `place` with a part of its surroundings, inside of `monitor`.
fn surroundings(place: Rect, monitor: Rect) -> Option<Rect> {
    let across = (place.width() / 2).clamp(60, 240);
    let down = (place.height() / 2).clamp(40, 160);
    Rect::new(
        place.left - across,
        place.top - down,
        place.right + across,
        place.bottom + down,
    )
    .intersection(monitor)
}

/// What a control says: its name, and what is in it.
fn says(el: &ElementNode) -> String {
    let value = match el.cells.is_empty() {
        true => el.value.clone().unwrap_or_default(),
        false => el.shown_value().unwrap_or_default(),
    };
    let value = value.trim();
    match el.label().trim() {
        "" => value.to_string(),
        name if value.is_empty() || value == name => name.to_string(),
        name if name.ends_with([':', '\u{FF1A}']) => format!("{name} {value}"),
        name => format!("{name}: {value}"),
    }
}

/// The sign in front of a box that is ticked or not, and of the radio button that is chosen.
fn sign_of(el: &ElementNode) -> &'static str {
    match (el.state.checked, el.control_type.as_str()) {
        (Some(Checked::Yes), _) => "[x] ",
        (Some(Checked::Partly), _) => "[-] ",
        (Some(Checked::No), "CheckBox") => "[ ] ",
        (_, "RadioButton") if el.state.selected => "(x) ",
        _ => "",
    }
}

/// What the controls of a window say, in the order in which a person reads it: one line for
/// every row. The text inside of a list entry says the same as the entry and is left out.
fn what_controls_say(controls: &[ElementNode]) -> String {
    /// A field with room for many lines stands in the row of its first one.
    const LINE: i32 = 40;
    let title_bar = controls.iter().find(|el| is_in_the_title_bar(el));
    // Its buttons say the same in every window, and so does the menu next to them.
    let in_title_bar = |el: &ElementNode| {
        let next_to_it = title_bar.is_some_and(|button| {
            let middle = el.rect.center().1;
            middle >= button.rect.top && middle < button.rect.bottom
        });
        is_in_the_title_bar(el) || (el.control_type == "MenuItem" && next_to_it)
    };
    let says_nothing = |el: &ElementNode| in_title_bar(el) || is_of_a_scroll_bar(el);
    let telling: Vec<ElementNode> = controls
        .iter()
        .filter(|el| !el.is_password && !says(el).is_empty() && !says_nothing(el))
        .map(|el| {
            let mut el = el.clone();
            if matches!(el.control_type.as_str(), "Edit" | "Document") {
                el.rect.bottom = el.rect.bottom.min(el.rect.top + LINE);
            }
            el
        })
        .collect();
    let mut lines = Vec::new();
    let mut said: Vec<(Rect, String)> = Vec::new();
    for mut row in find::rows(telling.iter().collect()) {
        // The label in front of a field is its name most of the time.
        let fields = row.iter().filter(|el| {
            let kind = el.control_type.as_str();
            matches!(
                kind,
                "Edit" | "Document" | "ComboBox" | "Spinner" | "Slider"
            )
        });
        let named: Vec<String> = fields.map(|el| find::plain(&el.label())).collect();
        row.retain(|el| el.control_type != "Text" || !named.contains(&find::plain(&el.name)));
        let mut line: Vec<String> = Vec::new();
        for el in row {
            let text = says(el);
            // WPF marks the letter for the Alt key like this in the text inside of a label.
            let unmarked = text.replacen('_', "", 1);
            let (x, y) = el.rect.center();
            let again = said.iter().rev().take(40).any(|(r, other)| {
                r.contains(x, y) && (other.contains(&text) || other.contains(&unmarked))
            });
            if !again {
                line.push(format!("{}{text}", sign_of(el)));
                said.push((el.rect, text));
            }
        }
        if !line.is_empty() {
            lines.push(line.join("  "));
        }
    }
    lines.join("\n")
}

/// The same, with the texts of the fields that do not say it as their value. A short one stands
/// next to the name of its field, a long one with that name behind all rows.
fn what_a_window_says(mut controls: Vec<ElementNode>, fields: Vec<FieldText>) -> String {
    let is_for_text = |el: &ElementNode| matches!(el.control_type.as_str(), "Edit" | "Document");
    let mut long = Vec::new();
    for field in fields {
        let text = with_line_breaks(field.text.trim_end());
        let its = controls
            .iter_mut()
            .find(|el| is_for_text(el) && el.rect == field.rect && !el.is_password);
        match its {
            Some(el) => el.value = Some(text),
            None => long.push((String::new(), text)),
        }
    }
    controls.retain(|el| {
        let value = el.value.as_deref().filter(|_| is_for_text(el));
        let value = with_line_breaks(value.unwrap_or("").trim_end());
        let is_long = value.contains('\n') || value.chars().count() > SHORT;
        if is_long {
            long.push((el.name.trim().to_string(), value));
        }
        !is_long
    });
    let mut said = what_controls_say(&controls);
    for (name, text) in long {
        if !said.is_empty() {
            said.push_str("\n\n");
        }
        if !name.is_empty() {
            said.push_str(&format!("{}:\n", name.trim_end_matches(':')));
        }
        said.push_str(&text);
    }
    said
}

/// A text with the line breaks that everybody knows. A field with a layout has others.
fn with_line_breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The same without the sign that stands for a picture or an empty field in a page. A line with
/// nothing else in it is left out.
fn without_objects(text: &str) -> String {
    const OBJECT: char = '\u{FFFC}';
    let text = with_line_breaks(text);
    if !text.contains(OBJECT) {
        return text;
    }
    let is_empty = |line: &str| line.contains(OBJECT) && line.replace(OBJECT, "").trim().is_empty();
    let lines = text.split('\n').filter(|line| !is_empty(line));
    let lines: Vec<String> = lines.map(|line| line.replace(OBJECT, "")).collect();
    lines.join("\n")
}

/// What was read, and how.
struct Reading {
    text: String,
    method: &'static str,
    /// For a whole window: whether it is the document in it or all that can be seen.
    text_of: Option<&'static str>,
    note: Option<&'static str>,
}

impl Reading {
    fn new(text: String, method: &'static str) -> Self {
        Self {
            text,
            method,
            text_of: None,
            note: None,
        }
    }
}

impl ToolRegistry {
    /// These two look at the desktop of this PC with its own means.
    pub(super) fn only_on_this_desktop(&self, action: &str) -> WinUseResult<()> {
        if self.is_host_desktop() {
            return Ok(());
        }
        Err(WinUseError::NotSupported(format!(
            "'{action}' works on the desktop of this PC only; use observe in a guest mode."
        )))
    }

    /// Where a call points, without touching anything: no window is brought to the front, and
    /// nothing is scrolled. The control is `None` for a mere place.
    pub(super) async fn place_of(
        &self,
        spot: &Spot<'_>,
        window: Option<&WindowInfo>,
    ) -> WinUseResult<Option<Rect>> {
        let expected;
        let rect = match &spot.at {
            At::Nothing => return Ok(None),
            At::Element(id) => {
                let obs = self.resolve_observation_for_element(spot.observation)?;
                let el = obs.as_ref().and_then(|o| o.find_element(*id));
                let el = el.ok_or_else(|| WinUseError::no_element(*id))?;
                expected = Some(el.hwnd).filter(|&h| h != 0);
                el.rect
            }
            At::Known(el) => {
                expected = Some(el.hwnd).filter(|&h| h != 0);
                el.rect
            }
            At::Named(wanted) => {
                let (window, el) = self.find_one(window, wanted, false).await?;
                expected = Some(window.hwnd);
                el.rect
            }
            At::Picture(x, y) => {
                expected = window.map(|w| w.hwnd);
                let (x, y) = match self.resolve_observation_for_coords(spot.observation)? {
                    Some(o) => o.image_to_screen_f64(*x, *y),
                    None => (x.round() as i32, y.round() as i32),
                };
                Rect::new(x, y, x + 1, y + 1)
            }
        };
        let point = rect.center();
        self.validate_host_screen_point(point, "read")?;
        let there = window_from_point(point.0, point.1);
        self.verify_point_matches_target_window(point, there.as_ref(), expected, "read")?;
        self.window_to_search(there.as_ref())?;
        Ok(Some(rect))
    }

    /// The text of a window, of a control in it, or of what is selected.
    pub(super) async fn read(&self, args: &Value) -> WinUseResult<Done> {
        self.only_on_this_desktop("read")?;
        let behind = self.stays_behind(args);
        let shown = Shown::start_where(&self.runtime, LiveAction::Look, behind);
        let asked = self.window_of_call(args).await?;
        let window = self.window_to_search(asked.as_ref())?;
        let selection = args.get("selection").and_then(Value::as_bool) == Some(true);
        let spot = Spot::of(args)?;
        let mut control = None;
        let place = match selection {
            true => None,
            false if behind && spot.at != At::Nothing => {
                let aimed = self.target_behind(&spot, false).await?;
                control = aimed.control_behind();
                let known = control.as_ref().or(aimed.known.as_ref());
                let point = aimed.point.map(|(x, y)| Rect::new(x, y, x + 1, y + 1));
                known.map(|el| el.rect).or(point)
            }
            false => self.place_of(&spot, asked.as_ref()).await?,
        };
        if let Some(place) = place {
            shown.aim(Some(place.center()), None);
        }
        let reading = phase("read");
        let found = if selection {
            // What is selected belongs to the window with the keyboard focus, so that is the one
            // to be checked.
            let front = self.window_to_search(None)?;
            if !is_hwnd_owned_by_or_same(front.hwnd, window.hwnd) {
                return Err(WinUseError::FocusFailed(format!(
                    "'{}' is not in front, so its selection cannot be read. Bring it to the front with focus_window first.",
                    self.safe_window_title(&window)
                )));
            }
            let text = told(TextOf::Selection(front.hwnd)).await?;
            Some(Reading::new(text.unwrap_or_default(), "ui_automation"))
        } else if let Some(place) = place {
            let (x, y) = place.center();
            let text = match &control {
                Some(el) => told(TextOf::Control(ControlAt::behind(el))).await?,
                None if behind => None,
                None => told(TextOf::Point(x, y)).await?,
            };
            match text {
                Some(text) => Some(Reading::new(text, "ui_automation")),
                None => self.text_of_place(&window, place).await,
            }
        } else {
            self.ensure_nothing_hidden_above(&window)?;
            self.text_of_window(&window).await
        };
        let found = found.ok_or_else(|| {
            let what = match place {
                Some(_) => "there",
                None => "in this window",
            };
            WinUseError::NotSupported(format!(
                "No text was found {what}, neither by asking the program nor in its pixels."
            ))
        })?;
        drop(reading);

        let text = self.policy.redact_text(&without_objects(&found.text));
        let whole = text.chars().count();
        let most = args
            .get("max_chars")
            .and_then(Value::as_u64)
            .map_or(CHARS_DEFAULT, |n| n as usize)
            .clamp(100, CHARS_MAX);
        let offset = args.get("offset").and_then(Value::as_i64);
        let offset = offset.unwrap_or_else(|| match place {
            None if !selection && writes_at_the_end(&window) => -(most as i64),
            _ => 0,
        });
        let (part, from) = part_of(&text, offset, most);
        let shown_chars = part.chars().count();
        let mut about = json!({
            "window": {
                "hwnd": window.hwnd,
                "title": self.safe_window_title(&window),
                "process_name": window.process_name
            },
            "method": found.method,
            "chars": whole,
            "from": from
        });
        if let Some(what) = found.text_of {
            about["text_of"] = json!(what);
        }
        if from + shown_chars < whole {
            about["next_offset"] = json!(from + shown_chars);
        }
        if selection && whole == 0 {
            about["note"] = json!("Nothing is selected, or this program does not say what is.");
        } else if let Some(note) = found.note {
            about["note"] = json!(note);
        }
        shown.done();
        let answer = format!("{about}\n{part}");
        Ok((
            vec![raw_text_content(wrap_untrusted_screen_text(&answer))],
            format!("read {shown_chars} of {whole} characters"),
            RiskLevel::L0ReadOnly,
        ))
    }

    /// The text of a window as a whole: that of its document, when there is one that the window is
    /// there for, else what can be seen in it. An open dialog comes first.
    async fn text_of_window(&self, window: &WindowInfo) -> Option<Reading> {
        let hwnd = window.hwnd;
        let told = tokio::task::spawn_blocking(move || uia_read_window(hwnd, CHARS_ASKED));
        let told = told.await.ok()?.unwrap_or_default();
        if let Some(text) = told.document {
            let above = self.controls_above(window).await;
            let method = match told.told_windows {
                true => "window_text",
                false => "ui_automation",
            };
            return Some(Reading {
                text_of: Some("document"),
                ..Reading::new(self.under_what_is_open(window, above, text), method)
            });
        }
        let all = self.controls_of(window, None).await;
        let tells = !told.fields.is_empty() || all.told > 0;
        let controls = self.shown_names(all.all).into_iter();
        let (own, above): (Vec<_>, Vec<_>) = controls.partition(|el| el.told_by == hwnd);
        let said = what_a_window_says(own, told.fields);
        let said = self.under_what_is_open(window, above, said);
        let mut found = Reading::new(said, "controls");
        found.note = told.silent_page.then_some(SILENT_PAGE);
        let length = |text: &str| text.trim().chars().count();
        // Nothing else says what is in a page that only draws. Other pixels say the same as the
        // controls of a small form, only less exactly, and the title of the window as well. When
        // they say much more, the controls are only a part of what is in the window.
        let draws = told.silent_page && !has_stopped_drawing(hwnd);
        let enough = match tells && !draws {
            true => 2 * length(&found.text) + length(&window.title),
            false => 0,
        };
        let few = all.told < self.cfg.capture.ocr_min_uia_elements;
        if draws || few || length(&found.text) < ENOUGH {
            let read = self.pixels_as_text(window, None).await;
            if length(&read) > enough {
                found = Reading::new(read, "ocr");
                found.note = told.silent_page.then_some(DRAWN_PAGE);
            }
        }
        found.text_of = Some("window");
        (!found.text.trim().is_empty()).then_some(found)
    }

    /// The controls of what floats above a window: a dialog, an open menu.
    async fn controls_above(&self, window: &WindowInfo) -> Vec<ElementNode> {
        let mut open = self.floating_above(window).open;
        let place = open.iter().map(|(_, r)| *r).reduce(|a, b| a.union(b));
        let (Some(place), Some((last, _))) = (place, open.pop()) else {
            return Vec::new();
        };
        let request = UiaCollectRequest {
            hwnd: Some(last),
            popups: open.iter().map(|(hwnd, _)| *hwnd).collect(),
            capture_rect: place,
            max_elements: 500,
            max_depth: self.cfg.capture.uia_max_depth,
            timeout_ms: 1_000,
            only: None,
        };
        let found = tokio::task::spawn_blocking(move || collect_uia_elements(request)).await;
        self.shown_names(found.map(|found| found.elements).unwrap_or_default())
    }

    /// The text of a window under what the dialogs and menus say that are open above it, each
    /// under its name.
    fn under_what_is_open(
        &self,
        window: &WindowInfo,
        above: Vec<ElementNode>,
        text: String,
    ) -> String {
        let mut open: Vec<(isize, Vec<ElementNode>)> = Vec::new();
        for el in above {
            match open.iter_mut().find(|(hwnd, _)| *hwnd == el.told_by) {
                Some((_, its)) => its.push(el),
                None => open.push((el.told_by, vec![el])),
            }
        }
        let mut parts = Vec::new();
        for (hwnd, its) in open {
            let said = what_controls_say(&its);
            if said.is_empty() {
                continue;
            }
            let dialog = get_window_info(hwnd).filter(|w| has_title_bar(w.hwnd));
            let what = match dialog {
                Some(dialog) => format!("Dialog '{}'", self.safe_window_title(&dialog)),
                None => "Open above the window".to_string(),
            };
            parts.push(format!("[{what}]\n{said}\n\n"));
        }
        if parts.is_empty() {
            return text;
        }
        let title = self.safe_window_title(window);
        format!("{}[Window '{title}']\n{text}", parts.concat())
    }

    /// The text at a place in a window: what the controls there say, else what its pixels show.
    async fn text_of_place(&self, window: &WindowInfo, place: Rect) -> Option<Reading> {
        let mut controls = self.shown_names(self.controls_of(window, None).await.all);
        controls.retain(|el| {
            let (x, y) = el.rect.center();
            let inside = place.contains(x, y);
            inside && el.rect.width() <= place.width() && el.rect.height() <= place.height()
        });
        // A label is one word, and small letters are hard to read from pixels.
        let said = what_controls_say(&controls);
        if !said.is_empty() {
            return Some(Reading::new(said, "controls"));
        }
        let read = self.pixels_as_text(window, Some(place)).await;
        (!read.trim().is_empty()).then(|| Reading::new(read, "ocr"))
    }

    /// The text in the pixels of a window, or of a part of it, line by line.
    async fn pixels_as_text(&self, window: &WindowInfo, place: Option<Rect>) -> String {
        let lines = self.read_window(window).await.unwrap_or_default();
        let wanted = lines
            .iter()
            .filter(|line| place.is_none_or(|place| place.intersects(&line.rect)));
        let mut out = String::new();
        let mut last: Option<Rect> = None;
        for line in wanted {
            // What stands next to each other stays in one line.
            let same = last.is_some_and(|l| line.rect.center().1 < l.bottom);
            if last.is_some() {
                out.push_str(if same { "  " } else { "\n" });
            }
            out.push_str(&line.text);
            last = Some(line.rect);
        }
        out
    }

    /// A part of the screen, enlarged.
    pub(super) async fn zoom(&self, args: &Value) -> WinUseResult<Done> {
        self.only_on_this_desktop("zoom")?;
        let behind = self.stays_behind(args);
        let shown = Shown::start_where(&self.runtime, LiveAction::Look, behind);
        let spot = Spot::of(args)?;
        let mut window = None;
        let place = if let Some([left, top, right, bottom]) = region_arg(args)? {
            let picture = self.resolve_observation_for_coords(spot.observation)?;
            let point = |x: f64, y: f64| match &picture {
                Some(o) => o.image_to_screen_f64(x, y),
                None => (x.round() as i32, y.round() as i32),
            };
            let ((l, t), (r, b)) = (point(left, top), point(right, bottom));
            Rect::new(l, t, r.max(l + ZOOM_MIN), b.max(t + ZOOM_MIN))
        } else {
            let place = if behind {
                let aimed = self.target_behind(&spot, false).await?;
                window = aimed.window.clone();
                let point = aimed.point.map(|(x, y)| Rect::new(x, y, x + 1, y + 1));
                aimed.known.map(|el| el.rect).or(point)
            } else {
                let asked = self.window_of_call(args).await?;
                self.place_of(&spot, asked.as_ref()).await?
            };
            place.ok_or_else(|| {
                WinUseError::InvalidParams(
                    "zoom needs 'region' [left, top, right, bottom], 'find', 'element_id' or (x, y)"
                        .into(),
                )
            })?
        };
        let monitors = list_monitors();
        let (x, y) = place.center();
        let monitor = monitors
            .iter()
            .map(|m| m.rect)
            .find(|m| m.contains(x, y))
            .unwrap_or_else(virtual_screen_rect);
        let place = match &spot.at {
            _ if args.get("region").is_some_and(|v| !v.is_null()) => place.intersection(monitor),
            At::Picture(..) => {
                // A quarter of the width and the height around a point.
                let (w, h) = (monitor.width() / 8, monitor.height() / 8);
                Rect::new(x - w, y - h, x + w, y + h).intersection(monitor)
            }
            _ => surroundings(place, monitor),
        }
        .ok_or_else(|| WinUseError::InvalidParams("this part is not on the screen".into()))?;

        let looking = phase("screenshot");
        let obs = if behind {
            let window = match window {
                Some(window) => window,
                None => self
                    .target_behind(&spot, false)
                    .await?
                    .window
                    .unwrap_or_default(),
            };
            self.picture_behind(window, Some(place)).await?
        } else {
            let (cfg, policy) = (self.cfg.capture.clone(), Arc::clone(&self.policy));
            let mode = self.runtime.isolation_mode();
            tokio::task::spawn_blocking(move || observe_place(place, &cfg, &policy, mode))
                .await
                .map_err(|e| WinUseError::Internal(e.to_string()))??
        };
        drop(looking);
        let place = obs.capture_rect;
        let obs = Arc::new(obs);
        self.runtime.record_visual_observation(Arc::clone(&obs));
        trace::picture(&obs.observation_id);
        let about = json!({
            "observation_id": obs.observation_id,
            "image_size": [obs.image_width, obs.image_height],
            "capture_rect": [place.left, place.top, place.right, place.bottom],
            "enlarged": round2(1.0 / obs.scale_x),
            "note": "x and y of the next call are in the pixels of this picture."
        });
        shown.done();
        Ok((
            vec![
                json!({ "type": "image", "data": B64.encode(&obs.image_bytes), "mimeType": obs.mime_type }),
                raw_text_content(wrap_untrusted_screen_text(&about.to_string())),
            ],
            format!("zoomed into {}x{}", place.width(), place.height()),
            RiskLevel::L0ReadOnly,
        ))
    }
}

#[cfg(test)]
mod tests {
    use winuse_common::ControlState;

    use super::*;

    #[test]
    fn a_long_text_is_returned_in_parts_from_either_end() {
        let text = "0123456789\u{65e5}\u{672c}";
        let part = |offset, most| part_of(text, offset, most);
        assert_eq!(part(0, 4), ("0123".into(), 0));
        assert_eq!(part(8, 100), ("89\u{65e5}\u{672c}".into(), 8));
        assert_eq!(part(-3, 100), ("9\u{65e5}\u{672c}".into(), 9));
        assert_eq!(part(-3, 1), ("9".into(), 9));
        assert_eq!(part(-99, 2), ("01".into(), 0));
        assert_eq!(part(99, 2), (String::new(), 12));
        assert_eq!(part(i64::MIN, 2), ("01".into(), 0));
        assert_eq!(part_of("", -5, 5), (String::new(), 0));
    }

    #[test]
    fn a_window_without_a_document_is_read_from_its_controls() {
        let control = |name: &str, value: &str, kind: &str, at: [i32; 4]| ElementNode {
            name: name.into(),
            value: (!value.is_empty()).then(|| value.to_string()),
            control_type: kind.into(),
            rect: Rect::new(at[0], at[1], at[2], at[3]),
            ..Default::default()
        };
        let mut secret = control("Password", "", "Edit", [0, 70, 200, 90]);
        secret.is_password = true;
        let chat = [
            control("Ann  09:12", "", "ListItem", [0, 30, 300, 60]),
            control("Send", "", "Button", [320, 100, 380, 120]),
            control("Ann", "", "Text", [10, 34, 60, 50]),
            control("Chats", "", "Text", [0, 0, 60, 20]),
            control("Message", "On my way", "Edit", [0, 100, 300, 122]),
            secret,
        ];
        let text = what_controls_say(&chat);
        assert_eq!(text, "Chats\nAnn  09:12\nMessage: On my way  Send");
    }

    #[test]
    fn a_box_shows_whether_it_is_ticked() {
        let at = |top: i32, kind: &str, name: &str, state: ControlState| ElementNode {
            name: name.into(),
            control_type: kind.into(),
            rect: Rect::new(0, top, 100, top + 20),
            state,
            ..Default::default()
        };
        let is = |checked: Checked| ControlState {
            checked: Some(checked),
            ..Default::default()
        };
        let chosen = ControlState {
            selected: true,
            ..Default::default()
        };
        let said = what_controls_say(&[
            at(0, "CheckBox", "Gift", is(Checked::Yes)),
            at(30, "CheckBox", "Express", is(Checked::No)),
            at(60, "CheckBox", "All files", is(Checked::Partly)),
            at(90, "Button", "Bold", is(Checked::No)),
            at(120, "RadioButton", "Small", chosen),
            at(150, "RadioButton", "Large", ControlState::default()),
        ]);
        assert_eq!(
            said,
            "[x] Gift\n[ ] Express\n[-] All files\nBold\n(x) Small\nLarge"
        );
    }

    #[test]
    fn an_empty_field_of_a_page_is_no_line() {
        let page =
            "Name\u{A0}\nold\r\nSearch\n\u{FFFC}\nBorn\n\u{FFFC}\n/\n\u{FFFC} \nA\u{FFFC}B\n\nend";
        assert_eq!(
            without_objects(page),
            "Name\u{A0}\nold\nSearch\nBorn\n/\nAB\n\nend"
        );
        assert_eq!(without_objects("a\rb"), "a\nb");
    }

    /// "Line up" and "Page down" stood between the words of a window.
    #[test]
    fn the_parts_of_a_scroll_bar_are_no_text() {
        let button = |name: &str, id: &str, top: i32| ElementNode {
            control_type: "Button".into(),
            name: name.into(),
            automation_id: id.into(),
            rect: Rect::new(580, top, 600, top + 20),
            ..ElementNode::default()
        };
        let controls = [
            button("Line up", "UpButton", 40),
            button("Page down", "DownPageButton", 60),
            button("Print", "", 400),
        ];
        assert_eq!(what_controls_say(&controls), "Print");
    }

    /// The window of a program in which a person is written down, with an open question.
    #[tokio::test]
    async fn a_form_is_read_with_all_its_fields_and_the_dialog_before_them() {
        let control = |name: &str, value: &str, kind: &str, at: [i32; 4]| ElementNode {
            name: name.into(),
            value: (!value.is_empty()).then(|| value.to_string()),
            control_type: kind.into(),
            rect: Rect::new(at[0], at[1], at[2], at[3]),
            is_interactive: kind != "Text",
            ..Default::default()
        };
        let mut close = control("Close", "", "Button", [670, 0, 700, 30]);
        close.automation_id = "Close".into();
        let form = vec![
            close,
            control("System", "", "MenuItem", [4, 4, 26, 26]),
            control("File", "", "MenuItem", [0, 32, 40, 52]),
            control("Name:", "", "Text", [20, 64, 80, 84]),
            control("Name:", "Berger", "Edit", [110, 60, 350, 86]),
            control("Memo", "", "Edit", [110, 100, 350, 160]),
            control("Letter", "", "Document", [20, 200, 680, 500]),
            control("Notes", "one\r\ntwo", "Edit", [360, 60, 680, 190]),
            control("Save", "", "Button", [600, 520, 680, 550]),
        ];
        let text = |at: [i32; 4], text: &str| FieldText {
            rect: Rect::new(at[0], at[1], at[2], at[3]),
            text: text.into(),
        };
        let fields = vec![
            text([20, 200, 680, 500], "Dear Ann,\rsee you.\r"),
            text([110, 100, 350, 160], "short"),
            text([0, 0, 9, 9], "of a control that nobody told of"),
        ];
        let said = what_a_window_says(form, fields);
        assert_eq!(
            said,
            "File\nName: Berger\nMemo: short\nSave\n\nof a control that nobody told of\n\nLetter:\nDear Ann,\nsee you.\n\nNotes:\none\ntwo"
        );

        let (reg, _) = super::super::tests::make_registry();
        let window = WindowInfo {
            title: "People".into(),
            ..WindowInfo::default()
        };
        let mut yes = control("Yes", "", "Button", [300, 340, 360, 366]);
        yes.told_by = 1;
        let question = ElementNode {
            name: "Delete it?".into(),
            control_type: "Text".into(),
            rect: Rect::new(300, 300, 400, 320),
            ..yes.clone()
        };
        let whole = reg.under_what_is_open(&window, vec![question, yes], "Berger".into());
        assert_eq!(
            whole,
            "[Open above the window]\nDelete it?\nYes\n\n[Window 'People']\nBerger"
        );
        let alone = reg.under_what_is_open(&window, Vec::new(), "Berger".into());
        assert_eq!(alone, "Berger");
    }

    #[test]
    fn a_region_has_four_edges_in_order() {
        let region = |v: Value| region_arg(&json!({ "region": v }));
        assert_eq!(region(json!(null)).unwrap(), None);
        assert_eq!(
            region(json!([1, 2, 3.5, 4])).unwrap(),
            Some([1.0, 2.0, 3.5, 4.0])
        );
        for odd in [
            json!([1, 2, 3]),
            json!([3, 2, 1, 4]),
            json!("1,2,3,4"),
            json!([1, 2, "3", 4]),
        ] {
            assert!(region(odd).is_err());
        }
    }

    #[test]
    fn a_control_is_enlarged_with_what_is_around_it() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let button = Rect::new(500, 500, 580, 524);
        assert_eq!(
            surroundings(button, screen),
            Some(Rect::new(440, 460, 640, 564))
        );
        let corner = Rect::new(0, 0, 20, 20);
        assert_eq!(surroundings(corner, screen), Some(Rect::new(0, 0, 80, 60)));
        assert_eq!(surroundings(Rect::new(5000, 0, 5020, 20), screen), None);
    }
}
