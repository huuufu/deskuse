//! Waits for something to happen instead of for a while.
//!
//! The screen says when it is worth looking again: a check follows the next change, and
//! without one it comes a few times per second.

use std::time::SystemTime;

use super::desktop::Done;
use super::find::{Missing, Wanted};
use super::*;

/// Longest and shortest time to wait for something.
const TIMEOUT_MS: std::ops::RangeInclusive<u64> = 300..=30_000;
const TIMEOUT_DEFAULT_MS: u64 = 8_000;
/// Longest wait for a fixed time.
const SLEEP_MAX_MS: u64 = 15_000;
/// Without a change for this long, the screen is at rest.
const REST_MS: u64 = 600;
/// A check comes at least this often, also when no change was seen: a window behind others
/// changes unseen.
const LOOK_AGAIN: Duration = Duration::from_millis(400);
/// Longest wait for the connection to the screen, which is opened when it is needed.
const CONNECTING: Duration = Duration::from_secs(2);

/// What a call waits for.
#[derive(Debug, Clone, PartialEq)]
enum Goal {
    Time(u64),
    /// A window with this in its title opens, or closes.
    Window {
        title: String,
        gone: bool,
    },
    /// A control or a text is there, or not there any more.
    Control {
        wanted: Wanted,
        gone: bool,
    },
    /// A file is there and complete, or gone. The name may contain `*`.
    File {
        path: PathBuf,
        gone: bool,
    },
    /// Something on the screen looks different.
    Change,
    /// Nothing on the screen has changed for this long.
    Rest(u64),
}

impl Goal {
    fn of(args: &Value) -> WinUseResult<Self> {
        let gone = args.get("gone").and_then(Value::as_bool).unwrap_or(false);
        let ms = args.get("ms").and_then(Value::as_u64);
        if let Some(wanted) = Wanted::of(args, "")? {
            return Ok(Self::Control { wanted, gone });
        }
        if let Some(title) = args.get("wait_for_window_title").and_then(Value::as_str) {
            if title.trim().is_empty() {
                return Err(WinUseError::InvalidParams(
                    "'wait_for_window_title' cannot be empty".into(),
                ));
            }
            return Ok(Self::Window {
                title: title.to_string(),
                gone,
            });
        }
        if let Some(path) = args.get("path").and_then(Value::as_str) {
            let path = PathBuf::from(path.trim());
            if !path.is_absolute() || path.file_name().is_none() {
                return Err(WinUseError::InvalidParams(
                    "'path' must be the absolute path of a file; its name may contain *".into(),
                ));
            }
            return Ok(Self::File { path, gone });
        }
        match args.get("until").and_then(Value::as_str) {
            None => Ok(Self::Time(ms.unwrap_or(800).clamp(50, SLEEP_MAX_MS))),
            Some("change") => Ok(Self::Change),
            Some("rest") => Ok(Self::Rest(ms.unwrap_or(REST_MS).clamp(100, 5_000))),
            Some(other) => Err(WinUseError::InvalidParams(format!(
                "unknown until '{}' (expected \"change\" or \"rest\"; for a text or a control use 'find')",
                truncate(other, 40)
            ))),
        }
    }

    /// Whether it is about something that goes away.
    fn is_an_end(&self) -> bool {
        matches!(
            self,
            Self::Window { gone: true, .. }
                | Self::Control { gone: true, .. }
                | Self::File { gone: true, .. }
        )
    }

    /// For messages: that nobody could tell whether it has happened.
    fn unknown(&self) -> String {
        let what = match self {
            Self::Control { wanted, .. } => format!("{} is there", wanted.describe()),
            _ => "it has happened".into(),
        };
        format!("it is not known whether {what}")
    }

    /// For messages: what did not happen in time.
    fn missed(&self) -> String {
        match self {
            Self::Time(_) => "the time did not pass".into(),
            Self::Window { title, gone: false } => format!("no window with '{title}' in its title"),
            Self::Window { title, gone: true } => {
                format!("a window with '{title}' in its title is still open")
            }
            Self::Control {
                wanted,
                gone: false,
            } => format!("nothing says {}", wanted.describe()),
            Self::Control { wanted, gone: true } => format!("{} is still there", wanted.describe()),
            Self::File { path, gone: false } => {
                format!("there is no complete file '{}'", path.display())
            }
            Self::File { path, gone: true } => format!("'{}' is still there", path.display()),
            Self::Change => "nothing changed on the screen".into(),
            Self::Rest(ms) => format!("the screen was never still for {ms} ms"),
        }
    }
}

