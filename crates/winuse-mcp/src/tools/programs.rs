//! Starts programs and says which window they opened.

use super::desktop::Done;
use super::*;

/// How long a started program is waited for to show its window.
const WINDOW_LIMIT: Duration = Duration::from_secs(5);
/// Smaller windows are not what a person would call the window of a program.
const WINDOW_MIN: (i32, i32) = (120, 60);
/// A window of another program only counts when the program itself has not shown one by then:
/// the title of a terminal or a player changes all the time.
const MAY_BE_ANOTHER: Duration = Duration::from_millis(1_000);

/// So long before the start nobody has touched anything, when nothing that opens then is taken
/// for theirs: a document that they have opened needs its time as well.
const LEFT_ALONE_BEFORE: Duration = Duration::from_secs(5);
/// Names under which a program is started that has another one itself.
const ALSO_CALLED: [(&str, &str); 1] = [("wt", "windowsterminal")];

/// The windows there were before a program was started.
struct Before {
    /// Each with its process.
    windows: Vec<(isize, u32)>,
    front: Option<(isize, String)>,
    at: Instant,
}

/// What is known about the program that was started.
struct Started<'a> {
    /// The program, the file or the address.
    target: &'a str,
    /// What Windows opens such a file or address with.
    opens_with: Option<String>,
    pid: Option<u32>,
    after: Duration,
    /// It was started behind the window of a person who goes on working. What comes to the front
    /// now can be theirs: a new document, a dialog, another program.
    beside_a_person: bool,
}

/// Whether the title of a window names a file or a program, in whole words: "code" is not in
/// "Barcodes".
fn names(title: &str, name: &str) -> bool {
    let joins = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut places = title.match_indices(name).filter(|_| !name.is_empty());
    places.any(|(at, part)| {
        let (before, after) = (&title[..at], &title[at + part.len()..]);
        !joins(before.chars().next_back()) && !joins(after.chars().next())
    })
}

impl Before {
    async fn now(host: bool) -> Self {
        let at = Instant::now();
        let look = move || {
            if !host {
                return (Vec::new(), None);
            }
            let front = get_foreground_window_info().map(|w| (w.hwnd, w.title));
            let windows = list_windows();
            (windows.iter().map(|w| (w.hwnd, w.pid)).collect(), front)
        };
        let (windows, front) = tokio::task::spawn_blocking(look).await.unwrap_or_default();
        Self { windows, front, at }
    }

