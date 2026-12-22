//! `click` with `menu`: an entry of the menus of a window, by the way to it: "File > Export".
//!
//! Step by step it takes a turn of the model to open a menu, another one to look at it, and a
//! third to click. A menu that Windows draws need not even be opened: the program is told what
//! was chosen, so it works in a window behind others as well. Other programs draw theirs
//! themselves, and there the entries are clicked one after the other.

use super::aim::{Aimed, Spot};
use super::behind::{ensure_no_more_rights, held_by_a_dialog, needs_the_front};
use super::desktop::{arg_bool, arg_str, Done};
use super::find::{likeness_of_text, plain, Wanted};
use super::*;

const LABEL: &str = "desktop_click";
/// What stands between two names of a way in one text.
const BETWEEN: [char; 3] = ['>', '\u{2192}', '\u{203a}'];
/// Names are the same or begin and end with a whole word up to this likeness. A part of a word
/// is nobody's entry: "Bookmarks" is not "OK".
const WHOLE_WORDS: u8 = 3;
/// How often a menu is looked at again while the last action may still change it.
const LOOK_AGAIN: Duration = Duration::from_millis(200);
/// Most ways that are told when a name is somewhere in the menus.
const WAYS_TOLD: usize = 5;

/// The way in the `menu` of a call.
pub(super) fn way_of(args: &Value) -> WinUseResult<Option<Vec<String>>> {
    const LONGEST: usize = 8;
    let steps: Vec<&str> = match args.get("menu") {
        None | Some(Value::Null) => return Ok(None),
        // A menu is listed as "Recent >".
        Some(Value::String(way)) => {
            let way = way.trim();
            way.strip_suffix(BETWEEN).unwrap_or(way).split(BETWEEN)
        }
        .collect(),
        // For a name that has such a sign in it.
        Some(Value::Array(steps)) => steps.iter().filter_map(Value::as_str).collect(),
        Some(_) => Vec::new(),
    };
    let steps: Vec<String> = steps.iter().map(|step| unmarked(step)).collect();
    if !(1..=LONGEST).contains(&steps.len()) || steps.iter().any(String::is_empty) {
        return Err(WinUseError::InvalidParams(
            "'menu' needs the way to an entry, for example 'File > Save as'".into(),
        ));
    }
    Ok(Some(steps))
}

/// A name without what a list of entries says about it, see [`shown`].
fn unmarked(name: &str) -> String {
    let name = name.trim();
    let name = name.strip_suffix("[gray]").unwrap_or(name).trim_end();
    let name = name.strip_suffix("[on]").unwrap_or(name).trim_end();
    name.strip_suffix(BETWEEN)
        .unwrap_or(name)
        .trim()
        .to_string()
}

/// The one entry that a step means. Several that fit equally well are none.
fn pick(step: &str, entries: &[MenuEntry]) -> Option<usize> {
    let wanted = plain(step);
    let fits = |entry: &MenuEntry| match plain(&with_keys(&entry.text)) == wanted {
        true => Some(0),
        false => likeness_of_text(&wanted, &entry.text).filter(|how| *how <= WHOLE_WORDS),
    };
    let ranked = entries.iter().enumerate();
    let ranked: Vec<(u8, usize)> = ranked
        .filter_map(|(n, entry)| Some((fits(entry)?, n)))
        .collect();
    let best = ranked.iter().min()?;
    let equals = ranked.iter().filter(|(how, _)| *how == best.0).count();
    (equals == 1).then_some(best.1)
}

/// The name of an entry and its shortcut: "Open... (Ctrl+O)".
fn with_keys(text: &str) -> String {
    let name = without_mark(text);
    match text.split_once('\t').map(|(_, keys)| keys.trim()) {
        Some(keys) if !keys.is_empty() => format!("{name} ({keys})"),
        _ => name,
    }
}

/// An entry as a person reads it: without the sign for the underlined letter, and with what
/// they see in front of it and behind it.
fn shown(entry: &MenuEntry) -> String {
    let mut out = with_keys(&entry.text);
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
fn without_letters(text: &str) -> String {
    text.replace("&&", "\u{0}")
        .replace('&', "")
        .replace('\u{0}', "&")
}

/// The same for the name alone, without the shortcut behind it.
fn without_mark(text: &str) -> String {
    without_letters(text.split('\t').next().unwrap_or("").trim())
}

/// The names of a way in one line.
fn in_one_line<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.map(without_mark).collect::<Vec<_>>().join(" > ")
}

