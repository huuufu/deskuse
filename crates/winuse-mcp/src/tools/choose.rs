//! Text for a control that is more than a field. A combo box or a number with two arrows has
//! the field inside of it. A drop-down list has none: there the entry that says the text is
//! chosen, with the clicks that a person would use.

use super::aim::{Aimed, At, Spot};
use super::desktop::{arg_bool, Allowances, Done};
use super::find::{likeness_of_text, plain, Wanted};
use super::*;

/// How long a list may take to open, and to show its entries.
const OPENS_WITHIN: Duration = Duration::from_millis(1_500);
/// Most entries that an error lists.
const LISTED_MAX: usize = 30;

/// What a call to type is really about.
pub(super) enum Wants {
    /// A field, which is what the call is aimed at now.
    Text,
    /// One of the entries of this list.
    Entry(Box<ElementNode>),
}

impl ToolRegistry {
    /// Look closer at the control that text is meant for, and turn to the field inside of it.
    pub(super) async fn what_takes_text(
        &self,
        aimed: &mut Aimed,
        text: &str,
    ) -> WinUseResult<Wants> {
        let target = aimed.known.as_ref().or(aimed.live.as_ref());
        let Some(el) = target.filter(|_| self.is_host_desktop()).cloned() else {
            return Ok(Wants::Text);
        };
        if is_a_colour(&el) {
            return Err(WinUseError::NotSupported(
                "This is a colour, and it takes no text, so nothing was typed. Click it, and then type into the fields of the picker that opens."
                    .into(),
            ));
        }
        if matches!(el.control_type.as_str(), "CheckBox" | "RadioButton") {
            return Err(WinUseError::NotSupported(
                "This is a box to tick, and it takes no text, so nothing was typed. Click it instead."
                    .into(),
            ));
        }
        let is_more = matches!(el.control_type.as_str(), "ComboBox" | "Spinner" | "Slider");
        if !is_more || el.source == "ocr" {
            return Ok(Wants::Text);
        }
        let control = match aimed.behind {
            true => ControlAt::behind(&el),
            false => ControlAt::new(&el, aimed.point),
        };
        let answer = tokio::task::spawn_blocking(move || uia_for_text(control)).await;
        match answer.unwrap_or(ForText::Takes) {
            ForText::Takes => Ok(Wants::Text),
            ForText::Choose => Ok(Wants::Entry(Box::new(el))),
            ForText::Number { least, most } => {
                let number = text.trim().parse::<f64>().ok();
                match number.filter(|number| (least..=most).contains(number)) {
                    Some(_) => Ok(Wants::Text),
                    None => Err(WinUseError::InvalidParams(format!(
                        "This slider takes a number from {least} to {most}. Nothing was changed."
                    ))),
                }
            }
            ForText::ReadOnly => Err(WinUseError::NotSupported(
                "This field is read-only, so nothing was typed.".into(),
            )),
            ForText::In(field) if field.is_password => Err(WinUseError::PolicyDenied(
                "Automated typing into password fields is blocked.".into(),
            )),
            ForText::In(field) => {
                aimed.point = Some(field.rect.center());
                let field = ElementNode {
                    // The policy has judged this name, and the answer shows it.
                    name: el.name,
                    told_by: el.told_by,
                    hwnd: el.hwnd,
                    ..*field
                };
                aimed.live = aimed.live.is_some().then(|| field.clone());
                aimed.known = Some(field);
                Ok(Wants::Text)
            }
        }
    }

