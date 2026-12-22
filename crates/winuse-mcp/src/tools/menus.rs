//! `click` with `menu`: an entry of the menus of a window, by the way to it: "File > Export".
//!
//! Step by step it takes a turn of the model to open a menu, another one to look at it, and a
//! third to click. A menu that Windows draws need not even be opened: the program is told what
//! was chosen, so it works in a window behind others as well. Other programs draw theirs
//! themselves, and there the entries are clicked one after the other.

use super::aim::{Aimed, Spot};
use super::behind::{ensure_no_more_rights, held_by_a_dialog};
use super::desktop::{arg_bool, arg_str, Done};
use super::find::{likeness_of_text, plain, Wanted};
use super::*;

const LABEL: &str = "desktop_click";
/// How often a menu is looked at again while the last action may still change it.
const LOOK_AGAIN: Duration = Duration::from_millis(200);
/// Most ways that are told when a name is somewhere in the menus.
const WAYS_TOLD: usize = 5;

/// The way in the `menu` of a call.
pub(super) fn way_of(args: &Value) -> WinUseResult<Option<Vec<String>>> {
    const LONGEST: usize = 8;
    let steps: Vec<&str> = match args.get("menu") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(way)) => way.split(['>', '\u{2192}', '\u{203a}']).collect(),
        // For a name that has such a sign in it.
        Some(Value::Array(steps)) => steps.iter().filter_map(Value::as_str).collect(),
        Some(_) => Vec::new(),
    };
    let steps: Vec<String> = steps.iter().map(|step| step.trim().to_string()).collect();
    if !(1..=LONGEST).contains(&steps.len()) || steps.iter().any(String::is_empty) {
        return Err(WinUseError::InvalidParams(
            "'menu' needs the way to an entry, for example 'File > Save as'".into(),
        ));
    }
    Ok(Some(steps))
}

/// The one entry that a step means. Several that fit equally well are none.
fn pick(step: &str, entries: &[MenuEntry]) -> Option<usize> {
    let wanted = plain(step);
    let ranked = entries.iter().enumerate();
    let ranked = ranked.filter_map(|(n, entry)| Some((likeness_of_text(&wanted, &entry.text)?, n)));
    let ranked: Vec<(u8, usize)> = ranked.collect();
    let best = ranked.iter().min()?;
    let equals = ranked.iter().filter(|(how, _)| *how == best.0).count();
    (equals == 1).then_some(best.1)
}

/// An entry as a person reads it: without the sign for the underlined letter, and with what
/// they see in front of it and behind it.
fn shown(entry: &MenuEntry) -> String {
    let (name, keys) = match entry.text.split_once('\t') {
        Some((name, keys)) => (name, Some(keys.trim())),
        None => (entry.text.as_str(), None),
    };
    let mut out = without_mark(name);
    if let Some(keys) = keys.filter(|k| !k.is_empty()) {
        out.push_str(&format!(" ({keys})"));
    }
    for (so, what) in [
        (entry.is_menu(), " >"),
        (entry.checked, " [on]"),
        (!entry.enabled, " [gray]"),
    ] {
        if so {
            out.push_str(what);
        }
    }
    out
}

/// "&File" is written as "File", and "&&" is a real one.
fn without_mark(name: &str) -> String {
    let name = name.split('\t').next().unwrap_or("").trim();
    name.replace("&&", "\u{0}")
        .replace('&', "")
        .replace('\u{0}', "&")
}

/// The names of a way in one line.
fn in_one_line<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.map(without_mark).collect::<Vec<_>>().join(" > ")
}

/// A way that leads to something.
struct Reached {
    /// "File > Export as PDF"
    name: String,
    way: MenuWay,
}

