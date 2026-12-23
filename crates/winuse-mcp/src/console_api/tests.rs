//! The console's API over real connections: a server on a free port and an HTTP client.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::routing::get;
use axum::Router;
use dashmap::DashMap;
use parking_lot::Mutex;
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use winuse_common::{
    ActionLogEntry, AppConfig, ApprovalDecisionKind, CaptureTimingMs, ControlGuardConfig,
    EngineState, IsolationMode, LiveAction, LiveCue, ObservationResult, PolicyAction, Rect,
    RiskLevel, RuntimeEvent, RuntimeState, UtcTimestamp, Word,
};
use winuse_isolation::IsolationManager;
use winuse_security::{ApprovalBroker, OAuthServer, PolicyEngine};
use winuse_sys::ShellManager;

use super::{events, ConsoleContext, LockedBy, SettingsStore};
use crate::clients::{Places, Start};
use crate::http_server::{local_routes, serve_http_listener_with_shutdown, HttpAppState};
use crate::protocol::McpDispatcher;
use crate::tools::ToolRegistry;

/// Long enough for a busy PC, short enough to notice that something never comes.
const PATIENCE: Duration = Duration::from_secs(10);

struct Rig {
    st: Arc<HttpAppState>,
    runtime: Arc<RuntimeState>,
    client: Client,
    base: String,
    stop: Arc<Notify>,
    server: JoinHandle<anyhow::Result<()>>,
    dir: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.server.abort();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Rig {
    async fn start() -> Self {
        Self::start_with(|_| {}, |settings, _| settings).await
    }

    /// `flags` are the options of the command line: they change the configuration after it was
    /// written to the file. `settings` is what the program does with the settings.
    async fn start_with(
        flags: impl FnOnce(&mut AppConfig),
        settings: impl FnOnce(SettingsStore, &Arc<RuntimeState>) -> SettingsStore,
    ) -> Self {
        // A random number in the name can look like personal data, which no recipe may contain.
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        let (process, n) = (std::process::id(), STARTED.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(format!("deskuse-console-{process}-{n}"));
        let _ = std::fs::remove_dir_all(&dir);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut cfg = AppConfig {
            data_dir: dir.to_string_lossy().into_owned(),
            ..AppConfig::default()
        };
        cfg.server.port = port;
        cfg.ensure_dirs().unwrap();
        cfg.save().unwrap();
        flags(&mut cfg);

        let runtime = RuntimeState::new(IsolationMode::Host);
        let policy = Arc::new(PolicyEngine::from_default());
        let approvals = ApprovalBroker::new(Arc::clone(&runtime));
        let tools = ToolRegistry::new(
            cfg.clone(),
            Arc::clone(&runtime),
            Arc::clone(&policy),
            Arc::clone(&approvals),
            IsolationManager::new(cfg.clone(), Arc::clone(&runtime), Arc::clone(&policy)),
            ShellManager::new(),
        );
        let oauth = OAuthServer::new(
            cfg.auth.clone(),
            cfg.oauth_store_path(),
            Arc::clone(&runtime),
        );
        let settings = settings(SettingsStore::new(&cfg), &runtime);
        // An AI client on a PC that does not exist.
        let home = dir.join("home");
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        let places = Places {
            home,
            roaming: dir.join("roaming"),
            ..Places::default()
        };
        let start = Start {
            command: r"C:\deskuse-under-test.exe".into(),
            args: vec!["serve".into(), "--stdio".into()],
            temporary: false,
        };
        let st = Arc::new(HttpAppState {
            cfg,
            runtime: Arc::clone(&runtime),
            policy,
            approvals,
            oauth,
            dispatcher: McpDispatcher::new(tools),
            sessions: DashMap::new(),
            tunnel: None,
            console: ConsoleContext::new(settings).with_clients(places, start),
        });
        let stop = Arc::new(Notify::new());
        let stopped = Arc::clone(&stop);
        let server = tokio::spawn(serve_http_listener_with_shutdown(
            listener,
            Arc::clone(&st),
            async move { stopped.notified().await },
        ));
        Self {
            st,
            runtime,
            client: Client::builder().no_proxy().build().unwrap(),
            base: format!("http://127.0.0.1:{port}"),
            stop,
            server,
            dir,
        }
    }

    /// A request without the console's key.
    fn stranger(&self, method: Method, path: &str) -> RequestBuilder {
        self.client.request(method, format!("{}{path}", self.base))
    }

    /// A request of the console page.
    fn page(&self, method: Method, path: &str) -> RequestBuilder {
        self.stranger(method, path)
            .header("Origin", &self.base)
            .header("Sec-Fetch-Site", "same-origin")
            .header("X-WinUse-Local", "1")
            .header("X-WinUse-Console-Token", self.runtime.console_token())
    }

    async fn get(&self, path: &str) -> Response {
        self.page(Method::GET, path).send().await.unwrap()
    }

    async fn json(&self, path: &str) -> Value {
        let res = self.get(path).await;
        assert_eq!(res.status(), StatusCode::OK, "{path}");
        res.json().await.unwrap()
    }

    async fn change(&self, changes: Value) -> Value {
        let body = json!({ "changes": changes });
        let res = self.page(Method::POST, "/api/local/settings").json(&body);
        let res = res.send().await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        res.json().await.unwrap()
    }

    /// One setting as the page gets it.
    async fn setting(&self, key: &str) -> Value {
        let settings = self.json("/api/local/settings").await;
        let fields = settings["fields"].as_array().unwrap();
        let field = fields.iter().find(|f| f["key"] == key);
        field.unwrap_or_else(|| panic!("no {key}")).clone()
    }

    fn file(&self) -> Value {
        let text = std::fs::read(self.dir.join("config.json")).unwrap();
        serde_json::from_slice(&text).unwrap()
    }

    async fn events(&self) -> Stream {
        Stream::new(self.get("/api/local/events").await)
    }
}

/// The page's side of an event stream.
struct Stream {
    res: Response,
    text: String,
    /// Number of the last message.
    last: u64,
}

#[derive(Debug)]
struct Received {
    event: String,
    data: Value,
}

impl Stream {
    fn new(res: Response) -> Self {
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()["content-type"], "text/event-stream");
        assert_eq!(res.headers()["cache-control"], "no-store");
        Self {
            res,
            text: String::new(),
            last: 0,
        }
    }

    /// The next block of lines, or `None` when the stream has ended.
    async fn block(&mut self) -> Option<String> {
        loop {
            if let Some((block, rest)) = self.text.split_once("\n\n") {
                let block = block.to_string();
                self.text = rest.to_string();
                return Some(block);
            }
            let more = timeout(PATIENCE, self.res.chunk())
                .await
                .expect("the stream must go on or end")
                .ok()??;
            self.text.push_str(std::str::from_utf8(&more).unwrap());
        }
    }

    async fn next(&mut self) -> Option<Received> {
        loop {
            let block = self.block().await?;
            if block.starts_with(':') {
                continue;
            }
            let field = |name: &str| {
                let line = block.lines().find_map(|line| line.strip_prefix(name));
                line.unwrap_or_else(|| panic!("no {name} in {block}"))
                    .trim_start()
            };
            self.last += 1;
            assert_eq!(field("id:"), self.last.to_string(), "no gap, no repeat");
            return Some(Received {
                event: field("event:").to_string(),
                data: serde_json::from_str(field("data:")).unwrap(),
            });
        }
    }

    /// The next message, which has to be an `event`.
    async fn expect(&mut self, event: &str) -> Value {
        let received = self.next().await.expect("the stream must not end");
        assert_eq!(received.event, event, "{received:?}");
        received.data
    }

    /// The next message that is an `event`, whatever comes before it.
    async fn wait_for(&mut self, event: &str) -> Value {
        loop {
            let received = self.next().await.expect("the stream must not end");
            if received.event == event {
                return received.data;
            }
        }
    }
}

fn entry(id: u64, action: &str) -> ActionLogEntry {
    ActionLogEntry {
        id,
        action: Some(action.to_string()),
        elapsed_ms: 12.5,
        ..ActionLogEntry::event("deskuse", format!("did {action}"), RiskLevel::L1Low)
    }
}

fn picture(id: &str) -> Arc<ObservationResult> {
    Arc::new(ObservationResult {
        observation_id: id.to_string(),
        timestamp: UtcTimestamp::now(),
        mode: IsolationMode::Host,
        target_hwnd: None,
        active_window: None,
        capture_rect: Rect::new(-1920, 0, 0, 1080),
        image_width: 1280,
        image_height: 720,
        scale_x: 1.5,
        scale_y: 1.5,
        mime_type: "image/jpeg".into(),
        image_bytes: format!("picture {id}").into_bytes(),
        elements: Vec::new(),
        redacted_regions: 0,
        ocr_used: false,
        timing_ms: CaptureTimingMs {
            total_ms: 41.5,
            ..Default::default()
        },
    })
}

/// The guard names every route of this API, so that a command which only holds the path (the
/// host put together at run time) is refused in a shell, in a terminal it is typed into, and
/// in the clipboard. A route that is added without it is a way for the AI to the console.
#[test]
fn the_shell_guard_covers_every_route_of_the_local_api() {
    let routes = local_routes();
    let engine = PolicyEngine::from_default();
    assert!(routes.paths().len() >= 17, "{:?}", routes.paths());
    for path in routes.paths() {
        assert!(path.starts_with("/api/local/"), "{path}");
        let path = path.replace(['{', '}'], "");
        for command in [
            format!("Invoke-RestMethod ($base + '{path}')"),
            format!("curl.exe -s \"$env:HOST_AND_PORT{path}\""),
        ] {
            let decision = engine.evaluate_shell_command(&command);
            assert_eq!(decision.action, PolicyAction::Deny, "{command}");
            // This one goes by the list of routes alone.
            let decision = engine.evaluate_clipboard_write(&command);
            assert_eq!(
                decision.action,
                PolicyAction::Deny,
                "add the route to the guard in winuse-security/src/policy.rs: {command}"
            );
        }
    }
    // The list is complete, because the router gets these routes from it and from nowhere else.
    let source = include_str!("../http_server.rs");
    let code = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
    let list = code.find("fn local_routes()").unwrap();
    let list_end = list + code[list..].find("\n}\n").unwrap();
    let elsewhere = format!("{}{}", &code[..list], &code[list_end..]);
    assert!(!elsewhere.contains("\"/api/local"), "use local_routes()");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_stream_begins_with_the_status_and_tells_what_happens_in_order() {
    let rig = Rig::start().await;
    let rt = &rig.runtime;
    let mut stream = rig.events().await;

    let first = stream.expect("snapshot").await;
    let status = &first["status"];
    assert_eq!(status["runtime"]["state"], "ready");
    assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        (&status["frames"], &status["running"]),
        (&json!([]), &json!([]))
    );

    let batch = rt.begin_action("batch", None, None);
    let id = rt.begin_action("click", Some("Notes".into()), Some(batch));
    rt.cue(LiveCue::Aim {
        action: LiveAction::Click,
        point: Some((10, 20)),
        target: Some(Rect::new(0, 0, 30, 40)),
        name: Some("Save".into()),
        behind: false,
    });
    assert_eq!(
        stream.expect("started").await,
        json!({ "id": batch, "action": "batch" })
    );
    assert_eq!(
        stream.expect("started").await,
        json!({ "id": id, "batch": batch, "action": "click", "target": "Notes" })
    );
    // A page that is opened now is told the same by its first message.
    let running = &rig.json("/api/local/status").await["running"];
    assert_eq!(
        (&running[0]["id"], &running[1]["id"]),
        (&json!(batch), &json!(id))
    );
    assert_eq!(running[1]["target"], "Notes");
    assert!(running[1]["elapsed_ms"].is_u64());
    assert_eq!(
        stream.expect("cue").await,
        json!({
            "cue": "aim", "action": "click", "point": [10, 20],
            "target": { "left": 0, "top": 0, "right": 30, "bottom": 40 }, "name": "Save"
        })
    );
    rt.log_action(entry(id, "click"));
    let action = stream.expect("action").await;
    assert_eq!(action["id"], id);
    assert_eq!(action["action"], "click");
    assert_eq!(action["elapsed_ms"], 12.5);

    let seen = picture("obs-1");
    rt.record_visual_observation(Arc::clone(&seen));
    let frame = stream.expect("frame").await;
    assert_eq!(
        frame,
        json!({
            "observation_id": "obs-1", "image_size": [1280, 720],
            "capture_rect": [-1920, 0, 0, 1080], "elements": 0, "total_ms": 41.5,
            "mode": "host", "at": seen.timestamp.to_string()
        })
    );
    // The page needs no event for the pictures that were there before it was opened.
    rt.record_visual_observation(picture("obs-2"));
    stream.expect("frame").await;
    let status = rig.json("/api/local/status").await;
    assert_eq!(status["frames"][0], frame);
    assert_eq!(status["frames"][1]["observation_id"], "obs-2");

    // Every change of state comes twice: as a cue for the live view, and with its reason.
    rt.trigger_emergency_stop("panic button");
    let mut both = [stream.next().await.unwrap(), stream.next().await.unwrap()];
    both.sort_by(|a, b| a.event.cmp(&b.event));
    assert_eq!(both[0].data["cue"], "state");
    assert_eq!(both[1].event, "state");
    assert_eq!(
        both[1].data,
        json!({ "state": "emergency_stopped", "reason": "panic button" })
    );

    rt.emit(RuntimeEvent::TunnelUpdated {
        public_url: Some("https://my-pc.example.ts.net".into()),
        provider: "tsnet_embedded".into(),
    });
    assert_eq!(stream.expect("tunnel").await, json!({}));
    // The code itself stays in the status, which the page reads again.
    rt.rotate_pairing_code();
    assert_eq!(stream.expect("pairing").await, json!({}));

    let last = rt.begin_action("scroll", None, None);
    assert_eq!(stream.expect("started").await["id"], last);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_approval_is_announced_and_its_answer_too() {
    let rig = Rig::start().await;
    let mut stream = rig.events().await;
    stream.expect("snapshot").await;
    let broker = Arc::clone(&rig.st.approvals);
    let waiting = tokio::spawn(async move {
        broker
            .request_approval(
                "shell_start",
                "run: Remove-Item x",
                "cleanup",
                "high_risk_shell_command",
                "system",
                "",
                Some("shell:mutating".into()),
                30,
                Some("cGljdHVyZQ==".into()),
            )
            .await
    });
    let asked = stream.wait_for("approval").await;
    assert_eq!(asked["ticket"]["summary"], "run: Remove-Item x");
    assert!(asked["ticket"].get("preview_image_b64").is_none());
    let ticket_id = asked["ticket"]["ticket_id"].as_str().unwrap().to_string();

    let answer = ApprovalDecisionKind::Deny;
    assert!(rig
        .st
        .approvals
        .resolve(&ticket_id, answer, Some("not that one".into()), 600));
    assert_eq!(
        stream.wait_for("approval").await,
        json!({ "ticket_id": ticket_id, "decision": "deny" })
    );
    assert!(waiting.await.unwrap().is_err());
}

/// A click of this server's own may have hit the button. Nothing is allowed by it, and the
/// request goes on waiting for the person. The tray icon and the Windows dialog have the same
/// rule (security review S-01).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_right_after_the_servers_own_input_allows_nothing() {
    let rig = Rig::start().await;
    let mut stream = rig.events().await;
    stream.expect("snapshot").await;
    let ask = |summary: &'static str| {
        let broker = Arc::clone(&rig.st.approvals);
        tokio::spawn(async move {
            broker
                .request_approval(
                    "shell_start",
                    summary,
                    "",
                    "rule",
                    "system",
                    "",
                    None,
                    30,
                    None,
                )
                .await
        })
    };
    let answer = |ticket: String, decision: &'static str| {
        rig.page(Method::POST, &format!("/api/local/approvals/{ticket}"))
            .json(&json!({ "decision": decision }))
            .send()
    };
    let first = ask("one");
    let asked = stream.wait_for("approval").await;
    let ticket = asked["ticket"]["ticket_id"].as_str().unwrap().to_string();

    drop(rig.runtime.enter_own_input());
    for decision in ["approve_once", "approve_session"] {
        let res = answer(ticket.clone(), decision).await.unwrap();
        let said: Value = res.json().await.unwrap();
        assert_eq!(
            (&said["ok"], &said["refused"]),
            (&json!(false), &json!("own_input"))
        );
    }
    assert_eq!(rig.st.approvals.list_pending().len(), 1, "it still waits");
    let res = answer(ticket, "deny").await.unwrap();
    assert_eq!(res.json::<Value>().await.unwrap()["ok"], true);
    assert!(first.await.unwrap().is_err());

    // The same for giving control back.
    rig.runtime.trigger_emergency_stop("test");
    let resume = || rig.page(Method::POST, "/api/local/control/resume").send();
    let said: Value = resume().await.unwrap().json().await.unwrap();
    assert_eq!(said["refused"], "own_input");
    assert_eq!(rig.runtime.state(), EngineState::EmergencyStopped);

    // A hand on the mouse after it: there is a person.
    tokio::time::sleep(Duration::from_millis(5)).await;
    rig.runtime.record_human_input_timestamp();
    let said: Value = resume().await.unwrap().json().await.unwrap();
    assert_eq!(
        (&said["ok"], &said["state"]),
        (&json!(true), &json!("ready"))
    );

    // Taking control is possible at any time. Ending the takeover is a resume.
    drop(rig.runtime.enter_own_input());
    let takeover = |active: bool| {
        rig.page(Method::POST, "/api/local/control/takeover")
            .json(&json!({ "active": active }))
            .send()
    };
    let said: Value = takeover(true).await.unwrap().json().await.unwrap();
    assert_eq!(said["ok"], true);
    let said: Value = takeover(false).await.unwrap().json().await.unwrap();
    assert_eq!(said["refused"], "own_input");
    assert_eq!(rig.runtime.state(), EngineState::HumanTakeover);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_told_to_anyone_without_the_key() {
    let rig = Rig::start().await;
    rig.runtime.record_visual_observation(picture("obs-1"));
    for path in [
        "/api/local/events",
        "/api/local/frames/obs-1",
        "/api/local/actions",
        "/api/local/settings",
        "/api/local/diagnostics",
        "/api/local/grants",
    ] {
        let stranger = rig.stranger(Method::GET, path);
        assert_eq!(stranger.send().await.unwrap().status(), 403, "{path}");
        let guess = rig
            .stranger(Method::GET, path)
            .header("X-WinUse-Console-Token", "guess");
        assert_eq!(guess.send().await.unwrap().status(), 403, "{path}");
        // The key of a page does not help another website, nor a request through a tunnel.
        let other_site = rig
            .stranger(Method::GET, path)
            .header("X-WinUse-Console-Token", rig.runtime.console_token())
            .header("Origin", "https://example.com");
        assert_eq!(other_site.send().await.unwrap().status(), 403, "{path}");
        let tunnel = rig
            .page(Method::GET, path)
            .header("X-Forwarded-For", "203.0.113.7");
        assert_eq!(tunnel.send().await.unwrap().status(), 403, "{path}");
    }
}