    /// What a field says after something was typed into it, when that is not the text. A mask, a
    /// limit or a date can have made something else of it.
    pub(super) async fn what_it_shows(&self, aimed: &Aimed, input: &TypeInput) -> Option<String> {
        /// So long a program may take to show it.
        const SHOWS_WITHIN: Duration = Duration::from_millis(300);
        /// A longer text is not compared.
        const LONGEST: usize = 500;
        let field = aimed.known.as_ref().filter(|el| el.source != "ocr")?;
        let is_sent = input.press_enter || input.text.contains('\n');
        if is_sent || field.is_password || input.text.len() > LONGEST || !self.is_host_desktop() {
            return None;
        }
        let control = ControlAt::behind(field);
        let may_be_moment = Moment::parse(&input.text).is_some() || input.text.is_empty();
        let field = field.clone();
        let of_moment = move || {
            let window = child_at(field.hwnd, field.rect.center());
            MomentField::of(Some(&field), window, "")
        };
        let moment = match may_be_moment {
            true => tokio::task::spawn_blocking(of_moment).await.ok()?,
            false => None,
        };
        let typed = Instant::now();
        loop {
            let asked = tokio::task::spawn_blocking(move || match moment {
                Some(field) => field.shown(),
                None => uia_value_of(control),
            });
            let now = asked.await.ok().flatten()?;
            if says(&now, &input.text, input.clear_first) {
                return None;
            }
            if typed.elapsed() >= SHOWS_WITHIN {
                return Some(self.policy.redact_text(&truncate(&now, 200)));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Open a drop-down list and click the entry that says `text`.
    pub(super) async fn choose_entry(
        &self,
        args: &Value,
        aimed: &Aimed,
        list: ElementNode,
        text: &str,
    ) -> WinUseResult<Done> {
        let window = aimed.window.clone().unwrap_or_default();
        let window = self.window_to_search(Some(&window))?;
        let mut allowed = Allowances::default();
        let quiet = a_click(args, false);
        let was_open = list.patterns.iter().any(|p| p == IS_OPEN);
        let before = match was_open {
            true => Vec::new(),
            false => self.entries_in(&window).await,
        };
        if !was_open {
            let opens = Self::spot_on(&quiet, &window, list.clone());
            self.click_allowed(&quiet, opens, &mut allowed).await?;
        }
        let until = Instant::now() + OPENS_WITHIN;
        let entry = loop {
            let looked = Instant::now();
            let mut entries = self.entries_in(&window).await;
            entries.retain(|entry| !before.contains(entry));
            let over = Instant::now() >= until;
            match choose(&entries, text) {
                Ok(entry) if !entry.is_enabled => {
                    self.close_list(&quiet, &window, list).await;
                    return Err(WinUseError::NotSupported(
                        "This entry of the list is disabled, so nothing was chosen.".into(),
                    ));
                }
                Ok(entry) => break entry.clone(),
                Err(_) if entries.is_empty() && !over => {}
                Err(why) => {
                    // It may be further down in a long list.
                    let hidden = Wanted::entry(text);
                    if over || !self.bring_into_view(&window, &hidden).await? {
                        self.close_list(&quiet, &window, list).await;
                        return Err(why.with_screen_text(names_of(&entries)));
                    }
                }
            }
            self.next_look_at(Some(&window), looked, until).await?;
        };
        allowed.step += 1;
        let press_enter = arg_bool(args, "press_enter").unwrap_or(false);
        let args = a_click(args, !press_enter);
        let chooses = Self::spot_on(&args, &window, entry);
        let done = self.click_allowed(&args, chooses, &mut allowed).await?;
        if !press_enter {
            return Ok(done);
        }
        let mut enter = args.clone();
        enter["keys"] = json!(["enter"]);
        enter["return_screenshot"] = json!(true);
        Box::pin(self.hotkey(&enter)).await
    }

    fn spot_on<'a>(args: &'a Value, window: &WindowInfo, control: ElementNode) -> Spot<'a> {
        Spot {
            window: args.get("target_window").and_then(Value::as_str),
            hwnd: Some(window.hwnd),
            observation: None,
            at: At::Known(Box::new(control)),
            behind: args.get("background").and_then(Value::as_bool) == Some(true),
        }
    }

    /// The entries of all lists of a window that can be seen.
    async fn entries_in(&self, window: &WindowInfo) -> Vec<ElementNode> {
        let mut all = self.controls_of(window, None).await.all;
        all.retain(|el| el.control_type == "ListItem");
        self.shown_names(all)
    }

    /// Close a list from which nothing was chosen. A page would hear the key, and could close
    /// more than the list with it.
    async fn close_list(&self, args: &Value, window: &WindowInfo, list: ElementNode) {
        if is_page(window.hwnd) {
            let again = Self::spot_on(args, window, list);
            let _ = self
                .click_allowed(args, again, &mut Allowances::default())
                .await;
            return;
        }
        let mut escape = args.clone();
        escape["keys"] = json!(["esc"]);
        let _ = Box::pin(self.hotkey(&escape)).await;
    }
}

/// Whether a control is a colour of a page. It is a button that says what the colour consists of:
/// "0% red 100% green 0% blue", in the language of the browser.
fn is_a_colour(control: &ElementNode) -> bool {
    let says = control.value.as_deref().unwrap_or_default();
    control.control_type == "Button" && says.matches('%').count() == 3
}

/// Whether a field says what was typed: just that when it was cleared before, else among others.
/// A date can be written in another order, a number in another way, and a mask puts in signs of
/// its own: (555) 123-4567.
fn says(now: &str, typed: &str, cleared: bool) -> bool {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (now, typed) = (words(now), words(typed));
    let number = |text: &str| text.replace(',', "").parse::<f64>().ok();
    let begins = |now: &str| {
        let mut rest = typed.chars().peekable();
        for sign in now.chars() {
            match rest.peek() {
                Some(next) if *next == sign => _ = rest.next(),
                None if !cleared => return true,
                _ if sign.is_alphanumeric() => return false,
                _ => {}
            }
        }
        rest.peek().is_none()
    };
    let is_said = match cleared {
        true => begins(&now),
        false => now.char_indices().any(|(at, _)| begins(&now[at..])) || typed.is_empty(),
    };
    is_said
        || number(&now).is_some_and(|now| Some(now) == number(&typed))
        || Moment::parse(&typed).is_some_and(|moment| moment.is_said_by(&now))
}

/// The entry that is meant: the one that says just this, or the only one that contains it.
fn choose<'a>(entries: &'a [ElementNode], text: &str) -> WinUseResult<&'a ElementNode> {
    let text = plain(text);
    let mut fits: Vec<(u8, &ElementNode)> = entries
        .iter()
        .filter_map(|entry| Some((likeness_of_text(&text, &entry.name)?, entry)))
        .collect();
    fits.sort_by_key(|(how, _)| *how);
    match fits.as_slice() {
        [] => Err(WinUseError::ElementNotFound(
            "This field takes no text, only one of its entries, and none of them says that. Nothing was chosen. These can be seen:"
                .into(),
        )),
        [(_, only)] => Ok(only),
        // Words in the middle of a name do not count as much as the whole name.
        [(first, entry), (second, _), ..] if first < second && *first == 0 => Ok(entry),
        _ => Err(WinUseError::Ambiguous(
            "This field takes no text, only one of its entries, and more than one fits. Nothing was chosen. Give the whole text of the entry. These can be seen:"
                .into(),
        )),
    }
}