    /// The window a program has opened since, or an existing one that it has brought to the
    /// front: a second start of many programs only does that.
    fn opened<'a>(
        &self,
        now: &'a [WindowInfo],
        front: Option<&WindowInfo>,
        started: &Started,
    ) -> Option<&'a WindowInfo> {
        let &Started {
            target,
            pid,
            after,
            beside_a_person,
            ..
        } = started;
        let name = launch_name(target).to_lowercase();
        let is_address = target.contains("://");
        let waited = after >= MAY_BE_ANOTHER;
        let in_front = |w: &WindowInfo| front.is_some_and(|f| f.hwnd == w.hwnd);
        let large = |w: &WindowInfo| {
            w.rect.width() >= WINDOW_MIN.0 && w.rect.height() >= WINDOW_MIN.1 && !w.is_minimized
        };
        let had_a_window = |w: &WindowInfo| self.windows.iter().any(|(_, pid)| *pid == w.pid);
        let new =
            |w: &&WindowInfo| large(w) && !self.windows.iter().any(|(hwnd, _)| *hwnd == w.hwnd);

        let process = |w: &WindowInfo| launch_name(&w.process_name).to_lowercase();
        let also = ALSO_CALLED.iter().find(|(called, _)| *called == name);
        let itself = |w: &WindowInfo| {
            let process = process(w);
            pid == Some(w.pid)
                || (!process.is_empty()
                    && (process == name || also.is_some_and(|(_, it)| *it == process)))
        };
        // An editor shows the name of the file, often without its ending. "Q4" and "10" mean
        // the file only there: elsewhere they can mean anything. A page can be about the program.
        let opened_with = |w: &WindowInfo| started.opens_with.as_deref() == Some(&process(w));
        let says_so = |w: &WindowInfo| {
            let title = w.title.to_lowercase();
            let Some((stem, _)) = name.rsplit_once('.') else {
                return !is_address && !is_browser_window(w) && names(&title, &name);
            };
            let tells = stem.chars().count() >= 3 && !stem.chars().all(|c| c.is_ascii_digit());
            let by_stem = || (tells || opened_with(w)) && names(&title, stem);
            !is_address && (names(&title, &name) || by_stem())
        };
        let of_program = |w: &WindowInfo| itself(w) || says_so(w);
        // The title of a page or a folder says something else. The person can use the same
        // program, and open something in it at the same time: a new document is not the file,
        // and neither is a dialog.
        let has_its_own_title = is_address
            || !name.contains('.')
            || [".html", ".htm", ".pdf"].iter().any(|e| name.ends_with(e))
            || started.opens_with.as_deref() == Some("explorer");
        let opens_it = |w: &WindowInfo| {
            let surely = !beside_a_person || !had_a_window(w);
            let is_a_dialog = || get_root_owner_window_hwnd(w.hwnd) != w.hwnd;
            let may_be = || waited && has_its_own_title && !is_a_dialog();
            opened_with(w) && (surely || may_be())
        };
        // Beside a person, any other one proves something by coming to the front only when its
        // program had no window before. The others can have been called there.
        let may_count =
            |w: &WindowInfo| !beside_a_person || of_program(w) || opens_it(w) || !had_a_window(w);
        // The windows of apps from the Store all belong to one program of Windows, and are
        // started by a name, not by a file.
        let of_an_app = |w: &&WindowInfo| {
            w.class_name == "ApplicationFrameWindow" && !target.contains(['\\', '/'])
        };
        // It may have opened behind the one the person uses. Something else can open at the same
        // time, so the program itself gets some time first.
        let only_new = || {
            let mut all = now.iter().filter(new).filter(|w| may_count(w));
            all.next().filter(|_| all.next().is_none() && waited)
        };
        now.iter()
            .filter(new)
            .find(|w| of_program(w))
            .or_else(|| now.iter().filter(new).find(|w| opens_it(w)))
            .or_else(|| {
                let mut new = now.iter().filter(new);
                new.find(|w| in_front(w) && may_count(w))
            })
            .or_else(|| now.iter().filter(new).find(of_an_app))
            .or_else(only_new)
            .or_else(|| {
                let w = now.iter().find(|w| large(w) && in_front(w))?;
                let (was_in_front, same_title) = match &self.front {
                    Some((hwnd, title)) => (*hwnd == w.hwnd, *title == w.title),
                    None => (false, false),
                };
                let meant = if was_in_front {
                    // It was there before and only its title is new: an open browser shows
                    // the page, an editor the file.
                    let page = is_address && waited && is_browser_window(w);
                    !same_title && (of_program(w) || page)
                } else {
                    let at_once = itself(w) || (!beside_a_person && says_so(w));
                    at_once || (waited && may_count(w))
                };
                meant.then_some(w)
            })
    }
}

