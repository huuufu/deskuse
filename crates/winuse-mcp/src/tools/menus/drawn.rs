//! Menus that a program draws itself: each one is opened with a click on its entry, and the
//! next entry is looked for in the menu that has opened there, and nowhere else. "File > Edit"
//! is not the menu "Edit" next to it.

use super::*;

/// A menu that has shown the same entries for so long shows all of them.
const SHOWS_ALL_AFTER: Duration = Duration::from_millis(700);
/// So long after a click a menu can take to open or to close.
const MOVES_WITHIN: Duration = Duration::from_millis(600);
/// So many clicks close a menu. The first one closes only the inner one in some programs.
const CLICKS_TO_CLOSE: usize = 3;
/// How far a menu can be from the entry that it hangs from, in pixels.
const NEAR: i32 = 12;
/// The same where nothing but its place tells that it hangs there: the menu of a right click
/// can be just as near.
const TOUCHES: i32 = 4;

/// What can be seen of the menus of a program now.
#[derive(Debug, Clone, Default)]
struct OnScreen {
    /// The entries of the window itself, those of its menu bar among them, and of open menus.
    entries: Vec<ElementNode>,
    /// The windows of open menus. A tool window or a dialog that floats there is none.
    menus: Vec<(isize, Rect)>,
}

/// A menu that a way goes through.
#[derive(Debug, Clone)]
struct Opened {
    /// What it hangs from.
    entry: ElementNode,
    /// That is an entry of the menu bar.
    in_bar: bool,
    /// What there was before the click that has opened it. `None` when it was open already.
    before: Option<OnScreen>,
    /// The entry has said that its menu is open, so it will say so when it is closed.
    says_so: bool,
    /// The entries that were seen in it, each with its place.
    seen: Vec<(String, Rect)>,
    /// All menus have closed, this entry with them, instead of the next one opening.
    gone: bool,
}

fn near(a: i32, b: i32) -> bool {
    (a - b).abs() <= NEAR
}

fn touches(a: i32, b: i32) -> bool {
    (a - b).abs() <= TOUCHES
}

fn says_open(entry: &ElementNode) -> bool {
    entry.patterns.iter().any(|p| p == IS_OPEN)
}

fn says_closed(entry: &ElementNode) -> bool {
    entry.patterns.iter().any(|p| p == IS_CLOSED)
}

/// Whether two entries stand next to each other in a menu bar.
fn in_one_row(a: Rect, b: Rect) -> bool {
    (a.top, a.bottom) == (b.top, b.bottom)
}

/// Whether two entries stand below each other in a menu.
fn in_one_column(a: Rect, b: Rect) -> bool {
    (a.left, a.right) == (b.left, b.right)
}