fn names_of(entries: &[ElementNode]) -> String {
    let names = entries.iter().take(LISTED_MAX);
    let names: Vec<String> = names
        .map(|entry| format!("'{}'", truncate(&entry.name, 80)))
        .collect();
    let more = entries.len().saturating_sub(LISTED_MAX);
    match more {
        0 => names.join(", "),
        more => format!("{}, and {more} more", names.join(", ")),
    }
}

/// The arguments of a call for a plain click on something else.
fn a_click(args: &Value, with_picture: bool) -> Value {
    let mut click = args.clone();
    for key in [
        "text",
        "clear_first",
        "press_enter",
        "find",
        "element_id",
        "x",
        "y",
        "observation_id",
    ] {
        click[key] = Value::Null;
    }
    if !with_picture {
        click["return_screenshot"] = json!(false);
        click["wait_after_ms"] = Value::Null;
    }
    click
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(names: &[&str]) -> Vec<ElementNode> {
        let entry = |name: &&str| ElementNode {
            name: (*name).into(),
            control_type: "ListItem".into(),
            is_enabled: true,
            ..ElementNode::default()
        };
        names.iter().map(entry).collect()
    }

    #[test]
    fn the_entry_with_just_this_text_is_chosen() {
        let list = entries(&["Country 1", "Country 12", "Red", "Dark red", "Blue"]);
        let chosen = |text: &str| choose(&list, text).map(|entry| entry.name.as_str());
        assert_eq!(chosen("country 1").unwrap(), "Country 1");
        assert_eq!(chosen("Red").unwrap(), "Red");
        // The only one that contains it.
        assert_eq!(chosen("dark").unwrap(), "Dark red");
        assert!(matches!(chosen("Count"), Err(WinUseError::Ambiguous(_))));
        assert!(matches!(
            chosen("Green"),
            Err(WinUseError::ElementNotFound(_))
        ));
        // Two with the same name.
        let twice = entries(&["Berlin", "Berlin"]);
        assert!(choose(&twice, "Berlin").is_err());
    }

    #[test]
    fn a_field_can_make_something_else_of_a_text() {
        assert!(says("New GmbH", "New GmbH", true));
        assert!(says("one\r\ntwo ", "one\ntwo", true));
        assert!(says("Dear Anna, thank you", " thank you", false));
        assert!(says("24.12.2026", "2026-12-24", true));
        assert!(says("(555) 123-4567", "5551234567", true));
        assert!(says("(555) 123-4567", "5551234567", false));
        assert!(says("1,234.50", "1234.5", true));
        assert!(says("", "", true) && says("---", "", true) && says("abc", "", false));
        assert!(!says("(555) 123-456", "5551234567", true));
        assert!(!says("15", "1.5", true));
        assert!(!says("abc", "", true));
        assert!(!says("9:45", "10:45", true));
        assert!(!says("Old New", "New", true));
        assert!(!says("12345", "1234567", false));
    }

    #[test]
    fn a_long_list_is_cut() {
        let many: Vec<String> = (0..40).map(|n| format!("Entry {n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let listed = names_of(&entries(&many));
        assert!(listed.starts_with("'Entry 0', 'Entry 1'"));
        assert!(listed.ends_with("'Entry 29', and 10 more"));
    }

    #[test]
    fn the_click_keeps_only_what_is_about_the_window() {
        let args = json!({
            "hwnd": 5, "background": true, "find": "Colour", "text": "Red", "clear_first": true,
            "wait_after_ms": 100
        });
        let click = a_click(&args, false);
        assert_eq!(click["hwnd"], 5);
        assert_eq!(click["background"], true);
        assert_eq!(click["return_screenshot"], false);
        for gone in ["find", "text", "clear_first", "wait_after_ms"] {
            assert!(click[gone].is_null(), "{gone}");
        }
        assert_eq!(a_click(&args, true)["wait_after_ms"], 100);
    }
}
