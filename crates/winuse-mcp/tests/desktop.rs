//! The tools on the real desktop, against a window with ordinary controls. They are ignored
//! by default:
//!
//! ```text
//! cargo test -p winuse-mcp --test desktop -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! The tests whose name begins with `quietly` neither move the mouse nor bring a window to
//! the front. In one of them the window comes forward by itself and has to be gone again in the
//! blink of an eye: do not click while it runs. Run the others on a desktop nobody is using.
//!
//! The window belongs to another process (this program, started once more), because DeskUse
//! never touches its own windows.
#![cfg(windows)]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use winuse_common::{AppConfig, ControlGuardConfig, IsolationMode, RuntimeState};
use winuse_isolation::IsolationManager;
use winuse_mcp::ToolRegistry;
use winuse_security::{ApprovalBroker, PolicyEngine};
use winuse_sys::ShellManager;
use winuse_win32::{init_dpi_awareness, uia_scroll_into_view, DesktopGuardHandle};

const FORM: &str = "DESKUSE_TEST_FORM";

/// The window that the tests work with, in a process of its own.
mod form {
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        EnableWindow, SendInput, INPUT, INPUT_MOUSE,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub const LEFT: i32 = 220;
    pub const TOP: i32 = 160;
    const START: usize = 110;
    const RESULT: usize = 111;
    const CONTINUE: usize = 112;
    const COME_FORWARD: usize = 113;
    const LIST: usize = 108;
    const FILE_MENU_FIRST: usize = 200;
    /// In a menu that is empty until the program is told that it is going to be shown.
    pub const RECENT: usize = 210;
    const DELAY: usize = 1;
    const COMES: usize = 2;
    /// Open a dialog with a secret in it.
    pub const OPEN_DIALOG: u32 = WM_APP + 1;
    /// Do not answer for so many milliseconds.
    pub const HANG: u32 = WM_APP + 2;
    /// Where the words are that no control knows about, inside of the window.
    pub const PAINTED: RECT = RECT {
        left: 20,
        top: 400,
        right: 420,
        bottom: 440,
    };