impl ToolRegistry {
    /// Wait for a time, a window, a control, a text, a change, or for the screen to be still.
    pub(super) async fn wait(&self, args: &Value) -> WinUseResult<Done> {
        let behind = self.stays_behind(args);
        let shown = Shown::start_where(&self.runtime, LiveAction::Wait, behind);
        let _effects = self.front.wait_for_effects();
        let goal = Goal::of(args)?;
        let started = Instant::now();
        let timeout = args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(TIMEOUT_DEFAULT_MS)
            .clamp(*TIMEOUT_MS.start(), *TIMEOUT_MS.end());
        let until = started + Duration::from_millis(timeout);
        let mut window = match &goal {
            // The window of a control is looked up with every look: it may open or close.
            Goal::Time(_) | Goal::Window { .. } | Goal::Control { .. } | Goal::File { .. } => None,
            _ => self.window_of_call(args).await?,
        };

        // Whether it happened, and what the answer says about it.
        let mut hint = String::new();
        let mut missed = goal.missed();
        let (reached, about) = match &goal {
            Goal::Time(ms) => {
                self.sleep(*ms).await?;
                (true, json!({}))
            }
            Goal::Window { .. } | Goal::Control { .. } => {
                let (check, last) = self.check_until(&goal, args, until).await?;
                hint = match (&check, &last.missing) {
                    (Check::Yes(_), _) => String::new(),
                    (Check::NoWindow, _) => " There was no window of the name in 'target_window'; list_windows shows which ones there are.".into(),
                    (_, Some(Missing::Busy)) => {
                        missed = format!("the program did not answer, so {}", goal.unknown());
                        String::new()
                    }
                    (_, Some(why @ Missing::PageUnseen)) => {
                        missed = goal.unknown();
                        why.advice("")
                    }
                    (Check::CannotTell, _) if goal.is_an_end() => " The program did not answer, or its text could not be read.".into(),
                    (_, Some(why)) if !goal.is_an_end() => why.advice(""),
                    _ => String::new(),
                };
                window = last.window;
                match check {
                    Check::Yes(about) => (true, about),
                    _ => (false, Value::Null),
                }
            }
            Goal::File { path, gone } => self.wait_for_file(path, *gone, until).await?,
            goal @ (Goal::Change | Goal::Rest(_)) => {
                let rest = match goal {
                    Goal::Rest(ms) => Some(*ms),
                    _ => None,
                };
                let covered = window.as_ref().filter(|_| behind);
                let reached = match (covered, rest) {
                    (Some(window), rest) => {
                        let seen = self.wait_behind(window.hwnd, rest, until).await;
                        if seen != Some(true) && has_stopped_drawing(window.hwnd) {
                            hint = " Other windows cover this browser completely, and it draws nothing then.".into();
                        }
                        seen.unwrap_or(false)
                    }
                    (None, None) => self.wait_for_any_change(window.as_ref(), until).await?,
                    (None, Some(ms)) => self.wait_for_rest(window.as_ref(), ms, until).await?,
                };
                (reached, json!({}))
            }
        };
        self.runtime.ensure_can_act()?;
        let waited_ms = started.elapsed().as_millis() as u64;
        if !reached {
            return Err(WinUseError::Timeout(format!(
                "Waited {:.1} s: {}.{hint} Call observe to see what is there instead.",
                waited_ms as f64 / 1_000.0,
                missed
            )));
        }
        if matches!(
            goal,
            Goal::Change | Goal::Window { gone: false, .. } | Goal::Control { gone: false, .. }
        ) {
            // What has come may not be complete: a window opens before anything is in it.
            *self.acted.lock() = Some(Instant::now());
        }
        let hwnd = window.as_ref().map(|w| w.hwnd);
        let mut payload = json!({ "waited_ms": waited_ms });
        let for_something = !matches!(goal, Goal::Time(_));
        // A file says nothing about the screen.
        let shows = for_something && !matches!(goal, Goal::File { .. });
        if for_something {
            payload["matched"] = json!(true);
        }
        if let (Some(payload), Value::Object(about)) = (payload.as_object_mut(), about) {
            payload.extend(about);
        }
        let content = self
            .finalize_gui_result(
                args,
                payload,
                None,
                hwnd,
                shows.then_some(Patience::BetweenSteps),
                shows,
            )
            .await;
        shown.done();
        let summary = match &goal {
            Goal::Time(_) => format!("waited {waited_ms}ms"),
            _ => format!("waited {waited_ms}ms until it happened"),
        };
        Ok((content, summary, RiskLevel::L0ReadOnly))
    }

