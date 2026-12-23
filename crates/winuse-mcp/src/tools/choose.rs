//! Text for a control that is more than a field. A combo box or a number with two arrows has
//! the field inside of it. A drop-down list has none: it is opened with a click, as a person does
//! it, and the entry that says the text is chosen from it.

use super::aim::{changed_meanwhile, Aimed, At, Spot};
use super::desktop::{arg_bool, arg_str, Allowances, Done};
use super::find::plain;
use super::*;
use winuse_win32::{
    uia_ask_for_text, uia_chosen_instead_of, uia_dialog_of, FieldList, ListEntry, ListLook,
    ListPassed,
};

/// How long a list may take to open, and to show its entries.
const OPENS_WITHIN: Duration = Duration::from_millis(1_500);
/// When it is still closed so long after the click, that click has done something else: it closed
/// the list of another field.
const OPENS_AT_ONCE: Duration = Duration::from_millis(500);
/// How long a list may take to close after a click on one of its entries.
const CLOSES_WITHIN: Duration = Duration::from_millis(300);
/// The same for a list of a page. It can be busy with the choice, and the browser tells what was
/// there before for as long.
const PAGE_TAKES_IT_WITHIN: Duration = Duration::from_millis(2_500);
/// How long a dialog may take to open after the choice, where a key would answer it.
const DIALOG_COMES_WITHIN: Duration = Duration::from_millis(120);
/// How long a list is looked through. Some have thousands of entries and show ten of them.
const LOOKS_THROUGH: Duration = Duration::from_secs(10);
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
        let answer = tokio::task::spawn_blocking(move || uia_ask_for_text(control));
        let answer = answer.await.ok().flatten();
        // Letters that are typed at a list would choose something else.
        let can_be_a_list = el.control_type == "ComboBox" && field_in(el.native_hwnd).is_none();
        if answer.is_none() && can_be_a_list {
            return Err(WinUseError::Timeout(
                "The program does not answer, so it is not known what this field takes. Nothing was typed. Wait a moment and try again."
                    .into(),
            ));
        }
        match answer.unwrap_or(ForText::Takes) {
            ForText::Takes => Ok(Wants::Text),
            ForText::Choose => Ok(Wants::Entry(Box::new(el))),
            ForText::Number {
                least,
                most,
                is_whole,
            } => match fits_a_slider(text, (least, most), is_whole, is_rounded(&el)) {
                true => Ok(Wants::Text),
                false => Err(WinUseError::InvalidParams(format!(
                    "This slider takes a {}number from {least} to {most}. Nothing was changed.",
                    if is_whole { "whole " } else { "" }
                ))),
            },
            ForText::ReadOnly => Err(WinUseError::NotSupported(
                "This field is read-only, so nothing was typed.".into(),
            )),
            ForText::In(field) if field.is_password => Err(WinUseError::PolicyDenied(
                "Automated typing into password fields is blocked.".into(),
            )),
            ForText::In(field) => {
                // The point that was found is not covered.
                let point = aimed.point.filter(|&(x, y)| field.rect.contains(x, y));
                aimed.point = point.or(Some(field.rect.center()));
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
        let is_long = input.text.chars().count() > LONGEST;
        if input.press_enter || field.is_password || is_long || !self.is_host_desktop() {
            return None;
        }
        let is_slider = field.control_type == "Slider";
        let is_rounded = is_slider && is_rounded(field);
        let control = ControlAt::behind(field);
        let may_be_moment =
            !is_slider && (Moment::parse(&input.text).is_some() || input.text.is_empty());
        let field = Arc::new(field.clone());
        let (same, text) = (Arc::clone(&field), input.text.clone());
        let of_moment = move || {
            let window = child_at(same.hwnd, same.rect.center());
            MomentField::of(Some(&same), window, &text)
        };
        let moment = match may_be_moment {
            true => tokio::task::spawn_blocking(of_moment).await.ok()?,
            false => None,
        };
        let typed = Instant::now();
        loop {
            let field = Arc::clone(&field);
            let asked = tokio::task::spawn_blocking(move || match moment {
                Some(moment) => moment.shown(),
                // A cell says what it has said before until its field is closed.
                None if matches!(field.control_type.as_str(), "DataItem" | "ListItem") => {
                    text_over(&field)
                }
                None => text_over(&field).or_else(|| uia_value_of(control)),
            });
            let now = asked.await.ok().flatten()?;
            let is_said = match is_slider {
                true => stands_at(&now, &input.text, is_rounded),
                false => says(&now, &input.text, input.clear_first) || was_sent(&now, &input.text),
            };
            if is_said {
                return None;
            }
            if typed.elapsed() >= SHOWS_WITHIN {
                return Some(self.shown_text(&now));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A text of the screen for an answer. What is secret in it is taken out before it is cut: a
    /// half of it would not be recognized any more.
    fn shown_text(&self, text: &str) -> String {
        truncate(&self.policy.redact_text(text), 200)
    }

    /// Open a drop-down list and choose the entry that says `text`. `allowed` has the list in it
    /// when the person was asked about that already.
    pub(super) async fn choose_entry(
        &self,
        args: &Value,
        aimed: &Aimed,
        list: ElementNode,
        text: &str,
        allowed: Allowances,
    ) -> WinUseResult<Done> {
        let window = aimed.window.clone().unwrap_or_default();
        let (field, is_behind) = (list.clone(), self.stays_behind(args));
        let its_list = tokio::task::spawn_blocking(move || FieldList::of(&field, is_behind));
        let mut choice = Choice {
            window: self.window_to_search(Some(&window))?,
            quiet: a_click(args, false),
            list: its_list
                .await
                .map_err(|e| WinUseError::Internal(e.to_string()))?,
            field: list,
            said: None,
            text,
            allowed,
            permitted: None,
            may_be_chosen: false,
            may_have_a_better_one: false,
            has_opened_a_dialog: false,
        };
        let mut chosen = self.choose_in(&mut choice).await;
        // To ask the person takes the front away from the program, and its list closes. They are
        // not asked about the same entry again.
        if chosen.is_err() && std::mem::take(&mut choice.allowed.gone) {
            chosen = self.choose_in(&mut choice).await;
        }
        // To close the list of a page that is busy would open it again after that.
        if chosen.is_err() && !choice.may_be_chosen {
            self.close_list(&mut choice).await;
        }
        let Chosen {
            mut answer,
            risk,
            entry,
        } = chosen?;
        let press_enter = arg_bool(args, "press_enter").unwrap_or(false);
        if !choice.has_opened_a_dialog {
            if press_enter {
                tokio::time::sleep(DIALOG_COMES_WITHIN).await;
            }
            choice.has_opened_a_dialog = has_opened_a_dialog(&choice).await;
        }
        let mut goes_on = true;
        if choice.has_opened_a_dialog {
            goes_on = false;
            answer["note"] = json!(
                "The choice has opened a dialog, which has to be answered first. observe shows it."
            );
        } else if let Some(shows) = self.what_was_made_of(&choice, &entry).await {
            goes_on = false;
            answer["shows"] = json!(shows);
            answer["note"] = json!(
                "The field shows something else than the entry that was chosen, see 'shows'."
            );
        } else if choice.may_have_a_better_one {
            answer["note"] = json!(format!(
                "'{}' was chosen, which is not written quite like the text. The list may have more entries than those that were seen.",
                self.shown_text(&entry)
            ));
        }
        // It would answer the dialog, or send a form with another entry in it.
        if press_enter && !goes_on {
            let note = answer["note"].as_str().unwrap_or_default();
            answer["note"] = json!(format!("{note} Enter was not pressed."));
        } else if press_enter {
            let mut enter = choice.quiet.clone();
            enter["keys"] = json!(["enter"]);
            enter["return_screenshot"] = args.get("return_screenshot").cloned().into();
            enter["wait_after_ms"] = args.get("wait_after_ms").cloned().into();
            return Box::pin(self.hotkey(&enter)).await;
        }
        let detail = answer["detail"].as_str().unwrap_or_default().to_string();
        let hwnd = Some(choice.window.hwnd);
        let patience = Some(Patience::AfterClick);
        let content = self
            .finalize_gui_result(&a_click(args, true), answer, None, hwnd, patience, true)
            .await;
        Ok((content, detail, risk))
    }

    /// Open the list, find the entry in it and take it.
    async fn choose_in(&self, choice: &mut Choice<'_>) -> WinUseResult<Chosen> {
        choice.allowed.step = 0;
        let mut look = self.open_list(choice).await?;
        choice.allowed.step = 1;
        let mut may_look_again = true;
        loop {
            let entry = self.entry_in(choice, &look).await?;
            if !entry.is_enabled {
                return Err(WinUseError::NotSupported(
                    "This entry of the list is disabled, so nothing was chosen.".into(),
                ));
            }
            let done = match look.is_taken {
                true => self.take_entry(choice, entry).await,
                false => self.click_entry(choice, entry).await,
            };
            match done {
                // The list was still moving.
                Err(WinUseError::StaleElement(_)) if !choice.allowed.gone && may_look_again => {
                    may_look_again = false;
                    look = self.look_at(choice).await?;
                }
                done => return done,
            }
        }
    }

    /// Click the field until its list is open, and look at that.
    async fn open_list(&self, choice: &mut Choice<'_>) -> WinUseResult<ListLook> {
        let mut now = self.look_first(choice).await?;
        let is_known = choice.list.is_of_windows();
        if now.is_open == Some(true) && now.entries.is_empty() && !is_known {
            // Nothing says which entries are its own, so it has to be seen how they come.
            self.close_list(choice).await;
            now = self.look_first(choice).await?;
        }
        if now.is_open != Some(true) {
            let hwnd = choice.window.hwnd;
            if is_qt(hwnd) && !floating_popups(hwnd).is_empty() {
                let list = choice.list.clone();
                self.with_list(choice, move |runtime| list.clear_the_way(runtime))
                    .await?;
            }
            self.click_field(choice).await?;
        }
        let mut until = Instant::now() + OPENS_WITHIN;
        let mut again = Some(Instant::now() + OPENS_AT_ONCE);
        let is_time = |at: Option<Instant>| at.is_some_and(|at| Instant::now() >= at);
        loop {
            let asked = Instant::now();
            let looked = self.look_at(choice).await;
            let is_over = asked >= until;
            match looked {
                Ok(now) if now.has_entries() => {
                    // The click before that can be long ago when the page had to ask for them.
                    self.note_arrival(&choice.window);
                    return Ok(now);
                }
                Ok(now) if is_over => return Err(no_entries(&now)),
                Err(why) if is_over => return Err(why),
                Ok(now) if now.is_open == Some(false) && is_time(again) => {
                    again = None;
                    self.click_field(choice).await?;
                    until = Instant::now() + OPENS_WITHIN;
                }
                _ => {}
            }
            self.runtime.ensure_can_act()?;
            self.runtime.ensure_may_touch()?;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn click_field(&self, choice: &mut Choice<'_>) -> WinUseResult<()> {
        let field = Self::spot_on(&choice.quiet, &choice.window, choice.field.clone());
        let click = self.click_allowed(&choice.quiet, field, &mut choice.allowed);
        Box::pin(click).await.map(drop)
    }

    /// Look at the list before it is opened, and at what the field says.
    async fn look_first(&self, choice: &mut Choice<'_>) -> WinUseResult<ListLook> {
        let mut list = choice.list.clone();
        let control = ControlAt::behind(&choice.field);
        let looked = tokio::task::spawn_blocking(move || {
            let look = list.look_first();
            (uia_value_of(control), look, list)
        });
        let looked = looked.await;
        let (said, look, list) = looked.map_err(|e| WinUseError::Internal(e.to_string()))?;
        (choice.said, choice.list) = (said, list);
        look.map_err(|_| does_not_answer())
    }

    async fn look_at(&self, choice: &Choice<'_>) -> WinUseResult<ListLook> {
        let floating = self.floating_above(&choice.window).open;
        let popups: Vec<isize> = floating.iter().map(|(hwnd, _)| *hwnd).collect();
        let (list, text) = (choice.list.clone(), choice.text.to_string());
        tokio::task::spawn_blocking(move || list.look(Some(&text), &popups))
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))?
            .map_err(|_| does_not_answer())
    }

    /// The entry that is meant, where it can be seen, as its program tells it. The whole list is
    /// looked through for one that says just the text before one is taken that only contains it.
    ///
    /// Capitals that are missing in the text are no reason for that: people often leave them out.
    /// But whoever writes "MB" does not mean "mb".
    async fn entry_in(
        &self,
        choice: &mut Choice<'_>,
        look: &ListLook,
    ) -> WinUseResult<ElementNode> {
        let seen = look.entries.iter().map(|entry| entry.node.clone());
        let seen = self.shown_names(seen.collect());
        let almost = with_other_capitals(&seen, choice.text);
        let meant = choose(&seen, choice.text, look.is_all).ok().or(almost);
        let may_have_more = !look.is_all && look.entries.iter().all(|entry| entry.in_view);
        choice.may_have_a_better_one = almost.is_some() && meant == almost && may_have_more;
        if let Some(ListEntry { node, in_view }) = meant.map(|n| &look.entries[n]) {
            if *in_view || look.is_taken {
                return Ok(node.clone());
            }
            let label = node.label().into_owned();
            let is_it = move |entry: &ElementNode| entry.label() == label;
            if let Some(found) = self.look_through_list(choice, is_it).await?.found {
                return Ok(found);
            }
        }
        let how = {
            let (policy, text) = (Arc::clone(&self.policy), choice.text.to_string());
            move |entry: &ElementNode| {
                let shown = find::shown_names(&policy, vec![entry.clone()]);
                shown.first().and_then(|entry| how_it_says(&text, entry))
            }
        };
        let is_known = choice.list.is_of_windows();
        let until = Instant::now() + OPENS_WITHIN;
        loop {
            let how_it_says = how.clone();
            let text = choice.text.to_string();
            let says_it = move |entry: &ElementNode| match how_it_says(entry) {
                Some(Says::Whole) => leaves_out_capitals(&text, &entry.label()),
                how => how == Some(Says::Exactly),
            };
            let passed = self.look_through_list(choice, says_it).await?;
            if let Some(found) = passed.found {
                choice.may_have_a_better_one = how(&found) != Some(Says::Exactly);
                return Ok(found);
            }
            let entries = self.shown_names(passed.entries.clone());
            match choose(&entries, choice.text, passed.is_all) {
                Ok(n) => {
                    let meant = passed.entries[n].label().into_owned();
                    let is_it = move |entry: &ElementNode| entry.label() == meant;
                    let found = self.look_through_list(choice, is_it).await?.found;
                    return found.ok_or_else(list_has_changed);
                }
                // A list that is still being filled has one entry, and that says so.
                Err(_) if entries.len() < 2 && !is_known && Instant::now() < until => {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                }
                Err(why) => return Err(why.with_screen_text(names_of(&entries))),
            }
        }
    }

    /// An entry with the name that an observation would show.
    fn as_shown(&self, entry: &ElementNode) -> ElementNode {
        let mut shown = self.shown_names(vec![entry.clone()]);
        shown.pop().unwrap_or_default()
    }

    async fn look_through_list(
        &self,
        choice: &Choice<'_>,
        is_it: impl Fn(&ElementNode) -> bool + Send + 'static,
    ) -> WinUseResult<ListPassed> {
        let (list, text) = (choice.list.clone(), choice.text.to_string());
        let until = Instant::now() + LOOKS_THROUGH;
        self.with_list(choice, move |runtime| {
            list.look_through(runtime, &text, until, &is_it)
        })
        .await
    }

    /// Do something with the list that is no click. In the background the front stays the
    /// person's.
    async fn with_list<T: Send + 'static>(
        &self,
        choice: &Choice<'_>,
        act: impl FnOnce(&RuntimeState) -> WinUseResult<T> + Send + 'static,
    ) -> WinUseResult<T> {
        if self.stays_behind(&choice.quiet) && !choice.list.is_of_windows() {
            // What counts for the answer is what the window looked like before the list was open.
            let before = self.before.lock().take();
            let done = self.act_behind(choice.window.hwnd, act).await;
            if before.is_some() {
                *self.before.lock() = before;
            }
            return done;
        }
        self.runtime.ensure_may_touch()?;
        let runtime = Arc::clone(&self.runtime);
        tokio::task::spawn_blocking(move || act(&runtime))
            .await
            .map_err(|e| WinUseError::Internal(e.to_string()))?
    }

    /// Click an entry, and make sure that the list has taken it.
    async fn click_entry(
        &self,
        choice: &mut Choice<'_>,
        entry: ElementNode,
    ) -> WinUseResult<Chosen> {
        let mut entry = self.as_shown(&entry);
        if !self.stays_behind(&choice.quiet) && !choice.list.is_of_windows() {
            // As the window that shows it tells of it: that is compared with what is there.
            let all = self.controls_of(&choice.window, None).await.all;
            let mut all = self.shown_names(all).into_iter();
            let same = all.find(|now| {
                now.control_type == entry.control_type
                    && now.name == entry.name
                    && behind::stays(now.rect, entry.rect)
            });
            entry = ElementNode {
                runtime_id: entry.runtime_id.clone(),
                state: entry.state,
                ..same.unwrap_or(entry)
            };
        }
        let is_in_page = is_page(choice.window.hwnd);
        // A page that is busy with the first click gets a second one when the list has closed, and
        // that would hit what was under it. Any other program has read the first one by then.
        let times = if is_in_page { 1 } else { 2 };
        for _ in 0..times {
            let spot = Self::spot_on(&choice.quiet, &choice.window, entry.clone());
            let click = self.click_allowed(&choice.quiet, spot, &mut choice.allowed);
            let (content, _, risk) = Box::pin(click).await?;
            if self.has_taken(choice, &entry).await {
                return Ok(Chosen {
                    answer: answer_in(&content),
                    risk,
                    entry: entry.label().into_owned(),
                });
            }
        }
        if is_in_page {
            choice.may_be_chosen = true;
            return Err(WinUseError::Timeout(
                "The entry was clicked, but its list is still open and the field shows what it showed before. The page can be busy with the choice, or the list does not listen to a click. Look at the field with observe before you choose again."
                    .into(),
            ));
        }
        Err(WinUseError::NotSupported(
            "The entry was clicked, but the list is still open and the field shows what it showed before, so nothing was chosen. Open the list with a click, and use the arrow keys and Enter (hotkey)."
                .into(),
        ))
    }

    /// Whether something came of a click on an entry: the list has closed, or the field or the
    /// entry says something else now. Some lists stay open for more than one entry.
    async fn has_taken(&self, choice: &mut Choice<'_>, entry: &ElementNode) -> bool {
        // An entry of Qt changes its state as soon as the mouse is over it.
        let tells_by_state = !is_qt(choice.window.hwnd);
        let within = match is_page(choice.window.hwnd) {
            true => PAGE_TAKES_IT_WITHIN,
            false => CLOSES_WITHIN,
        };
        let clicked = Instant::now();
        loop {
            let Ok(now) = self.look_at(choice).await else {
                return true;
            };
            if now.is_closed() {
                return true;
            }
            if clicked.elapsed() >= CLOSES_WITHIN {
                let mut entries = now.entries.iter().map(|now| &now.node);
                let is_as_before = |now: &ElementNode| {
                    let is_changed = tells_by_state && now.state != entry.state;
                    now.runtime_id == entry.runtime_id && !is_changed
                };
                if !entries.any(is_as_before) {
                    return true;
                }
                // One that is hidden while its list is open says nothing.
                let said = self.said_now(choice).await;
                if said.is_some() && said != choice.said {
                    return true;
                }
                // The page asks something about the choice, and stands still until then.
                if has_opened_a_dialog(choice).await {
                    choice.has_opened_a_dialog = true;
                    return true;
                }
            }
            if clicked.elapsed() >= within {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn said_now(&self, choice: &Choice<'_>) -> Option<String> {
        let list = choice.list.clone();
        let said = tokio::task::spawn_blocking(move || list.said());
        said.await.ok().flatten()
    }

    /// Take an entry where the list itself does it. The person is asked about it as about a click.
    async fn take_entry(
        &self,
        choice: &mut Choice<'_>,
        entry: ElementNode,
    ) -> WinUseResult<Chosen> {
        const LABEL: &str = "desktop_click";
        let meant = entry;
        let entry = self.as_shown(&meant);
        let quiet = choice.quiet.clone();
        let before = self.before.lock().take();
        let shown = self.begin(&quiet, LiveAction::Click).await?;
        *self.before.lock() = before;
        let window = &choice.window;
        shown.aim(Some(choice.field.rect.center()), Some(&choice.field));
        let decision = self.policy.evaluate_click(Some(window), [&entry]);
        let label = entry.label().into_owned();
        let known = choice
            .permitted
            .as_ref()
            .filter(|(known, _)| *known == label && decision.action == PolicyAction::Approve);
        let risk = match known {
            Some((_, risk)) => *risk,
            None => {
                let summary = format!("click left x1 on '{label}'");
                let reason = arg_str(&quiet, "reason").unwrap_or("UI click");
                let permit = self.permit(decision, LABEL, &summary, reason, Some(window));
                let permit = permit.await?;
                if permit.asked {
                    choice.permitted = Some((label, permit.risk));
                    if self.look_at(choice).await?.is_open != Some(true) {
                        choice.allowed.gone = true;
                        return Err(changed_meanwhile(LABEL));
                    }
                }
                permit.risk
            }
        };
        if !self.stays_behind(&quiet) {
            self.before_action().await;
        }
        let list = choice.list.clone();
        let taken = self.with_list(choice, move |runtime| {
            let taken = list.take(runtime, &meant)?;
            if taken.is_some() {
                // One that was only asked for its entry stays open.
                let closed = list.close(runtime);
                tracing::debug!("took an entry, and its list is closed: {closed:?}");
            }
            Ok(taken)
        });
        let method = taken.await?.ok_or_else(list_has_changed)?;
        let label = entry.label().into_owned();
        let out = ActionOutcome::new(method, format!("Chose '{label}'"));
        let aimed = Aimed {
            known: Some(entry),
            window: Some(choice.window.clone()),
            ..Aimed::default()
        };
        let answer = self.outcome(&out, &aimed);
        shown.done();
        Ok(Chosen {
            answer,
            risk,
            entry: label,
        })
    }

    /// The entry that is chosen now, when that is another one. A list of WPF has no text of its own.
    async fn chosen_instead_of(&self, choice: &Choice<'_>, entry: &str) -> Option<String> {
        let (control, entry) = (ControlAt::behind(&choice.field), entry.to_string());
        let chosen = tokio::task::spawn_blocking(move || uia_chosen_instead_of(control, entry));
        chosen.await.ok().flatten()
    }

    /// What the field shows when that is not the entry that was chosen: its program can have
    /// refused it, or gone back to what it always shows.
    async fn what_was_made_of(&self, choice: &Choice<'_>, entry: &str) -> Option<String> {
        let redact = |said: &String| self.policy.redact_text(said);
        let before = choice.said.as_ref().map(redact);
        let clicked = Instant::now();
        loop {
            let said = match self.said_now(choice).await {
                // One that says nothing at all is not one that says something else.
                Some(said) if said.is_empty() => return None,
                Some(said) if shows_entry(before.as_deref(), &redact(&said), entry) => {
                    return None;
                }
                Some(said) => said,
                None => self.chosen_instead_of(choice, entry).await?,
            };
            if clicked.elapsed() >= CLOSES_WITHIN {
                return Some(self.shown_text(&said));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn spot_on<'a>(args: &'a Value, window: &WindowInfo, control: ElementNode) -> Spot<'a> {
        Spot {
            window: args.get("target_window").and_then(Value::as_str),
            hwnd: Some(window.hwnd),
            observation: None,
            at: At::Known(Box::new(ElementNode {
                // Its number is one of this look, and nothing that the call knows of.
                element_id: 0,
                ..control
            })),
            behind: args.get("background").and_then(Value::as_bool) == Some(true),
        }
    }

    /// Close a list from which nothing was chosen. Whoever has stopped the AI, or taken over, finds
    /// it as it is.
    async fn close_list(&self, choice: &mut Choice<'_>) {
        if self.runtime.ensure_can_act().is_err() || self.runtime.ensure_may_touch().is_err() {
            return;
        }
        let list = choice.list.clone();
        let closed = self
            .with_list(choice, move |runtime| list.close(runtime))
            .await;
        tracing::debug!("closed the list that nothing was chosen from: {closed:?}");
        if matches!(closed, Ok(false)) && is_page(choice.window.hwnd) {
            // Some fields of a page listen only to the mouse.
            choice.allowed.step = 0;
            let _ = self.click_field(choice).await;
        }
    }
}

/// An entry that is being chosen.
struct Choice<'a> {
    window: WindowInfo,
    /// The arguments of the call for a plain click without a picture.
    quiet: Value,
    list: FieldList,
    field: ElementNode,
    /// What the field said before.
    said: Option<String>,
    text: &'a str,
    allowed: Allowances,
    /// The person has allowed an entry that is not clicked.
    permitted: Option<(String, RiskLevel)>,
    /// An entry was clicked, and it is not known what came of it.
    may_be_chosen: bool,
    /// The entry has other capitals than the text, and not all of the list was seen.
    may_have_a_better_one: bool,
    /// The click on the entry has opened a dialog of the page.
    has_opened_a_dialog: bool,
}

/// An entry that was chosen.
struct Chosen {
    /// What the call answers, as far as it is known without a picture.
    answer: Value,
    risk: RiskLevel,
    /// What the entry says.
    entry: String,
}

/// Whether a dialog came with the choice. The field itself can be in one, and that was open before.
async fn has_opened_a_dialog(choice: &Choice<'_>) -> bool {
    let (window, field) = (choice.window.hwnd, choice.field.rect.center());
    if !is_page(window) {
        return is_held_by_a_dialog(window);
    }
    let asked = tokio::task::spawn_blocking(move || uia_dialog_of(window));
    let dialog = asked.await.ok().flatten();
    dialog.is_some_and(|it| it.is_of_the_browser || !it.at.contains(field.0, field.1))
}

fn does_not_answer() -> WinUseError {
    WinUseError::Timeout(
        "The program does not answer, so it is not known what this list has. Nothing was chosen. Wait a moment and try again."
            .into(),
    )
}

fn list_has_changed() -> WinUseError {
    WinUseError::StaleElement(
        "The list has changed meanwhile, so nothing was chosen. Try it once more.".into(),
    )
}

/// The error for a list that does not open, or shows nothing.
fn no_entries(look: &ListLook) -> WinUseError {
    let why = match look.is_open {
        Some(true) => "This field takes no text, only one of its entries, and its list shows none, so nothing was chosen.",
        _ => "This field takes no text, only one of its entries, and its list did not open, so nothing was chosen. It may be empty. observe shows the field.",
    };
    WinUseError::ElementNotFound(why.into())
}

/// Whether a control is a colour of a page. It is a button that says what the colour consists of:
/// "0% red 100% green 0% blue", in the language of the browser.
fn is_a_colour(control: &ElementNode) -> bool {
    let says = control.value.as_deref().unwrap_or_default();
    control.control_type == "Button" && says.matches('%').count() == 3
}

fn fits_a_slider(text: &str, (least, most): (f64, f64), is_whole: bool, is_rounded: bool) -> bool {
    let text = text.trim();
    if is_whole && text.parse::<i32>().is_err() {
        return false;
    }
    text.parse::<f64>().is_ok_and(|number| {
        let is_it = |limit: f64| is_same_place(number, limit, is_rounded);
        (least..=most).contains(&number) || is_it(least) || is_it(most)
    })
}

/// Whether only about seven digits are told of where a slider stands and of its limits. Chromium
/// counts them in this way, and its pages can count in time stamps. Everybody else tells the number.
fn is_rounded(slider: &ElementNode) -> bool {
    page_at(slider.hwnd, slider.rect.center()).is_some()
}

/// Whether two numbers are the same for a slider.
fn is_same_place(one: f64, other: f64, is_rounded: bool) -> bool {
    one == other || (is_rounded && one as f32 == other as f32)
}

/// Whether a slider stands where it was set to.
fn stands_at(now: &str, typed: &str, is_rounded: bool) -> bool {
    let number = |text: &str| text.trim().parse::<f64>().ok();
    let both = number(now).zip(number(typed));
    both.is_some_and(|(now, typed)| is_same_place(now, typed, is_rounded))
}

/// Whether the line breaks in a text have sent it line by line, as Enter does in a field of one
/// line: only the last line is left, which can be empty.
fn was_sent(now: &str, typed: &str) -> bool {
    let typed = typed.replace("\r\n", "\n").replace('\r', "\n");
    let last = typed.rsplit_once('\n').map(|(_, last)| last.trim());
    last == Some(now.trim())
}

/// Whether a field says what was typed: just that when it was cleared before, else among others.
/// A date can be written in another order, a number in another way, and a mask puts in signs of
/// its own: (555) 123-4567.
fn says(now: &str, typed: &str, cleared: bool) -> bool {
    let breaks = |text: &str| {
        let text = text.replace("\r\n", "\n");
        text.trim_end().matches(['\r', '\n']).count()
    };
    if breaks(now) < breaks(typed) {
        return false;
    }
    let (now, typed) = (in_lines(now), in_lines(typed));
    let digits = |text: &str| {
        text.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    // Nothing else is in it, whether it was cleared or not.
    let is_all = cleared || digits(&now) == digits(&typed);
    if let (true, Some(now), Some(typed)) = (is_all, numbers(&now), typed_number(&typed)) {
        // For a mask, 1.5 would be a 15 with a sign of its own in it.
        return typed
            .iter()
            .any(|typed| now.iter().any(|now| typed.is_kept_in(now)));
    }
    let begins = |now: &str| {
        let mut rest = typed.chars().peekable();
        for sign in now.chars() {
            match rest.peek() {
                Some(next) if *next == sign => _ = rest.next(),
                None if !cleared => return true,
                _ if sign.is_alphanumeric() || sign == '\n' => return false,
                _ => {}
            }
        }
        rest.peek().is_none()
    };
    let is_said = match cleared {
        true => begins(&now),
        false => now.char_indices().any(|(at, _)| begins(&now[at..])) || typed.is_empty(),
    };
    is_said || Moment::parse(&typed).is_some_and(|moment| moment.is_said_by(&now))
}

/// A text with one line break between its lines, however they are written, and one space between
/// its words. An editor can make an empty line of its own between two paragraphs.
fn in_lines(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    let lines: Vec<String> = text
        .lines()
        .map(words)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

/// A number that is written somewhere.
#[derive(Debug)]
struct Written {
    number: f64,
    /// The digits before the point, without what groups them. None for a single zero, which some
    /// leave out.
    whole: String,
}

impl Written {
    fn new(number: f64, whole: String) -> Option<Self> {
        let whole = if whole == "0" { String::new() } else { whole };
        number.is_finite().then_some(Self { number, whole })
    }

    /// Whether `now` is this number, with all the digits that it was typed with. A postcode is not
    /// the same without the zero that it begins with, and a long number of an account can end in
    /// other digits than those that were typed.
    fn is_kept_in(&self, now: &Self) -> bool {
        let digits = |it: &Self| it.whole.trim_start_matches('0').len();
        self.number == now.number && digits(self) == digits(now) && now.whole.ends_with(&self.whole)
    }
}

/// What a text can mean as a number. In one country 1,234.50 is what is 1.234,50 in another one, and
/// 1.234 can be more than a thousand or little more than one. `None` when it is no number.
fn numbers(text: &str) -> Option<Vec<Written>> {
    /// They stand beside a number and change nothing in it.
    const UNITS: [char; 8] = [
        '$', '\u{20ac}', '\u{a3}', '\u{a5}', '\u{20b9}', '\u{20bd}', '\u{20a9}', '%',
    ];
    let text = text.replace(UNITS, "");
    let text = text.trim();
    let read = |point: char, thousands: char| {
        let (whole, part) = text.split_once(point).unwrap_or((text, ""));
        let is_plain = |digits: &str| digits.chars().all(|c| c.is_ascii_digit());
        let bare = whole.strip_prefix(['-', '+']).unwrap_or(whole);
        let groups: Vec<&str> = bare
            .split([thousands, ' ', '\u{a0}', '\u{202f}', '\''])
            .collect();
        let (first, others) = groups.split_first()?;
        let are_groups = others.is_empty() || (1..=3).contains(&first.len());
        let is_number = groups.iter().all(|group| is_plain(group))
            && is_plain(part)
            && are_groups
            && others.iter().all(|group| group.len() == 3)
            && !(bare.is_empty() && part.is_empty());
        let sign = if whole.starts_with('-') { "-" } else { "" };
        let whole = groups.concat();
        let number = format!("{sign}0{whole}.{part}0").parse::<f64>().ok();
        number
            .filter(|_| is_number)
            .and_then(|number| Written::new(number, whole))
    };
    let mut all: Vec<Written> = [read('.', ','), read(',', '.')]
        .into_iter()
        .flatten()
        .collect();
    if all.is_empty() {
        let is_like_one = text.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c));
        // Such as 1e3.
        let number = text.parse::<f64>().ok().filter(|_| is_like_one);
        all.extend(number.and_then(|it| Written::new(it, it.trunc().abs().to_string())));
    }
    (!all.is_empty()).then_some(all)
}

/// The same for a number that was typed. One with a point means what it means everywhere in a call.
fn typed_number(text: &str) -> Option<Vec<Written>> {
    let mut all = numbers(text)?;
    if text.parse::<f64>().is_ok() {
        all.truncate(1);
    }
    Some(all)
}

/// How well an entry says a text, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Says {
    /// Sign by sign.
    Exactly,
    /// The same without what only decorates it.
    Whole,
    /// One of the texts in it says just this.
    InOneText,
    /// It contains these words, and others.
    Among,
}

fn how_it_says(text: &str, entry: &ElementNode) -> Option<Says> {
    let label = entry.label();
    let wanted = plain(text);
    if wanted.is_empty() {
        return None;
    }
    let is_text = |said: &str| plain(said) == wanted;
    if label.trim() == text.trim() {
        Some(Says::Exactly)
    } else if is_text(&label) || is_text(&entry.name) {
        Some(Says::Whole)
    } else if entry.words.iter().any(|word| is_text(word)) {
        Some(Says::InOneText)
    } else {
        let label = plain(&label);
        (has_words(&label, &wanted) || begins_at(&label, &wanted)).then_some(Says::Among)
    }
}

/// Whether an entry is the span of time that begins at the one that is asked for: 09:00 - 10:00.
/// Any other number can be meant as either end.
fn begins_at(entry: &str, time: &str) -> bool {
    let is_time = time.split_once(':').is_some_and(|(hour, minute)| {
        let is_number = |it: &str, long: std::ops::RangeInclusive<usize>| {
            long.contains(&it.len()) && it.bytes().all(|c| c.is_ascii_digit())
        };
        is_number(hour, 1..=2) && is_number(minute, 2..=2)
    });
    let rest = entry.strip_prefix(time).filter(|_| is_time);
    rest.is_some_and(|rest| leads_to_a_number(time.chars().next_back(), rest.chars()))
}

/// Whether a field shows the entry that was chosen, a part of it, or more than that. A field that
/// says what it said `before` has to say just this entry: the program can have gone back from
/// West Virginia to Virginia.
fn shows_entry(before: Option<&str>, now: &str, entry: &str) -> bool {
    let is_as_before = before == Some(now);
    let (now, entry) = (plain(now), plain(entry));
    now == entry || (!is_as_before && (has_words(&now, &entry) || has_words(&entry, &now)))
}

/// Hyphens and dashes of one digit's width, and the minus sign.
fn is_dash(sign: char) -> bool {
    matches!(sign, '-' | '\u{2010}'..='\u{2013}' | '\u{2212}')
}

/// Whether some words are in a text, and not as a part of other words or of a longer number.
fn has_words(text: &str, words: &str) -> bool {
    !words.is_empty()
        && text.match_indices(words).any(|(at, part)| {
            let (before, after) = (&text[..at], &text[at + part.len()..]);
            let (first, last) = (part.chars().next(), part.chars().next_back());
            !goes_on(last, after.chars()) && !goes_on(first, before.chars().rev()) && {
                // The sign belongs to its number.
                let is_number = first.is_some_and(|c| c.is_ascii_digit());
                let is_minus = before.ends_with(is_dash);
                !(is_number && is_minus)
            }
        })
}

/// Whether what stands next to a word is a part of it. `next` goes away from the word.
fn goes_on(edge: Option<char>, next: impl Iterator<Item = char> + Clone) -> bool {
    let is_digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let mut signs = next.clone();
    let [first, second, third, fourth] = std::array::from_fn(|_| signs.next());
    let is_in_number = is_digit(edge) && is_digit(second);
    let is_there = match first {
        // An accent of its own belongs to the letter before it.
        Some(c) if c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c) => true,
        // 1.5, 10:30, 12/2026
        Some('.' | ',' | ':' | '/' | '\'' | '\u{2019}') => is_in_number,
        // 1 000
        Some(' ') => is_in_number && is_digit(third) && is_digit(fourth),
        _ => false,
    };
    is_there || leads_to_a_number(edge, next)
}

/// Whether a number is one end of a range: 1-10, 1 - 10, $0-$10. In "10 - 3rd floor" it is not.
fn leads_to_a_number(edge: Option<char>, next: impl Iterator<Item = char>) -> bool {
    let is_unit = |c: char| matches!(c, '%' | '$' | '\u{a3}' | '\u{a5}' | '\u{20ac}' | '\u{ffe5}');
    let is_part = |c: char| c.is_ascii_digit() || is_unit(c);
    let is_to = |c: char| {
        is_dash(c) || matches!(c, '~' | '\u{2014}' | '\u{2015}' | '\u{301c}' | '\u{ff5e}')
    };
    let mut next = next.skip_while(|&c| is_unit(c));
    if !edge.is_some_and(is_part) {
        return false;
    }
    match next.next() {
        Some(c) if is_to(c) => next.next().is_some_and(is_part),
        Some(' ') if next.next().is_some_and(is_to) && next.next() == Some(' ') => {
            let other: String = next.take_while(|c| *c != ' ').collect();
            let is_number = |c: char| is_part(c) || ".,:/'\u{2019}".contains(c);
            other.contains(|c: char| c.is_ascii_digit()) && other.chars().all(is_number)
        }
        _ => false,
    }
}

/// The entry that is meant: the only one that says the text best. `is_all`: none is missing. One that
/// does not say it sign by sign is taken when it is known that no other one does.
fn choose(entries: &[ElementNode], text: &str, is_all: bool) -> WinUseResult<usize> {
    let fits: Vec<(Says, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(n, entry)| Some((how_it_says(text, entry)?, n)))
        .collect();
    let best = fits.iter().map(|(how, _)| *how).min();
    let mut meant = fits.iter().filter(|(how, _)| Some(*how) == best);
    let (first, second) = (meant.next(), meant.next());
    let why = match (first, second) {
        (Some((how, n)), None) if is_all || *how == Says::Exactly => return Ok(*n),
        (Some(_), None) => WinUseError::Ambiguous(
            "This field takes no text, only one of its entries. One of them fits, but its list could not be looked through to the end, and another one may say just this. Nothing was chosen. Give the whole text of the entry, with its capitals. These were seen:"
                .into(),
        ),
        (Some(_), Some(_)) => WinUseError::Ambiguous(
            "This field takes no text, only one of its entries, and more than one fits. Nothing was chosen. Give the whole text of the entry. These were seen:"
                .into(),
        ),
        (None, _) if is_all => WinUseError::ElementNotFound(
            "This field takes no text, only one of its entries, and none of them says that. Nothing was chosen. Its entries:"
                .into(),
        ),
        (None, _) => WinUseError::ElementNotFound(
            "This field takes no text, only one of its entries. None of those that were seen says that, but its list could not be looked through to the end. Nothing was chosen. Open it with a click and scroll in it to see the others. These were seen:"
                .into(),
        ),
    };
    Err(why)
}

/// Whether a text has no capital where the entry has a small letter.
fn leaves_out_capitals(text: &str, entry: &str) -> bool {
    let letters =
        |text: &str| -> Vec<char> { text.chars().filter(|c| c.is_alphabetic()).collect() };
    let (text, entry) = (letters(text), letters(entry));
    let is_fewer = |(text, entry): (&char, &char)| !text.is_uppercase() || entry.is_uppercase();
    text.len() == entry.len() && text.iter().zip(&entry).all(is_fewer)
}

/// The only entry that says the whole text, apart from the capitals that the text leaves out and
/// what decorates the entry.
fn with_other_capitals(entries: &[ElementNode], text: &str) -> Option<usize> {
    let says = |entry| how_it_says(text, entry);
    let mut whole = (0..entries.len()).filter(|&n| {
        says(&entries[n]) == Some(Says::Whole) && leaves_out_capitals(text, &entries[n].label())
    });
    let is_there = entries
        .iter()
        .any(|entry| says(entry) == Some(Says::Exactly));
    let (first, second) = (whole.next(), whole.next());
    first.filter(|_| second.is_none() && !is_there)
}

fn names_of(entries: &[ElementNode]) -> String {
    let names = entries.iter().take(LISTED_MAX);
    let names: Vec<String> = names
        .map(|entry| format!("'{}'", truncate(&entry.label(), 80)))
        .collect();
    let more = entries.len().saturating_sub(LISTED_MAX);
    match more {
        0 => names.join(", "),
        more => format!("{}, and {more} more", names.join(", ")),
    }
}

/// What the answer to an action says, as it was before it was written down.
fn answer_in(content: &[Value]) -> Value {
    let text = content.iter().rev().find_map(|part| part["text"].as_str());
    let inside = text.and_then(|text| {
        let (from, to) = (text.find('{')?, text.rfind('}')?);
        serde_json::from_str(text.get(from..=to)?).ok()
    });
    inside.unwrap_or_else(|| json!({ "ok": true }))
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

    /// The entry that is chosen from a list that was looked through as a whole.
    fn chosen<'a>(names: &[&'a str], text: &str) -> WinUseResult<&'a str> {
        choose(&entries(names), text, true).map(|n| names[n])
    }

    #[test]
    fn the_entry_with_just_this_text_is_chosen() {
        let list = ["Country 1", "Country 12", "Red", "Dark red", "Blue"];
        assert_eq!(chosen(&list, "country 1").unwrap(), "Country 1");
        assert_eq!(chosen(&list, "Red").unwrap(), "Red");
        // The only one that contains it.
        assert_eq!(chosen(&list, "dark").unwrap(), "Dark red");
        assert!(matches!(
            chosen(&list, "Country"),
            Err(WinUseError::Ambiguous(_))
        ));
        let missing =
            |text: &str| matches!(chosen(&list, text), Err(WinUseError::ElementNotFound(_)));
        assert!(missing("Green") && missing(""));
        // Two with the same name.
        assert!(chosen(&["Berlin", "Berlin"], "Berlin").is_err());
        // Sign by sign goes before the same without capitals.
        assert_eq!(chosen(&["a", "A"], "A").unwrap(), "A");
        assert!(chosen(&["a", "A"], "a ").is_ok());
    }

    #[test]
    fn a_part_of_a_word_does_not_count() {
        for (list, text) in [
            (["Arkansas", "Ohio"], "Kansas"),
            (["Female", "Other"], "Male"),
            (["Ukraine", "Romania"], "UK"),
            (["Ukraine", "Romania"], "Oman"),
            (["Infrared", "Green"], "red"),
            (["Österreich", "Schweiz"], "sterreich"),
            (["Café", "Bar"], "Caf"),
            (["Cafe\u{301}", "Bar"], "Cafe"),
            // Nothing says where a word ends there.
            (
                ["\u{6771}\u{4eac}\u{90fd}", "\u{5927}\u{962a}\u{5e9c}"],
                "\u{4eac}\u{90fd}",
            ),
            // Nor is it the same number.
            (["1.5", "2.5"], "5"),
            (["10:30", "11:45"], "10"),
            (["-5", "15"], "5"),
            (["1 000", "2 500"], "1"),
            (["12/2026", "12/2027"], "2026"),
            (["\u{2013}5", "15"], "5"),
            // One end of a range.
            (["1-10", "11-100"], "10"),
            (["1\u{2013}10", "11\u{2013}100"], "10"),
            (["1\u{2013}10", "11\u{2013}100"], "11"),
            (["1\u{2212}10", "11\u{2212}100"], "100"),
            (["1 \u{2013} 10", "11 - 100"], "10"),
            (["1 \u{2013} 10", "11 - 100"], "11"),
            (["1~10", "11\u{ff5e}100"], "10"),
            (["1~10", "11\u{ff5e}100"], "11"),
            (["1\u{2014}10", "11\u{2014}100"], "100"),
            (["$0\u{2013}$10", "$11\u{2013}$50"], "10"),
            (["$0\u{2013}$10", "$11\u{2013}$50"], "$10"),
            (["0%-10%", "10% - 20%"], "10%"),
            (["12/24 - 12/31", "01/02 - 01/09"], "12/31"),
            // Its end, and nothing begins then.
            (["09:00 - 10:00", "10:30 - 11:30"], "10:00"),
            (["09:00\u{2013}10:00", "10:30\u{2013}11:30"], "11:30"),
            // A number and not a time.
            (["9 - 10", "10 - 12"], "10"),
        ] {
            let why = chosen(&list, text);
            assert!(
                matches!(why, Err(WinUseError::ElementNotFound(_))),
                "{text} in {list:?}"
            );
        }
        for (list, text, entry) in [
            (["United Kingdom", "Ukraine"], "united", "United Kingdom"),
            (
                ["Germany (+49)", "France (+33)"],
                "Germany",
                "Germany (+49)",
            ),
            (["Germany (+49)", "France (+33)"], "+33", "France (+33)"),
            (["30 days", "130 days"], "30", "30 days"),
            (["10, 20", "30, 40"], "20", "10, 20"),
            (
                ["1\u{2013}10 days", "11\u{2013}100 days"],
                "1\u{2013}10",
                "1\u{2013}10 days",
            ),
            (
                ["Oslo \u{2013} 10", "Rome \u{2013} 20"],
                "10",
                "Oslo \u{2013} 10",
            ),
            (
                ["10 \u{2013} Oslo", "20 \u{2013} Rome"],
                "10",
                "10 \u{2013} Oslo",
            ),
            (["10 - 3rd floor", "20 - 1st floor"], "10", "10 - 3rd floor"),
            (["10 - 3rd floor", "20 - 1st floor"], "20", "20 - 1st floor"),
            // The time at which it begins.
            (["09:00 - 10:00", "10:00 - 11:00"], "10:00", "10:00 - 11:00"),
            (
                ["9:00\u{2013}10:00", "10:00\u{2013}11:00"],
                "9:00",
                "9:00\u{2013}10:00",
            ),
            (["5 %", "15 %"], "5", "5 %"),
            (
                ["\u{65e5}\u{672c} (JP)", "US"],
                "\u{65e5}\u{672c}",
                "\u{65e5}\u{672c} (JP)",
            ),
        ] {
            assert_eq!(chosen(&list, text).unwrap(), entry, "{text}");
        }
    }

    #[test]
    fn a_field_that_went_back_is_told() {
        let shows = |before, now, entry| shows_entry(Some(before), now, entry);
        // It shows the whole entry, a part of it, or it and others.
        assert!(shows("Ohio", "West Virginia", "West Virginia"));
        assert!(shows("Ohio", "+49", "Germany (+49)"));
        assert!(shows("Red", "Red, Blue", "Blue"));
        assert!(shows_entry(None, "+49", "Germany (+49)"));
        // It was chosen already.
        assert!(shows("Virginia", "Virginia", " virginia"));
        // The program has gone back to what was there.
        assert!(!shows("Virginia", "Virginia", "West Virginia"));
        assert!(!shows("West Virginia", "West Virginia", "Virginia"));
        assert!(!shows("Ohio", "Ohio", "West Virginia"));
        assert!(!shows("Ohio", "Utah", "West Virginia"));
    }

    #[test]
    fn one_entry_with_other_capitals_is_as_good_as_found() {
        let almost = |list: &[&str], text: &str| with_other_capitals(&entries(list), text);
        assert_eq!(almost(&["Utah", "Ohio", "New York"], "ohio"), Some(1));
        assert_eq!(
            almost(&["Utah", "Ohio", "New York"], " new  york "),
            Some(2)
        );
        assert_eq!(
            almost(&["USA", "\u{d6}sterreich"], "\u{f6}sterreich"),
            Some(1)
        );
        // It is there as it was given, or it is not clear which one is meant.
        assert_eq!(almost(&["mb", "MB"], "MB"), None);
        assert_eq!(almost(&["Mb", "mB"], "mb"), None);
        // "MB" can still come.
        assert_eq!(almost(&["kb", "mb"], "MB"), None);
        assert_eq!(almost(&["Ohio"], "OHIO"), None);
        // This one says more than that.
        assert_eq!(almost(&["West Virginia", "Ohio"], "virginia"), None);
    }

    #[test]
    fn what_only_contains_the_text_needs_the_whole_list() {
        let seen = entries(&["West Virginia", "Ohio"]);
        // Virginia can still come.
        let why = choose(&seen, "Virginia", false);
        assert!(matches!(why, Err(WinUseError::Ambiguous(why)) if why.contains("to the end")));
        assert_eq!(choose(&seen, "Virginia", true).unwrap(), 0);
        assert_eq!(choose(&seen, "Ohio", false).unwrap(), 1);
        // So can one with these capitals.
        let units = entries(&["GB", "mb"]);
        let why = choose(&units, "MB", false);
        assert!(matches!(why, Err(WinUseError::Ambiguous(why)) if why.contains("to the end")));
        assert_eq!(choose(&units, "MB", true).unwrap(), 1);
        assert_eq!(chosen(&["GB", "mb", "MB"], "MB").unwrap(), "MB");
        // Nobody says that an entry is not there who has not seen all of them.
        let why = choose(&seen, "Utah", false);
        assert!(
            matches!(why, Err(WinUseError::ElementNotFound(why)) if why.contains("to the end"))
        );
        let why = choose(&seen, "Utah", true);
        assert!(
            matches!(why, Err(WinUseError::ElementNotFound(why)) if !why.contains("to the end"))
        );
    }

    #[test]
    fn a_row_is_called_by_the_texts_in_it() {
        let row = |words: &[&str]| ElementNode {
            words: words.iter().map(|word| (*word).into()).collect(),
            ..entries(&["Shop.Person"]).remove(0)
        };
        let rows = [
            row(&["Anna", "Rome"]),
            row(&["Anna Maria", "Oslo"]),
            row(&["Bert", "Oslo"]),
        ];
        let n = |text: &str| choose(&rows, text, true).ok();
        // One whole text of a row goes before a part of one.
        assert_eq!(n("Anna"), Some(0));
        assert_eq!(n("Maria"), Some(1));
        assert_eq!(n("Bert, Oslo"), Some(2));
        assert_eq!(n("Oslo"), None);
        assert_eq!(names_of(&rows[..2]), "'Anna, Rome', 'Anna Maria, Oslo'");
    }

    #[test]
    fn a_slider_takes_a_number_between_its_limits() {
        let fits = |text: &str, is_whole| fits_a_slider(text, (-20.0, 300.0), is_whole, false);
        assert!(fits("250", true) && fits(" -20 ", true) && fits("7.5", false));
        for text in ["301", "-21", "abc", "", "nan", "inf"] {
            assert!(!fits(text, true) && !fits(text, false), "{text}");
        }
        // One of Windows counts in whole numbers.
        assert!(!fits("7.5", true));
        assert!(!fits_a_slider("16777217", (0.0, 16_777_216.0), true, false));
    }

    #[test]
    fn a_slider_takes_its_limits() {
        let fits = |text: &str, least, most| fits_a_slider(text, (least, most), false, true);
        assert!(fits("0.1", 0.1, 0.7) && fits("0.7", 0.1, 0.7) && fits("0.70", 0.1, 0.7));
        assert!(!fits("0.09", 0.1, 0.7) && !fits("0.71", 0.1, 0.7));
        // A page has set it to 0.123456789, and its browser tells less.
        assert!(fits("0.123456789", 0.12345679, 0.9));
        assert!(!fits("0.12345", 0.12345679, 0.9));
        // Other programs tell all of it.
        let limits = (0.0, 50_000_000.0);
        assert!(!fits_a_slider("50000001", limits, false, false));
    }

    #[test]
    fn a_slider_that_moved_on_is_told() {
        for (now, typed) in [
            ("0.3", " 0.30 "),
            ("0.5123457", "0.5123456789"),
            ("1750000100000", "1750000061000"),
        ] {
            assert!(stands_at(now, typed, true), "{typed} is {now}");
        }
        for (now, typed) in [("13", "12.5"), ("0.4", "0.35"), ("-7", "7"), ("", "7")] {
            assert!(!stands_at(now, typed, true), "{typed} is no {now}");
        }
        // A program that goes in steps of ten, or of a minute, and tells every digit.
        for (now, typed) in [("50000000", "50000001"), ("1749999960", "1750000010")] {
            assert!(!stands_at(now, typed, false), "{typed} is no {now}");
        }
        assert!(stands_at("0.3", " 0.30 ", false));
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
    fn a_number_that_became_another_one_is_told() {
        for (now, typed) in [
            ("15", "1,5"),
            ("1.2345", "1.234,50"),
            ("1.23450", "1.234,50"),
            // Not only digits with a sign of its own between them.
            ("1.5", "15"),
            ("12.34", "1234"),
            ("-5", "5"),
            ("5", "-5"),
            ("1234", "1.234"),
            ("", "1,5"),
            ("$12.34", "1234"),
            // Digits were lost that a number does not need, and a postcode or an account does.
            ("2134", "02134"),
            ("7", "007"),
            ("0", "00"),
            ("9007199254740992", "9007199254740993"),
            ("9,007,199,254,740,992", "9007199254740993"),
            ("12345678901234567000", "12345678901234567890"),
            ("1.2345678901234567e+19", "12345678901234567890"),
        ] {
            assert!(!says(now, typed, true), "{typed} is no {now}");
            assert!(!says(now, typed, false), "{typed} is no {now}, added");
        }
        assert!(!says("-$5.00", "5", true));
        for (now, typed) in [
            ("1,234.50", "1234.5"),
            ("1.234,50", "1234.5"),
            ("1.234,50", "1,234.50"),
            ("1,5", "1.5"),
            ("1.5", "1,5"),
            ("1 234", "1234"),
            ("1234", "1,234"),
            ("1e3", "1e3"),
            ("0.50", ".5"),
            ("-0.5", "-0,5"),
            ("$1,234.00", "1234"),
            ("12,5 %", "12.5"),
            ("0.5", ".5"),
            (".5", "0.5"),
            ("02134", "2134"),
            ("0,555,123", "0555123"),
            ("1000", "1e3"),
            ("1e+21", "1000000000000000000000"),
            ("3.1400000000000001", "3.14"),
            ("0", "0.0"),
            ("0", "-0"),
        ] {
            assert!(says(now, typed, true), "{typed} is {now}");
        }
        // It was added to what stood there.
        assert!(says("125", "5", false));
    }

    #[test]
    fn texts_with_several_lines_are_compared() {
        assert!(says("x\r\n\r\ny", "x\n\ny", true));
        assert!(says("x\ry", "x\r\ny", true));
        assert!(says("one\ntwo\nthree", "\nthree", false));
        // An editor puts a line of its own between two paragraphs.
        assert!(says("one\n\ntwo\n", "one\ntwo", true));
        // The line breaks, or a tab, are gone.
        assert!(!says("xy", "x\n\ny", true));
        assert!(!says("x y", "x\ny", true));
        assert!(!says("x\ny", "x\n\ny", true));
        assert!(!says("pq\r\nr", "p\tq\r\nr", true));
    }

    #[test]
    fn a_line_break_can_have_sent_the_text() {
        assert!(was_sent("", "dog\n") && was_sent("", "a\r\nb\r\n") && was_sent("b", "a\nb"));
        assert!(!was_sent("ab", "a\nb") && !was_sent("dog", "dog"));
        // Only the line break has not come.
        assert!(says("dog", "dog\n", true));
        // Without a line break nothing was sent, and an empty field is told.
        assert!(!was_sent("", "1999-10") && !says("", "1999-10", true));
        assert!(!was_sent("", "red,") && !says("", "red,", false));
    }

    #[test]
    fn an_answer_is_read_before_it_is_completed() {
        let said = wrap_untrusted_screen_text("{\"ok\":true,\"hit\":{\"name\":\"a } b\"}}");
        let answer = answer_in(&[raw_text_content(said)]);
        assert_eq!(answer["hit"]["name"], "a } b");
        assert_eq!(answer_in(&[]), json!({ "ok": true }));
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