    unsafe extern "system" fn procedure(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_COMMAND => {
                let (id, what) = (wparam.0 & 0xffff, (wparam.0 >> 16) as u32);
                // A click on a button, or a choice in the menu.
                if what == 0 {
                    println!("command {id}");
                }
                if id == LIST && what == LBN_SELCHANGE {
                    let list = GetDlgItem(hwnd, LIST as i32).unwrap();
                    let chosen = SendMessageW(list, LB_GETCURSEL, WPARAM(0), LPARAM(0));
                    println!("chosen {}", chosen.0);
                }
                if id == START && what == 0 {
                    SetTimer(hwnd, DELAY, 700, None);
                }
                if id == COME_FORWARD && what == 0 {
                    SetTimer(hwnd, COMES, 200, None);
                }
                LRESULT(0)
            }
            WM_INITMENUPOPUP => {
                let menu = HMENU(wparam.0 as *mut _);
                if GetMenuItemID(menu, 0) == RECENT as u32 {
                    let name = w!("Ledger && plans.xlsx");
                    let _ = ModifyMenuW(menu, RECENT as u32, MF_STRING, RECENT, name);
                }
                println!("menu opens");
                LRESULT(0)
            }
            WM_UNINITMENUPOPUP => {
                println!("menu closes");
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == COMES => {
                let _ = KillTimer(hwnd, COMES);
                // Windows lets a program do this that had the last input. An event in which
                // nothing happens is enough.
                let nothing = INPUT {
                    r#type: INPUT_MOUSE,
                    ..Default::default()
                };
                SendInput(&[nothing], std::mem::size_of::<INPUT>() as i32);
                if !SetForegroundWindow(hwnd).as_bool() {
                    // The way of programs that insist.
                    let own = GetCurrentThreadId();
                    let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
                    let _ = AttachThreadInput(own, front, true);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = AttachThreadInput(own, front, false);
                }
                LRESULT(0)
            }
            WM_ACTIVATE if wparam.0 as u32 & 0xFFFF != WA_INACTIVE => {
                println!("is active");
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_TIMER => {
                let _ = KillTimer(hwnd, DELAY);
                let result = GetDlgItem(hwnd, RESULT as i32).unwrap();
                let _ = SetWindowTextW(result, w!("Finished at last"));
                let next = GetDlgItem(hwnd, CONTINUE as i32).unwrap();
                let _ = EnableWindow(next, true);
                println!("finished");
                LRESULT(0)
            }
            OPEN_DIALOG => {
                let dialog = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("Recovery key"),
                    WS_POPUP | WS_CAPTION | WS_SYSMENU,
                    LEFT + 340,
                    TOP + 200,
                    300,
                    160,
                    hwnd,
                    None,
                    None,
                    None,
                )
                .unwrap();
                let field = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    w!("correct horse battery"),
                    WS_CHILD | WS_VISIBLE | WS_BORDER,
                    20,
                    40,
                    240,
                    24,
                    dialog,
                    None,
                    None,
                    None,
                )
                .unwrap();
                let _ = ShowWindow(dialog, SW_SHOWNOACTIVATE);
                println!("dialog {} {}", dialog.0 as isize, field.0 as isize);
                LRESULT(0)
            }
            HANG => {
                println!("hangs");
                std::thread::sleep(std::time::Duration::from_millis(wparam.0 as u64));
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                println!("wheel {}", (wparam.0 >> 16) as i16);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = (lparam.0 as i16, (lparam.0 >> 16) as i16);
                println!("down {x} {y}");
                LRESULT(0)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let font = CreateFontW(26, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"));
                let before = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0));
                let mut place = PAINTED;
                let mut text: Vec<u16> = "Open the painted settings".encode_utf16().collect();
                DrawTextW(dc, &mut text, &mut place, DT_LEFT | DT_SINGLELINE);
                SelectObject(dc, before);
                let _ = DeleteObject(font);
                let _ = EndPaint(hwnd, &paint);
                LRESULT(0)
            }
            WM_CLOSE | WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn run() {
        winuse_win32::init_dpi_awareness();
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                lpszClassName: w!("DeskUseTestForm"),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
                ..Default::default()
            };
            RegisterClassW(&class);
            let menu = CreateMenu().unwrap();
            let file = CreatePopupMenu().unwrap();
            for (n, entry) in ["&New", "&Open...\tCtrl+O", "Export as &PDF"]
                .iter()
                .enumerate()
            {
                let entry = HSTRING::from(*entry);
                AppendMenuW(file, MF_STRING, FILE_MENU_FIRST + n, &entry).unwrap();
            }
            AppendMenuW(file, MF_SEPARATOR, 0, None).unwrap();
            let last = FILE_MENU_FIRST + 3;
            AppendMenuW(file, MF_STRING | MF_GRAYED, last, w!("&Undo\tCtrl+Z")).unwrap();
            AppendMenuW(file, MF_STRING | MF_CHECKED, last + 1, w!("&Word wrap")).unwrap();
            let recent = CreatePopupMenu().unwrap();
            AppendMenuW(recent, MF_STRING, RECENT, w!("...")).unwrap();
            AppendMenuW(file, MF_POPUP, recent.0 as usize, w!("&Recent")).unwrap();
            AppendMenuW(menu, MF_POPUP, file.0 as usize, w!("&File")).unwrap();
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("DeskUseTestForm"),
                w!("Test form for tools"),
                WS_OVERLAPPEDWINDOW,
                LEFT,
                TOP,
                660,
                540,
                None,
                menu,
                None,
                None,
            )
            .unwrap();
            let font = GetStockObject(DEFAULT_GUI_FONT);
            let add = |class: &str, text: &str, style: u32, id: usize, at: [i32; 4]| {
                let control = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    &HSTRING::from(class),
                    &HSTRING::from(text),
                    WINDOW_STYLE(style) | WS_CHILD | WS_VISIBLE,
                    at[0],
                    at[1],
                    at[2],
                    at[3],
                    window,
                    HMENU(id as *mut _),
                    None,
                    None,
                )
                .unwrap();
                SendMessageW(control, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
                control
            };
            let tab = WS_TABSTOP.0;
            let border = WS_BORDER.0;
            add("STATIC", "Invoice 41", 0, 1, [20, 16, 120, 20]);
            add("BUTTON", "Delete", tab, 101, [160, 12, 90, 26]);
            add("STATIC", "Invoice 42", 0, 2, [20, 46, 120, 20]);
            add("BUTTON", "Delete", tab, 102, [160, 42, 90, 26]);
            add("STATIC", "Your name", 0, 3, [20, 80, 120, 20]);
            let edge = tab | border | ES_AUTOHSCROLL as u32;
            add("EDIT", "nobody", edge, 103, [160, 78, 200, 24]);
            add("STATIC", "Password", 0, 4, [20, 112, 120, 20]);
            let secret = edge | ES_PASSWORD as u32;
            add("EDIT", "hunter2", secret, 104, [160, 110, 200, 24]);
            add("BUTTON", "Save as...", tab, 105, [20, 150, 110, 28]);
            add("BUTTON", "Save", tab, 106, [140, 150, 110, 28]);
            let check = tab | BS_AUTOCHECKBOX as u32;
            add("BUTTON", "Remember me", check, 107, [270, 150, 140, 28]);
            add("BUTTON", "Start", tab, START, [20, 190, 110, 28]);
            add("STATIC", "Nothing yet", 0, RESULT, [140, 196, 200, 20]);
            let gray = tab | WS_DISABLED.0;
            add("BUTTON", "Continue", gray, CONTINUE, [360, 190, 110, 28]);
            let come = [340, 232, 130, 28];
            add("BUTTON", "Come forward", tab, COME_FORWARD, come);
            let tells = (LBS_NOINTEGRALHEIGHT | LBS_NOTIFY) as u32;
            let list = tab | border | WS_VSCROLL.0 | tells;
            let list = add("LISTBOX", "", list, LIST, [20, 232, 300, 150]);
            for n in 1..=100 {
                let entry = HSTRING::from(format!("Entry {n}"));
                SendMessageW(
                    list,
                    LB_ADDSTRING,
                    WPARAM(0),
                    LPARAM(entry.as_ptr() as isize),
                );
            }
            // Behind everything else, and without taking the focus from anybody.
            let quiet = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            SetWindowPos(window, HWND_BOTTOM, 0, 0, 0, 0, quiet).unwrap();
            println!("ready {}", window.0 as isize);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Not a test: the window, when this program is started once more for it.
#[test]
#[ignore = "the window the other tests work with"]
fn the_form() {
    if std::env::var_os(FORM).is_some() {
        form::run();
    }
}