/// Whether a menu touches an entry, wherever there was room for it: below it, above it or
/// beside it. At the edge of the screen it is moved along the entry.
fn hangs_from(menu: Rect, entry: Rect) -> bool {
    let beside_each_other = menu.left < entry.right && entry.left < menu.right;
    // The one of the next entry touches this one with a corner.
    let at_one_height = menu.top < entry.center().1 && entry.center().1 < menu.bottom;
    let below_or_above = near(menu.top, entry.bottom) || near(menu.bottom, entry.top);
    let left_or_right = near(menu.left, entry.right) || near(menu.right, entry.left);
    (below_or_above && beside_each_other) || (left_or_right && at_one_height)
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

fn with_places(entries: &[&ElementNode]) -> Vec<(String, Rect)> {
    let entries = entries.iter();
    entries.map(|el| (el.name.clone(), el.rect)).collect()
}

impl Opened {
    /// Whether the entry was clicked, and nothing says that it has a menu at all.
    fn has_shown_no_menu(&self) -> bool {
        self.before.is_some() && !self.says_so && !says_closed(&self.entry)
    }
}

impl OnScreen {
    fn is_menu(&self, window: isize) -> bool {
        self.menus.iter().any(|(menu, _)| *menu == window)
    }

    /// The entry that a menu hangs from, for a program that does not say which one is open. The
    /// menu begins at an edge of its entry; of two next to each other it is the nearer one.
    fn owner_of(&self, (window, menu): (isize, Rect)) -> Option<&ElementNode> {
        let off = |r: Rect| {
            let below_or_above = touches(menu.top, r.bottom) || touches(menu.bottom, r.top);
            let left_or_right = touches(menu.left, r.right) || touches(menu.right, r.left);
            let below_or_above = below_or_above.then(|| {
                let (left, right) = (menu.left - r.left, menu.right - r.right);
                left.abs().min(right.abs())
            });
            let left_or_right = left_or_right.then(|| {
                let (top, bottom) = (menu.top - r.top, menu.bottom - r.bottom);
                top.abs().min(bottom.abs())
            });
            let off = below_or_above.into_iter().chain(left_or_right).min()?;
            (off <= TOUCHES).then_some(off)
        };
        let outside = self.entries.iter().filter(|el| el.told_by != window);
        let owners = outside.filter_map(|el| Some((off(el.rect)?, el)));
        owners.min_by_key(|(off, _)| *off).map(|(_, el)| el)
    }

    /// The windows of the menu of an entry. One that is wide enough touches the next entry as
    /// well, so one at the edge of this entry goes before it.
    fn menus_of(&self, entry: &ElementNode) -> Vec<isize> {
        let others = self.menus.iter().filter(|(menu, _)| *menu != entry.told_by);
        let its = others.filter(|(_, place)| hangs_from(*place, entry.rect));
        let its: Vec<_> = its.collect();
        let surely = its
            .iter()
            .filter(|menu| self.owner_of(***menu) == Some(entry));
        let surely: Vec<isize> = surely.map(|(menu, _)| *menu).collect();
        match surely.is_empty() {
            true => its.iter().map(|(menu, _)| *menu).collect(),
            false => surely,
        }
    }

    /// Whether the menu of an entry is open.
    fn is_open(&self, entry: &ElementNode) -> bool {
        // A program that says it of one entry says it of those next to it that have a menu. What
        // hangs there all the same is the menu of a right click.
        let mut others = self.entries.iter().filter(|el| {
            el.told_by == entry.told_by
                && (in_one_row(el.rect, entry.rect) || in_one_column(el.rect, entry.rect))
        });
        if others.any(|el| says_open(el) || says_closed(el)) {
            return says_open(entry);
        }
        let mut menus = self.menus.iter();
        menus.any(|menu| self.owner_of(*menu) == Some(entry))
    }

    /// The menu of another entry of the menu bar that says it is open. A page can have a list of
    /// entries somewhere else that says the same of its open groups.
    fn another_open(&self, entry: &ElementNode) -> Option<Opened> {
        let mut bar = self.entries_of(None).into_iter();
        let other = bar.find(|el| {
            *el != entry
                && says_open(el)
                && (in_one_row(el.rect, entry.rect) || !self.menus_of(el).is_empty())
        })?;
        Some(Opened {
            entry: other.clone(),
            in_bar: true,
            before: None,
            says_so: true,
            seen: Vec::new(),
            gone: false,
        })
    }

    /// The entry that a name means. What the menu bar does not have can be in an open menu: that
    /// of a right click hangs from no entry.
    fn find(&self, name: &str, menu: Option<&Opened>) -> Option<&ElementNode> {
        let open = || {
            let open = self.entries.iter().filter(|el| self.is_menu(el.told_by));
            meant(name, &open.collect::<Vec<_>>())
        };
        let found = meant(name, &self.entries_of(menu));
        found.or_else(|| menu.is_none().then(open).flatten())
    }

    /// The entries that the next name of a way can mean: those of the menu that it goes
    /// through, or of the menu bar.
    fn entries_of(&self, menu: Option<&Opened>) -> Vec<&ElementNode> {
        let in_the_window = self.entries.iter().filter(|el| !self.is_menu(el.told_by));
        let Some(menu) = menu else {
            return in_the_window.collect();
        };
        // What was there before the click is another one, that of a right click for example.
        let its = match &menu.before {
            Some(before) => {
                let came = self
                    .menus
                    .iter()
                    .filter(|menu| !before.menus.contains(menu));
                came.map(|(menu, _)| *menu).collect()
            }
            None => self.menus_of(&menu.entry),
        };
        let inside = self.entries.iter().filter(|el| its.contains(&el.told_by));
        let inside: Vec<&ElementNode> = inside.collect();
        if !inside.is_empty() {
            return inside;
        }
        // It is drawn in the window itself: what was not there before. What stands next to the
        // entry is not in its menu either.
        let Some(before) = &menu.before else {
            return self.in_line_with(&menu.entry, menu.in_bar);
        };
        let known = before.entries.iter();
        let known: Vec<(&str, Rect)> = known.map(|el| (el.name.as_str(), el.rect)).collect();
        let next_to_it = |r: Rect| match menu.in_bar {
            true => in_one_row(r, menu.entry.rect),
            false => in_one_column(r, menu.entry.rect),
        };
        in_the_window
            .filter(|el| !next_to_it(el.rect) && !known.contains(&(el.name.as_str(), el.rect)))
            .collect()
    }

    /// The entries that begin right at an entry, under one of the menu bar and beside one of a
    /// menu, and those in one column with them: its menu, when that is open and drawn in the same
    /// window.
    fn in_line_with(&self, entry: &ElementNode, in_bar: bool) -> Vec<&ElementNode> {
        let (line, at) = (entry.rect.height(), entry.rect);
        let below = |r: Rect, at: Rect| (0..=line).contains(&(r.top - at.bottom));
        let begins = |r: Rect| match in_bar {
            true => below(r, at) && r.left < at.right && at.left < r.right,
            false => {
                let beside = near(r.left, at.right) || near(r.right, at.left);
                beside && r.top < at.bottom && at.top < r.bottom
            }
        };
        let same_window = self.entries.iter().filter(|el| el.told_by == entry.told_by);
        let mut others: Vec<&ElementNode> = same_window.collect();
        others.sort_by_key(|el| el.rect.top);
        let mut line_up: Vec<&ElementNode> = Vec::new();
        for el in others {
            let goes_on = |last: &&ElementNode| {
                in_one_column(last.rect, el.rect) && below(el.rect, last.rect)
            };
            if begins(el.rect) || line_up.iter().any(goes_on) {
                line_up.push(el);
            }
        }
        line_up
    }

    /// Whether the menu of an entry is to be seen.
    fn begins_at(&self, entry: &ElementNode, in_bar: bool) -> bool {
        !self.menus_of(entry).is_empty() || !self.in_line_with(entry, in_bar).is_empty()
    }

    /// The entry of a menu as it is now.
    fn now<'a>(&'a self, entry: &ElementNode) -> Option<&'a ElementNode> {
        let mut same = self.entries.iter().filter(|el| el.rect == entry.rect);
        same.find(|el| el.told_by == entry.told_by)
    }

    /// Whether a menu that was opened is still there.
    fn shows(&self, menu: &Opened) -> bool {
        if menu.says_so {
            return self.now(&menu.entry).is_some_and(says_open);
        }
        // An entry that has no menu can have made others somewhere else in the window.
        let is_there = |(name, at): &(String, Rect)| {
            let mut now = self.entries.iter();
            now.any(|el| el.name == *name && el.rect == *at)
        };
        self.begins_at(&menu.entry, menu.in_bar) && menu.seen.iter().any(is_there)
    }

    /// Whether the click that was to open a menu has only closed one: this very one, where a
    /// program keeps to itself that it is open, or that of a right click. Its entries are gone,
    /// and none has come. An entry without a menu is never clicked twice for that.
    fn has_lost(&self, menu: &Opened) -> bool {
        let (Some(before), Some(entry)) = (&menu.before, self.now(&menu.entry)) else {
            return false;
        };
        let has_closed_one = if says_closed(entry) {
            before.menus.iter().any(|menu| !self.menus.contains(menu))
        } else {
            let mut menus = before.menus.iter();
            let its_own = menus.any(|menu| before.owner_of(*menu) == Some(entry))
                || !before.in_line_with(entry, menu.in_bar).is_empty();
            its_own && !self.begins_at(entry, menu.in_bar)
        };
        has_closed_one && !says_open(entry) && self.entries_of(Some(menu)).is_empty()
    }

    /// Whether an entry that has a menu, inside of another one, is gone with all the menus.
    fn has_lost_the_way(&self, menu: &Opened) -> bool {
        !menu.in_bar
            && says_closed(&menu.entry)
            && self.now(&menu.entry).is_none()
            && !self.is_menu(menu.entry.told_by)
            && self.entries_of(Some(menu)).is_empty()
    }
}