/// The same for everything that changes something. Taking a grant back is on this list because
/// it is the one that a check could be left out of without anybody noticing: it only ever
/// narrows what the AI may do, but it is still not for everyone to do.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_changed_for_anyone_without_the_key() {
    let rig = Rig::start().await;
    grant(&rig, "shell:mutating").await;
    let file = rig.file();
    for (path, body) in [
        ("/api/local/grants/revoke", json!({ "all": true })),
        (
            "/api/local/settings",
            json!({ "changes": { "capture.jpeg_quality": 60 } }),
        ),
        ("/api/local/control/emergency-stop", json!({})),
        ("/api/local/control/takeover", json!({ "active": true })),
        ("/api/local/control/resume", json!({})),
        ("/api/local/pairing/rotate", json!({})),
        ("/api/local/approvals/x", json!({ "decision": "deny" })),
    ] {
        let marked = || {
            rig.stranger(Method::POST, path)
                .header("X-WinUse-Local", "1")
        };
        let guess = marked().header("X-WinUse-Console-Token", "guess");
        let other_site = marked()
            .header("X-WinUse-Console-Token", rig.runtime.console_token())
            .header("Origin", "https://example.com");
        let tunnel = rig
            .page(Method::POST, path)
            .header("X-Forwarded-For", "203.0.113.7");
        for request in [marked(), guess, other_site, tunnel] {
            let res = request.json(&body).send().await.unwrap();
            assert_eq!(res.status(), StatusCode::FORBIDDEN, "{path}");
        }
    }
    assert!(rig.st.approvals.has_active_session_grant("shell:mutating"));
    assert_eq!(rig.runtime.state(), EngineState::Ready);
    assert_eq!(rig.file(), file);
}