struct Form {
    process: Child,
    hwnd: isize,
    said: mpsc::Receiver<String>,
}

impl Form {
    fn open() -> Self {
        let mut process = Command::new(std::env::current_exe().unwrap())
            .args(["the_form", "--exact", "--ignored", "--nocapture"])
            .env(FORM, "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(process.stdout.take().unwrap());
        let (tell, said) = mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                // The test runner has something to say too, on the same line.
                let line = line.rsplit("... ").next().unwrap_or("").to_string();
                let _ = tell.send(line);
            }
        });
        let mut form = Self {
            process,
            hwnd: 0,
            said,
        };
        form.hwnd = form.says("ready").parse().unwrap();
        form
    }

    /// Wait until the window says `word`, and return what comes after it.
    fn says(&self, word: &str) -> String {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let line = self
                .said
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("the window did not say '{word}'"));
            if let Some(rest) = line.strip_prefix(word) {
                return rest.trim().to_string();
            }
        }
    }

    /// Ask it to do something, see the messages in [`form`].
    fn ask(&self, what: u32, how: usize) {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        let hwnd = HWND(self.hwnd as _);
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                hwnd,
                what,
                WPARAM(how),
                LPARAM(0),
            )
            .unwrap();
        }
    }

    /// Whether it has said `word` since it was last listened to.
    fn has_said(&self, word: &str) -> bool {
        self.said.try_iter().any(|line| line.starts_with(word))
    }

    /// Forget what it has said so far.
    fn hush(&self) {
        while self.said.try_recv().is_ok() {}
    }
}

impl Drop for Form {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The tools of a server, for one test at a time.
struct Tools {
    runtime: Arc<RuntimeState>,
    registry: Arc<ToolRegistry>,
    form: Form,
    _turn: MutexGuard<'static, ()>,
}

fn tools(may_touch: bool) -> Tools {
    static TURN: Mutex<()> = Mutex::new(());
    static GUARDS: OnceLock<(Arc<RuntimeState>, DesktopGuardHandle)> = OnceLock::new();
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    init_dpi_awareness();
    let runtime = if may_touch {
        let (runtime, _) = GUARDS.get_or_init(|| {
            let runtime = RuntimeState::new(IsolationMode::Host);
            let config = ControlGuardConfig {
                enable_global_hotkey: false,
                ..ControlGuardConfig::default()
            };
            let guards = DesktopGuardHandle::start(Arc::clone(&runtime), config);
            (runtime, guards)
        });
        Arc::clone(runtime)
    } else {
        RuntimeState::new(IsolationMode::Host)
    };
    runtime.set_look_only(!may_touch);
    let cfg = AppConfig::default();
    let policy = Arc::new(PolicyEngine::from_default());
    let isolation = IsolationManager::new(cfg.clone(), Arc::clone(&runtime), Arc::clone(&policy));
    let registry = ToolRegistry::new(
        cfg,
        Arc::clone(&runtime),
        policy,
        ApprovalBroker::new(Arc::clone(&runtime)),
        isolation,
        ShellManager::new(),
    );
    Tools {
        runtime,
        registry,
        form: Form::open(),
        _turn: turn,
    }
}

impl Tools {
    /// Call the unified tool on the window; what it says, and how long it took.
    async fn call(&self, mut args: Value) -> (Value, String, f64) {
        let hwnd = args.as_object_mut().unwrap().entry("hwnd");
        hwnd.or_insert(json!(self.form.hwnd));
        let started = Instant::now();
        let answer = self.registry.call("deskuse", args.clone()).await;
        let took = started.elapsed().as_secs_f64() * 1_000.0;
        let texts = answer["content"].as_array().unwrap();
        let text = texts
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<String>();
        println!(
            "{:>7.1} ms  {}{}",
            took,
            args["action"].as_str().unwrap(),
            if answer["isError"] == true {
                "  (error)"
            } else {
                ""
            }
        );
        (answer, text, took)
    }

    /// The JSON in an answer that has to be a success.
    async fn ok(&self, args: Value) -> Value {
        let (answer, text, _) = self.call(args.clone()).await;
        assert_eq!(answer["isError"], false, "{args}: {text}");
        json_in(&text)
    }

