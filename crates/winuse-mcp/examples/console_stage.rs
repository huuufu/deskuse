//! The console with a story in place of a desktop, for pictures and for work on the page.
//!
//! ```text
//! cargo run -p winuse-mcp --example console_stage -- <data folder> <port> <language>
//! ```
//!
//! It is the real server with the real page. But it takes no screenshots, sends no input and
//! runs nothing: what happens is told on standard input, one JSON object a line, for example
//!
//! ```text
//! {"do": "begin", "action": "click", "target": "Save"}
//! {"do": "log", "entry": {"id": 1, "action": "click", "target": "Save", "elapsed_ms": 212}}
//! {"do": "cue", "cue": {"cue": "keys", "chord": "Ctrl + S"}}
//! {"do": "frame", "id": "a", "file": "C:/pictures/a.jpg", "size": [1280, 800]}
//! {"do": "ask", "tool": "shell_start", "summary": "run: dir", "program": "cmd.exe",
//!  "folder": "C:\\", "rule": "high_risk_shell_command"}
//! {"do": "address", "url": "https://my-pc.example.ts.net"}
//! ```
//!
//! The first line of its output is the key of the console; `begin` answers with the number of
//! the action. The data folder is written to: give it one of its own.

use std::io::BufRead;
use std::sync::Arc;

use anyhow::{Context, Result};
use dashmap::DashMap;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use winuse_common::{
    ActionLogEntry, AppConfig, CaptureTimingMs, ElementNode, IsolationMode, LiveCue, Locale,
    LocalizedText, ObservationResult, Rect, RuntimeState, StopKeys, TunnelMode,
    TunnelStateSnapshot, UtcTimestamp,
};
use winuse_isolation::IsolationManager;
use winuse_mcp::{
    bind_http_listener, serve_http_listener_with_shutdown, ConsoleContext, HttpAppState,
    McpDispatcher, SettingsStore, ToolRegistry,
};
use winuse_security::{ApprovalBroker, OAuthServer, PolicyEngine, Request};
use winuse_sys::ShellManager;

/// One line of the story.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Line {
    /// An action begins.
    Begin {
        action: String,
        target: Option<String>,
        batch: Option<u64>,
    },
    /// An action is in the log. What `entry` leaves out is filled in.
    Log {
        entry: Value,
        #[serde(default)]
        ago_sec: i64,
    },
    /// Something is drawn on the desktop.
    Cue {
        cue: LiveCue,
    },
    /// The AI has seen a picture. One pixel of it is one pixel of the desktop.
    Frame {
        id: String,
        file: String,
        size: [u32; 2],
        #[serde(default)]
        ago_sec: i64,
    },
    /// Something waits for an approval.
    Ask {
        tool: String,
        summary: String,
        rule: String,
        #[serde(default)]
        reason: String,
        #[serde(default)]
        program: String,
        #[serde(default)]
        window: String,
        folder: Option<String>,
        grant: Option<String>,
    },
    /// The server has this public address.
    Address {
        url: String,
    },
    /// The AI hands over to the person.
    HandOver {
        what: String,
    },
    Stop,
    Resume,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, port, language] = args.as_slice() else {
        anyhow::bail!("give a data folder, a port and a language");
    };
    let mut cfg = AppConfig {
        data_dir: folder.clone(),
        // So that approvals look as they do when they are turned on.
        autonomous_mode: false,
        ..AppConfig::default()
    };
    cfg.server.port = port.parse()?;
    cfg.tunnel.enabled = false;
    cfg.tunnel.mode = TunnelMode::None;
    cfg.ensure_dirs()?;
    cfg.save()?;

    let runtime = RuntimeState::new(IsolationMode::Host);
    runtime.set_locale(Locale::from_tag(language).context("the language is not compiled in")?);
    runtime.mark_guards_enabled();
    runtime.install_stop_keys(|| StopKeys {
        f12: true,
        pause: true,
        seen_at_work: true,
    });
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
    let state = Arc::new(HttpAppState {
        cfg: cfg.clone(),
        runtime: Arc::clone(&runtime),
        policy,
        approvals: Arc::clone(&approvals),
        oauth: OAuthServer::new(
            cfg.auth.clone(),
            cfg.oauth_store_path(),
            Arc::clone(&runtime),
        ),
        dispatcher: McpDispatcher::new(tools),
        sessions: DashMap::new(),
        tunnel: None,
        console: ConsoleContext::new(SettingsStore::new(&cfg)),
    });
    let listener = bind_http_listener(&cfg).await?;
    tokio::spawn(serve_http_listener_with_shutdown(
        listener,
        state,
        std::future::pending(),
    ));
    println!("{}", runtime.console_token());

    let (tell, mut told) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = tell.send(line);
        }
    });
    while let Some(line) = told.recv().await {
        let line = serde_json::from_str(&line).with_context(|| line.clone())?;
        play(line, &runtime, &approvals)?;
    }
    Ok(())
}

