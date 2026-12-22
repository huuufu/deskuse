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

/// The windows there were before a program was started.
struct Before {
    windows: Vec<isize>,
    front: Option<(isize, String)>,
}

impl Before {
    async fn now(host: bool) -> Self {
        let look = move || {
            if !host {
                return (Vec::new(), None);
            }
            let front = get_foreground_window_info().map(|w| (w.hwnd, w.title));
            (list_windows().iter().map(|w| w.hwnd).collect(), front)
        };
        let (windows, front) = tokio::task::spawn_blocking(look).await.unwrap_or_default();
        Self { windows, front }
    }

    /// The window a program has opened since, or an existing one that it has brought to the
    /// front: a second start of many programs only does that. `pid` is the started process
    /// and `target` what was started, as far as they are known; `after` is the time since.
    fn opened<'a>(
        &self,
        now: &'a [WindowInfo],
        front: Option<&WindowInfo>,
        pid: Option<u32>,
        target: &str,
        after: Duration,
    ) -> Option<&'a WindowInfo> {
        let name = launch_name(target).to_lowercase();
        let is_address = target.contains("://");
        let of_program = |w: &WindowInfo| {
            let process = launch_name(&w.process_name).to_lowercase();
            pid == Some(w.pid) || (!process.is_empty() && process == name)
        };
        let in_front = |w: &WindowInfo| front.is_some_and(|f| f.hwnd == w.hwnd);
        let large = |w: &WindowInfo| {
            w.rect.width() >= WINDOW_MIN.0 && w.rect.height() >= WINDOW_MIN.1 && !w.is_minimized
        };
        let new = |w: &&WindowInfo| large(w) && !self.windows.contains(&w.hwnd);
        // The windows of apps from the Store all belong to one program of Windows.
        let of_an_app = |w: &&WindowInfo| w.class_name == "ApplicationFrameWindow";
        // It may have opened behind the one the person uses. Something else can open at the same
        // time, so the program itself gets some time first.
        let only_new = || {
            let mut all = now.iter().filter(new);
            all.next()
                .filter(|_| all.next().is_none() && after >= MAY_BE_ANOTHER)
        };
        now.iter()
            .filter(new)
            .find(|w| of_program(w))
            .or_else(|| now.iter().filter(new).find(|w| in_front(w)))
            .or_else(|| now.iter().filter(new).find(of_an_app))
            .or_else(only_new)
            .or_else(|| {
                let w = now.iter().find(|w| large(w) && in_front(w))?;
                let (was_in_front, same_title) = match &self.front {
                    Some((hwnd, title)) => (*hwnd == w.hwnd, *title == w.title),
                    None => (false, false),
                };
                let waited = after >= MAY_BE_ANOTHER;
                let meant = if was_in_front {
                    // It was there before and only its title is new: an open browser shows
                    // the page, an editor the file.
                    let stem = name
                        .rsplit_once('.')
                        .map_or(name.as_str(), |(stem, _)| stem);
                    let says_so = !is_address
                        && stem.chars().count() >= 3
                        && w.title.to_lowercase().contains(stem);
                    let page = is_address && waited && is_browser_window(w);
                    !same_title && (of_program(w) || says_so || page)
                } else {
                    of_program(w) || waited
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
            self.window_that_opens(before, target, out.spawned_pid, limit)
                .await?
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
                payload["note"] = json!("No window has opened yet.");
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

    /// Wait for the window of a program that was just started.
    async fn window_that_opens(
        &self,
        before: Before,
        target: &str,
        pid: Option<u32>,
        limit: Duration,
    ) -> WinUseResult<Option<WindowInfo>> {
        let _opening = phase("open");
        let started = Instant::now();
        let until = started + limit;
        loop {
            self.runtime.ensure_can_act()?;
            let (now, front) =
                tokio::task::spawn_blocking(|| (list_windows(), get_foreground_window_info()))
                    .await
                    .unwrap_or_default();
            let after = started.elapsed();
            if let Some(window) = before.opened(&now, front.as_ref(), pid, target, after) {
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
            windows: vec![1],
            front: Some((1, "Chat".into())),
        };
        let look = |now: &[WindowInfo], front: &WindowInfo, pid, target: &str, after: u64| {
            let after = Duration::from_millis(after);
            let window = before.opened(now, Some(front), pid, target, after);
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
            windows: vec![1],
            front: Some((1, "New tab".into())),
        };
        let page = [window(1, "News", "chrome.exe", 10)];
        let shows = |after: u64| {
            let after = Duration::from_millis(after);
            browsing.opened(&page, Some(&page[0]), None, "https://example.com", after)
        };
        assert!(shows(0).is_none());
        assert_eq!(shows(1_000).map(|w| w.hwnd), Some(1));
        // Another window that was there comes to the front: a second start of its program.
        let other = [chat.clone(), window(3, "Mail", "mail.exe", 30)];
        let before = Before {
            windows: vec![1, 3],
            front: Some((1, "Chat".into())),
        };
        let raised = |target: &str, after: u64| {
            let after = Duration::from_millis(after);
            let window = before.opened(&other, Some(&other[1]), None, target, after);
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
}