    /// A fixed time, which a stop ends early.
    async fn sleep(&self, ms: u64) -> WinUseResult<()> {
        let until = Instant::now() + Duration::from_millis(ms);
        loop {
            self.runtime.ensure_can_act()?;
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            tokio::time::sleep(left.min(Duration::from_millis(100))).await;
        }
    }

    /// Watch the screen from now on. False when changes cannot be seen here: in a guest, or
    /// where the screen cannot be duplicated.
    async fn begin_to_watch(&self) -> bool {
        let until = Instant::now() + CONNECTING;
        while !self.before_action().await {
            if !self.is_host_desktop() || !changes_can_be_watched() || Instant::now() >= until {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        true
    }

    /// Wait for the next change on the screen, but not beyond `until`. False when none came,
    /// `None` when changes cannot be seen, or no longer.
    async fn next_look(
        &self,
        window: Option<&WindowInfo>,
        until: Instant,
    ) -> WinUseResult<Option<bool>> {
        let mut seen = None;
        if self.is_host_desktop() {
            let left = until.saturating_duration_since(Instant::now());
            let region = match window {
                Some(window) => get_window_info(window.hwnd).map_or(window.rect, |w| w.rect),
                None => self.region_of(None),
            };
            let hwnd = window.map(|w| w.hwnd);
            let runtime = Arc::clone(&self.runtime);
            seen = tokio::task::spawn_blocking(move || {
                wait_for_change(region, hwnd, left, || runtime.ensure_can_act().is_ok())
            })
            .await
            .ok()
            .flatten();
        }
        self.runtime.ensure_can_act()?;
        Ok(seen)
    }

    /// Wait until something looks different. Where nobody tells what has changed, pictures are
    /// compared.
    async fn wait_for_any_change(
        &self,
        window: Option<&WindowInfo>,
        until: Instant,
    ) -> WinUseResult<bool> {
        while self.begin_to_watch().await {
            if let Some(changed) = self.next_look(window, until).await? {
                return Ok(changed);
            }
            // The connection broke, by a change of the resolution for example.
            if Instant::now() >= until {
                return Ok(false);
            }
        }
        let hwnd = window.map(|w| w.hwnd);
        let monitor = hwnd.map_or(0, monitor_index_for_hwnd);
        let driver = self.isolation.active();
        let first = driver.observe_fast_visual(hwnd, monitor, false).await?;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(false);
            }
            tokio::time::sleep(left.min(LOOK_AGAIN)).await;
            self.runtime.ensure_can_act()?;
            let now = driver.observe_fast_visual(hwnd, monitor, false).await?;
            if now.image_bytes != first.image_bytes {
                return Ok(true);
            }
        }
    }

    /// Check until it is so: after every change on the screen, and now and then without one.
    /// Returns also what is known of the last look.
    async fn check_until(
        &self,
        goal: &Goal,
        args: &Value,
        until: Instant,
    ) -> WinUseResult<(Check, LastLook)> {
        self.before_action().await;
        // What is to go away may not have come yet: the click before this has only started it.
        let may_still_come = self.last_effects_until().min(until);
        let mut was_there = false;
        let mut last = LastLook::default();
        loop {
            let looked = Instant::now();
            let mut check = match goal {
                Goal::Window { title, gone } => self.window_is_there(title, *gone).await?,
                Goal::Control { wanted, gone } => {
                    self.control_is_there(args, &mut last, wanted, *gone)
                        .await?
                }
                _ => Check::No,
            };
            let never_there = goal.is_an_end() && !was_there;
            match &mut check {
                Check::Yes(_) if never_there && Instant::now() < may_still_come => {}
                Check::Yes(about) => {
                    if never_there {
                        about["seen"] = json!(false);
                    }
                    return Ok((check, last));
                }
                _ if Instant::now() >= until => return Ok((check, last)),
                Check::No => was_there = true,
                _ => {}
            }
            self.next_look_at(last.window.as_ref(), looked, until)
                .await?;
        }
    }

