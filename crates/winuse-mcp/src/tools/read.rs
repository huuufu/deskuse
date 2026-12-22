//! Reads what is on the screen more closely than a screenshot shows it: the text of a window
//! or a control, and a part of the picture enlarged.

use super::aim::{At, Spot};
use super::desktop::Done;
use super::*;

/// How much text one call returns.
const CHARS_DEFAULT: usize = 8_000;
const CHARS_MAX: usize = 40_000;
/// How much text is asked for, so that a later part can be returned.
const CHARS_ASKED: usize = 400_000;
/// The smallest part of the screen that is enlarged.
const ZOOM_MIN: i32 = 24;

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

/// What the controls of a window say, in the order in which a person reads it: one line for
/// every row. The text inside of a list entry says the same as the entry and is left out.
fn what_controls_say(controls: &[ElementNode]) -> String {
    let says = |el: &ElementNode| -> String {
        let value = el.value.as_deref().unwrap_or("").trim();
        match el.name.trim() {
            "" => value.to_string(),
            name if value.is_empty() || value == name => name.to_string(),
            name => format!("{name}: {value}"),
        }
    };
    let telling = controls.iter().filter(|el| !el.is_password).collect();
    let mut lines = Vec::new();
    let mut said: Vec<(Rect, String)> = Vec::new();
    for row in find::rows(telling) {
        let mut line: Vec<String> = Vec::new();
        for el in row {
            let text = says(el);
            let (x, y) = el.rect.center();
            let again = said
                .iter()
                .rev()
                .take(40)
                .any(|(r, other)| r.contains(x, y) && other.contains(&text));
            if !text.is_empty() && !again {
                said.push((el.rect, text.clone()));
                line.push(text);
            }
        }
        if !line.is_empty() {
            lines.push(line.join("  "));
        }
    }
    lines.join("\n")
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
                control = self.target_behind(&spot, false).await?.control_behind();
                control.as_ref().map(|el| el.rect)
            }
            false => self.place_of(&spot, asked.as_ref()).await?,
        };
        if let Some(place) = place {
            shown.aim(Some(place.center()), None);
        }
        let source = match place.map(|p| p.center()) {
            _ if selection => {
                // What is selected belongs to the window with the keyboard focus, so that is
                // the one to be checked.
                let front = self.window_to_search(None)?;
                if !is_hwnd_owned_by_or_same(front.hwnd, window.hwnd) {
                    return Err(WinUseError::FocusFailed(format!(
                        "'{}' is not in front, so its selection cannot be read. Bring it to the front with focus_window first.",
                        self.safe_window_title(&window)
                    )));
                }
                TextOf::Selection(front.hwnd)
            }
            Some((x, y)) => match &control {
                Some(el) => TextOf::Control(ControlAt::behind(el)),
                None => TextOf::Point(x, y),
            },
            None => {
                self.ensure_nothing_hidden_above(&window)?;
                TextOf::Window(window.hwnd)
            }
        };
        let reading = phase("read");
        let answer = tokio::task::spawn_blocking(move || uia_read_text(source, CHARS_ASKED))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
        let (text, method) = match answer {
            Ok(Some(text)) => (text, "ui_automation"),
            // A password field, or a program that does not answer: pixels are not a way
            // around the first, and the second shows nothing current.
            Err(why) if place.is_some() || selection => {
                return Err(WinUseError::NotSupported(format!(
                    "The text cannot be read: {why}."
                )))
            }
            _ if selection => (String::new(), "ui_automation"),
            _ => self
                .text_some_other_way(&window, place)
                .await
                .ok_or_else(|| {
                    WinUseError::NotSupported(
                        "No text was found in this window, neither by asking the program nor in its pixels."
                            .into(),
                    )
                })?,
        };
        drop(reading);

        let text = self.policy.redact_text(&text);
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
            "method": method,
            "chars": whole,
            "from": from
        });
        if from + shown_chars < whole {
            about["next_offset"] = json!(from + shown_chars);
        }
        if selection && whole == 0 {
            about["note"] = json!("Nothing is selected, or this program does not say what is.");
        }
        shown.done();
        let answer = format!("{about}\n{part}");
        Ok((
            vec![raw_text_content(wrap_untrusted_screen_text(&answer))],
            format!("read {shown_chars} of {whole} characters"),
            RiskLevel::L0ReadOnly,
        ))
    }

    /// The text of a program that has no document for UI Automation: the text its main control
    /// tells Windows, else what its controls say (those in `place`), else what can be read from
    /// the pixels. Returns also how it was found.
    async fn text_some_other_way(
        &self,
        window: &WindowInfo,
        place: Option<Rect>,
    ) -> Option<(String, &'static str)> {
        /// Fewer characters are a few buttons and no text.
        const ENOUGH: usize = 40;
        if place.is_none() {
            let hwnd = window.hwnd;
            let told = tokio::task::spawn_blocking(move || text_of_main_control(hwnd, CHARS_ASKED))
                .await
                .ok()
                .flatten();
            // Less is the caption of a frame, not a document.
            if let Some(text) = told.filter(|text| text.chars().count() >= ENOUGH) {
                return Some((text, "window_text"));
            }
        }
        let mut controls = self.shown_names(self.controls_of(window, None).await.all);
        if let Some(place) = place {
            controls.retain(|el| {
                let (x, y) = el.rect.center();
                let inside = place.contains(x, y);
                inside && el.rect.width() <= place.width() && el.rect.height() <= place.height()
            });
        }
        let said = what_controls_say(&controls);
        // A label is one word, and small letters are hard to read from pixels.
        if said.chars().count() >= if place.is_some() { 1 } else { ENOUGH } {
            return Some((said, "controls"));
        }
        let read = self.pixels_as_text(window, place).await;
        (!read.trim().is_empty()).then_some((read, "ocr"))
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