/// A way as a call takes it: a text, or a list when a name has such a sign in it.
fn as_argument(way: &[String]) -> Value {
    let names: Vec<String> = way.iter().map(|name| without_mark(name)).collect();
    match names.iter().any(|name| name.contains(BETWEEN)) {
        true => json!(names),
        false => json!(names.join(" > ")),
    }
}

/// Each entry of a way with the name that it has on the screen, and the whole way.
fn rated_as<'a>(
    policy: &PolicyEngine,
    names: impl Iterator<Item = &'a str>,
    whole: &ElementNode,
) -> Vec<ElementNode> {
    let each = names.map(|name| ElementNode {
        name: policy.redact_text(&without_letters(name)),
        ..whole.clone()
    });
    each.chain([whole.clone()]).collect()
}

/// Whether a menu lies where the one of this entry opens: below it, or beside it.
fn hangs_from(menu: Rect, entry: Rect) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= 12;
    let below = near(menu.top, entry.bottom)
        && (near(menu.left, entry.left) || near(menu.right, entry.right));
    let beside = (near(menu.left, entry.right) || near(menu.right, entry.left))
        && menu.top <= entry.bottom
        && menu.bottom >= entry.top;
    below || beside
}

/// Whether an error means that nothing was done. Anything else may have had an effect.
fn did_nothing(why: &WinUseError) -> bool {
    const NOTHING: [&str; 7] = [
        "ELEMENT_NOT_FOUND",
        "AMBIGUOUS",
        "STALE_ELEMENT",
        "NOT_SUPPORTED",
        "POLICY_DENIED",
        "APPROVAL_DENIED",
        "APPROVAL_TIMEOUT",
    ];
    NOTHING.contains(&why.code())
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
        let classic = self.is_host_desktop() && has_classic_menu(window.hwnd);
        // A program that is told to do something while its menu is open does it, and keeps the
        // menu: the next letter would choose an entry of it.
        if classic && is_menu_open(window.hwnd) {
            let hwnd = window.hwnd;
            if behind {
                return Err(needs_the_front(
                    "Using a menu of a window that has one open",
                ));
            }
            let closed = tokio::task::spawn_blocking(move || close_open_menu(hwnd));
            if !closed.await.unwrap_or(false) {
                return Err(WinUseError::NotSupported(
                    "A menu of this window is open and does not close, so nothing was done. Press Esc with hotkey first."
                        .into(),
                ));
            }
        }
        if !classic || by_mouse {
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
            return self.told_what_is_in(&window, steps, &reached);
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
        // Rated like a click on each of them: a rule may be about the whole name of an entry.
        let names = reached.way.steps.iter().map(|entry| entry.text.as_str());
        let each = rated_as(&self.policy, names, &known);
        let decision = self.policy.evaluate_click(Some(&window), &each);
        let summary = format!("click left x1 on '{}'", known.name);
        let reason = arg_str(args, "reason").unwrap_or("UI click");
        let permit = self
            .permit(decision, LABEL, &summary, reason, Some(&window))
            .await?;
        let mut entry = entry.clone();
        if permit.asked {
            // The person took their time. Another window is in front, and the menu, or the whole
            // window, may be another one by now.
            let hwnd = Some(window.hwnd);
            if behind {
                let spot = Spot {
                    window: None,
                    hwnd,
                    ..spot.clone()
                };
                self.window_behind(&spot, None).await?;
            } else {
                let back = self.ensure_target_window_foreground(None, hwnd, false, true);
                self.window_to_search(back.await?.0.as_ref())?;
            }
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
        let taken = if behind {
            self.act_behind(hwnd, move |rt| choose_from_menu(rt, hwnd, &entry))
                .await?
        } else {
            self.before_action().await;
            let session = self.runtime.enter_control_session()?;
            let rt = Arc::clone(&self.runtime);
            tokio::task::spawn_blocking(move || session.run(|| choose_from_menu(&rt, hwnd, &entry)))
                .await
                .map_err(|e| WinUseError::Internal(e.to_string()))??
        };
        if !taken {
            return Err(held_by_a_dialog());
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
        let step = |n: usize| {
            let mut one = args.clone();
            one["menu"] = Value::Null;
            one["find"] = json!(steps[n]);
            one["role"] = json!("menuitem");
            if n + 1 < steps.len() {
                one["return_screenshot"] = json!(false);
            }
            one
        };
        // Whoever has looked into the menu has left it open. Another click on its name would
        // close it.
        let something_open = self.is_host_desktop() && !floating_popups(window.hwnd).is_empty();
        let mut begin = 0;
        for n in (1..steps.len()).rev().filter(|_| something_open) {
            if self.is_open(window, &steps[n - 1], &steps[n]).await {
                begin = n;
                break;
            }
        }
        let mut allowed = None;
        let mut again = true;
        let mut n = begin;
        loop {
            let one = step(n);
            let done = Box::pin(self.click_allowed(&one, &mut allowed)).await;
            match done {
                Ok(_) if n + 1 < steps.len() => n += 1,
                // To ask the person takes the front away from the program, and its menus close.
                // Or one was open that did not say so, and the click on its name has closed it.
                Err(ref why)
                    if again
                        && n > 0
                        && (allowed.is_some() || something_open)
                        && why.code() == "ELEMENT_NOT_FOUND" =>
                {
                    again = false;
                    (n, begin) = (0, 0);
                }
                Err(ref why) => {
                    let held = is_held_by_a_dialog(window.hwnd);
                    if n > begin && did_nothing(why) && !held {
                        self.close_menus(&one, window, &steps[begin..n]).await;
                    }
                    return done;
                }
                Ok(_) => return done,
            }
        }
    }

    /// Whether the menu `name` is open and shows `entry`. Another one that is open may have an
    /// entry of the same name.
    async fn is_open(&self, window: &WindowInfo, name: &str, entry: &str) -> bool {
        let find = async |text: &str| {
            let wanted = json!({ "find": text, "role": "menuitem", "exact": true });
            let wanted = Wanted::of(&wanted, "").ok().flatten()?;
            let mut fits = self.look_for(window, &wanted).await.ok()?.all.into_iter();
            fits.next()
        };
        let Some(entry) = find(entry).await else {
            return false;
        };
        let Some(name) = find(name).await else {
            return false;
        };
        let (x, y) = entry.rect.center();
        let mut open = floating_popups(window.hwnd).into_iter();
        name.patterns.iter().any(|p| p == IS_OPEN)
            || open.any(|(_, menu)| menu.contains(x, y) && hangs_from(menu, name.rect))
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
            if !way.entries.is_empty() && way.entries.iter().all(|e| e.text.is_empty()) {
                return Err(self.cannot_be_read(window, &steps[..way.steps.len()]));
            }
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
        let named = entries.iter().filter(|entry| !entry.text.is_empty());
        named
            .map(|entry| self.policy.redact_text(&shown(entry)))
            .collect()
    }

    /// The answer when a way ends at a menu.
    fn told_what_is_in(
        &self,
        window: &WindowInfo,
        steps: &[String],
        reached: &Reached,
    ) -> WinUseResult<Done> {
        let entries = self.listed_entries(&reached.way.entries);
        if entries.is_empty() && !reached.way.entries.is_empty() {
            return Err(self.cannot_be_read(window, steps));
        }
        let payload = json!({
            "ok": true,
            "menu": reached.name,
            "entries": entries,
            "note": "Nothing was chosen: this is a menu. Add one of its entries to 'menu'."
        });
        let text = serde_json::to_string(&payload).unwrap_or_default();
        let summary = format!("looked into the menu '{}'", reached.name);
        let content = vec![raw_text_content(wrap_untrusted_screen_text(&text))];
        Ok((content, summary, RiskLevel::L0ReadOnly))
    }

    /// For a program that draws the entries of its menu itself and tells nobody their names.
    fn cannot_be_read(&self, window: &WindowInfo, open: &[String]) -> WinUseError {
        WinUseError::NotSupported(format!(
            "'{}' ({}) draws the entries of the menu '{}' itself, so their names cannot be read. Nothing was chosen. Open the menu with find='{}' and role='menuitem', with background=false, and click the entry in the picture.",
            self.safe_window_title(window),
            window.process_name,
            open.join(" > "),
            open.first().map_or("", String::as_str)
        ))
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

    /// The ways to entries in the menus of a window that say what was not found on the screen, as
    /// `menu` takes them.
    pub(super) fn ways_in_menus(&self, window: &WindowInfo, wanted: &Wanted) -> Vec<Value> {
        if !self.is_host_desktop() || !wanted.may_be_in_a_menu() {
            return Vec::new();
        }
        let text = plain(&wanted.text);
        let mut ways: Vec<(u8, Value)> = entries_of_menus(window.hwnd)
            .iter()
            .filter_map(|way| {
                let how = likeness_of_text(&text, way.last()?).filter(|h| *h <= WHOLE_WORDS)?;
                let way: Vec<String> = way.iter().map(|n| self.policy.redact_text(n)).collect();
                Some((how, as_argument(&way)))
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
        let WinUseError::ElementNotFound(said) = &why else {
            return why;
        };
        let ways = window.map_or_else(Vec::new, |w| self.ways_in_menus(w, wanted));
        if ways.is_empty() {
            return why;
        }
        let ways: Vec<String> = ways
            .iter()
            .map(|way| way.as_str().map_or_else(|| way.to_string(), str::to_string))
            .collect();
        WinUseError::ElementNotFound(format!(
            "{said} The menus of the window have it, or something like it: click with 'menu' and one of the ways below, which works without opening the menu."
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
        for wrong in [
            json!(""),
            json!(" > "),
            json!("a > > b"),
            json!([]),
            json!(4),
        ] {
            assert!(way(wrong.clone()).is_err(), "{wrong}");
        }
        // As the answers write them.
        let listed = way(json!("File > Recent >")).unwrap().unwrap();
        assert_eq!(listed, ["File", "Recent"]);
        let listed = way(json!("Edit > Undo (Ctrl+Z) [gray]")).unwrap().unwrap();
        assert_eq!(listed, ["Edit", "Undo (Ctrl+Z)"]);
        let odd = ["&View", "Zoom > 100 %"].map(String::from);
        assert_eq!(as_argument(&odd), json!(["View", "Zoom > 100 %"]));
        assert_eq!(as_argument(&odd[..1]), json!("View"));
    }

    /// Many rules are about the whole name of an entry, or about how it begins.
    #[test]
    fn an_entry_is_rated_like_a_click_on_it() {
        let policy = PolicyEngine::from_default();
        let asks = |names: &[&str]| {
            let whole = ElementNode {
                name: in_one_line(names.iter().copied()),
                ..ElementNode::default()
            };
            let each = rated_as(&policy, names.iter().copied(), &whole);
            policy.rate_click(None, &each).action == PolicyAction::Approve
        };
        assert!(asks(&["&Tools", "&Remove account..."]));
        assert!(asks(&["&Edit", "C&lear\tDelete"]));
        assert!(asks(&["&Delete", "&All"]));
        assert!(!asks(&["&File", "&Save as...\tCtrl+Shift+S"]));
    }

    /// "File > Close" is not the "Close" of the menu "Window", which is open.
    #[test]
    fn an_open_menu_belongs_to_the_entry_that_it_hangs_from() {
        let file = Rect::new(514, 333, 553, 354);
        let window = Rect::new(560, 333, 620, 354);
        let menu = Rect::new(514, 353, 681, 401);
        assert!(hangs_from(menu, file) && !hangs_from(menu, window));
        let recent = Rect::new(514, 377, 680, 399);
        let branch = Rect::new(679, 375, 900, 460);
        assert!(hangs_from(branch, recent) && !hangs_from(branch, file));
    }

    #[test]
    fn a_name_is_shown_without_its_mark() {
        assert_eq!(without_mark("&Open...\tCtrl+O"), "Open...");
        assert_eq!(without_mark("Drag && drop"), "Drag & drop");
        assert_eq!(in_one_line(["&File", "&New"].into_iter()), "File > New");
        assert_eq!(with_keys("&Open...\tCtrl+O"), "Open... (Ctrl+O)");
        assert_eq!(with_keys("&New"), "New");
        // This is how it is called on the screen, where the rules are about.
        assert_eq!(without_letters("C&lear\tDelete"), "Clear\tDelete");
    }
}