fn play(line: Line, runtime: &Arc<RuntimeState>, approvals: &Arc<ApprovalBroker>) -> Result<()> {
    match line {
        Line::Begin {
            action,
            target,
            batch,
        } => println!("{}", runtime.begin_action(&action, target, batch)),
        Line::Log { entry, ago_sec } => {
            let mut whole = json!({
                "timestamp": UtcTimestamp::now().plus_seconds(-ago_sec),
                "tool": "deskuse", "summary": "", "status": "ok", "elapsed_ms": 1.0,
                "risk_level": "L1_LOW", "detail": null
            });
            if let (Some(whole), Value::Object(entry)) = (whole.as_object_mut(), entry) {
                whole.extend(entry);
            }
            runtime.log_action(serde_json::from_value::<ActionLogEntry>(whole)?);
        }
        Line::Cue { cue } => runtime.cue(cue),
        Line::Frame {
            id,
            file,
            size: [width, height],
            ago_sec,
        } => runtime.set_latest_observation(Arc::new(ObservationResult {
            observation_id: id,
            timestamp: UtcTimestamp::now().plus_seconds(-ago_sec),
            mode: IsolationMode::Host,
            target_hwnd: None,
            active_window: None,
            capture_rect: Rect::new(0, 0, width as i32, height as i32),
            image_width: width,
            image_height: height,
            scale_x: 1.0,
            scale_y: 1.0,
            mime_type: "image/jpeg".into(),
            image_bytes: std::fs::read(&file).with_context(|| file)?,
            elements: vec![ElementNode::default(); 44],
            redacted_regions: 0,
            ocr_used: false,
            timing_ms: CaptureTimingMs {
                total_ms: 38.0,
                ..CaptureTimingMs::default()
            },
        })),
        Line::Ask {
            tool,
            summary,
            rule,
            reason,
            program,
            window,
            folder,
            grant,
        } => {
            let approvals = Arc::clone(approvals);
            tokio::spawn(async move {
                let request = Request {
                    tool_name: tool,
                    summary,
                    reason,
                    risk_rule: rule,
                    target_process: program,
                    target_window_title: window,
                    folder,
                    grant_scope_key: grant,
                    timeout_sec: 60,
                    preview_image_b64: None,
                };
                let _ = approvals.ask(request).await;
            });
        }
        Line::Address { url } => runtime.set_tunnel_detail(TunnelStateSnapshot {
            provider: "tailscale".into(),
            phase: "ready".into(),
            public_url: Some(url),
            action_url: None,
            message: String::new(),
            message_i18n: LocalizedText::default(),
            permanent: true,
        }),
        Line::HandOver { what } => runtime.hand_over(&what),
        Line::Stop => runtime.trigger_emergency_stop("a person at the console"),
        Line::Resume => {
            runtime.reset_emergency_stop();
            runtime.clear_user_yield();
        }
    }
    Ok(())
}