    /// The text of an answer that has to be a failure.
    async fn fails(&self, args: Value) -> String {
        let (answer, text, _) = self.call(args.clone()).await;
        assert_eq!(answer["isError"], true, "{args}: {text}");
        text
    }
}

/// The JSON between the marks that say whose words it is.
fn json_in(text: &str) -> Value {
    let from = text.find('{').unwrap();
    let mut all = serde_json::Deserializer::from_str(&text[from..]).into_iter::<Value>();
    all.next().unwrap().unwrap()
}

fn names(found: &Value) -> Vec<&str> {
    let all = found["elements"].as_array().unwrap();
    all.iter().map(|el| el["name"].as_str().unwrap()).collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_controls_are_found_by_name_kind_and_neighbour() {
    let tools = tools(false);
    let find = |args: Value| {
        let mut args = args;
        args["action"] = json!("find");
        tools.ok(args)
    };
    let twins = find(json!({"find": "delete"})).await;
    assert_eq!(twins["found"], 2, "{twins}");
    let near = find(json!({"find": "delete", "near": "invoice 42"})).await;
    assert_eq!(near["elements"][0]["bbox"], twins["elements"][1]["bbox"]);
    let save = find(json!({"find": "save"})).await;
    assert_eq!(names(&save), ["Save", "Save as..."], "{save}");
    let menu = find(json!({"find": "file", "role": "menuitem"})).await;
    assert_eq!(names(&menu), ["File"], "{menu}");
    // A label in front of a field is its name.
    let field = find(json!({"find": "your name", "role": "field"})).await;
    assert_eq!(field["elements"][0]["type"], "Edit", "{field}");
    assert_eq!(field["elements"][0]["value"], "nobody");
    // The password field is there, but not what is in it.
    let secret = find(json!({"find": "password", "role": "field"})).await;
    assert_eq!(names(&secret), ["Password"], "{secret}");
    assert_eq!(secret["elements"][0].get("value"), None, "{secret}");
    let nothing = find(json!({"find": "no such thing"})).await;
    assert_eq!(nothing["found"], 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_something_out_of_sight_is_scrolled_into_view() {
    let tools = tools(false);
    let find = json!({"action": "find", "find": "entry 90", "exact": true});
    assert_eq!(tools.ok(find.clone()).await["found"], 0);
    let hwnd = tools.form.hwnd;
    let revealed = uia_scroll_into_view(hwnd, "Entry 90", Duration::from_secs(1), |hidden| {
        hidden.iter().position(|el| el.name == "Entry 90")
    });
    assert_eq!(revealed.unwrap().control.unwrap().name, "Entry 90");
    assert_eq!(tools.ok(find).await["found"], 1);
    let missing = uia_scroll_into_view(hwnd, "Entry 900", Duration::from_secs(1), |_| Some(0));
    let missing = missing.unwrap();
    assert_eq!((missing.control, missing.looked_through.len()), (None, 1));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_waiting_ends_with_what_was_waited_for() {
    let tools = tools(false);
    let there = json!({"action": "wait", "find": "Nothing yet", "return_screenshot": false});
    assert_eq!(tools.ok(there).await["matched"], true);
    let gone = json!({
        "action": "wait", "find": "no such thing", "gone": true, "return_screenshot": false
    });
    assert_eq!(tools.ok(gone).await["matched"], true);
    let late = json!({"action": "wait", "find": "no such thing", "timeout_ms": 700});
    let (answer, why, took) = tools.call(late).await;
    assert_eq!(answer["isError"], true);
    assert!(
        why.contains("TIMEOUT") && why.contains("nothing says 'no such thing'"),
        "{why}"
    );
    assert!((650.0..2_500.0).contains(&took), "{took}");
    let title = json!({
        "action": "wait", "wait_for_window_title": "test form for", "return_screenshot": false
    });
    assert_eq!(tools.ok(title).await["hwnd"], tools.form.hwnd);
}

/// A dialog with a sensitive title was hidden in every picture, but `find` and `read` on the
/// window it belongs to told what is in it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_a_sensitive_dialog_is_not_told_about() {
    let tools = tools(false);
    tools.form.ask(form::OPEN_DIALOG, 0);
    let dialog = tools.form.says("dialog");
    let (dialog, field) = dialog.split_once(' ').unwrap();
    let handle = |s: &str| json!(s.parse::<isize>().unwrap());

    let through_the_window = json!({"action": "find", "find": "correct horse"});
    assert_eq!(tools.ok(through_the_window).await["found"], 0);
    let fields = json!({"action": "find", "find": "o", "role": "field"});
    let fields = tools.ok(fields).await;
    assert!(!fields.to_string().contains("battery"), "{fields}");
    let whole = tools.fails(json!({"action": "read"})).await;
    assert!(
        whole.contains("POLICY_DENIED") && !whole.contains("battery"),
        "{whole}"
    );
    // Not by the handle of the dialog either, nor by that of the field in it.
    for hwnd in [handle(dialog), handle(field)] {
        for action in [
            json!({"action": "find", "find": "correct"}),
            json!({"action": "read"}),
            json!({"action": "wait", "find": "correct", "timeout_ms": 500}),
        ] {
            let mut action = action;
            action["hwnd"] = hwnd.clone();
            let why = tools.fails(action).await;
            assert!(
                why.contains("POLICY_DENIED") && !why.contains("battery"),
                "{why}"
            );
        }
    }
}

/// The program is busy and does not answer. That a button cannot be found then does not mean
/// that it is gone.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_a_program_that_hangs_has_not_finished() {
    let tools = tools(false);
    let gone = |ms: u64| {
        json!({
            "action": "wait", "find": "Start", "role": "button", "gone": true,
            "timeout_ms": ms, "return_screenshot": false
        })
    };
    tools.form.ask(form::HANG, 6_000);
    tools.form.says("hangs");
    let why = tools.fails(gone(2_000)).await;
    assert!(
        why.contains("TIMEOUT") && why.contains("did not answer"),
        "{why}"
    );
    // It answers again, and the button is there.
    let found =
        json!({"action": "wait", "find": "Start", "timeout_ms": 9_000, "return_screenshot": false});
    assert_eq!(tools.ok(found).await["matched"], true);
    let why = tools.fails(gone(600)).await;
    assert!(
        why.contains("'Start' (Button/SplitButton) is still there"),
        "{why}"
    );
}

/// Nothing had looked at the screen for a while, so the connection to it had to be opened
/// first. Waiting for a change gave up at once then.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_waiting_for_a_change_does_not_give_up_early() {
    let tools = tools(false);
    let still = json!({
        "action": "wait", "until": "change", "timeout_ms": 1_500, "return_screenshot": false
    });
    let (answer, text, took) = tools.call(still).await;
    // The window lies behind others. Either something in its place changed, or the time is up.
    if answer["isError"] == true {
        assert!(text.contains("TIMEOUT"), "{text}");
        assert!(took >= 1_400.0, "gave up after {took:.0} ms");
    }
}

/// What belongs to the person while the AI works behind their window: which one is in front, and
/// where the pointer is.
fn theirs() -> (isize, (i32, i32)) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow};
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
        (GetForegroundWindow().0 as isize, (at.x, at.y))
    }
}