impl ToolRegistry {
    /// Start a program or open a file or an address.
    pub(super) async fn launch_app(&self, args: &Value) -> WinUseResult<Done> {
        self.runtime.ensure_can_act()?;
        // Nobody is asked about something that cannot happen anyway.
        self.runtime.ensure_may_touch()?;
        let target = args
            .get("target")
            .and_then(|v| v.as_str())
            .ok_or_else(|| WinUseError::InvalidParams("missing 'target'".into()))?;
        let cli_args: Vec<String> = args
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let behind = self.stays_behind(args);
        if !behind && self.is_host_desktop() {
            self.wait_for_the_person().await?;
            self.takes_the_front();
        }
        let shown =
            Shown::start_named(&self.runtime, LiveAction::Launch, Some(launch_name(target)));
        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("launch app");
        let decision = self.policy.evaluate_launch_app_with_args(target, &cli_args);
        let launch_summary = if cli_args.is_empty() {
            format!("launch '{target}'")
        } else {
            let redacted_args = self.policy.redact_text(&cli_args.join(" "));
            format!("launch '{}' {}", target, approval_text(&redacted_args).0)
        };
        let risk = self
            .enforce_policy(
                decision,
                "desktop_launch_app",
                &launch_summary,
                reason,
                None,
            )
            .await?;
        self.runtime.ensure_can_act()?;
        // Bind EVERY script interpreter, direct script/executable file, non-whitelisted
        // executable (e.g. `ffmpeg`/`curl`), or whitelisted launcher invoked with risky
        // executable/script/loopback arguments into a kill-on-close Job Object so BOTH
        // EmergencyStopped and HumanTakeover terminate them immediately. Only benign
        // whitelisted GUI apps (e.g. Notepad/Excel opening a document) and standard web
        // URLs stay outside Job tracking so user apps are never unexpectedly closed.
        let should_track_job = should_track_launch_in_job(&self.policy, target, &cli_args);
        let before = Before::now(self.is_host_desktop()).await;
        let works = behind.then(|| self.front.start_behind(&self.runtime));
        let out = self
            .isolation
            .active()
            .launch_app(target, &cli_args, should_track_job)
            .await?;
        if should_track_job {
            if let Some(pid) = out.spawned_pid {
                let _ = self.shell.track_launched_pid(pid, &launch_summary);
                match self.runtime.state() {
                    EngineState::EmergencyStopped => {
                        self.shell.kill_all_sessions().await;
                        return Err(WinUseError::EmergencyStopped);
                    }
                    EngineState::HumanTakeover => {
                        self.shell.kill_all_sessions().await;
                        return Err(WinUseError::HumanTakeoverActive);
                    }
                    _ => {}
                }
            }
        }
        let mut payload = json!({ "ok": true, "method": out.method, "detail": out.detail });
        let window = if self.is_host_desktop() {
            let limit = args
                .get("timeout_ms")
                .and_then(Value::as_u64)
                .map_or(WINDOW_LIMIT, |ms| Duration::from_millis(ms.min(30_000)));
            let opened = target.to_string();
            let opens_with = tokio::task::spawn_blocking(move || program_that_opens(&opened));
            let started = Started {
                target,
                opens_with: opens_with.await.unwrap_or_default(),
                pid: out.spawned_pid,
                after: Duration::ZERO,
                beside_a_person: behind,
            };
            self.window_that_opens(before, started, limit).await?
        } else {
            None
        };
        if let (Some(window), Some(works)) = (&window, works) {
            self.put_behind(window, works).await;
        }
        match &window {
            Some(window) => {
                payload["window"] = json!({
                    "hwnd": window.hwnd,
                    "title": self.safe_window_title(window),
                    "process_name": window.process_name
                });
                if !behind && !is_ai_host_browser_window(window) {
                    self.runtime.set_last_target_window(Some(window.clone()));
                }
            }
            // Nobody has looked in a guest.
            None if self.is_host_desktop() => {
                payload["note"] = json!(match behind {
                    true => "No window has opened yet that is surely of this program. One that was open before may show it: list_windows tells which there are.",
                    false => "No window has opened yet.",
                });
            }
            None => {}
        }
        let content = self
            .finalize_gui_result(
                args,
                payload,
                None,
                window.map(|w| w.hwnd),
                Some(Patience::AfterClick),
                true,
            )
            .await;
        shown.done();
        Ok((content, out.detail, risk))
    }

    /// Whether nobody has used this desktop since some seconds before a program was started.
    /// What opens then is not theirs.
    fn is_left_alone_since(&self, start: Instant) -> bool {
        let limit = start.elapsed() + LEFT_ALONE_BEFORE;
        let Some(last) = since_last_input() else {
            return false;
        };
        // The last one can be from this server. What came before it only the guards have seen.
        let own = self.runtime.since_own_input();
        if own.is_none_or(|own| own > last + Duration::from_millis(100)) {
            return last > limit;
        }
        let theirs = self.runtime.millis_since_human_input();
        self.runtime.guards_are_awake() && theirs.is_none_or(|ms| Duration::from_millis(ms) > limit)
    }