impl ToolRegistry {
    pub(super) async fn click_menu(&self, args: &Value, steps: &[String]) -> WinUseResult<Done> {
        let set = |key: &str| args.get(key).is_some_and(|v| !v.is_null());
        if ["find", "element_id", "x", "y"].into_iter().any(set) {
            return Err(WinUseError::InvalidParams(
                "say what to click either with 'menu', or with 'find', 'element_id' or coordinates"
                    .into(),
            ));
        }
        let spot = Spot::of(args)?;
        let behind = self.stays_behind(args);
        let shown = self.begin(args, LiveAction::Click).await?;
        let (window, refocused) = if behind {
            (self.window_behind(&spot, None).await?, None)
        } else {
            let (asked, refocused) = self
                .ensure_target_window_foreground(spot.window, spot.hwnd, false, true)
                .await?;
            (self.window_to_search(asked.as_ref())?, refocused)
        };
        let by_mouse = arg_bool(args, "prefer_cursorless") == Some(false);
        if !self.is_host_desktop() || by_mouse || !has_classic_menu(window.hwnd) {
            shown.done();
            return self.click_one_by_one(args, &window, steps).await;
        }
        if is_held_by_a_dialog(window.hwnd) {
            return Err(held_by_a_dialog());
        }
        ensure_no_more_rights(&window)?;

        let reached = self.reach(&window, steps).await?;
        let Some(entry) = reached.way.steps.last().filter(|e| !e.is_menu()) else {
            shown.done();
            return Ok(self.told_what_is_in(&reached));
        };
        let known = self.as_control(&window, &reached, entry);
        let mut aimed = Aimed {
            point: Some(known.rect.center()),
            asked: Some(window.clone()),
            window: Some(window.clone()),
            refocused,
            behind,
            ..Aimed::default()
        };
        shown.aim(aimed.point, Some(&known));
        let decision = self.policy.evaluate_click(Some(&window), [&known]);
        let summary = format!("click left x1 on '{}'", known.name);
        let reason = arg_str(args, "reason").unwrap_or("UI click");
        let permit = self
            .permit(decision, LABEL, &summary, reason, Some(&window))
            .await?;
        let mut entry = entry.clone();
        if permit.asked {
            // The person took their time, and the menu may be another one by now.
            let again = self.reach(&window, steps).await?;
            entry = match again.way.steps.last() {
                Some(now) if again.name == reached.name && !now.is_menu() => now.clone(),
                _ => return Err(super::aim::changed_meanwhile(LABEL)),
            };
        }
        aimed.known = Some(known);

        let hwnd = window.hwnd;
        self.runtime.cue(LiveCue::Press {
            point: aimed.point.unwrap_or_default(),
            button: PointerButton::Left,
            clicks: 1,
        });
        if behind {
            self.act_behind(hwnd, move |rt| choose_from_menu(rt, hwnd, &entry))
                .await?;
        } else {
            self.before_action().await;
            let session = self.runtime.enter_control_session()?;
            let rt = Arc::clone(&self.runtime);
            tokio::task::spawn_blocking(move || {
                session.run(|| choose_from_menu(&rt, hwnd, &entry))
            })
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))??;
        }
        let what = format!("Chose '{}' from the menu", reached.name);
        let out = ActionOutcome::new("menu_command", what);
        let content = self
            .finalize_gui_result(
                args,
                self.outcome(&out, &aimed),
                aimed.refocused.clone(),
                Some(hwnd),
                Some(Patience::AfterClick),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, permit.risk))
    }

    /// For a program that draws its menus itself: open each one, and click in it.
    async fn click_one_by_one(
        &self,
        args: &Value,
        window: &WindowInfo,
        steps: &[String],
    ) -> WinUseResult<Done> {
        let mut done = Err(WinUseError::InvalidParams("'menu' names no entry".into()));
        for (n, step) in steps.iter().enumerate() {
            let mut one = args.clone();
            one["menu"] = Value::Null;
            one["find"] = json!(step);
            one["role"] = json!("menuitem");
            if n + 1 < steps.len() {
                one["return_screenshot"] = json!(false);
            }
            done = Box::pin(self.click(&one)).await;
            if done.is_err() {
                if n > 0 {
                    self.close_menus(&one, window, &steps[..n]).await;
                }
                break;
            }
        }
        done
    }

    /// Close the menus that a way has opened when it leads no further: nobody has use for them.
    async fn close_menus(&self, args: &Value, window: &WindowInfo, open: &[String]) {
        let mut one = args.clone();
        one["return_screenshot"] = json!(false);
        one["find"] = Value::Null;
        one["keys"] = json!(["esc"]);
        for _ in open {
            let _ = Box::pin(self.hotkey(&one)).await;
        }
        // Behind other windows some programs hear no key. There the entry that has opened a
        // menu closes it as well.
        if self.stays_behind(args) && !floating_popups(window.hwnd).is_empty() {
            one["find"] = json!(open[0]);
            let _ = Box::pin(self.click(&one)).await;
        }
    }

    /// Follow a way. When it does not lead there yet, because the last action has not had all
    /// its effects, it is tried again.
    async fn reach(&self, window: &WindowInfo, steps: &[String]) -> WinUseResult<Reached> {
        let until = self.last_effects_until();
        loop {
            let (hwnd, wanted) = (window.hwnd, steps.to_vec());
            let way = tokio::task::spawn_blocking(move || {
                follow_menus(hwnd, wanted.len(), |n, entries| pick(&wanted[n], entries))
            })
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))??
            .ok_or(WinUseError::WindowNotFound(hwnd))?;
            let found = self.led_there(window, steps, way);
            if found.is_ok() || Instant::now() + LOOK_AGAIN >= until {
                return found;
            }
            tokio::time::sleep(LOOK_AGAIN).await;
            self.runtime.ensure_may_go_on()?;
        }
    }

    fn led_there(
        &self,
        window: &WindowInfo,
        steps: &[String],
        way: MenuWay,
    ) -> WinUseResult<Reached> {
        let names = way.steps.iter().map(|entry| entry.text.as_str());
        let name = self.policy.redact_text(&in_one_line(names));
        if way.steps.len() < steps.len() {
            let missing = &steps[way.steps.len()];
            // Where it ends is said in the words of the call; those of the program go below.
            let there = match way.steps.len() {
                0 => "The menu bar".to_string(),
                n => format!("'{}'", steps[..n].join(" > ")),
            };
            let why = WinUseError::ElementNotFound(format!(
                "{there} of window '{}' ({}) has no entry '{missing}', or more than one. Nothing was chosen. What it has is listed below.",
                self.safe_window_title(window),
                window.process_name
            ));
            return Err(why.with_screen_text(self.listed_entries(&way.entries).join("; ")));
        }
        if let Some(gray) = way.steps.iter().find(|entry| !entry.enabled) {
            let gray = self.policy.redact_text(&shown(gray));
            let why = WinUseError::ElementNotFound(format!(
                "The program does not offer '{}' now: the entry is gray. Nothing was chosen.",
                steps.join(" > ")
            ));
            return Err(why.with_screen_text(gray));
        }
        Ok(Reached { name, way })
    }

    fn listed_entries(&self, entries: &[MenuEntry]) -> Vec<String> {
        let listed = entries
            .iter()
            .map(|entry| self.policy.redact_text(&shown(entry)));
        listed.collect()
    }

    /// The answer when a way ends at a menu.
    fn told_what_is_in(&self, reached: &Reached) -> Done {
        let payload = json!({
            "ok": true,
            "menu": reached.name,
            "entries": self.listed_entries(&reached.way.entries),
            "note": "Nothing was chosen: this is a menu. Add one of its entries to 'menu'."
        });
        let text = serde_json::to_string(&payload).unwrap_or_default();
        let summary = format!("looked into the menu '{}'", reached.name);
        let content = vec![raw_text_content(wrap_untrusted_screen_text(&text))];
        (content, summary, RiskLevel::L0ReadOnly)
    }

    /// The entry as something that is on the screen: where its menu begins in the menu bar.
    fn as_control(&self, window: &WindowInfo, reached: &Reached, entry: &MenuEntry) -> ElementNode {
        let first = reached.way.steps.first().unwrap_or(entry);
        ElementNode {
            name: reached.name.clone(),
            control_type: "MenuItem".into(),
            rect: place_in_menu_bar(window.hwnd, first).unwrap_or(window.rect),
            is_enabled: true,
            is_interactive: true,
            source: "menu".into(),
            hwnd: window.hwnd,
            ..ElementNode::default()
        }
    }

    /// The ways to entries in the menus of a window that say what was not found on the screen.
    pub(super) fn ways_in_menus(&self, window: &WindowInfo, wanted: &Wanted) -> Vec<String> {
        if !self.is_host_desktop() || !wanted.may_be_in_a_menu() {
            return Vec::new();
        }
        let text = plain(&wanted.text);
        let mut ways: Vec<(u8, String)> = entries_of_menus(window.hwnd)
            .iter()
            .filter_map(|way| {
                let how = likeness_of_text(&text, way.last()?)?;
                let names = way.iter().map(String::as_str);
                Some((how, self.policy.redact_text(&in_one_line(names))))
            })
            .collect();
        ways.sort_by_key(|(how, _)| *how);
        ways.into_iter()
            .map(|(_, way)| way)
            .take(WAYS_TOLD)
            .collect()
    }

    /// Say with an error that the menus of the window have what is not on the screen.
    pub(super) fn or_in_a_menu(
        &self,
        why: WinUseError,
        window: Option<&WindowInfo>,
        wanted: &Wanted,
    ) -> WinUseError {
        let nothing = matches!(why, WinUseError::ElementNotFound(_));
        let window = window.filter(|_| nothing);
        let ways = window.map_or_else(Vec::new, |w| self.ways_in_menus(w, wanted));
        if ways.is_empty() {
            return why;
        }
        WinUseError::ElementNotFound(format!(
            "{} is not on the screen, but in a menu of the window. Click it with 'menu' and the way that is listed below, which works without opening the menu.",
            wanted.describe()
        ))
        .with_screen_text(ways.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_is_a_text_or_a_list() {
        let way = |menu: Value| way_of(&json!({ "menu": menu }));
        let file = ["File", "Save as..."].map(String::from).to_vec();
        assert_eq!(way(json!("File > Save as...")).unwrap(), Some(file.clone()));
        assert_eq!(way(json!("File\u{2192}Save as...")).unwrap(), Some(file));
        let odd = way(json!(["View", "Zoom > 100 %"])).unwrap().unwrap();
        assert_eq!(odd[1], "Zoom > 100 %");
        assert_eq!(way(Value::Null).unwrap(), None);
        for wrong in [json!(""), json!("File >"), json!([]), json!(4)] {
            assert!(way(wrong).is_err());
        }
    }

    #[test]
    fn a_name_is_shown_without_its_mark() {
        assert_eq!(without_mark("&Open...\tCtrl+O"), "Open...");
        assert_eq!(without_mark("Drag && drop"), "Drag & drop");
        assert_eq!(in_one_line(["&File", "&New"].into_iter()), "File > New");
    }
}