    /// Wait until it is worth looking again: something has changed, or some time has passed.
    /// `looked` is when the last look began. A program is not kept busy with questions more
    /// than half of the time.
    pub(super) async fn next_look_at(
        &self,
        window: Option<&WindowInfo>,
        looked: Instant,
        until: Instant,
    ) -> WinUseResult<()> {
        let pause = looked.elapsed();
        let pause = pause.clamp(Duration::from_millis(30), LOOK_AGAIN);
        tokio::time::sleep(pause).await;
        // It has changed already, and is told any moment.
        if window.is_some_and(|window| self.is_told_soon(window)) {
            return Ok(());
        }
        let next = (Instant::now() + LOOK_AGAIN).min(until);
        if self.next_look(window, next).await?.is_none() {
            let left = next.saturating_duration_since(Instant::now());
            tokio::time::sleep(left.min(Duration::from_millis(150))).await;
            self.before_action().await;
        }
        Ok(())
    }

    /// Whether a window with this title is there (or, for `gone`, is not). With it, what the
    /// answer says about the window.
    async fn window_is_there(&self, title: &str, gone: bool) -> WinUseResult<Check> {
        let needle = title.to_ascii_lowercase();
        let windows = self.isolation.active().list_windows().await?;
        // Matched against what the result shows: a sensitive window has no title for this
        // purpose, and other titles are matched after scrubbing. Otherwise "matched: true"
        // would confirm a guess about a title that is masked everywhere else.
        let window = windows
            .into_iter()
            .find(|w| self.wait_title_matches(w, &needle));
        Ok(match (window, gone) {
            (Some(w), false) => Check::Yes(json!({
                "hwnd": w.hwnd,
                "title": self.safe_window_title(&w),
                "process_name": w.process_name,
                "is_responding": w.is_responding
            })),
            (None, true) => Check::Yes(json!({})),
            _ => Check::No,
        })
    }

    /// The same for a control or a text. `last` is the look before, and becomes this one.
    async fn control_is_there(
        &self,
        args: &Value,
        last: &mut LastLook,
        wanted: &Wanted,
        gone: bool,
    ) -> WinUseResult<Check> {
        last.missing = None;
        let title = text_arg(args, "target_window");
        let asked = match title {
            Some(title) => match self.windows_called(title).await? {
                open if open.is_empty() => {
                    // It opens after a while, or it has closed and everything in it with it.
                    // A name that never fitted would mean the same, so the answer says so.
                    let about = match last.window.take() {
                        Some(_) => json!({ "window": "closed" }),
                        None => json!({
                            "window": "not_found",
                            "note": "No window of the name in 'target_window' is open."
                        }),
                    };
                    return Ok(if gone {
                        Check::Yes(about)
                    } else {
                        Check::NoWindow
                    });
                }
                open => Some(self.the_one_window(title, open)?),
            },
            None => match self.window_of_call(args).await {
                Err(WinUseError::WindowNotFound(_)) if gone => {
                    return Ok(Check::Yes(json!({ "window": "closed" })));
                }
                asked => asked?,
            },
        };
        // Without a window in the call it is the one in front, which may be another one by
        // now: a dialog has opened. While one closes there may be none for a moment.
        let window = match self.window_to_search(asked.as_ref()) {
            Ok(window) => window,
            Err(WinUseError::FocusFailed(_) | WinUseError::WindowNotFound(_)) => {
                return Ok(if gone { Check::CannotTell } else { Check::No });
            }
            Err(e) => return Err(e),
        };
        let fits = self.look_for(&window, wanted).await?;
        *last = LastLook {
            window: Some(window),
            missing: fits.none().then(|| fits.missing.clone()),
        };
        Ok(Check::of(fits, gone))
    }