/// The program hears the same as from a menu that a person opens, but nothing of it is seen,
/// and the window stays where it is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_an_entry_of_a_menu_is_chosen_by_its_way() {
    let tools = tools(true);
    let before = theirs();
    let menu = |way: &str| json!({"action": "click", "menu": way, "background": true});
    let done = tools.ok(menu("File > Export as PDF")).await;
    assert_eq!(done["hit"]["name"], "File > Export as PDF", "{done}");
    // In this order: Windows does it in the same one.
    let heard: Vec<String> = (0..3).map(|_| tools.form.says("")).collect();
    assert_eq!(heard, ["menu opens", "menu closes", "command 202"]);

    // Several menus deep, with a name the program writes only when it is asked, and without
    // what only decorates it.
    tools.ok(menu("file > recent > ledger & plans")).await;
    assert_eq!(tools.form.says("command"), form::RECENT.to_string());

    let inside = tools.ok(menu("File")).await;
    let entries = json!([
        "New",
        "Open... (Ctrl+O)",
        "Export as PDF",
        "Undo (Ctrl+Z) [gray]",
        "Word wrap [on]",
        "Recent >"
    ]);
    assert_eq!(inside["entries"], entries, "{inside}");
    // They are taken as they are listed.
    tools.ok(menu("File > Open... (Ctrl+O)")).await;
    assert_eq!(tools.form.says("command"), "201");
    let recent = tools.ok(menu("File > Recent >")).await;
    assert_eq!(recent["entries"], json!(["Ledger & plans.xlsx"]));
    tools.form.hush();
    let gray = tools.fails(menu("File > Undo")).await;
    assert!(gray.contains("gray"), "{gray}");
    let missing = tools.fails(menu("File > Print")).await;
    assert!(missing.contains("Export as PDF; Undo"), "{missing}");
    // "New" is a part of no other word here, and "or" of nothing that anybody would call so.
    let part = tools.fails(menu("File > or")).await;
    assert!(part.contains("ELEMENT_NOT_FOUND"), "{part}");
    assert!(!tools.form.has_said("command"));

    // Who looks for it on the screen is told where it is.
    let found = tools.ok(json!({"action": "find", "find": "export as pdf"}));
    assert_eq!(found.await["in_menus"], json!(["File > Export as PDF"]));
    let click = json!({"action": "click", "find": "export", "background": true});
    let why = tools.fails(click).await;
    assert!(why.contains("File > Export as PDF"), "{why}");
    assert_eq!(theirs(), before);
}