/// The one of these entries that a name means.
fn meant<'a>(name: &str, entries: &[&'a ElementNode]) -> Option<&'a ElementNode> {
    // Some programs tell an entry twice, once inside of the other.
    let mut single: Vec<&ElementNode> = Vec::new();
    for el in entries {
        let (x, y) = el.rect.center();
        if !single
            .iter()
            .any(|s| s.name == el.name && s.rect.contains(x, y))
        {
            single.push(el);
        }
    }
    let n = pick_name(name, single.iter().map(|el| el.name.as_str()))?;
    Some(single[n])
}

impl ToolRegistry {
    /// Open each menu of a way, and click in it.
    pub(super) async fn click_one_by_one(
        &self,
        args: &Value,
        window: &WindowInfo,
        steps: &[String],
    ) -> WinUseResult<Done> {
        let mut allowed = Allowances::default();
        let mut may_start_again = true;
        loop {
            let mut path: Vec<Opened> = Vec::new();
            let known = allowed.len();
            let way = self.follow_by_clicks(args, window, steps, &mut allowed, &mut path);
            let done = Box::pin(way).await;
            let Err(why) = &done else {
                return done;
            };
            // To ask the person takes the front away from the program, and its menus close. Each
            // round has allowed one more entry then, so there are not more of them than names.
            if std::mem::take(&mut allowed.gone) && allowed.len() > known {
                continue;
            }
            // Qt 5 closes all of them on the way from one inner menu to the next.
            if may_start_again && path.last().is_some_and(|menu| menu.gone) {
                may_start_again = false;
                continue;
            }
            let held = self.is_host_desktop() && is_held_by_a_dialog(window.hwnd);
            let first = path.iter().find(|menu| menu.before.is_some());
            if let Some(first) = first.filter(|_| did_nothing(why) && !held) {
                self.close(args, window, first, steps.len()).await;
            }
            return done;
        }
    }