    /// Wait for a file, for example the end of a download or an export. It counts once nobody
    /// writes to it any more and its size stays the same.
    async fn wait_for_file(
        &self,
        path: &Path,
        gone: bool,
        until: Instant,
    ) -> WinUseResult<(bool, Value)> {
        ensure_enabled(self.cfg.system_tools.enable_filesystem, "filesystem")?;
        let folder = path.parent().unwrap_or(path);
        let what = format!("wait for file '{}'", path.display());
        for place in [folder, path] {
            let decision = self.policy.evaluate_fs_read(place);
            self.enforce_policy(decision, "desktop_wait", &what, "wait for a file", None)
                .await?;
        }
        let may_still_come = self.last_effects_until().min(until);
        let mut was_there = false;
        // A download may have ended just before the call that waits for it.
        let since = SystemTime::now() - Duration::from_secs(60);
        let mut last: Option<(PathBuf, u64, u32)> = None;
        loop {
            self.runtime.ensure_can_act()?;
            let pattern = path.to_path_buf();
            let found = tokio::task::spawn_blocking(move || newest_file(&pattern, since, gone))
                .await
                .unwrap_or_default();
            match found {
                None if gone && was_there => return Ok((true, json!({}))),
                None if gone => {
                    if Instant::now() >= may_still_come {
                        return Ok((true, json!({ "seen": false })));
                    }
                }
                Some(_) if gone => was_there = true,
                Some((file, size, free)) if !gone => {
                    let same = |(f, s, _): &(PathBuf, u64, u32)| *f == file && *s == size;
                    let checks = last.take().filter(same).map_or(1, |(_, _, n)| n + 1);
                    // An empty file is often one that a download is going to fill.
                    let enough = if size == 0 { 8 } else { 2 };
                    if free && checks >= enough {
                        let about = json!({ "path": file.display().to_string(), "size": size });
                        return Ok((true, about));
                    }
                    last = Some((file, size, checks));
                }
                _ => last = None,
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok((false, json!({})));
            }
            tokio::time::sleep(left.min(Duration::from_millis(250))).await;
        }
    }

    /// Wait until nothing has changed for `ms`.
    async fn wait_for_rest(
        &self,
        window: Option<&WindowInfo>,
        ms: u64,
        until: Instant,
    ) -> WinUseResult<bool> {
        let time = Duration::from_millis(ms);
        while self.begin_to_watch().await {
            loop {
                let still = Instant::now() + time;
                if still > until {
                    return Ok(false);
                }
                match self.next_look(window, still).await? {
                    Some(true) => {}
                    Some(false) => return Ok(true),
                    // The connection broke; the time begins again with the next one.
                    None => break,
                }
            }
        }
        // Where changes cannot be watched, the time has to do.
        self.sleep(ms).await?;
        Ok(true)
    }
}

/// The last look for a control.
#[derive(Debug, Clone, Default)]
struct LastLook {
    window: Option<WindowInfo>,
    /// Why it was not found, when it was looked for.
    missing: Option<Missing>,
}

/// What one look has shown.
#[derive(Debug, Clone, PartialEq)]
enum Check {
    /// It is so. With what the answer says about it.
    Yes(Value),
    No,
    /// The program did not answer, or its text could not be seen.
    CannotTell,
    /// No window has the name that the call asks for.
    NoWindow,
}

impl Check {
    /// Whether a control is there (or, for `gone`, is not). "Not found" means that it is gone
    /// only when everything was looked at.
    fn of(fits: find::Fits, gone: bool) -> Self {
        match (fits.all.into_iter().next(), gone) {
            (Some(el), false) => {
                let mut hit = json!({ "type": el.control_type, "name": truncate(&el.label(), 80) });
                for (key, value) in el.state_json() {
                    hit[key] = value;
                }
                Self::Yes(json!({ "hit": hit }))
            }
            (None, true) if fits.sure => Self::Yes(json!({})),
            (None, _) if !fits.sure => Self::CannotTell,
            _ => Self::No,
        }
    }
}