/// The window lies under all others. Everything in it is used, and nothing of the person's
/// moves.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_the_ai_works_behind_the_persons_window() {
    let tools = tools(true);
    let before = theirs();
    let behind = |action: &str, more: Value| {
        let mut args = json!({ "action": action, "background": true });
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        args
    };
    let field = async || {
        let found = tools
            .ok(json!({"action": "find", "find": "your name", "role": "field"}))
            .await;
        found["elements"][0]["value"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };

    let seen = tools.ok(behind("observe", json!({}))).await;
    assert_eq!(
        seen["active_window"]["title"], "Test form for tools",
        "{seen}"
    );
    let numbers = seen["elements"].as_array().unwrap();
    let number = |name: &str| {
        let el = numbers.iter().find(|el| el["name"] == name);
        el.unwrap_or_else(|| panic!("no {name} in {seen}"))["id"].clone()
    };

    // A button: by its name, by its number, and by a point of the picture.
    let done = tools
        .ok(behind("click", json!({"find": "Save", "exact": true})))
        .await;
    println!("{done}");
    assert_eq!(tools.form.says("command"), "106");
    assert_eq!(done["window"]["title"], "Test form for tools", "{done}");
    assert_eq!(
        done.get("foreground_window"),
        None,
        "that is the person's: {done}"
    );
    tools
        .ok(behind("click", json!({"element_id": number("Save as...")})))
        .await;
    assert_eq!(tools.form.says("command"), "105");
    let place = &numbers.iter().find(|el| el["name"] == "Start").unwrap()["bbox"];
    let middle =
        |a: usize, b: usize| (place[a].as_f64().unwrap() + place[b].as_f64().unwrap()) / 2.0;
    let point = json!({
        "x": middle(0, 2), "y": middle(1, 3), "observation_id": seen["observation_id"]
    });
    tools.ok(behind("click", point)).await;
    assert_eq!(tools.form.says("command"), "110");
    // What it brings is waited for, as in front.
    tools
        .ok(json!({"action": "wait", "find": "Finished at last", "background": true}))
        .await;

    // Text is added at the end, or takes the place of what is there.
    let name = json!({"find": "your name", "role": "field"});
    let with = |more: Value| {
        let mut args = name.clone();
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        behind("type", args)
    };
    tools
        .ok(with(json!({"text": "Ada", "clear_first": true})))
        .await;
    assert_eq!(field().await, "Ada");
    let typed = tools.ok(with(json!({"text": " Lovelace \u{65e5}"}))).await;
    println!("{typed}");
    assert_eq!(field().await, "Ada Lovelace \u{65e5}");
    assert_eq!(typed["screen"]["changed"], true, "{typed}");
    let secret = json!({"find": "password", "role": "field", "text": "x"});
    let refused = tools.fails(behind("type", secret)).await;
    assert!(refused.contains("POLICY_DENIED"), "{refused}");

    // A check box, and an entry of a list that is told about it.
    tools
        .ok(behind("click", json!({"find": "Remember me"})))
        .await;
    assert_eq!(tools.form.says("command"), "107");
    let done = tools
        .ok(behind("click", json!({"find": "Entry 3", "exact": true})))
        .await;
    println!("{done}");
    assert_eq!(tools.form.says("chosen"), "2");
    let entry = |n: usize| json!({"action": "find", "find": format!("Entry {n}"), "exact": true});
    let visible = async |n: usize| tools.ok(entry(n)).await["found"] == 1;
    assert!(visible(1).await && !visible(40).await);
    let list = json!({"find": "Entry 3", "exact": true, "direction": "down"});
    let list = list.as_object().unwrap().clone();
    // The wheel goes to what is under the point, so the entry is only a place here.
    let place = tools.ok(entry(3)).await["elements"][0]["bbox"].clone();
    drop(list);
    let at = |a: usize, b: usize| (place[a].as_f64().unwrap() + place[b].as_f64().unwrap()) / 2.0;
    let turn = json!({"x": at(0, 2), "y": at(1, 3), "amount": 5});
    let turned = tools.ok(behind("scroll", turn)).await;
    println!("{turned}");
    assert!(!visible(1).await, "{turned}");
    // Until something is in view.
    tools
        .ok(behind("scroll", json!({"find": "Entry 80"})))
        .await;
    assert!(visible(80).await);

    // The words that no control knows about are read from the window itself.
    let read = tools
        .ok(json!({"action": "find", "find": "painted settings", "background": true}))
        .await;
    assert_eq!(read["found"], 1, "{read}");
    tools.form.hush();
    tools
        .ok(behind("click", json!({"find": "painted settings"})))
        .await;
    tools.form.says("down");

    // Several steps with one picture at the end.
    tools.form.hush();
    let steps = json!({"steps": [
        {"action": "type", "find": "your name", "role": "field", "text": "Grace", "clear_first": true},
        {"action": "click", "find": "Save", "exact": true},
        {"action": "hotkey", "keys": ["ctrl", "a"]}
    ]});
    let all = tools.ok(behind("batch", steps)).await;
    assert_eq!(all["completed_steps"], 3, "{all}");
    assert_eq!(tools.form.says("command"), "106");
    assert_eq!(field().await, "Grace");

    // What only the real mouse can do is refused before anything happens.
    for (action, more) in [
        ("click", json!({"find": "Save", "button": "right"})),
        ("click", json!({"find": "File", "role": "menuitem"})),
        ("move", json!({"find": "Save"})),
        (
            "drag",
            json!({"start_find": "Entry 80", "end_find": "Save"}),
        ),
    ] {
        let why = tools.fails(behind(action, more)).await;
        assert!(
            why.contains("NOT_SUPPORTED") && why.contains("background=false"),
            "{why}"
        );
    }
    assert_eq!(
        theirs(),
        before,
        "the front window and the pointer are the person's"
    );
}

/// The program comes forward by itself a moment after the click, as many do when they open
/// something. Whatever the server does then, the person has their window back at once.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_the_front_goes_back_to_the_person() {
    let tools = tools(true);
    let (before, _) = theirs();
    let click = |more: Value| {
        let mut args = json!({"action": "click", "find": "Come forward", "background": true});
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        args
    };
    let batch = |steps: Value| json!({"action": "batch", "steps": steps});
    let wait = json!({"action": "wait", "ms": 700});
    for call in [
        // Its effect is waited for; nobody waits; the call has a wait of its own.
        click(json!({})),
        click(json!({"return_screenshot": false})),
        click(json!({"wait_after_ms": 20})),
        // The next step looks at nothing, or works in the background, too.
        batch(json!([click(json!({})), wait])),
        batch(json!([click(json!({"wait_after_ms": 20})), {"action": "fs_list", "path": "C:\\"}])),
        batch(json!([
            click(json!({"wait_after_ms": 260})),
            {"action": "click", "find": "Save", "exact": true, "background": true}
        ])),
    ] {
        tools.form.hush();
        tools.ok(call.clone()).await;
        tools.form.says("is active");
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(theirs().0, before, "{call}");
    }
}

/// The same window, but this time a step has brought it to the front on purpose. It was pushed
/// back, and the keys of the next step went to the person's window.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "brings a window to the front on the real desktop"]
async fn a_window_that_was_called_to_the_front_stays_there() {
    let tools = tools(true);
    let steps = json!({"action": "batch", "steps": [
        {"action": "click", "find": "Save", "exact": true, "background": true},
        {"action": "wait", "ms": 100},
        {"action": "focus_window"},
        {"action": "wait", "ms": 400}
    ]});
    tools.ok(steps).await;
    assert_eq!(theirs().0, tools.form.hwnd);
    // Two calls directly after each other.
    let click = json!({
        "action": "click", "find": "Save", "exact": true, "background": true,
        "return_screenshot": false
    });
    tools.ok(click).await;
    tools.ok(json!({"action": "focus_window"})).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(theirs().0, tools.form.hwnd);
}