    /// `path` gets the menus that it goes through.
    async fn follow_by_clicks(
        &self,
        args: &Value,
        window: &WindowInfo,
        steps: &[String],
        allowed: &mut Allowances,
        path: &mut Vec<Opened>,
    ) -> WinUseResult<Done> {
        let on_the_way = plain_click(args);
        for n in 0..steps.len() {
            let is_last = n + 1 == steps.len();
            let (mut entry, mut now) = self.entry_of(args, window, steps, path).await?;
            // On the way from one open menu to the next the mouse opens that already, and a click
            // closes it again in some programs.
            let in_the_bar = n == 0 && !now.is_menu(entry.told_by);
            let other = now.another_open(&entry).filter(|_| in_the_bar);
            if let Some(other) = other {
                self.close(args, window, &other, 1).await;
                (entry, now) = self.entry_of(args, window, steps, path).await?;
            }
            let mut is_open = now.is_open(&entry);
            if is_last && is_open {
                return self.is_open_already(args, window, &entry).await;
            }
            // Drawn in the window itself, its entries cannot be told from those of other menus
            // there, unless it was seen how they came.
            if is_open && now.menus_of(&entry).is_empty() {
                let menu = Opened {
                    entry: entry.clone(),
                    in_bar: n == 0,
                    before: None,
                    says_so: true,
                    seen: Vec::new(),
                    gone: false,
                };
                self.press(args, window, &entry).await?;
                is_open = self.is_still_there(window, &menu, MOVES_WITHIN).await;
                (entry, now) = self.entry_of(args, window, steps, path).await?;
            }
            // Its menu can be on its way out since the last action. Its entries would pass for
            // some that are there all the time.
            let acted = *self.acted.lock();
            let fades_until = acted.map(|at| at + MOVES_WITHIN);
            while in_the_bar
                && !is_open
                && fades_until.is_some_and(|until| Instant::now() < until)
                && now.begins_at(&entry, true)
            {
                tokio::time::sleep(Duration::from_millis(60)).await;
                now = self.menus_on_screen(window).await?;
            }
            allowed.step = n;
            let spot = self.spot_of(args, window, &entry);
            if is_last {
                return Box::pin(self.click_allowed(args, spot, allowed)).await;
            }
            // Whoever has looked into it has left it open. Another click would close it.
            path.push(Opened {
                entry,
                in_bar: n == 0,
                before: (!is_open).then_some(now),
                says_so: is_open,
                seen: Vec::new(),
                gone: false,
            });
            if !is_open {
                Box::pin(self.click_allowed(&on_the_way, spot, allowed)).await?;
            }
        }
        Err(WinUseError::InvalidParams("'menu' is empty".into()))
    }