/// The file that `path` names, its size, and whether nobody writes to it. A name with `*` can
/// fit several: the newest one that was changed after `since` counts, or any if `any`.
fn newest_file(path: &Path, since: SystemTime, any: bool) -> Option<(PathBuf, u64, bool)> {
    let pattern = path.file_name()?.to_str()?.to_lowercase();
    let (file, about) = if pattern.contains('*') {
        std::fs::read_dir(path.parent()?)
            .ok()?
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                // A download that is not finished has one of these behind its name.
                let partial = [".crdownload", ".part", ".partial", ".tmp", ".download"];
                fits(&pattern, &name) && !partial.iter().any(|end| name.ends_with(end))
            })
            .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?)))
            .filter(|(_, about)| about.is_file())
            .filter(|(_, about)| any || about.modified().is_ok_and(|at| at >= since))
            .max_by_key(|(_, about)| about.modified().ok())?
    } else {
        (path.to_path_buf(), std::fs::metadata(path).ok()?)
    };
    let free = {
        use std::os::windows::fs::OpenOptionsExt;
        // Nobody may be writing. Whoever has made the file can rename and delete it meanwhile.
        const SHARE_READ: u32 = 1;
        const SHARE_DELETE: u32 = 4;
        let mut open = std::fs::OpenOptions::new();
        let open = open.read(true).share_mode(SHARE_READ | SHARE_DELETE);
        about.is_dir() || open.open(&file).is_ok()
    };
    Some((file, about.len(), free))
}