/// Only the step names the window, or says that it stays behind. The picture showed what the
/// person was doing, or there was none.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_a_batch_shows_the_window_its_last_step_worked_in() {
    let tools = tools(true);
    let title = "Test form for tools";
    let click = |more: Value| {
        let mut step = json!({"action": "click", "find": "Save", "exact": true});
        step["target_window"] = json!(title);
        step.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        step
    };
    let look = json!({"action": "find", "find": "Save", "target_window": title});
    let wait = json!({"action": "wait", "ms": 50});
    let all_behind = |steps: Value| json!({"background": true, "steps": steps});
    let says_so = click(json!({"background": true}));
    let shown = async |batch: Value| {
        let mut batch = batch;
        batch["action"] = json!("batch");
        // Else the helper names the window here.
        batch["hwnd"] = Value::Null;
        let (answer, text, _) = tools.call(batch.clone()).await;
        assert_eq!(answer["isError"], false, "{batch}: {text}");
        let about = json_in(&text);
        assert_eq!(about["window"]["title"], title, "{batch}: {about}");
        assert_eq!(about["background"], true, "{batch}: {about}");
        assert_eq!(about.get("foreground_window"), None, "{about}");
        let pictures = answer["content"].as_array().unwrap().iter();
        let pictures = pictures.filter(|part| part["type"] == "image");
        assert_eq!(pictures.count(), 1, "{batch}");
        let [left, top] = [0, 1].map(|n| about["capture_rect"][n].as_i64().unwrap());
        let near = |a: i64, b: i32| (a - i64::from(b)).abs() < 20;
        assert!(near(left, form::LEFT) && near(top, form::TOP), "{about}");
    };
    shown(json!({"steps": [says_so]})).await;
    shown(json!({"steps": [says_so, wait]})).await;
    // A step that only looks need not say that it stays behind.
    let read = json!({"action": "read", "find": "Save", "exact": true, "target_window": title});
    let comes = json!({"action": "wait", "find": "Save", "target_window": title});
    for looks in [&look, &read, &comes] {
        shown(json!({"steps": [says_so, looks]})).await;
    }
    shown(all_behind(json!([click(json!({}))]))).await;
    shown(all_behind(json!([click(json!({})), look]))).await;
    tools.runtime.set_prefers_background(true);
    shown(json!({"steps": [click(json!({}))]})).await;
    shown(json!({"steps": [click(json!({})), wait, look]})).await;
    tools.runtime.set_prefers_background(false);
}