/// An open page used to be a request that ends by itself. A stream does not, and the server
/// waits for open responses when it shuts down.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shutdown_ends_the_streams_and_does_not_wait_for_them() {
    let mut rig = Rig::start().await;
    let mut streams = [rig.events().await, rig.events().await];
    for stream in &mut streams {
        stream.expect("snapshot").await;
    }
    let asked = Instant::now();
    rig.stop.notify_waiters();
    for stream in &mut streams {
        assert!(stream.next().await.is_none());
    }
    timeout(PATIENCE, &mut rig.server)
        .await
        .expect("the server must stop although pages were open")
        .unwrap()
        .unwrap();
    // The program gives up waiting after three seconds; this must not need it.
    assert!(asked.elapsed() < Duration::from_secs(2), "{asked:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stream_is_over_on_the_server_when_the_page_is_closed() {
    let rig = Rig::start().await;
    // A first request, so that the server is up and its routes hold the state.
    rig.json("/api/local/actions").await;
    let before = Arc::strong_count(&rig.st);
    let mut stream = rig.events().await;
    stream.expect("snapshot").await;
    assert!(Arc::strong_count(&rig.st) > before);
    drop(stream);
    let gone = async {
        while Arc::strong_count(&rig.st) > before {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, gone).await.expect("the stream must end");
}

/// A page that does not read (a laptop that sleeps, a debugger at a breakpoint) neither holds
/// up the server nor makes it keep everything the page has missed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_reader_gets_a_new_snapshot_instead_of_everything_it_missed() {
    const ACTIONS: u64 = 5000;
    let rig = Rig::start().await;
    let mut slow = rig.events().await;
    slow.expect("snapshot").await;
    for id in 1..=ACTIONS {
        // More than the connection buffers in between.
        rig.runtime.log_action(ActionLogEntry {
            detail: Some("x".repeat(4000)),
            ..entry(id, "click")
        });
    }
    let (mut snapshots, mut newest) = (0, 0);
    while newest < ACTIONS {
        let received = slow.next().await.unwrap();
        let action = if received.event == "snapshot" {
            snapshots += 1;
            let runtime = &received.data["status"]["runtime"];
            runtime["recent_actions"]
                .as_array()
                .unwrap()
                .last()
                .cloned()
        } else {
            Some(received.data)
        };
        // What happened while a snapshot was made can come once more after it.
        newest = newest.max(action.unwrap()["id"].as_u64().unwrap());
    }
    assert!(snapshots > 0, "events were dropped without a word");
    assert!(slow.last < ACTIONS, "everything was kept for the reader");
    // From there on it is live again.
    let id = rig.runtime.begin_action("scroll", None, None);
    assert_eq!(slow.wait_for("started").await["id"], id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quiet_stream_is_kept_open_with_comments() {
    let rig = Rig::start().await;
    let st = Arc::clone(&rig.st);
    let every = Duration::from_millis(30);
    let app = Router::new().route(
        "/quick",
        get(move || {
            let st = Arc::clone(&st);
            async move { events::respond(st, every) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await });
    let url = format!("http://{address}/quick");
    let mut stream = Stream {
        res: rig.client.get(url).send().await.unwrap(),
        text: String::new(),
        last: 1,
    };
    let asked = Instant::now();
    assert!(stream.block().await.unwrap().contains("event: snapshot"));
    for _ in 0..4 {
        let block = stream.block().await.unwrap();
        assert!(block.starts_with(':') && !block.contains("data"), "{block}");
    }
    assert!(asked.elapsed() >= every * 3);
    // Comments do not count as messages.
    let id = rig.runtime.begin_action("scroll", None, None);
    assert_eq!(stream.expect("started").await["id"], id);
    server.abort();
}

/// The seconds until the AI goes on start again with every movement of the mouse, so the page
/// is told the new end, and only then.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pause_says_when_it_ends_and_again_when_that_moves() {
    let rig = Rig::start().await;
    let rt = &rig.runtime;
    let whole = Duration::from_secs(60);
    rt.set_resume_after_idle(Some(whole));
    let mut stream = rig.events().await;
    stream.expect("snapshot").await;
    let session = rt.enter_control_session().unwrap();
    rt.notify_physical_human_input("physical mouse movement");
    drop(session);

    let left = |data: &Value| {
        assert_eq!(data["state"], "user_yielded");
        assert_eq!(data["reason"], "physical mouse movement");
        assert_eq!(data["resumes_after_ms"], 60_000);
        data["resumes_in_ms"].as_u64().unwrap()
    };
    let state = stream.wait_for("state").await;
    assert!((58_000..=60_000).contains(&left(&state)), "{state}");

    // Nothing is said while the person is still, and the new end once they move again.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    rt.record_human_input_timestamp();
    let moved = Instant::now();
    let state = stream.wait_for("state").await;
    let since = moved.elapsed().as_millis() as u64;
    assert!(left(&state) + since >= 59_900, "{state} after {since} ms");

    // A page that is opened in the middle of it learns the same from its snapshot.
    let status = rig.events().await.expect("snapshot").await["status"].clone();
    assert_eq!(status["resumes_after_ms"], 60_000);
    assert!(status["resumes_in_ms"].as_u64().unwrap() > 50_000);

    rt.clear_user_yield();
    let state = stream.wait_for("state").await;
    assert_eq!(state["state"], json!(EngineState::Ready));
    assert!(state.get("resumes_in_ms").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_is_served_by_its_id_as_long_as_it_is_kept() {
    let rig = Rig::start().await;
    for n in 0..25 {
        rig.runtime
            .record_visual_observation(picture(&format!("obs-{n}")));
    }
    let res = rig.get("/api/local/frames/obs-24").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "image/jpeg");
    assert_eq!(res.headers()["cache-control"], "no-store");
    assert_eq!(res.text().await.unwrap(), "picture obs-24");
    assert_eq!(
        rig.get("/api/local/frames/obs-1").await.status(),
        StatusCode::OK
    );
    for gone in ["obs-0", "obs-99", "%20"] {
        let res = rig.get(&format!("/api/local/frames/{gone}")).await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND, "{gone}");
    }
}

/// The first step of most people: a file they have never heard of. The console writes it, for a
/// person only, and only in the folders it was given.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_on_this_pc_is_connected_with_a_click() {
    let rig = Rig::start().await;
    let all = rig.json("/api/local/clients").await;
    assert!(!all["clients"].as_array().unwrap().is_empty(), "{all}");
    assert_eq!(all["temporary"], false);
    let cursor = |all: &Value| {
        let clients = all["clients"].as_array().unwrap().iter();
        let found = clients.clone().find(|c| c["id"] == "cursor").unwrap();
        found["state"].clone()
    };
    assert_eq!(cursor(&all), "not_added");
    let ask = |body: Value| {
        let connect = rig.page(Method::POST, "/api/local/clients/connect");
        connect.json(&body).send()
    };
    let click = async || -> Value {
        let done = ask(json!({"id": "cursor"})).await.unwrap();
        done.json().await.unwrap()
    };
    let done = click().await;
    assert_eq!(
        (&done["ok"], &done["problem"], cursor(&done)),
        (&json!(true), &json!(null), json!("added"))
    );
    let file = rig.dir.join(r"home\.cursor\mcp.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("deskuse-under-test.exe"), "{text}");

    // Another change is still running.
    std::fs::write(&file, "{}").unwrap();
    let running = rig.st.console.changing_client.lock().await;
    let done = click().await;
    assert_eq!(
        (&done["ok"], &done["problem"], cursor(&done)),
        (&json!(true), &json!("busy"), json!("not_added"))
    );
    drop(running);

    // A file that cannot be read stays as it is, and the page is told why.
    std::fs::write(&file, "{ // mine\n}").unwrap();
    let done = click().await;
    assert_eq!(
        (&done["ok"], &done["problem"], cursor(&done)),
        (&json!(true), &json!("by_hand"), json!("unreadable"))
    );
    let detail = done["detail"].as_str().unwrap();
    assert!(detail.contains("mcp.json was not changed"), "{detail}");
    let unknown = ask(json!({"id": "notepad"})).await.unwrap();
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);

    let bearer = rig.st.cfg.auth.local_bearer_token.clone();
    let foreign = rig
        .client
        .post(format!("{}/api/local/clients/connect", rig.base));
    let foreign = foreign.bearer_auth(bearer).json(&json!({"id": "cursor"}));
    assert_eq!(
        foreign.send().await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
}

/// What the AI has kept can be run by the person, without an AI, and it goes the way of any
/// batch: it is in the log, and it is refused while the AI may not act.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_person_runs_and_deletes_what_the_ai_has_kept() {
    let rig = Rig::start().await;
    let note = rig.dir.join("note.txt");
    let keep = json!({
        "action": "batch", "save_as": "Take a note", "return_screenshot": false,
        "values": {"what": "first"},
        "steps": [{"action": "fs_write", "path": note, "content": "{{what}}"}]
    });
    let kept = rig.st.dispatcher.tools().call("deskuse", keep).await;
    assert_eq!(kept["isError"], false, "{kept}");
    let recipes = rig.json("/api/local/recipes").await["recipes"].clone();
    assert_eq!(recipes[0]["name"], "Take a note");
    assert_eq!(recipes[0]["values"], json!(["what"]));
    assert_eq!(recipes[0]["steps"][0]["says"], "{{what}}");

    let run = || {
        let text = &recipes[0]["text"];
        let what = json!({"name": "Take a note", "text": text, "values": {"what": "second"}});
        rig.page(Method::POST, "/api/local/recipes/run").json(&what)
    };
    let mut stream = rig.events().await;
    assert!(stream.next().await.is_some(), "the snapshot");
    let answer: Value = run().send().await.unwrap().json().await.unwrap();
    assert_eq!(answer, json!({"ok": true}));
    // The page must not take it for the work of a client.
    let begun = stream.wait_for("started").await;
    assert_eq!(
        (&begun["action"], &begun["by_person"]),
        (&json!("batch"), &json!(true))
    );
    loop {
        let done = stream.wait_for("action").await;
        assert_eq!(done["by_person"], true, "{done}");
        if done["action"] == "batch" {
            assert_eq!(
                (&done["status"], &done["target"]),
                (&json!("ok"), &json!("Take a note"))
            );
            break;
        }
    }
    assert_eq!(std::fs::read_to_string(&note).unwrap(), "second");
    let log = rig.json("/api/local/actions").await["actions"].clone();
    let whose: Vec<bool> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["by_person"] == true)
        .collect();
    assert_eq!(whose, [true, true, false, false], "{log}");

    // Neither a program with the token on the disk nor a server that may not act runs it.
    let bearer = rig.st.cfg.auth.local_bearer_token.clone();
    let foreign = rig
        .client
        .post(format!("{}/api/local/recipes/run", rig.base));
    let foreign = foreign
        .bearer_auth(bearer)
        .json(&json!({"name": "Take a note", "text": ""}));
    assert_eq!(
        foreign.send().await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    rig.runtime.set_look_only(true);
    let answer: Value = run().send().await.unwrap().json().await.unwrap();
    assert_eq!(answer, json!({"ok": false, "refused": "LOOK_ONLY"}));
    rig.runtime.set_look_only(false);
    rig.runtime.trigger_emergency_stop("test");
    let answer: Value = run().send().await.unwrap().json().await.unwrap();
    assert_eq!(answer["refused"], "EMERGENCY_STOPPED");

    let delete = rig.page(Method::POST, "/api/local/recipes/delete");
    let delete = delete.json(&json!({"name": "take a NOTE"}));
    let answer: Value = delete.send().await.unwrap().json().await.unwrap();
    assert_eq!(answer, json!({"ok": true}));
    assert_eq!(rig.json("/api/local/recipes").await["recipes"], json!([]));
}

/// An agent on this PC can keep other steps under the same name while the person reads, and the
/// AI can write to the file. The person runs what they have read, or nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_what_the_person_has_read_is_run() {
    let rig = Rig::start().await;
    let folder = rig.dir.join("recipes");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("recipe-note.json");
    let note = |name: &str| rig.dir.join(name);
    let keep = |step: Value| {
        let recipe = json!({ "name": "Note", "steps": [step] });
        std::fs::write(&file, recipe.to_string()).unwrap();
        recipe.to_string()
    };
    let write = |to: &str| json!({"action": "fs_write", "path": note(to), "content": "{{what}}"});
    let run = |text: &str, values: Value| {
        let body = json!({"name": "Note", "text": text, "values": values});
        let run = rig.page(Method::POST, "/api/local/recipes/run").json(&body);
        async { run.send().await.unwrap().json::<Value>().await.unwrap() }
    };
    let refused = |why: &str| json!({"ok": false, "refused": why});
    let what = json!({"what": "x"});

    let read = keep(write("read.txt"));
    let listed = rig.json("/api/local/recipes").await;
    assert_eq!(listed["recipes"][0]["text"], read);
    let another = keep(write("another.txt"));
    assert_eq!(run(&read, what.clone()).await, refused("RECIPE_CHANGED"));
    // What cannot begin is said at once.
    assert_eq!(run(&another, json!({})).await, refused("INVALID_PARAMS"));
    let nested = keep(json!({"action": "batch", "steps": []}));
    assert_eq!(run(&nested, json!({})).await, refused("INVALID_PARAMS"));
    std::fs::remove_file(&file).unwrap();
    assert_eq!(run(&nested, json!({})).await, refused("RECIPE_CHANGED"));
    assert_eq!(rig.json("/api/local/actions").await["actions"], json!([]));

    // Between the comparison and the first step nothing is read a second time.
    let read = keep(write("read.txt"));
    let tools = rig.st.dispatcher.tools();
    let ready = tools.ready_recipe("note", &read, what).unwrap();
    keep(write("another.txt"));
    let done = tools.run_recipe(ready).await;
    assert_eq!(done["isError"], false, "{done}");
    assert_eq!(std::fs::read_to_string(note("read.txt")).unwrap(), "x");
    assert!(!note("another.txt").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_action_log_is_served_in_pages() {
    let rig = Rig::start().await;
    for id in 1..=230 {
        rig.runtime.log_action(entry(id, "click"));
    }
    let page = |answer: &Value| -> (Vec<u64>, bool) {
        let actions = answer["actions"].as_array().unwrap();
        (
            actions.iter().map(|a| a["id"].as_u64().unwrap()).collect(),
            answer["more"].as_bool().unwrap(),
        )
    };
    let (ids, more) = page(&rig.json("/api/local/actions").await);
    assert_eq!((ids.len(), ids[0], more), (50, 230, true));
    let (ids, more) = page(&rig.json("/api/local/actions?limit=9999").await);
    assert_eq!((ids.len(), ids[199], more), (200, 31, true));
    let (ids, more) = page(&rig.json("/api/local/actions?before=31&limit=200").await);
    assert_eq!((ids.len(), ids[0], ids[29], more), (30, 30, 1, false));
    let (ids, more) = page(&rig.json("/api/local/actions?before=1&limit=0").await);
    assert_eq!((ids.len(), more), (0, false));
    let nonsense = rig.get("/api/local/actions?before=newest").await;
    assert_eq!(nonsense.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_are_described_without_a_secret() {
    let rig = Rig::start().await;
    let res = rig.get("/api/local/settings").await;
    let text = res.text().await.unwrap();
    let auth = &rig.st.cfg.auth;
    for secret in [
        &auth.local_bearer_token,
        &auth.oauth_signing_secret,
        &auth.static_client_secret,
        &rig.st.cfg.isolation.guest_agent_token,
    ] {
        assert!(!text.contains(secret.as_str()));
    }
    let linger = rig.setting("control_guard.overlay.linger_sec").await;
    assert_eq!(
        linger,
        json!({
            "key": "control_guard.overlay.linger_sec", "group": "overlay", "kind": "int",
            "value": 12, "default": 12, "min": 1, "max": 600,
            // Nothing in this test puts a change in force, as it is without the guards.
            "live": false, "restart_pending": false
        })
    );
    let approvals = rig.setting("autonomous_mode").await;
    assert_eq!(
        (&approvals["kind"], &approvals["loosens"]),
        (&json!("bool"), &json!("on"))
    );
    let language = rig.setting("language").await;
    assert_eq!(language["choices"][0], "auto");
    let sites = rig.setting("system_tools.chrome_blocked_sites").await;
    assert_eq!(sites["kind"], "list");
}

/// What the overlay draws and the wait before control returns change in the running server.
/// Everything else is written and waits for the next start, and the page can see that it does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_is_written_and_applied_at_once_where_that_is_possible() {
    let applied: Arc<Mutex<Vec<ControlGuardConfig>>> = Arc::default();
    let seen = Arc::clone(&applied);
    let rig = Rig::start_with(
        |_| {},
        |settings, _| settings.applied_with(move |guards| seen.lock().push(guards.clone())),
    )
    .await;
    let before = rig.file();
    assert_eq!(
        rig.change(json!({
            "control_guard.overlay.pointer": false,
            "control_guard.resume_after_idle_sec": 30,
            "capture.jpeg_quality": 60,
            "system_tools.chrome_blocked_sites": ["Example.com"],
            // As it is already: nothing to restart for.
            "capture.enable_ocr_fallback": true
        }))
        .await,
        json!({
            "ok": true, "errors": {},
            "applied": [
                "capture.enable_ocr_fallback",
                "control_guard.overlay.pointer",
                "control_guard.resume_after_idle_sec"
            ],
            "restart_needed": ["capture.jpeg_quality", "system_tools.chrome_blocked_sites"]
        })
    );
    {
        let applied = applied.lock();
        assert_eq!(applied.len(), 1, "once for all of them");
        assert!(!applied[0].overlay.pointer);
        assert_eq!(applied[0].resume_after_idle_sec, 30);
    }

    // The file has the new values, and nothing else in it has changed.
    let mut expected = before;
    expected["control_guard"]["overlay"]["pointer"] = json!(false);
    expected["control_guard"]["resume_after_idle_sec"] = json!(30);
    expected["capture"]["jpeg_quality"] = json!(60);
    expected["system_tools"]["chrome_blocked_sites"] = json!(["example.com"]);
    assert_eq!(rig.file(), expected);

    let quality = rig.setting("capture.jpeg_quality").await;
    assert_eq!(
        (&quality["value"], &quality["live"]),
        (&json!(60), &json!(false))
    );
    assert_eq!(quality["restart_pending"], true);
    let pointer = rig.setting("control_guard.overlay.pointer").await;
    assert_eq!(
        (&pointer["value"], &pointer["live"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(pointer["restart_pending"], false);
    // Back to what is in force: the restart is not needed any more.
    let back = rig.change(json!({ "capture.jpeg_quality": 78 })).await;
    assert_eq!(back["applied"], json!(["capture.jpeg_quality"]));
    assert_eq!(applied.lock().len(), 1, "the guards had no part in it");
}

/// The person ticked "Look, but do not touch" while a comma was missing in config.json, and the
/// AI went on clicking without a word.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_ai_can_be_held_back_whatever_becomes_of_the_file() {
    const LOOK_ONLY: &str = "control_guard.look_only";
    let told: Arc<Mutex<Vec<Word>>> = Arc::default();
    let telling = Arc::clone(&told);
    let rig = Rig::start_with(
        |_| {},
        |settings, runtime| {
            let runtime = Arc::clone(runtime);
            settings
                .applied_with(move |guards| runtime.set_look_only(guards.look_only))
                .telling(move |word| telling.lock().push(word))
        },
    )
    .await;
    let path = rig.dir.join("config.json");
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, "{ \"capture\": ").unwrap();
    // And while the AI is clicking.
    let click = rig.runtime.enter_own_input();
    let answer = rig.change(json!({ LOOK_ONLY: true })).await;
    let why = answer["errors"][LOOK_ONLY].as_str().unwrap();
    assert!(why.contains("could not be saved"), "{why}");
    assert!(rig.runtime.is_look_only());
    assert_eq!(rig.setting(LOOK_ONLY).await["value"], true, "what is true");
    assert_eq!(told.lock().split_off(0), [Word::Settings, Word::LookOnly]);

    // To let it act again takes a person.
    let answer = rig.change(json!({ LOOK_ONLY: false })).await;
    assert_eq!(answer["ok"], false);
    assert!(rig.runtime.is_look_only());
    drop(click);
    tokio::time::sleep(Duration::from_millis(3)).await;
    rig.runtime.record_human_input_timestamp();
    std::fs::write(&path, good).unwrap();
    let answer = rig.change(json!({ LOOK_ONLY: false })).await;
    assert_eq!(answer["applied"], json!([LOOK_ONLY]));
    assert!(!rig.runtime.is_look_only());
    assert_eq!(told.lock().split_off(0), [Word::Settings]);
}

/// What the person changes in one console holds for the servers of all apps on this desktop.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_follows_what_another_one_has_written() {
    let applied: Arc<Mutex<Vec<ControlGuardConfig>>> = Arc::default();
    let seen = Arc::clone(&applied);
    let rig = Rig::start_with(
        |_| {},
        |settings, _| settings.applied_with(move |guards| seen.lock().push(guards.clone())),
    )
    .await;
    let settings = rig.st.console.settings();
    settings.heard(Word::Settings);
    assert!(applied.lock().is_empty(), "nothing is new");

    let write = |look_only: bool| {
        let mut file = rig.file();
        file["control_guard"]["look_only"] = json!(look_only);
        file["control_guard"]["overlay"]["motion"] = json!("reduced");
        file["capture"]["jpeg_quality"] = json!(60);
        std::fs::write(rig.dir.join("config.json"), file.to_string()).unwrap();
    };
    write(true);
    settings.heard(Word::Settings);
    {
        let applied = applied.lock();
        assert_eq!(applied.len(), 1);
        assert!(applied[0].look_only);
        assert_eq!(applied[0].overlay.motion, "reduced");
    }
    let quality = rig.setting("capture.jpeg_quality").await;
    assert_eq!(quality["restart_pending"], true, "this one has to wait");

    // Held back by a word alone, because the file could not be written there.
    write(false);
    settings.heard(Word::Settings);
    settings.heard(Word::LookOnly);
    let look_only = || applied.lock().last().unwrap().look_only;
    assert!(look_only());
    assert_eq!(rig.setting("control_guard.look_only").await["value"], true);
    settings.heard(Word::Settings);
    assert!(!look_only());
}

/// An option of the command line is meant for one run. The running configuration holds it, so
/// that one must never be written, and a setting that is overruled cannot be changed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn options_of_the_command_line_are_shown_and_never_written() {
    let rig = Rig::start_with(
        |cfg| {
            cfg.autonomous_mode = false;
            cfg.compact_tool_mode = false;
        },
        |settings, _| settings.locked("autonomous_mode", LockedBy::CommandLine),
    )
    .await;
    let approvals = rig.setting("autonomous_mode").await;
    assert_eq!(approvals["value"], false, "what is in force");
    assert_eq!(approvals["locked_by"], "command_line");

    let answer = rig
        .change(json!({ "autonomous_mode": true, "capture.jpeg_quality": 60 }))
        .await;
    assert_eq!(answer["ok"], false);
    let errors = answer["errors"].as_object().unwrap();
    assert_eq!(errors.keys().collect::<Vec<_>>(), ["autonomous_mode"]);

    assert_eq!(
        rig.change(json!({ "capture.jpeg_quality": 60 })).await["ok"],
        true
    );
    let file = rig.file();
    assert_eq!(file["autonomous_mode"], true);
    assert_eq!(file["compact_tool_mode"], true);
    assert_eq!(file["capture"]["jpeg_quality"], 60);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_written_when_one_of_the_values_is_wrong() {
    let rig = Rig::start().await;
    let path = rig.dir.join("config.json");
    let before = std::fs::read(&path).unwrap();
    let answer = rig
        .change(json!({
            "control_guard.overlay.pointer": false,
            "control_guard.overlay.linger_sec": 0,
            "capture.jpeg_quality": "best",
            "language": "tlh",
            "auth.require_auth": false,
            "auth.local_bearer_token": "guess"
        }))
        .await;
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["applied"], json!([]));
    assert_eq!(answer["restart_needed"], json!([]));
    let errors = answer["errors"].as_object().unwrap();
    assert_eq!(
        errors.keys().collect::<Vec<_>>(),
        [
            "auth.local_bearer_token",
            "auth.require_auth",
            "capture.jpeg_quality",
            "control_guard.overlay.linger_sec",
            "language"
        ]
    );
    let linger = errors["control_guard.overlay.linger_sec"].as_str().unwrap();
    assert!(linger.contains("600"), "{linger}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // A person is in the middle of editing the file: their work is not overwritten.
    std::fs::write(&path, "{ \"capture\": ").unwrap();
    let answer = rig.change(json!({ "capture.jpeg_quality": 60 })).await;
    assert_eq!(answer["ok"], false);
    assert!(answer["errors"]["capture.jpeg_quality"].is_string());
    assert_eq!(std::fs::read(&path).unwrap(), b"{ \"capture\": ");
    let settings = rig.json("/api/local/settings").await;
    assert!(settings["file_error"].is_string());
    assert_eq!(rig.setting("capture.jpeg_quality").await["value"], 78);
}

/// The person has two pages open, or edits config.json while one is: what was blocked there in
/// the meantime stays blocked, and so does every line of the file that is none of our business.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_keeps_what_somebody_else_put_into_the_file() {
    let rig = Rig::start().await;
    let path = rig.dir.join("config.json");
    let mut file = rig.file();
    file["note_of_mine"] = json!("keep");
    file["system_tools"]["tool_of_a_newer_version"] = json!(true);
    file["system_tools"]["chrome_blocked_sites"] = json!(["bank.example"]);
    std::fs::write(&path, file.to_string()).unwrap();

    let sites = "system_tools.chrome_blocked_sites";
    let edit = json!({ sites: { "add": ["mail.example"], "remove": [] } });
    assert_eq!(rig.change(edit).await["ok"], true);
    file["system_tools"]["chrome_blocked_sites"] = json!(["bank.example", "mail.example"]);
    assert_eq!(rig.file(), file);
    assert_eq!(
        rig.setting(sites).await["value"],
        json!(["bank.example", "mail.example"])
    );
}

/// The settings showed the values of a fresh installation as if they were the person's own, and
/// the next change wrote a file of them, without the tokens.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_that_is_gone_is_said_and_not_made_up() {
    let rig = Rig::start_with(|cfg| cfg.capture.jpeg_quality = 55, |settings, _| settings).await;
    let path = rig.dir.join("config.json");
    std::fs::remove_file(&path).unwrap();
    let settings = rig.json("/api/local/settings").await;
    assert!(settings["file_error"].is_string());
    assert_eq!(rig.setting("capture.jpeg_quality").await["value"], 55);
    let answer = rig.change(json!({ "capture.jpeg_quality": 60 })).await;
    assert_eq!(answer["ok"], false);
    assert!(answer["errors"]["capture.jpeg_quality"].is_string());
    assert!(!path.exists());
}

/// The settings hold the AI back, so it must not be able to change them: not with the token it
/// could read from the disk, and not with a click on the page.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_person_can_change_a_setting() {
    let rig = Rig::start().await;
    let before = rig.file();
    let off = json!({ "changes": { "control_guard.enable_human_yield": false } });
    let path = "/api/local/settings";
    let bearer = format!("Bearer {}", rig.st.cfg.auth.local_bearer_token);
    let program = rig
        .stranger(Method::POST, path)
        .header("Authorization", bearer)
        .header("X-WinUse-Local", "1");
    let no_marker = rig
        .stranger(Method::POST, path)
        .header("X-WinUse-Console-Token", rig.runtime.console_token());
    for request in [program, no_marker, rig.stranger(Method::POST, path)] {
        let res = request.json(&off).send().await.unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
    }

    let changes = off["changes"].clone();
    drop(rig.runtime.enter_own_input());
    let answer = rig.change(changes.clone()).await;
    assert_eq!(answer["ok"], false);
    let why = &answer["errors"]["control_guard.enable_human_yield"];
    assert!(why.as_str().unwrap().contains("DeskUse itself"), "{why}");
    assert_eq!(rig.file(), before);

    // A hand on the mouse after it: there is a person.
    tokio::time::sleep(Duration::from_millis(5)).await;
    rig.runtime.record_human_input_timestamp();
    assert_eq!(rig.change(changes).await["ok"], true);
    assert_eq!(rig.file()["control_guard"]["enable_human_yield"], false);
}

/// Something of this kind is asked for, and the person allows it for ten minutes.
async fn grant(rig: &Rig, scope: &'static str) {
    let broker = Arc::clone(&rig.st.approvals);
    let waiting = tokio::spawn(async move {
        broker
            .request_approval(
                "shell_start",
                "s",
                "r",
                "rule",
                "p",
                "",
                Some(scope.into()),
                30,
                None,
            )
            .await
    });
    let ticket = loop {
        if let Some(ticket) = rig.st.approvals.list_pending().pop() {
            break ticket.ticket_id;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    let similar = ApprovalDecisionKind::ApproveSession;
    assert!(rig.st.approvals.resolve(&ticket, similar, None, 600));
    waiting.await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn grants_are_listed_and_taken_back() {
    let rig = Rig::start().await;
    for scope in ["shell:mutating", "hotkey:alt+f4", "window_close"] {
        grant(&rig, scope).await;
    }
    let grants = rig.json("/api/local/grants").await["grants"].clone();
    assert_eq!(grants.as_array().unwrap().len(), 3);
    assert_eq!(grants[0]["scope"], "shell:mutating");
    assert_eq!(grants[0]["tool"], "shell_start");
    assert!(grants[0]["granted_at"].as_str() < grants[0]["expires_at"].as_str());

    let revoke = |body: Value| {
        let request = rig.page(Method::POST, "/api/local/grants/revoke");
        async move { request.json(&body).send().await.unwrap() }
    };
    let one = json!({ "id": grants[0]["id"] });
    let answer: Value = revoke(one.clone()).await.json().await.unwrap();
    assert_eq!(answer, json!({ "ok": true, "revoked": 1 }));
    assert!(!rig.st.approvals.has_active_session_grant("shell:mutating"));
    assert!(rig.st.approvals.has_active_session_grant("hotkey:alt+f4"));
    let again: Value = revoke(one).await.json().await.unwrap();
    assert_eq!(again, json!({ "ok": false, "revoked": 0 }));
    for unclear in [json!({}), json!({ "id": "x", "all": true })] {
        assert_eq!(revoke(unclear).await.status(), StatusCode::BAD_REQUEST);
    }
    let answer: Value = revoke(json!({ "all": true })).await.json().await.unwrap();
    assert_eq!(answer, json!({ "ok": true, "revoked": 2 }));
    assert_eq!(rig.json("/api/local/grants").await, json!({ "grants": [] }));
}

/// The report is made for a public issue: what a person had on the screen, their name in a
/// path and the address of their PC stay out of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_diagnostics_hold_facts_and_nothing_private() {
    let rig = Rig::start().await;
    let rt = &rig.runtime;
    rt.set_tunnel_status(
        "tsnet_embedded",
        Some("https://alices-pc.tail1.ts.net".into()),
    );
    let done = rt.begin_action("click", None, None);
    rt.log_action(ActionLogEntry {
        summary: "clicked 'Letter to Bob - Word'".into(),
        ..entry(done, "click")
    });
    let failed = rt.begin_action("fs_read", None, None);
    let message = "IO_ERROR: C:\\Users\\Alice\\letter.docx is not there";
    rt.log_action(ActionLogEntry {
        summary: message.into(),
        detail: Some(message.into()),
        status: "error".into(),
        ..entry(failed, "fs_read")
    });

    let report = rig.json("/api/local/diagnostics").await;
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        report["engine"],
        json!({ "state": "ready", "mode": "host" })
    );
    assert_eq!(
        report["tunnel"],
        json!({ "provider": "tsnet_embedded", "phase": "ready" })
    );
    assert_eq!(report["guards"]["enabled"], false);
    assert_eq!(report["hotkeys"]["ctrl_alt_f12"], false);
    assert_eq!(report["overlay"]["linger_sec"], 12);
    assert!(report["windows"]["remote_session"].is_boolean());
    assert_eq!(report["latency"]["count"], 1);
    assert_eq!(report["latency"]["p95_ms"], 12.5);
    assert_eq!(report["latency"]["by_action"][0]["action"], "click");
    let error = &report["recent_errors"][0];
    assert_eq!(
        (&error["action"], &error["code"]),
        (&json!("fs_read"), &json!("IO_ERROR"))
    );
    let text = report.to_string();
    for private in ["Alice", "alices", "Letter", "letter", "\\\\"] {
        assert!(!text.contains(private), "{text}");
    }
}