/// Whether `name` fits `pattern`, in which `*` stands for anything.
fn fits(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a batch, the wait for the end of an export came a few milliseconds after the click that
    /// starts it, when nothing had begun yet, and said that it was over.
    #[tokio::test]
    async fn what_is_to_go_away_may_only_be_about_to_come() {
        let (tools, _) = crate::tools::tests::make_registry();
        let file = std::env::temp_dir().join(format!("deskuse-gone-{}", std::process::id()));
        let wait = json!({
            "path": file.display().to_string(), "gone": true, "timeout_ms": 8_000,
            "return_screenshot": false
        });
        let text = |answer: Value| answer["content"][0]["text"].as_str().unwrap().to_string();
        *tools.acted.lock() = Some(Instant::now());
        let export = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            std::fs::write(&file, "half").unwrap();
            tokio::time::sleep(Duration::from_millis(600)).await;
            std::fs::remove_file(&file).unwrap();
        };
        let began = Instant::now();
        let (answer, ()) = tokio::join!(tools.call("desktop_wait", wait.clone()), export);
        assert!(began.elapsed() >= Duration::from_millis(900));
        let answer = text(answer);
        assert!(
            answer.contains("\"matched\":true") && !answer.contains("seen"),
            "{answer}"
        );
        // Long after the last action nothing is still to come, and the answer says that it was
        // never there.
        *tools.acted.lock() = Some(Instant::now() - Duration::from_secs(5));
        let began = Instant::now();
        let answer = text(tools.call("desktop_wait", wait).await);
        assert!(began.elapsed() < Duration::from_millis(900));
        assert!(answer.contains("\"seen\":false"), "{answer}");
    }

    /// A window that had closed before the wait began, or that opened after a while, ended the
    /// call with FOCUS_FAILED, whatever its time limit was.
    #[tokio::test]
    async fn the_window_of_a_wait_can_open_and_close() {
        let (tools, _) = crate::tools::tests::make_registry();
        let call = |gone: bool| {
            json!({
                "find": "Installing", "target_window": "DeskUse test: no window has this name",
                "gone": gone, "timeout_ms": 700, "return_screenshot": false
            })
        };
        let text = |answer: &Value| answer["content"][0]["text"].as_str().unwrap().to_string();
        let gone = tools.call("desktop_wait", call(true)).await;
        assert_eq!(gone["isError"], false, "{gone}");
        assert!(text(&gone).contains("not_found"), "{gone}");
        let began = Instant::now();
        let missing = tools.call("desktop_wait", call(false)).await;
        assert!(began.elapsed() >= Duration::from_millis(650));
        let why = text(&missing);
        assert!(
            why.contains("TIMEOUT") && why.contains("target_window"),
            "{why}"
        );
        // A handle that is closed does not come back.
        let mut handle = call(false);
        handle["target_window"] = Value::Null;
        handle["hwnd"] = json!(0x7fff_fff0);
        let began = Instant::now();
        let closed = tools.call("desktop_wait", handle).await;
        assert!(text(&closed).contains("WINDOW_NOT_FOUND"), "{closed}");
        assert!(began.elapsed() < Duration::from_millis(500));
    }

    /// A program that is busy does not answer. Waiting for its "Cancel" button to go away
    /// ended at once then, and the batch went on while the work was still being done.
    #[test]
    fn not_seen_is_not_gone() {
        let fits = |names: &[&str], sure: bool| find::Fits {
            all: names
                .iter()
                .map(|name| ElementNode {
                    name: (*name).into(),
                    ..Default::default()
                })
                .collect(),
            sure,
            ..Default::default()
        };
        assert_eq!(Check::of(fits(&[], true), true), Check::Yes(json!({})));
        assert_eq!(Check::of(fits(&[], false), true), Check::CannotTell);
        assert_eq!(Check::of(fits(&["Cancel"], false), true), Check::No);
        assert_eq!(Check::of(fits(&[], true), false), Check::No);
        let there = Check::of(fits(&["Done"], false), false);
        assert!(matches!(there, Check::Yes(about) if about["hit"]["name"] == "Done"));
    }

    #[test]
    fn what_nobody_could_see_is_not_said_to_be_missing() {
        let goal = |gone: bool| Goal::of(&json!({"find": "Done", "gone": gone})).unwrap();
        for goal in [goal(false), goal(true)] {
            let said = goal.unknown();
            assert_eq!(said, "it is not known whether 'Done' is there");
        }
    }

    #[test]
    fn a_star_stands_for_anything() {
        for (pattern, name, does) in [
            ("report*.pdf", "report-2026.pdf", true),
            ("report*.pdf", "report.pdf", true),
            ("report*.pdf", "report.pdf.crdownload", false),
            ("*", "anything", true),
            ("*.xlsx", ".xlsx", true),
            ("a*b*c", "a-b-b-c", true),
            ("a*b*c", "acb", false),
            ("ab*b", "ab", false),
            ("plain.txt", "plain.txt", true),
            ("plain.txt", "plain.txt2", false),
        ] {
            assert_eq!(fits(pattern, name), does, "{pattern} {name}");
        }
    }

    #[test]
    fn the_newest_complete_file_is_found() {
        let dir = std::env::temp_dir().join(format!("deskuse-wait-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(3_600);
        let find = |name: &str, since| newest_file(&dir.join(name), since, false);
        assert_eq!(find("*.pdf", long_ago), None);
        std::fs::write(dir.join("Report 1.PDF"), "one").unwrap();
        std::fs::write(dir.join("report 2.pdf.crdownload"), "half").unwrap();
        let (file, size, free) = find("report*", long_ago).unwrap();
        assert!(
            file.ends_with("Report 1.PDF") && size == 3 && free,
            "{file:?}"
        );
        // What was there before does not count, unless its name is said in full.
        let later = SystemTime::now() + Duration::from_secs(60);
        assert_eq!(find("report*", later), None);
        assert!(find("report 1.pdf", later).is_some());
        // Somebody still writes to it.
        let writing = std::fs::OpenOptions::new()
            .append(true)
            .open(dir.join("Report 1.PDF"))
            .unwrap();
        assert!(!find("report 1.pdf", long_ago).unwrap().2);
        drop(writing);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_wait_has_one_goal() {
        let goal = |args: Value| Goal::of(&args).unwrap();
        assert_eq!(goal(json!({})), Goal::Time(800));
        assert_eq!(goal(json!({"ms": 1})), Goal::Time(50));
        assert_eq!(goal(json!({"ms": 99_000})), Goal::Time(SLEEP_MAX_MS));
        assert_eq!(
            goal(json!({"wait_for_window_title": "Save As", "gone": true, "ms": 5})),
            Goal::Window {
                title: "Save As".into(),
                gone: true
            }
        );
        assert_eq!(goal(json!({"until": "change"})), Goal::Change);
        assert_eq!(goal(json!({"until": "rest"})), Goal::Rest(REST_MS));
        assert_eq!(
            goal(json!({"until": "rest", "ms": 1_500})),
            Goal::Rest(1_500)
        );
        let done = goal(json!({"find": "Done", "role": "button"}));
        assert!(matches!(&done, Goal::Control { gone: false, .. }));
        assert_eq!(done.missed(), "nothing says 'Done' (Button/SplitButton)");
        for odd in [
            json!({"until": "tomorrow"}),
            json!({"find": ""}),
            json!({"wait_for_window_title": " "}),
            json!({"path": "report.pdf"}),
        ] {
            assert!(Goal::of(&odd).is_err(), "{odd}");
        }
    }
}