/// With the setting, a call that names a window leaves it where it is without being asked to,
/// and says so. One that takes the real mouse is not refused for that.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "shows a window on the real desktop"]
async fn quietly_windows_stay_behind_when_the_person_prefers_it() {
    let tools = tools(true);
    let before = theirs();
    tools.runtime.set_prefers_background(true);
    let seen = tools.ok(json!({"action": "observe"})).await;
    assert_eq!(seen["background"], true, "{seen}");
    let done = tools
        .ok(json!({"action": "click", "find": "Save", "exact": true}))
        .await;
    assert_eq!(done["background"], true, "{done}");
    assert_eq!(tools.form.says("command"), "106");
    let steps = json!({"action": "batch", "steps": [
        {"action": "type", "find": "your name", "role": "field", "text": "Ada", "clear_first": true},
        {"action": "click", "find": "Save", "exact": true}
    ]});
    let all = tools.ok(steps).await;
    assert_eq!(all["window"]["title"], "Test form for tools", "{all}");
    assert_eq!(tools.form.says("command"), "106");
    let read = tools
        .ok(json!({"action": "find", "find": "your name", "role": "field"}))
        .await;
    assert_eq!(read["elements"][0]["value"], "Ada", "{read}");
    // What changes there is seen there, whatever happens on the screen.
    let start =
        json!({"action": "click", "find": "Start", "exact": true, "return_screenshot": false});
    tools.ok(start).await;
    let change = json!({"action": "wait", "until": "change", "timeout_ms": 3_000});
    let changed = tools.ok(change).await;
    assert!(changed["waited_ms"].as_u64().unwrap() < 1_500, "{changed}");
    let rest = tools
        .ok(json!({"action": "wait", "until": "rest", "ms": 400}))
        .await;
    assert!(rest["waited_ms"].as_u64().unwrap() >= 400, "{rest}");
    let nothing = json!({"action": "wait", "until": "change", "timeout_ms": 500});
    assert!(tools.fails(nothing).await.contains("TIMEOUT"));
    tools.runtime.set_prefers_background(false);
    assert_eq!(theirs(), before);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the mouse and the keyboard of the real desktop"]
async fn controls_are_used_by_name() {
    let tools = tools(true);
    let form = &tools.form;
    let done = tools.ok(json!({"action": "click", "find": "save"})).await;
    assert_eq!(done["hit"]["name"], "Save", "{done}");
    assert_eq!(form.says("command"), "106");
    let near = json!({"action": "click", "find": "delete", "near": "invoice 42"});
    tools.ok(near).await;
    assert_eq!(form.says("command"), "102");
    let twins = tools
        .fails(json!({"action": "click", "find": "delete"}))
        .await;
    assert!(
        twins.contains("AMBIGUOUS") && twins.contains("nth=2"),
        "{twins}"
    );
    tools
        .ok(json!({"action": "click", "find": "delete", "nth": 1}))
        .await;
    assert_eq!(form.says("command"), "101");
    let nothing = tools
        .fails(json!({"action": "click", "find": "print"}))
        .await;
    assert!(nothing.contains("ELEMENT_NOT_FOUND"), "{nothing}");

    // Text: added at the end, or in place of what is there.
    let typed = |text: &str, clear: bool| json!({"action": "type", "find": "your name", "text": text, "clear_first": clear});
    tools.ok(typed(" at all", false)).await;
    let name = json!({"action": "find", "find": "your name", "role": "field"});
    let value = tools.ok(name.clone()).await;
    assert_eq!(value["elements"][0]["value"], "nobody at all", "{value}");
    tools.ok(typed("Ada \u{5f20}\u{4e09}", true)).await;
    let value = tools.ok(name).await;
    assert_eq!(value["elements"][0]["value"], "Ada \u{5f20}\u{4e09}");
    let secret = json!({"action": "type", "find": "password", "text": "x"});
    let refused = tools.fails(secret).await;
    assert!(!refused.contains("hunter2"), "{refused}");

    // The entry is far down in the list; the menu is not open yet.
    tools
        .ok(json!({"action": "click", "find": "entry 77", "exact": true}))
        .await;
    let steps = json!({"action": "batch", "steps": [
        {"action": "click", "find": "File", "role": "menuitem"},
        {"action": "click", "find": "Export as PDF"}
    ]});
    form.hush();
    tools.ok(steps).await;
    assert_eq!(form.says("command"), "202");
}

/// The next step names a button that cannot be used yet, and the one after it a text that is
/// not there yet. Both come 700 ms after the first click.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the mouse and the keyboard of the real desktop"]
async fn what_the_last_action_brings_is_waited_for() {
    let tools = tools(true);
    let steps = json!({"action": "batch", "steps": [
        {"action": "click", "find": "start"},
        {"action": "click", "find": "continue"},
        {"action": "read", "find": "finished at last"}
    ]});
    let done = tools.ok(steps).await;
    assert_eq!(done["completed_steps"], 3, "{done}");
    assert_eq!(tools.form.says("command"), "110");
    assert_eq!(tools.form.says("command"), "112");
    // Nothing more can come of it after a while, and the answer comes at once.
    tokio::time::sleep(Duration::from_millis(2_600)).await;
    let missing = json!({"action": "click", "find": "no such thing"});
    let (_, why, took) = tools.call(missing).await;
    assert!(why.contains("ELEMENT_NOT_FOUND"), "{why}");
    assert!(took < 1_500.0, "{took}");
}

/// The pointer is back over something else after every click, and Windows gives the wheel to
/// whatever is under it. A program scrolled that nobody had asked for. Right after this window had
/// come to the front, that was still the one before it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the mouse and the keyboard of the real desktop"]
async fn the_wheel_turns_in_the_window_that_was_named() {
    use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;
    let tools = tools(true);
    let turned =
        json!({"action": "scroll", "direction": "down", "amount": 2, "return_screenshot": false});
    for _ in 0..5 {
        // SAFETY: moves the pointer next to the window.
        unsafe { SetCursorPos(form::LEFT - 60, form::TOP + 40) }.unwrap();
        let done = tools.ok(turned.clone()).await;
        for _ in 0..2 {
            assert!(tools.form.says("wheel").starts_with('-'), "{done}");
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the mouse and the keyboard of the real desktop"]
async fn the_screen_is_waited_for_read_and_enlarged() {
    let tools = tools(true);
    let form = &tools.form;
    let steps = json!({"action": "batch", "steps": [
        {"action": "click", "find": "start"},
        {"action": "wait", "find": "finished"}
    ]});
    let (answer, text, took) = tools.call(steps).await;
    assert_eq!(answer["isError"], false, "{text}");
    form.says("finished");
    assert!((700.0..2_000.0).contains(&took), "{took}");

    // Words that no control knows about are read from the pixels, and hit.
    let done = tools
        .ok(json!({"action": "click", "find": "painted settings"}))
        .await;
    let down = form.says("down");
    let at: Vec<i32> = down.split(' ').map(|n| n.parse().unwrap()).collect();
    let place = form::PAINTED;
    assert!(
        at[0] > place.left + 100 && at[0] < place.right,
        "{down} {done}"
    );
    assert!(at[1] > place.top && at[1] < place.bottom, "{down}");

    let (_, text, _) = tools.call(json!({"action": "read"})).await;
    println!("{text}");
    let zoom = json!({"action": "zoom", "find": "remember me"});
    let (answer, text, _) = tools.call(zoom).await;
    assert_eq!(answer["content"][0]["type"], "image", "{text}");
    assert!(json_in(&text)["enlarged"].as_f64().unwrap() > 1.5, "{text}");
    // Coordinates in the enlarged picture lead to the control.
    let size = json_in(&text)["image_size"].clone();
    let (x, y) = (
        size[0].as_f64().unwrap() / 2.0,
        size[1].as_f64().unwrap() / 2.0,
    );
    let done = tools.ok(json!({"action": "click", "x": x, "y": y})).await;
    assert_eq!(done["hit"]["name"], "Remember me", "{done}");
    assert_eq!(form.says("command"), "107");
}