    /// Wait for the window of a program that was just started.
    async fn window_that_opens(
        &self,
        before: Before,
        mut started: Started<'_>,
        limit: Duration,
    ) -> WinUseResult<Option<WindowInfo>> {
        let _opening = phase("open");
        let began = Instant::now();
        let until = began + limit;
        let behind = started.beside_a_person;
        loop {
            self.runtime.ensure_can_act()?;
            let (now, front) =
                tokio::task::spawn_blocking(|| (list_windows(), get_foreground_window_info()))
                    .await
                    .unwrap_or_default();
            started.after = began.elapsed();
            started.beside_a_person = behind && !self.is_left_alone_since(before.at);
            if let Some(window) = before.opened(&now, front.as_ref(), &started) {
                return Ok(Some(window.clone()));
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    }
}

/// What the person sees of a launch target: the site of a web address, or the name of the
/// program or file without its folder and without `.exe`.
pub(super) fn launch_name(target: &str) -> &str {
    let target = target.trim().trim_matches('"');
    if let Some((_, rest)) = target.split_once("://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        return host.rsplit('@').next().unwrap_or(host);
    }
    let file = target.rsplit(['\\', '/']).next().unwrap_or(target);
    match file.len().checked_sub(4) {
        Some(stem)
            if stem > 0
                && file.is_char_boundary(stem)
                && file[stem..].eq_ignore_ascii_case(".exe") =>
        {
            &file[..stem]
        }
        _ => file,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(hwnd: isize, title: &str, process: &str, pid: u32) -> WindowInfo {
        WindowInfo {
            hwnd,
            title: title.into(),
            process_name: process.into(),
            pid,
            rect: Rect::new(0, 0, 800, 600),
            is_visible: true,
            ..WindowInfo::default()
        }
    }

    /// Started so many milliseconds ago.
    fn started(target: &str, pid: Option<u32>, after: u64) -> Started<'_> {
        Started {
            target,
            opens_with: None,
            pid,
            after: Duration::from_millis(after),
            beside_a_person: false,
        }
    }

    #[test]
    fn a_launched_program_is_shown_by_its_plain_name() {
        for (target, shown) in [
            ("notepad", "notepad"),
            (r"C:\Program Files\App\App.EXE", "App"),
            (r#""C:\Tools\run.cmd""#, "run.cmd"),
            ("https://user:secret@example.com/a?token=1", "example.com"),
            ("https://example.com?token=1", "example.com"),
            ("ms-settings:display", "ms-settings:display"),
            (".exe", ".exe"),
            ("\u{8bb0}\u{4e8b}\u{672c}", "\u{8bb0}\u{4e8b}\u{672c}"),
        ] {
            assert_eq!(launch_name(target), shown, "{target}");
        }
    }

    #[test]
    fn the_window_of_a_started_program_is_recognised() {
        let chat = window(1, "Chat", "chat.exe", 10);
        let editor = window(2, "Untitled", "notepad.exe", 20);
        let before = Before {
            windows: vec![(1, 10)],
            front: Some((1, "Chat".into())),
            at: Instant::now(),
        };
        let look = |now: &[WindowInfo], front: &WindowInfo, pid, target: &str, after: u64| {
            let window = before.opened(now, Some(front), &started(target, pid, after));
            window.map(|w| w.hwnd)
        };
        let opened = |now: &[WindowInfo], front: &WindowInfo, pid, target: &str| {
            look(now, front, pid, target, 0)
        };
        let both = [chat.clone(), editor.clone()];
        // By its process, by its name, or because it is new and in front.
        assert_eq!(opened(&both, &chat, Some(20), "x"), Some(2));
        assert_eq!(opened(&both, &chat, None, "Notepad"), Some(2));
        assert_eq!(opened(&both, &editor, None, "report"), Some(2));
        // A new window of another program behind the others is not it, unless nothing else comes.
        assert_eq!(opened(&both, &chat, None, "report"), None);
        assert_eq!(look(&both, &chat, None, "report", 1_000), Some(2));
        // An app from the Store has its window in another program.
        let mut app = window(4, "Calculator", "ApplicationFrameHost.exe", 40);
        app.class_name = "ApplicationFrameWindow".into();
        assert_eq!(opened(&[chat.clone(), app], &chat, None, "calc"), Some(4));
        // Nothing has happened yet.
        assert_eq!(opened(&both[..1], &chat, None, "report"), None);
        // The title of the window in front changes all the time: a terminal in which something
        // runs, a player. That is not the program, however long it takes to come.
        let busy = [window(1, "Chat (3)", "chat.exe", 10)];
        assert_eq!(look(&busy, &busy[0], None, "report", 0), None);
        assert_eq!(look(&busy, &busy[0], None, "report", 4_000), None);
        assert_eq!(
            look(&busy, &busy[0], None, "https://a.example/", 4_000),
            None
        );
        // The same program shows it in the window that was in front.
        let file = [window(1, "report.txt - Chat", "chat.exe", 10)];
        assert_eq!(
            look(&file, &file[0], None, r"C:\Docs\Report.txt", 0),
            Some(1)
        );
        // An open browser shows the page in the window it has, a moment later.
        let browsing = Before {
            windows: vec![(1, 10)],
            front: Some((1, "New tab".into())),
            at: Instant::now(),
        };
        let page = [window(1, "News", "chrome.exe", 10)];
        let shows = |after: u64| {
            let started = started("https://example.com", None, after);
            browsing.opened(&page, Some(&page[0]), &started)
        };
        assert!(shows(0).is_none());
        assert_eq!(shows(1_000).map(|w| w.hwnd), Some(1));
        // Another window that was there comes to the front: a second start of its program.
        let other = [chat.clone(), window(3, "Mail", "mail.exe", 30)];
        let before = Before {
            windows: vec![(1, 10), (3, 30)],
            front: Some((1, "Chat".into())),
            at: Instant::now(),
        };
        let raised = |target: &str, after: u64| {
            let window = before.opened(&other, Some(&other[1]), &started(target, None, after));
            window.map(|w| w.hwnd)
        };
        assert_eq!(raised("mail", 0), Some(3));
        assert_eq!(raised("inbox", 0), None);
        assert_eq!(raised("inbox", 1_000), Some(3));
        // A splash of a few pixels is not a window yet.
        let mut dot = editor;
        dot.rect = Rect::new(0, 0, 10, 10);
        assert_eq!(
            opened(&[chat.clone(), dot], &chat, Some(20), "notepad"),
            None
        );
    }

    /// Word takes three seconds to start, and the person goes on in their letter. Their new
    /// document was taken for the window of the started program: it went behind the other one,
    /// and the AI worked in it.
    #[test]
    fn what_a_person_opens_meanwhile_is_not_the_started_program() {
        let letter = window(1, "Letter - Write", "write.exe", 10);
        let mail = window(3, "Inbox", "mail.exe", 30);
        let before = Before {
            windows: vec![(1, 10), (3, 30)],
            front: Some((1, letter.title.clone())),
            at: Instant::now(),
        };
        let look = |extra: &WindowInfo, front: &WindowInfo, target: &str, after: u64| {
            let now = [letter.clone(), mail.clone(), extra.clone()];
            let started = Started {
                beside_a_person: true,
                ..started(target, None, after)
            };
            before.opened(&now, Some(front), &started).map(|w| w.hwnd)
        };
        // A new document, a dialog, a new window of their mail, the mail itself.
        let theirs = [
            window(5, "Document2 - Write", "write.exe", 10),
            window(6, "Save as", "write.exe", 10),
            window(7, "Re: Offer", "mail.exe", 30),
            mail.clone(),
        ];
        for theirs in &theirs {
            for after in [100, 4_000] {
                assert_eq!(
                    look(theirs, theirs, "ledger", after),
                    None,
                    "{}",
                    theirs.title
                );
            }
        }
        // The program itself, wherever it opens, also through another one that starts it.
        let ledger = window(8, "Welcome", "ledger.exe", 80);
        let through = window(9, "Welcome", "app.exe", 90);
        for front in [&letter, &ledger] {
            assert_eq!(look(&ledger, front, "ledger", 100), Some(8));
        }
        assert_eq!(look(&through, &through, "ledger", 100), Some(9));
        assert_eq!(look(&through, &letter, "ledger", 1_000), Some(9));
        // A file that opens in a program of theirs is known by its name, also a short one.
        let file = window(5, "Report.txt - Write", "write.exe", 10);
        assert_eq!(look(&file, &file, r"C:\Docs\report.txt", 100), Some(5));
        let file = window(5, "Q4.docx - Write", "write.exe", 10);
        assert_eq!(look(&file, &file, r"C:\Docs\Q4.docx", 100), Some(5));
        // A page about the program is not the program.
        let page = window(5, "Sums in Ledger, explained", "chrome.exe", 30);
        assert_eq!(look(&page, &page, "ledger", 4_000), None);
    }

    /// Something opens in a program that was there before, and its title says something else: a
    /// page, a folder, a terminal. Windows knows which program that is.
    #[test]
    fn what_opens_in_a_program_that_was_there_is_known_by_that_program() {
        let letter = window(1, "Letter - Write", "write.exe", 10);
        let browser = window(3, "Inbox", "chrome.exe", 30);
        let before = Before {
            windows: vec![(1, 10), (3, 30)],
            front: Some((1, letter.title.clone())),
            at: Instant::now(),
        };
        let look = |now: &[WindowInfo], front: &WindowInfo, target: &str, with: &str, after| {
            let started = Started {
                opens_with: Some(with.into()),
                beside_a_person: true,
                ..started(target, None, after)
            };
            before.opened(now, Some(front), &started).map(|w| w.hwnd)
        };
        let page = window(5, "News of today", "chrome.exe", 30);
        for target in ["https://example.com", r"C:\Docs\report.html"] {
            // In a new window, behind or in front, and in one that comes to the front.
            for front in [&letter, &page] {
                let now = [letter.clone(), browser.clone(), page.clone()];
                assert_eq!(look(&now, front, target, "chrome", 1_000), Some(5));
                // It can be one that the person has opened just now, so the page gets its time.
                assert_eq!(look(&now, front, target, "chrome", 100), None);
            }
            let now = [letter.clone(), browser.clone()];
            assert_eq!(look(&now, &browser, target, "chrome", 1_000), Some(3));
            assert_eq!(look(&now, &letter, target, "chrome", 4_000), None);
            // Something else that the person opens is still theirs.
            let theirs = window(6, "Document2 - Write", "write.exe", 10);
            let now = [letter.clone(), browser.clone(), theirs.clone()];
            assert_eq!(look(&now, &theirs, target, "chrome", 4_000), None);
        }
        // What the person opens in the same program while a file loads there is not the file,
        // and the file is known by its name, without its ending too.
        for (title, is_it) in [
            ("Document2 - Write", false),
            ("Find and replace", false),
            ("Q4 - Write", true),
            ("Q4.docx - Write", true),
        ] {
            let new = window(8, title, "write.exe", 10);
            let now = [letter.clone(), browser.clone(), new.clone()];
            let found = look(&now, &new, r"C:\Docs\Q4.docx", "write", 4_000);
            assert_eq!(found, is_it.then_some(8), "{title}");
        }
        // Elsewhere such a short name means something else.
        for (title, file) in [
            ("Inbox (10) - Mail", "10.png"),
            ("Q4 plan - Mail", "Q4.docx"),
        ] {
            let mail = window(3, title, "chrome.exe", 30);
            let now = [letter.clone(), mail.clone()];
            assert_eq!(look(&now, &mail, file, "write", 4_000), None, "{title}");
        }
        // One that is started under another name.
        let terminal = window(7, "PowerShell", "WindowsTerminal.exe", 30);
        let now = [letter.clone(), terminal.clone()];
        assert_eq!(look(&now, &terminal, "wt", "", 100), Some(7));
    }

    #[test]
    fn a_title_names_something_in_whole_words() {
        for (title, name, does) in [
            ("report.txt - write", "report", true),
            ("* report - write", "report", true),
            ("reports - write", "report", false),
            ("barcodes", "code", false),
            ("q4 - excel", "q4", true),
            ("\u{62a5}\u{544a} - word", "\u{62a5}\u{544a}", true),
            ("\u{6708}\u{62a5}\u{544a} - word", "\u{62a5}\u{544a}", false),
            ("", "", false),
        ] {
            assert_eq!(names(title, name), does, "{title} / {name}");
        }
    }
}