    /// The target of a click on an entry that was found just now. It belongs to the window of
    /// the menu bar, whatever window its menu has.
    fn spot_of<'a>(&self, args: &'a Value, window: &WindowInfo, entry: &ElementNode) -> Spot<'a> {
        let hwnd = Some(window.hwnd).filter(|&h| h != 0);
        let is_here = self.is_host_desktop() && hwnd.is_some();
        let called = args.get("target_window").and_then(Value::as_str);
        // Its number is one of this look, and nothing that the call knows of.
        let entry = ElementNode {
            element_id: 0,
            ..entry.clone()
        };
        Spot {
            window: called.filter(|_| !is_here),
            hwnd,
            observation: None,
            at: At::Known(Box::new(entry)),
            behind: self.stays_behind(args),
        }
    }

    async fn menus_on_screen(&self, window: &WindowInfo) -> WinUseResult<OnScreen> {
        if !self.is_host_desktop() {
            let guest = self.isolation.active();
            let seen = guest.observe(None, 0, true, None, false).await?;
            let mut entries = self.shown_names(seen.elements);
            entries.retain(|el| el.control_type == "MenuItem");
            return Ok(OnScreen {
                entries,
                menus: Vec::new(),
            });
        }
        // Its title may be another one since the last look.
        self.window_to_search(Some(window))?;
        let entries = self.controls_of(window, Some(Only::Entries)).await.all;
        let mut entries = self.shown_names(entries);
        entries.retain(|el| el.control_type == "MenuItem");
        // The icon in the title bar of a dialog is an entry of a menu as well.
        let mut menus = floating_popups(window.hwnd);
        menus.retain(|(menu, _)| {
            !has_title_bar(*menu) && entries.iter().any(|el| el.told_by == *menu)
        });
        entries.retain(|el| {
            el.told_by == window.hwnd || menus.iter().any(|(menu, _)| *menu == el.told_by)
        });
        Ok(OnScreen { entries, menus })
    }

    /// The entry that the next name of the way means, as soon as it is there and can be chosen,
    /// and what else there is by then.
    async fn entry_of(
        &self,
        args: &Value,
        window: &WindowInfo,
        steps: &[String],
        path: &mut [Opened],
    ) -> WinUseResult<(ElementNode, OnScreen)> {
        let _looking = phase("find");
        let n = path.len();
        let mut menu = path.last_mut();
        let mut until = self.last_effects_until();
        let began = Instant::now();
        let mut may_click_again = true;
        let mut shows: Option<(Instant, Vec<String>)> = None;
        loop {
            let looked = Instant::now();
            let now = self.menus_on_screen(window).await?;
            let entries = now.entries_of(menu.as_deref());
            if let Some(menu) = menu.as_deref_mut() {
                menu.says_so |= now.now(&menu.entry).is_some_and(says_open);
                if !entries.is_empty() {
                    menu.seen = with_places(&entries);
                }
            }
            let found = now.find(&steps[n], menu.as_deref());
            if let Some(entry) = found.filter(|entry| entry.is_enabled) {
                let entry = entry.clone();
                return Ok((entry, now));
            }
            if let Some(menu) = menu.as_deref_mut() {
                if may_click_again && began.elapsed() >= MOVES_WITHIN && now.has_lost(menu) {
                    may_click_again = false;
                    self.press(args, window, &menu.entry).await?;
                    menu.before = Some(now);
                    until = self.last_effects_until();
                    continue;
                }
                menu.gone = began.elapsed() >= MOVES_WITHIN && now.has_lost_the_way(menu);
                if menu.gone {
                    return Err(self.cannot_go_on(window, steps, n, &[], false));
                }
            }
            let names: Vec<String> = entries.iter().map(|el| el.name.clone()).collect();
            let first = shows.is_none();
            let since = match &shows {
                Some((since, was)) if *was == names => *since,
                _ => looked,
            };
            let all = n > 0 && !names.is_empty() && since.elapsed() >= SHOWS_ALL_AFTER;
            if all || !self.is_host_desktop() || Instant::now() >= until {
                let has_no_menu = menu.as_deref().is_some_and(Opened::has_shown_no_menu);
                return Err(match has_no_menu && entries.is_empty() {
                    true => self.has_no_menu(window, &steps[..n]),
                    false => self.cannot_go_on(window, steps, n, &entries, found.is_some()),
                });
            }
            if first {
                self.before_action().await;
            }
            shows = Some((since, names));
            self.next_look_at(Some(window), looked, until).await?;
        }
    }

    /// Why a way ends before its entry `n`, and what is there instead.
    fn cannot_go_on(
        &self,
        window: &WindowInfo,
        steps: &[String],
        n: usize,
        entries: &[&ElementNode],
        is_gray: bool,
    ) -> WinUseError {
        if is_gray {
            return not_offered(&steps[..=n], steps[n].clone());
        }
        let names = entries.iter().filter(|el| !el.name.is_empty());
        let names: Vec<String> = names
            .map(|el| match el.is_enabled {
                true => without_mark(&el.name),
                false => format!("{} [gray]", without_mark(&el.name)),
            })
            .collect();
        self.has_no_such_entry(window, steps, n, &names)
    }

    /// The answer when the way ends at a menu that is open already. Another click would close
    /// it.
    async fn is_open_already(
        &self,
        args: &Value,
        window: &WindowInfo,
        entry: &ElementNode,
    ) -> WinUseResult<Done> {
        let payload = json!({
            "ok": true,
            "method": "none",
            "note": "This menu was open already, so nothing was clicked."
        });
        let hwnd = Some(window.hwnd).filter(|&h| h != 0);
        let content = self
            .finalize_gui_result(args, payload, None, hwnd, None, true)
            .await;
        let summary = format!("the menu '{}' was open already", entry.name);
        Ok((content, summary, RiskLevel::L0ReadOnly))
    }

    /// Close a menu, and those that hang from it: nobody has use for them. A click on its entry
    /// does it. After Esc the menu bar of many programs goes on listening to the keyboard, and
    /// the next letters choose something.
    async fn close(&self, args: &Value, window: &WindowInfo, menu: &Opened, levels: usize) {
        let mut patience = Duration::ZERO;
        // One that says nothing about it may not be closed by its entry at all.
        let clicks = if menu.says_so { CLICKS_TO_CLOSE } else { 1 };
        for _ in 0..clicks {
            if !self.is_still_there(window, menu, patience).await
                || self.press(args, window, &menu.entry).await.is_err()
            {
                return;
            }
            // One that fades out can be seen for a moment more. A click would open it again.
            patience = MOVES_WITHIN;
        }
        let mut escape = plain_click(args);
        escape["keys"] = json!(["esc"]);
        for _ in 0..levels {
            if !self.is_still_there(window, menu, patience).await {
                return;
            }
            let _ = Box::pin(self.hotkey(&escape)).await;
        }
    }

    /// Whether a menu is there, and stays for as long as `patience`.
    async fn is_still_there(&self, window: &WindowInfo, menu: &Opened, patience: Duration) -> bool {
        let until = Instant::now() + patience;
        loop {
            let now = self.menus_on_screen(window).await;
            if !now.is_ok_and(|now| now.shows(menu)) {
                return false;
            }
            if Instant::now() >= until {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    }

    /// Click an entry only to close its menu, or to open it once more. Nothing is chosen with
    /// that, so nobody is asked about its name.
    async fn press(
        &self,
        args: &Value,
        window: &WindowInfo,
        entry: &ElementNode,
    ) -> WinUseResult<()> {
        let shown = self.begin(args, LiveAction::Click).await?;
        let spot = self.spot_of(args, window, entry);
        let aimed = self.aim(&spot, Care::Pointer, LABEL, &shown).await?;
        self.refuse_sensitive(aimed.window.as_ref(), "Clicking in")?;
        let input = ClickInput {
            button: PointerButton::Left,
            clicks: 1,
            prefer_cursorless: false,
            element: aimed.element(),
            screen_xy: aimed.point,
            ..ClickInput::default()
        };
        if aimed.behind {
            self.click_behind(&input, &aimed).await?;
        } else {
            self.before_action().await;
            self.isolation.active().click(&input).await?;
        }
        *self.acted.lock() = Some(Instant::now());
        shown.done();
        Ok(())
    }
}

/// The arguments of a call for a click on the way: a plain one, without a picture.
fn plain_click(args: &Value) -> Value {
    let mut plain = args.clone();
    for key in ["wait_after_ms", "clicks", "button", "modifiers", "hold_ms"] {
        plain[key] = Value::Null;
    }
    plain["return_screenshot"] = json!(false);
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window of the program, and those of its menus.
    const MAIN: isize = 1;
    const MENU: isize = 7;
    const INNER: isize = 8;

    fn entry(name: &str, told_by: isize, rect: (i32, i32, i32, i32)) -> ElementNode {
        ElementNode {
            name: name.into(),
            control_type: "MenuItem".into(),
            rect: Rect::new(rect.0, rect.1, rect.2, rect.3),
            is_enabled: true,
            told_by,
            ..ElementNode::default()
        }
    }

    fn open(mut entry: ElementNode) -> ElementNode {
        entry.patterns = vec![IS_OPEN.into()];
        entry
    }

    fn closed(mut entry: ElementNode) -> ElementNode {
        entry.patterns = vec![IS_CLOSED.into()];
        entry
    }

    /// The menu bar, and the icon in the title bar, which is an entry of a menu as well.
    fn bar() -> Vec<ElementNode> {
        vec![
            entry("System", MAIN, (302, 172, 324, 194)),
            entry("File", MAIN, (310, 200, 347, 220)),
            entry("Edit", MAIN, (347, 200, 386, 220)),
            entry("Help", MAIN, (386, 200, 428, 220)),
        ]
    }

    fn only_the_bar() -> OnScreen {
        OnScreen {
            entries: bar(),
            menus: Vec::new(),
        }
    }

    fn names(entries: &[&ElementNode]) -> Vec<String> {
        entries.iter().map(|el| el.name.clone()).collect()
    }

    /// With the menu "Help" open in a window of its own.
    fn help_is_open(says_so: bool) -> OnScreen {
        let mut entries = bar();
        if says_so {
            entries[3] = open(entries[3].clone());
        }
        entries.extend([
            entry("Help", MENU, (388, 222, 520, 244)),
            entry("About", MENU, (388, 244, 520, 266)),
        ]);
        OnScreen {
            entries,
            menus: vec![(MENU, Rect::new(386, 220, 522, 268))],
        }
    }

    fn opened(entry: &ElementNode, in_bar: bool, before: Option<OnScreen>) -> Opened {
        Opened {
            entry: entry.clone(),
            in_bar,
            before,
            says_so: false,
            seen: Vec::new(),
            gone: false,
        }
    }

    /// "File > Edit" opened the menu "Edit" and was done, and "Help > Help" could not be chosen.
    #[test]
    fn an_entry_is_looked_for_in_the_menu_that_the_way_goes_through() {
        let bar_names = ["System", "File", "Edit", "Help"];
        assert_eq!(names(&only_the_bar().entries_of(None)), bar_names);
        let help = &bar()[3];
        for says_so in [false, true] {
            let now = help_is_open(says_so);
            // Its first step is still in the menu bar, but for what that does not have.
            assert_eq!(names(&now.entries_of(None)), bar_names);
            assert_eq!(now.find("Help", None).unwrap().rect.top, 200);
            assert_eq!(now.find("About", None).unwrap().rect.top, 244);
            assert!(now.find("Copy", None).is_none());
            for before in [Some(only_the_bar()), None] {
                let menu = opened(help, true, before);
                let entries = now.entries_of(Some(&menu));
                assert_eq!(names(&entries), ["Help", "About"]);
                assert_eq!(meant("help", &entries).unwrap().rect.top, 222);
                assert!(now.find("Edit", Some(&menu)).is_none());
                assert!(now.find("System", Some(&menu)).is_none());
            }
        }
    }

    /// At the edge of the screen a menu opens upwards, or is moved along its entry.
    #[test]
    fn a_menu_is_found_wherever_there_was_room_for_it() {
        for place in [
            Rect::new(386, 220, 522, 268),
            Rect::new(386, 152, 522, 200),
            Rect::new(310, 220, 446, 268),
            Rect::new(428, 190, 564, 238),
            Rect::new(250, 190, 386, 238),
        ] {
            let mut now = help_is_open(true);
            now.menus[0].1 = place;
            let menu = opened(&now.entries[3].clone(), true, None);
            let entries = now.entries_of(Some(&menu));
            assert_eq!(names(&entries), ["Help", "About"], "{place:?}");
        }
    }

    /// A page that draws its menus itself has no window for them.
    #[test]
    fn a_menu_inside_of_the_window_is_what_was_not_there_before() {
        let before = only_the_bar();
        let mut now = before.clone();
        now.entries[1] = open(now.entries[1].clone());
        now.entries.extend([
            entry("New", MAIN, (312, 222, 480, 244)),
            entry("Recent", MAIN, (312, 244, 480, 266)),
        ]);
        let file = now.entries[1].clone();
        let menu = opened(&file, true, Some(before.clone()));
        assert_eq!(names(&now.entries_of(Some(&menu))), ["New", "Recent"]);
        // They are still to be seen for a moment after it was closed.
        assert!(now.begins_at(&file, true) && !before.begins_at(&file, true));
        assert!(!before.begins_at(&now.entries[2], true));
        // Nobody has seen how they came. What hangs together with the entry is its menu, and not
        // a list somewhere else on the page.
        now.entries.push(entry("Chat A", MAIN, (20, 244, 200, 266)));
        let menu = opened(&file, true, None);
        assert_eq!(names(&now.entries_of(Some(&menu))), ["New", "Recent"]);
        now.entries.pop();
        // The first entry of the next one stands beside the entry that it belongs to.
        let recent = now.entries[5].clone();
        let known = now.clone();
        now.entries[5] = open(recent.clone());
        now.entries
            .push(entry("one.txt", MAIN, (482, 244, 600, 266)));
        let menu = opened(&recent, false, Some(known));
        assert_eq!(names(&now.entries_of(Some(&menu))), ["one.txt"]);
        assert!(now.begins_at(&now.entries[5], false));
    }

    /// Where a page does not say that its menu is open, the click has closed it. An entry that
    /// does something at once is not clicked a second time, whatever has gone or come elsewhere.
    #[test]
    fn only_a_menu_that_hung_there_is_opened_once_more() {
        let closed_now = only_the_bar();
        let file = closed_now.entries[1].clone();
        let mut open_before = closed_now.clone();
        open_before
            .entries
            .push(entry("New", MAIN, (312, 222, 480, 244)));
        let menu = opened(&file, true, Some(open_before.clone()));
        assert!(closed_now.has_lost(&menu) && !open_before.has_lost(&menu));
        assert!(!closed_now.has_lost(&opened(&file, true, Some(closed_now.clone()))));
        // A chat of the list at the side was deleted.
        let mut chats = only_the_bar();
        chats
            .entries
            .push(entry("Chat D", MAIN, (20, 400, 200, 430)));
        let mut one_less = chats.clone();
        one_less
            .entries
            .push(entry("Chat E", MAIN, (20, 430, 200, 460)));
        let menu = opened(&file, true, Some(one_less.clone()));
        assert!(!chats.has_lost(&menu));
        // Or one was made, and it is no menu of this entry.
        let mut menu = opened(&file, true, Some(chats));
        menu.seen = with_places(&one_less.entries_of(Some(&menu)));
        assert_eq!(menu.seen[0].0, "Chat E");
        assert!(!one_less.shows(&menu));
        // The menu of a right click has closed, and the entry under which it hung has none.
        let mut right_click = closed_now.clone();
        let near_file = Rect::new(318, 229, 440, 300);
        right_click.menus.push((MENU, near_file));
        assert!(right_click.begins_at(&file, true));
        assert!(!closed_now.has_lost(&opened(&file, true, Some(right_click))));
        // One that says it is closed has not kept anything to itself. But the click can have
        // closed the menu of a right click.
        let mut says_so = closed_now.clone();
        says_so.entries[1] = closed(says_so.entries[1].clone());
        let menu = opened(&says_so.entries[1], true, Some(open_before));
        assert!(!says_so.has_lost(&menu));
        let mut other_one = says_so.clone();
        other_one.menus.push((MENU, Rect::new(500, 400, 600, 480)));
        let menu = opened(&says_so.entries[1], true, Some(other_one.clone()));
        assert!(says_so.has_lost(&menu) && !other_one.has_lost(&menu));
    }

    #[test]
    fn a_menu_is_open_when_its_entry_says_so_or_it_hangs_from_there() {
        for says_so in [true, false] {
            let now = help_is_open(says_so);
            let open: Vec<bool> = now.entries.iter().map(|el| now.is_open(el)).collect();
            assert_eq!(open, [false, false, false, true, false, false]);
            // Nothing is clicked to close it when it is not sure that it is one.
            let other = now.another_open(&now.entries[1]);
            let other = other.map(|other| (other.entry.name, other.in_bar));
            assert_eq!(other, says_so.then(|| ("Help".to_string(), true)));
            assert!(now.another_open(&now.entries[3]).is_none());
        }
        // Its right edge is where the one of "Help" is, too.
        let mut file = only_the_bar();
        file.entries.push(entry("New", MENU, (312, 222, 426, 244)));
        file.menus.push((MENU, Rect::new(310, 220, 440, 268)));
        assert!(file.is_open(&file.entries[1]) && !file.is_open(&file.entries[3]));
        // The menu of "Recent" reaches down to the entries below it.
        let mut nested = file.clone();
        nested.entries.extend([
            entry("Recent", MENU, (312, 244, 438, 266)),
            entry("Close", MENU, (312, 266, 438, 288)),
            entry("one.txt", INNER, (442, 246, 600, 268)),
            entry("two.txt", INNER, (442, 268, 600, 290)),
        ]);
        nested.menus[0].1.bottom = 290;
        nested.menus.push((INNER, Rect::new(440, 243, 602, 292)));
        let open: Vec<bool> = nested.entries.iter().map(|el| nested.is_open(el)).collect();
        assert_eq!(
            open,
            [false, true, false, false, false, true, false, false, false]
        );
        let recent = opened(&nested.entries[5].clone(), false, None);
        assert_eq!(
            names(&nested.entries_of(Some(&recent))),
            ["one.txt", "two.txt"]
        );
    }

    /// Right under "Edit" somebody has pressed the right mouse button. "Edit > Delete" chose
    /// what the menu there has of that name.
    #[test]
    fn the_menu_of_a_right_click_is_not_that_of_the_entry_above_it() {
        let mut now = only_the_bar();
        for entry in &mut now.entries[1..] {
            *entry = closed(entry.clone());
        }
        now.entries
            .push(entry("Delete", INNER, (350, 226, 470, 248)));
        now.menus.push((INNER, Rect::new(348, 224, 472, 250)));
        let edit = now.entries[2].clone();
        assert!(!now.is_open(&edit) && now.another_open(&now.entries[1]).is_none());
        // It stays there while the right one opens, and after that.
        let menu = opened(&edit, true, Some(now.clone()));
        assert!(now.find("Delete", Some(&menu)).is_none());
        let before = now.clone();
        now.entries[2] = open(edit.clone());
        now.entries
            .push(entry("Delete", MENU, (349, 266, 460, 288)));
        now.menus.push((MENU, Rect::new(347, 220, 462, 290)));
        let menu = opened(&edit, true, Some(before));
        assert_eq!(now.find("Delete", Some(&menu)).unwrap().rect.top, 266);
    }

    /// The menu of "File" is wide and reaches under "Edit", and the one of "Edit" touches "File"
    /// with a corner.
    #[test]
    fn two_open_menus_are_not_taken_for_one() {
        let mut now = only_the_bar();
        now.entries.push(entry("New", MENU, (312, 222, 480, 244)));
        now.entries.push(entry("Copy", INNER, (349, 222, 500, 244)));
        now.menus = vec![
            (MENU, Rect::new(310, 220, 482, 268)),
            (INNER, Rect::new(347, 220, 502, 268)),
        ];
        assert_eq!(now.menus_of(&now.entries[1]), [MENU]);
        assert_eq!(now.menus_of(&now.entries[2]), [INNER]);
        for (n, name) in [(1, "New"), (2, "Copy")] {
            let menu = opened(&now.entries[n].clone(), true, None);
            assert_eq!(names(&now.entries_of(Some(&menu))), [name]);
        }
    }

    /// The groups of a list at the side of a page say that they are open, too. They were closed.
    #[test]
    fn an_open_group_somewhere_else_is_no_open_menu() {
        let mut now = only_the_bar();
        now.entries
            .push(open(entry("Users", MAIN, (20, 300, 200, 330))));
        assert!(now.is_open(&now.entries[4]));
        assert!(now.another_open(&now.entries[1]).is_none());
        // Another menu of the same bar is one, also when it has no window.
        now.entries[2] = open(now.entries[2].clone());
        let other = now.another_open(&now.entries[1]).unwrap();
        assert_eq!(other.entry.name, "Edit");
        // A bar can have two rows. Then its window tells.
        let mut rows = help_is_open(true);
        rows.entries[1].rect = Rect::new(310, 180, 347, 200);
        let other = rows.another_open(&rows.entries[1]).unwrap();
        assert_eq!(other.entry.name, "Help");
    }

    /// An entry that changes its name meanwhile, a counter, was taken for the menu.
    #[test]
    fn a_menu_is_there_while_its_entry_or_its_entries_are() {
        let now = help_is_open(true);
        let mut menu = opened(&now.entries[3], true, Some(only_the_bar()));
        menu.says_so = true;
        assert!(now.shows(&menu));
        let mut closed = only_the_bar();
        closed.entries[2].name = "Edit (1)".into();
        assert!(!closed.shows(&menu));
        // It says nothing: then what was seen in it counts.
        let now = help_is_open(false);
        menu.says_so = false;
        menu.seen = with_places(&now.entries_of(Some(&menu)));
        assert!(now.shows(&menu) && !closed.shows(&menu));
    }

    /// Qt 5 closes everything on the way from "Insert" to "Delete" next to it.
    #[test]
    fn a_way_is_lost_when_the_entry_is_gone_with_all_menus() {
        let mut table = only_the_bar();
        table
            .entries
            .push(closed(entry("Delete", MENU, (312, 222, 426, 244))));
        table.menus.push((MENU, Rect::new(310, 220, 440, 268)));
        let menu = opened(&table.entries[4], false, Some(table.clone()));
        assert!(only_the_bar().has_lost_the_way(&menu));
        assert!(!table.has_lost_the_way(&menu), "it only takes its time");
        // One without a menu has done what it is for.
        let mut acts = table.clone();
        acts.entries[4].patterns.clear();
        let menu = opened(&acts.entries[4], false, Some(acts.clone()));
        assert!(!only_the_bar().has_lost_the_way(&menu));
    }

    /// "Edit > OK" chose "Bookmarks".
    #[test]
    fn a_part_of_a_word_is_nobodys_entry() {
        let entries = [
            entry("Bookmarks", MENU, (0, 0, 90, 20)),
            entry("Printer setup", MENU, (0, 20, 90, 40)),
            entry("Delete all", MENU, (0, 40, 90, 60)),
            entry("E&xit\tAlt+F4", MENU, (0, 60, 90, 80)),
        ];
        let entries: Vec<&ElementNode> = entries.iter().collect();
        let name = |step: &str| meant(step, &entries).map(|el| el.name.clone());
        assert_eq!(name("OK"), None);
        assert_eq!(name("Print"), None);
        assert_eq!(name("delete"), Some("Delete all".into()));
        assert_eq!(name("Exit"), Some("E&xit\tAlt+F4".into()));
        assert_eq!(name("Exit (Alt+F4)"), Some("E&xit\tAlt+F4".into()));
        // Told twice it is one, in two places it is none.
        let inner = entry("Delete all", MENU, (4, 42, 80, 58));
        let twice = [entries[2], &inner];
        assert_eq!(meant("Delete all", &twice), Some(entries[2]));
        let other = entry("Delete all", MENU, (0, 200, 90, 220));
        assert_eq!(meant("Delete all", &[entries[2], &other]), None);
    }
}
