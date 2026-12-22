mod chrome_setup;
mod connect;
mod log_writer;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use dashmap::DashMap;
use serde_json::json;
use tracing_subscriber::EnvFilter;
use winuse_common::{
    build_skill_zip, resolve_locale, AppConfig, Locale, LocaleRequest, LocaleSource, RuntimeState,
    TunnelMode, TunnelStateSnapshot, UiMessage, LANG_AUTO, LANG_ENV_VAR, LEGACY_LANG_ENV_VAR,
};
use winuse_isolation::IsolationManager;
use winuse_mcp::clients::{Places, Start};
use winuse_mcp::{
    bind_http_listener, detect_tailscale_dns_name, is_system_tailscale_running,
    resolve_cloudflared_exe, resolve_tailscale_exe, resolve_tsnet_exe, run_guest_agent_server,
    run_stdio_server, serve_http_listener_with_shutdown, ConsoleContext, HttpAppState, LockedBy,
    McpDispatcher, SettingsStore, ToolRegistry, TunnelManager,
};
use winuse_security::{ApprovalBroker, OAuthServer, PolicyEngine};
use winuse_sys::{fs_search, ShellManager};
use winuse_win32::{
    apply_live_settings, autostart_status, init_dpi_awareness, is_process_elevated,
    is_winrt_ocr_available, list_monitors, list_windows, native_dialog_answer, observe_desktop,
    set_autostart_enabled, show_native_approval_dialog, try_acquire_single_instance,
    ApprovalQuestion, DesktopGuardHandle, ObserveParams, ParentProcess, SystemTrayHandle,
    TrayCallbacks,
};

#[derive(Parser, Debug)]
#[command(
    name = "deskuse",
    version,
    about = "DeskUse: native Windows MCP server letting Gemini, Claude, ChatGPT and local AI clients see and operate your PC"
)]
struct Cli {
    /// Optional custom config.json path
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// UI language as a BCP 47 tag (en, ja, zh-CN, ...) or "auto" to follow Windows.
    /// Overrides DESKUSE_LANG (and legacy GEMINI_WINUSE_LANG) and the "language" key in config.json
    #[arg(long, global = true, value_name = "TAG")]
    lang: Option<String>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliTunnelMode {
    Auto,
    Tsnet,
    Tailscale,
    Quick,
    Named,
    None,
}

impl From<CliTunnelMode> for TunnelMode {
    fn from(m: CliTunnelMode) -> Self {
        match m {
            CliTunnelMode::Auto => TunnelMode::Auto,
            CliTunnelMode::Tsnet => TunnelMode::Tsnet,
            CliTunnelMode::Tailscale => TunnelMode::Tailscale,
            CliTunnelMode::Quick => TunnelMode::Quick,
            CliTunnelMode::Named => TunnelMode::Named,
            CliTunnelMode::None => TunnelMode::None,
        }
    }
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the MCP server (Streamable HTTP with OAuth 2.1, optional tunnel, tray icon and desktop guards; or --stdio for local coding agents)
    Serve {
        /// Run in pure stdio JSON-RPC mode (for Claude Code / Cursor / Codex)
        #[arg(long)]
        stdio: bool,
        /// Override bind host (default from config.json)
        #[arg(long)]
        host: Option<String>,
        /// Override bind port (default from config.json)
        #[arg(long)]
        port: Option<u16>,
        /// Override tunnel mode: auto | tsnet | tailscale | quick | named | none
        #[arg(long, value_enum)]
        tunnel: Option<CliTunnelMode>,
        /// Run without the emergency-stop hotkeys, the hooks that notice you at the mouse and keyboard, and the live overlay
        #[arg(long)]
        no_guards: bool,
        /// Do not ask for approvals in a Windows dialog (answer them in the console; with --stdio they are denied when the time is over)
        #[arg(long)]
        no_native_dialog: bool,
        /// Disable native Windows system tray icon
        #[arg(long)]
        no_tray: bool,
        /// Do not auto-open browser for first-time Tailscale login / Funnel enable URL
        #[arg(long)]
        no_auto_open_login: bool,
        /// Automatically open local web control center in default browser
        #[arg(long)]
        open_ui: bool,
        /// Start silently in the Windows system tray without opening any browser windows (used for Windows startup autostart)
        #[arg(long)]
        silent: bool,
        /// List 41 MCP tools (the unified 'deskuse' tool plus 40 fine-grained tools) instead of only 'deskuse'
        #[arg(long)]
        full_tools: bool,
        /// Turn on approval prompts for high-risk actions (off by default: they then run without asking)
        #[arg(long)]
        strict_approvals: bool,
    },
    /// Add DeskUse to the AI clients on this PC; without a name, list them
    Connect {
        /// Which ones, for example claude-code cursor codex
        clients: Vec<String>,
        /// Every client that is found on this PC
        #[arg(long, conflicts_with = "clients")]
        all: bool,
        /// Take DeskUse out again
        #[arg(long)]
        remove: bool,
    },
    /// Configure or inspect Windows startup auto-launch (HKCU Run, no admin privileges required)
    Autostart {
        /// Enable automatic silent background launch on Windows startup
        #[arg(long, conflicts_with = "disable")]
        enable: bool,
        /// Disable automatic launch on Windows startup
        #[arg(long, conflicts_with = "enable")]
        disable: bool,
        /// Show current autostart registration status
        #[arg(long)]
        status: bool,
    },
    /// Run lightweight Guest Agent inside Hyper-V VM or Windows Sandbox
    GuestAgent {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 18945)]
        port: u16,
        #[arg(long)]
        token: Option<String>,
    },
    /// Run environment diagnostics (DPI, UIA, WinRT OCR, Tailscale, Cloudflared, Chrome CDP)
    Doctor,
    /// Benchmark native Rust capture, UIA, SIMD resize, SoM rendering, JPEG encoding & ripgrep search
    Benchmark {
        #[arg(long, default_value_t = 3)]
        runs: usize,
        #[arg(long)]
        ocr: bool,
    },
    /// Build the Gemini skill ZIP (deskuse-computer-use.zip)
    BuildSkill {
        #[arg(long)]
        output_dir: Option<PathBuf>,
    },
    /// Print all registered MCP tools and groups
    Tools,
    /// Set up the DeskUse Chrome extension for this Windows user: write the extension folder,
    /// register the native messaging host for Chrome/Edge/Chromium and turn on the chrome_* tools
    ChromeInstall,
    /// Remove the native messaging host registration and the extension folder, and turn the
    /// chrome_* tools off
    ChromeUninstall,
    /// Show whether the Chrome extension is connected
    ChromeStatus,
    /// Update persistent config defaults (e.g. switch tunnel mode to tailscale)
    Config {
        #[arg(long, value_enum)]
        tunnel_mode: Option<CliTunnelMode>,
        #[arg(long)]
        public_base_url: Option<String>,
        /// Persist the UI language ("auto" or a BCP 47 tag such as en, ja, zh-CN)
        #[arg(long, value_name = "TAG")]
        language: Option<String>,
        #[arg(long)]
        show: bool,
    },
}

/// What the start-up banner says about the emergency-stop hotkeys: only keys that Windows
/// really registered for this process are named as working.
fn emergency_stop_banner_text(status: winuse_common::GuardStatus) -> String {
    if !status.guards_enabled {
        return "hotkey OFF (--no-guards); use the console or tray menu".to_string();
    }
    match (status.hotkey_registered, status.pause_hotkey_registered) {
        (Some(false), _) if status.hotkey_at_work => {
            "Ctrl+Alt+F12 / Ctrl+Alt+Pause, only while the AI works (another program has the hotkey); else use the console or tray menu".to_string()
        }
        (None, _) | (_, None) => {
            "Ctrl+Alt+F12 / Ctrl+Alt+Pause (registration not confirmed yet)".to_string()
        }
        (Some(true), Some(true)) => "Ctrl+Alt+F12 / Ctrl+Alt+Pause".to_string(),
        (Some(true), Some(false)) => "Ctrl+Alt+F12 (Ctrl+Alt+Pause is not available)".to_string(),
        (Some(false), Some(true)) => "Ctrl+Alt+Pause (Ctrl+Alt+F12 is not available: taken by another program)".to_string(),
        (Some(false), Some(false)) => "hotkey NOT ACTIVE (turned off in config.json or taken by another program); use the console or tray menu".to_string(),
    }
}

/// In the data folder: the address of the console of the server that runs.
const CONSOLE_ADDRESS_FILE: &str = "console-address.txt";

/// The console of the server that runs already. It may listen on another port than this start
/// would, so the server has left its address; without that, `own` is the best guess.
fn console_of_the_running_server(data_dir: &std::path::Path, own: &str) -> String {
    std::fs::read_to_string(data_dir.join(CONSOLE_ADDRESS_FILE))
        .ok()
        .map(|address| address.trim().to_string())
        .filter(|address| is_console_of_this_pc(address))
        .unwrap_or_else(|| own.to_string())
}

/// The address is opened in the browser, so nothing else than a console of this PC may be in
/// the file.
fn is_console_of_this_pc(address: &str) -> bool {
    let host_and_port = address
        .strip_prefix("http://")
        .and_then(|rest| rest.strip_suffix("/ui"))
        .and_then(|rest| rest.rsplit_once(':'));
    host_and_port.is_some_and(|(host, port)| {
        matches!(host, "127.0.0.1" | "localhost" | "[::1]") && port.parse::<u16>().is_ok()
    })
}

/// Options that stand above `config.json` for this run.
struct StartOptions {
    strict_approvals: bool,
    no_guards: bool,
    /// What decided the language.
    language: LocaleSource,
}

/// The settings the console offers. What an option decided cannot be changed there while the
/// server runs, and what the desktop guards do with the rest is applied at once.
fn console_settings(
    cfg: &AppConfig,
    runtime: &Arc<RuntimeState>,
    options: &StartOptions,
) -> SettingsStore {
    let language_from = match options.language {
        LocaleSource::CliFlag => Some(LockedBy::CommandLine),
        LocaleSource::EnvVar => Some(LockedBy::Environment),
        LocaleSource::Config | LocaleSource::System | LocaleSource::Fallback => None,
    };
    let mut running = cfg.clone();
    if language_from.is_some() {
        running.language = runtime.locale().tag().to_string();
    }
    let mut settings = SettingsStore::new(&running);
    if let Some(by) = language_from {
        settings = settings.locked("language", by);
    }
    if options.strict_approvals {
        settings = settings.locked("autonomous_mode", LockedBy::CommandLine);
    }
    let neighbours = Arc::clone(runtime);
    settings = settings.telling(move |word| neighbours.tell_the_neighbours(word));
    let runtime = Arc::clone(runtime);
    if options.no_guards {
        // No overlay, no hooks and no hotkeys in this run, whatever the file says. That the AI
        // may only look does not depend on them.
        return settings
            .locked("control_guard", LockedBy::CommandLine)
            .open("control_guard.look_only")
            .open("control_guard.prefer_background")
            .applied_with(move |guards| {
                runtime.set_look_only(guards.look_only);
                runtime.set_prefers_background(guards.prefer_background);
            });
    }
    settings.applied_with(move |guards| apply_live_settings(&runtime, guards))
}

/// The console, with the AI clients of this PC: it can put this program into their files.
fn console_of(settings: Arc<SettingsStore>, config: Option<&std::path::Path>) -> ConsoleContext {
    let console = ConsoleContext::new(settings);
    match (Places::of_this_person(), Start::this_program(config)) {
        (Some(places), Ok(start)) => console.with_clients(places, start),
        _ => console,
    }
}

fn custom_config_mutex_scope(
    config_arg: Option<&std::path::Path>,
    cfg: &AppConfig,
) -> Option<String> {
    config_arg?;
    let default_path = AppConfig::default().config_file_path();
    let cur_path = cfg.config_file_path();
    let norm = |p: &std::path::Path| -> String {
        std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase()
    };
    let cur_norm = norm(&cur_path);
    if cur_norm == norm(&default_path) {
        return None;
    }
    // Deterministic 64-bit FNV-1a hash so isolated --config instances have their own mutex
    // while default-config launches always share the canonical Local\DeskUse mutex.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in cur_norm.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    Some(format!("{hash:016x}"))
}

/// `chrome-uninstall` turns off the chrome_* tools that `chrome-install` turned on: without the
/// extension they can only fail, and a later install should not find them already on. True
/// when the setting changed (and was saved).
fn turn_off_chrome_tools(cfg: &mut AppConfig) -> Result<bool> {
    if !cfg.system_tools.enable_chrome_extension {
        return Ok(false);
    }
    cfg.system_tools.enable_chrome_extension = false;
    cfg.save()?;
    Ok(true)
}

#[tokio::main]
async fn main() -> Result<()> {
    // Started by Chrome as the extension's native messaging host: stdout carries the messages,
    // so nothing else may print, and none of the server start-up below runs.
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(origin) = winuse_browser::ext_bridge::native_host_origin(&argv) {
        return winuse_browser::ext_bridge::run_native_host(&origin).await;
    }
    init_dpi_awareness();
    let cli = Cli::parse();
    let needs_writable_config = matches!(
        cli.command,
        None | Some(Commands::Serve { .. })
            | Some(Commands::GuestAgent { .. })
            | Some(Commands::ChromeInstall)
            | Some(Commands::ChromeUninstall)
            | Some(Commands::Config {
                tunnel_mode: Some(_),
                ..
            })
            | Some(Commands::Config {
                public_base_url: Some(_),
                ..
            })
            | Some(Commands::Config {
                language: Some(_),
                ..
            })
    );
    let mut cfg = if needs_writable_config {
        AppConfig::load_or_create(cli.config.as_deref())?
    } else {
        AppConfig::load_readonly(cli.config.as_deref())?
    };

    let is_stdio = matches!(cli.command, Some(Commands::Serve { stdio: true, .. }));

    // In stdio mode, NEVER log to stdout (reserved exclusively for JSON-RPC frames).
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(cfg.log_level.to_ascii_lowercase()));
    let log = log_writer::LogQueue::to(std::io::stderr());
    let _last_lines = log.until_the_end();
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(log)
        .with_target(false)
        .init();

    // UI locale: --lang > DESKUSE_LANG (or GEMINI_WINUSE_LANG) > config "language" > Windows display language > en.
    // It only affects human-facing text; the AI model always gets English.
    let env_lang = std::env::var(LANG_ENV_VAR)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| std::env::var(LEGACY_LANG_ENV_VAR).ok());
    let system_langs = winuse_win32::system_ui_languages();
    let resolved_locale = resolve_locale(&LocaleRequest {
        cli_flag: cli.lang.as_deref(),
        env_var: env_lang.as_deref(),
        config: Some(cfg.language.as_str()),
        system: &system_langs,
    });
    for (source, value) in &resolved_locale.unsupported {
        tracing::warn!(
            "UI language '{value}' (from {}) is not available in this build (available: {}); trying the next source",
            source.as_str(),
            Locale::all().map(|l| l.tag()).collect::<Vec<_>>().join(", ")
        );
    }
    let locale = resolved_locale.locale;

    if cfg.legacy_autonomous_upgraded {
        tracing::warn!(
            "Loaded legacy config.json without 'autonomous_mode': defaulting to autonomous_mode=true (zero internal popups; L4 hard denials remain active). Pass --strict-approvals or set \"autonomous_mode\": false in config.json to re-enable L3 approval dialogs."
        );
    }

    match cli.command.unwrap_or(Commands::Serve {
        stdio: false,
        host: None,
        port: None,
        tunnel: None,
        no_guards: false,
        no_native_dialog: false,
        no_tray: false,
        no_auto_open_login: false,
        open_ui: true,
        silent: false,
        full_tools: false,
        strict_approvals: false,
    }) {
        Commands::Serve {
            stdio,
            host,
            port,
            tunnel,
            no_guards,
            no_native_dialog,
            no_tray,
            no_auto_open_login,
            open_ui,
            silent,
            full_tools,
            strict_approvals,
        } => {
            if let Some(h) = host {
                cfg.server.host = h;
            }
            if let Some(p) = port {
                cfg.server.port = p;
            }
            if let Some(tm) = tunnel {
                let mode: TunnelMode = tm.into();
                cfg.tunnel.enabled = mode != TunnelMode::None;
                cfg.tunnel.mode = mode;
            }
            if no_auto_open_login || silent {
                cfg.tunnel.auto_open_login_url = false;
            }
            if full_tools {
                cfg.compact_tool_mode = false;
            }
            if strict_approvals {
                cfg.autonomous_mode = false;
            }

            let local_ui = format!("http://{}:{}/ui", cfg.server.host, cfg.server.port);
            let _single_instance_guard = if !(stdio || is_stdio) {
                let scope = custom_config_mutex_scope(cli.config.as_deref(), &cfg);
                match try_acquire_single_instance(scope.as_deref()) {
                    Ok(Some(guard)) => {
                        let file = cfg.data_dir_path().join(CONSOLE_ADDRESS_FILE);
                        if let Err(e) = std::fs::write(&file, &local_ui) {
                            tracing::debug!("a second start will not find this console: {e}");
                        }
                        Some(guard)
                    }
                    Ok(None) => {
                        tracing::info!(
                            "Another DeskUse instance is already running; exiting cleanly"
                        );
                        if !silent {
                            let console =
                                console_of_the_running_server(&cfg.data_dir_path(), &local_ui);
                            eprintln!("{} ({console})", locale.t("cli.already_running"));
                            let _ = winuse_win32::launch_app_smart(&console, &[]);
                        }
                        return Ok(());
                    }
                    Err(e) => {
                        anyhow::bail!(
                            "Single-instance mutex check failed ({e}); refusing duplicate startup"
                        );
                    }
                }
            } else {
                None
            };

            let runtime = RuntimeState::new(cfg.isolation.default_mode);
            runtime.set_locale(locale);
            runtime.set_look_only(cfg.control_guard.look_only);
            runtime.set_prefers_background(cfg.control_guard.prefer_background);
            let policy = Arc::new(PolicyEngine::load_or_create(
                std::path::Path::new(&cfg.policy_path),
                cfg.system_tools.allowed_roots.clone(),
            )?);
            policy.set_local_server_port(cfg.server.port);
            policy.set_own_data_dir(&cfg.data_dir_path());
            policy.set_own_config_path(&cfg.config_file_path());
            let approvals = ApprovalBroker::new(Arc::clone(&runtime));
            let isolation =
                IsolationManager::new(cfg.clone(), Arc::clone(&runtime), Arc::clone(&policy));
            let shell = ShellManager::new();
            let shell_for_shutdown = Arc::clone(&shell);

            // A server that an app has started has no console: the dialog is the only place
            // to answer there.
            if !cfg.autonomous_mode && !no_native_dialog {
                let broker_ref = Arc::clone(&approvals);
                let runtime_for_dialog = Arc::clone(&runtime);
                let ttl = policy.session_grant_ttl_sec();
                approvals.set_native_prompt_hook(move |ticket| {
                    let question = ApprovalQuestion {
                        locale,
                        ticket: &ticket,
                        console: !(stdio || is_stdio),
                    };
                    let id = &ticket.ticket_id;
                    let answer =
                        show_native_approval_dialog(&question, &|| broker_ref.is_pending(id));
                    // A Yes that may be this server's own key press or click is a No.
                    let decision = native_dialog_answer(
                        answer,
                        runtime_for_dialog
                            .own_input_just_sent(winuse_common::OWN_INPUT_GUARD_WINDOW),
                    );
                    broker_ref.resolve(id, decision, None, ttl);
                });
            }

            // A server that an app has started has no console, but it hears when the person
            // changes something in the console of another one.
            let settings = Arc::new(console_settings(
                &cfg,
                &runtime,
                &StartOptions {
                    strict_approvals,
                    no_guards,
                    language: resolved_locale.source,
                },
            ));
            let listening = Arc::clone(&settings);
            // Not on the thread that asks: the input hooks are there. And one after the other:
            // "the file has changed" and "look only" often come together, and the second one
            // must have the last word when the file could not be written.
            let (say, said) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("deskuse-settings".into())
                .spawn(move || said.into_iter().for_each(|word| listening.heard(word)))?;
            runtime.install_settings_reader(move |word| {
                let _ = say.send(word);
            });

            let _guards = if !no_guards {
                Some(DesktopGuardHandle::start(
                    Arc::clone(&runtime),
                    cfg.control_guard.clone(),
                ))
            } else {
                None
            };

            let tools = ToolRegistry::new(
                cfg.clone(),
                Arc::clone(&runtime),
                Arc::clone(&policy),
                Arc::clone(&approvals),
                isolation,
                shell,
            );
            let tool_count = tools.definitions().len();
            let dispatcher = McpDispatcher::new(tools);

            if stdio || is_stdio {
                tracing::info!("Starting DeskUse in stdio MCP mode ({tool_count} tools)");
                // An app that is closed takes its actions with it.
                let client = ParentProcess::find();
                let client_is_gone = || client.as_ref().is_some_and(ParentProcess::has_ended);
                let stdio_res = run_stdio_server(dispatcher, client_is_gone).await;
                let _ = shell_for_shutdown.kill_all_sessions().await;
                stdio_res?;
                return Ok(());
            }

            let oauth = OAuthServer::new(
                cfg.auth.clone(),
                cfg.oauth_store_path(),
                Arc::clone(&runtime),
            );
            oauth.attach_policy(Arc::clone(&policy));

            // Pre-initialize tunnel phase to "starting" BEFORE binding HTTP so `/ui` never
            // briefly flashes "Local Mode" during tunnel startup.
            if cfg.tunnel.enabled && cfg.tunnel.mode != TunnelMode::None {
                let initial_provider = match cfg.tunnel.mode {
                    TunnelMode::Auto => "auto",
                    TunnelMode::Tsnet => "tsnet",
                    TunnelMode::Tailscale => "tailscale",
                    TunnelMode::Quick => "cloudflared_quick",
                    TunnelMode::Named => "cloudflared_named",
                    TunnelMode::None => "none",
                };
                let starting = UiMessage::key(locale, "tunnel.starting");
                runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: initial_provider.to_string(),
                    phase: "starting".to_string(),
                    public_url: None,
                    action_url: None,
                    message: starting.text,
                    message_i18n: starting.i18n,
                    permanent: false,
                });
            }

            // Bind & start local HTTP listener BEFORE starting the tunnel so `/health`, `/ui`,
            // and reverse-proxied Funnel traffic are immediately served and never blocked by
            // `tailscale funnel` or sidecar startup.
            let listener = bind_http_listener(&cfg).await?;
            let tunnel_mgr = TunnelManager::new(cfg.clone(), Arc::clone(&runtime));
            let state = Arc::new(HttpAppState {
                cfg: cfg.clone(),
                runtime: Arc::clone(&runtime),
                policy,
                approvals,
                oauth,
                dispatcher,
                sessions: DashMap::new(),
                tunnel: Some(Arc::clone(&tunnel_mgr)),
                console: console_of(settings, cli.config.as_deref()),
            });

            let http_shutdown = Arc::new(tokio::sync::Notify::new());
            let http_shutdown_wait = Arc::clone(&http_shutdown);
            let mut http_task = tokio::spawn(serve_http_listener_with_shutdown(
                listener,
                Arc::clone(&state),
                async move {
                    http_shutdown_wait.notified().await;
                },
            ));

            let tunnel_info = tunnel_mgr.start().await;

            let pairing = runtime.current_pairing_code();
            let local_mcp_fallback = format!("http://{}:{}/mcp", cfg.server.host, cfg.server.port);
            let mcp_url = tunnel_info
                .public_url
                .as_ref()
                .map(|u| format!("{}/mcp", u.trim_end_matches('/')))
                .unwrap_or_else(|| local_mcp_fallback.clone());

            // The banner below shows the pairing code, and the log follows it. Give the
            // terminal window one of the protected titles first, so that it is blacked out
            // in screenshots and refused as an input target like the console page.
            let _terminal_title =
                winuse_win32::set_console_title(locale.t("title.server_terminal"));

            let as_status = autostart_status();
            eprintln!("================================================================");
            eprintln!(
                "  DeskUse v{} [{}] - MCP server for Windows",
                env!("CARGO_PKG_VERSION"),
                locale.tag()
            );
            eprintln!(
                "  Tools Mode    : {} ({tool_count} exposed)",
                if cfg.compact_tool_mode {
                    "one unified tool 'deskuse'"
                } else {
                    "full tool list"
                }
            );
            eprintln!(
                "  Approvals     : {}",
                if cfg.autonomous_mode {
                    "OFF (high-risk actions run without asking; start with --strict-approvals to be asked)"
                } else {
                    "ON (strict approvals: high-risk actions wait for your answer)"
                }
            );
            eprintln!("  MCP Endpoint  : {mcp_url}");
            eprintln!(
                "  Tunnel Status : [{} / {}] {}",
                tunnel_info.provider, tunnel_info.phase, tunnel_info.detail
            );
            if let Some(ref action) = tunnel_info.action_url {
                eprintln!("  Action Link   : {action}");
            }
            eprintln!(
                "  Pairing Code  : {} (6-digit one-time OAuth code)",
                pairing.code
            );
            eprintln!("  Control UI    : {local_ui}");
            let print_console_key = std::env::var("DESKUSE_PRINT_CONSOLE_KEY").as_deref()
                == Ok("1")
                || std::env::var("WINUSE_PRINT_CONSOLE_KEY").as_deref() == Ok("1");
            if print_console_key {
                eprintln!(
                    "  Console Key   : {} (in-memory only; printed via DESKUSE_PRINT_CONSOLE_KEY=1)",
                    runtime.console_token()
                );
            } else {
                eprintln!(
                    "  Console Auth  : In-memory session (open from system tray; set DESKUSE_PRINT_CONSOLE_KEY=1 to print key)"
                );
            }
            eprintln!(
                "  Autostart     : {}",
                if as_status.enabled { "ON" } else { "OFF" }
            );
            eprintln!(
                "  Emergency Stop: {} | Human-Yield: {}",
                emergency_stop_banner_text(runtime.guard_status()),
                !no_guards && cfg.control_guard.enable_human_yield
            );
            eprintln!("================================================================");

            let shutdown_notify = Arc::new(tokio::sync::Notify::new());
            let _tray = if !no_tray {
                let notify_exit = Arc::clone(&shutdown_notify);
                let look_only_state = Arc::clone(&state);
                Some(SystemTrayHandle::start(
                    Arc::clone(&runtime),
                    TrayCallbacks {
                        local_ui_url: local_ui.clone(),
                        local_mcp_fallback_url: local_mcp_fallback,
                        set_look_only: Arc::new(move |on| {
                            let settings = look_only_state.console.settings();
                            settings.set_look_only(on, look_only_state.runtime.locale())
                        }),
                        on_exit: Arc::new(move || {
                            notify_exit.notify_waiters();
                        }),
                    },
                ))
            } else {
                None
            };

            if open_ui && !silent {
                let ticket = runtime.issue_console_boot_ticket();
                let auth_url = format!("{}/auth?ticket={ticket}", local_ui.trim_end_matches('/'));
                let _ = winuse_win32::launch_app_smart(&auth_url, &[]);
            }

            let mut server_res: Result<()> = Ok(());
            let mut http_finished = false;
            tokio::select! {
                _ = shutdown_notify.notified() => {},
                _ = tokio::signal::ctrl_c() => {},
                join_res = &mut http_task => {
                    http_finished = true;
                    match join_res {
                        Ok(res) => server_res = res,
                        Err(e) => server_res = Err(anyhow::anyhow!("HTTP server task panicked: {e}")),
                    }
                }
            }
            if !http_finished {
                http_shutdown.notify_waiters();
                match tokio::time::timeout(std::time::Duration::from_secs(3), &mut http_task).await
                {
                    Ok(Ok(res)) => server_res = res,
                    Ok(Err(e)) => {
                        server_res = Err(anyhow::anyhow!("HTTP server task panicked: {e}"));
                    }
                    Err(_) => {
                        tracing::warn!(
                            "HTTP server graceful shutdown timed out after 3s; aborting listener task"
                        );
                        http_task.abort();
                    }
                }
            }
            tunnel_mgr.stop_and_wait().await;
            let killed_shells = shell_for_shutdown.kill_all_sessions().await;
            if killed_shells > 0 {
                tracing::info!(
                    "Shutdown terminated {killed_shells} active background shell session(s)"
                );
            }
            server_res?;
        }
        Commands::Connect {
            clients,
            all,
            remove,
        } => connect::run(&clients, all, remove, cli.config.as_deref())?,
        Commands::Autostart {
            enable,
            disable,
            status: _,
        } => {
            let st = if enable {
                set_autostart_enabled(true)?
            } else if disable {
                set_autostart_enabled(false)?
            } else {
                autostart_status()
            };
            println!("{}", serde_json::to_string_pretty(&st)?);
        }
        Commands::GuestAgent { host, port, token } => {
            let tok = token.unwrap_or_else(|| cfg.isolation.guest_agent_token.clone());
            run_guest_agent_server(cfg, &host, port, tok).await?;
        }
        Commands::Doctor => {
            let monitors = list_monitors();
            let windows = list_windows();
            let elevated = is_process_elevated();
            let ocr_ok = is_winrt_ocr_available();
            let tsnet_exe = resolve_tsnet_exe(&cfg);
            let ts_exe = resolve_tailscale_exe(&cfg.tunnel.tailscale_path);
            let ts_running = if let Some(ref p) = ts_exe {
                is_system_tailscale_running(p).await
            } else {
                false
            };
            let ts_dns = if let Some(ref p) = ts_exe {
                detect_tailscale_dns_name(p).await
            } else {
                None
            };
            let cf_exe = resolve_cloudflared_exe(&cfg.tunnel.cloudflared_path);
            let cdp_ok =
                winuse_browser::ChromeCdpClient::new(cfg.system_tools.chrome_cdp_url.clone())
                    .list_tabs()
                    .await
                    .is_ok();

            let report = json!({
                "version": env!("CARGO_PKG_VERSION"),
                "ui_lang": locale.tag(),
                "ui_lang_source": resolved_locale.source.as_str(),
                "ui_locales": Locale::all().map(|l| l.tag()).collect::<Vec<_>>(),
                "ui_locale_untranslated_keys": Locale::all()
                    .map(|l| (l.tag().to_string(), json!(l.missing_keys().len())))
                    .collect::<serde_json::Map<String, serde_json::Value>>(),
                "system_ui_languages": system_langs,
                "autonomous_mode": cfg.autonomous_mode,
                "compact_tool_mode": cfg.compact_tool_mode,
                "autostart": autostart_status(),
                "config_path": cfg.config_file_path(),
                "policy_path": cfg.policy_path,
                "elevated_admin": elevated,
                "msix_de_elevation_active": elevated,
                "monitors_count": monitors.len(),
                "monitors": monitors,
                "visible_windows_count": windows.len(),
                "winrt_ocr_available": ocr_ok,
                "tsnet_sidecar_exe": tsnet_exe,
                "tsnet_state_dir": cfg.tsnet_state_dir(),
                "tailscale_exe": ts_exe,
                "system_tailscale_running": ts_running,
                "tailscale_permanent_mcp_url": ts_dns.map(|d| format!("https://{d}/mcp")),
                "cloudflared_exe": cf_exe,
                "chrome_cdp_reachable": cdp_ok,
                "chrome_cdp_url": cfg.system_tools.chrome_cdp_url
            });
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::Benchmark { runs, ocr } => {
            let policy = PolicyEngine::from_default();
            let mut totals = Vec::new();
            let mut sample_timing = None;
            for i in 0..runs.max(1) {
                match observe_desktop(
                    &ObserveParams {
                        include_ocr: Some(ocr),
                        ..Default::default()
                    },
                    &cfg.capture,
                    &policy,
                ) {
                    Ok(obs) => {
                        totals.push(obs.timing_ms.total_ms);
                        println!(
                            "Run #{}: {}x{} | elements={} | screenshot={:.2}ms | uia={:.2}ms | ocr={:.2}ms | som+resize={:.2}ms | jpeg={:.2}ms | TOTAL={:.2}ms ({} KB)",
                            i + 1,
                            obs.image_width,
                            obs.image_height,
                            obs.elements.len(),
                            obs.timing_ms.screenshot_ms,
                            obs.timing_ms.uia_ms,
                            obs.timing_ms.ocr_ms,
                            obs.timing_ms.redact_and_som_ms,
                            obs.timing_ms.encode_ms,
                            obs.timing_ms.total_ms,
                            obs.image_bytes.len() / 1024
                        );
                        sample_timing = Some(obs.timing_ms);
                    }
                    Err(e) => {
                        println!(
                            "Run #{}: capture unavailable in current desktop session ({e})",
                            i + 1
                        );
                    }
                }
            }

            // Also benchmark ripgrep search on current working directory
            let cwd = std::env::current_dir()?;
            let t0 = Instant::now();
            if let Ok(sr) = fs_search(&cwd, "WinUse", Some("*.rs"), false, false, 100) {
                println!(
                    "FS Search benchmark: scanned {} files -> {} matches in {:.2}ms (wall {:.2}ms)",
                    sr.files_scanned,
                    sr.matches.len(),
                    sr.elapsed_ms,
                    t0.elapsed().as_secs_f64() * 1000.0
                );
            }
            if !totals.is_empty() {
                let avg = totals.iter().sum::<f64>() / (totals.len() as f64);
                println!("Average desktop_observe total: {avg:.2}ms ({sample_timing:?})");
            }
        }
        Commands::BuildSkill { output_dir } => {
            let dir = output_dir.unwrap_or_else(|| cfg.exports_dir());
            let out = build_skill_zip(&dir, None)?;
            println!("Built skill ZIP: {}", out.display());
        }
        Commands::ChromeInstall => {
            chrome_setup::install().await?;
            if !cfg.system_tools.enable_chrome_extension {
                cfg.system_tools.enable_chrome_extension = true;
                cfg.save()?;
                println!();
                println!(
                    "Turned on the chrome_* tools in {} (system_tools.enable_chrome_extension).",
                    cfg.config_file_path().display()
                );
                println!(
                    "Restart running DeskUse servers (and AI clients that start one) to get them."
                );
            }
        }
        Commands::ChromeUninstall => {
            // Off before anything is removed, so that a removal that fails half-way does not
            // leave the tools on.
            let turned_off = turn_off_chrome_tools(&mut cfg)?;
            chrome_setup::uninstall()?;
            println!();
            if turned_off {
                println!(
                    "Turned off the chrome_* tools in {} (system_tools.enable_chrome_extension).",
                    cfg.config_file_path().display()
                );
            } else {
                println!(
                    "The chrome_* tools were already off in {}.",
                    cfg.config_file_path().display()
                );
            }
            println!(
                "DeskUse servers that are running keep them until they are restarted (restart AI clients that start one)."
            );
        }
        Commands::ChromeStatus => {
            chrome_setup::status().await?;
        }
        Commands::Tools => {
            let runtime = RuntimeState::new(cfg.isolation.default_mode);
            let policy = Arc::new(PolicyEngine::from_default());
            let approvals = ApprovalBroker::new(Arc::clone(&runtime));
            let isolation =
                IsolationManager::new(cfg.clone(), Arc::clone(&runtime), Arc::clone(&policy));
            let shell = ShellManager::new();
            let reg = ToolRegistry::new(cfg, runtime, policy, approvals, isolation, shell);
            println!("Total tools: {}", reg.definitions().len());
            for (i, t) in reg.definitions().iter().enumerate() {
                println!(
                    "{:2}. {:<24} - {}",
                    i + 1,
                    t["name"].as_str().unwrap_or(""),
                    t["description"].as_str().unwrap_or("")
                );
            }
        }
        Commands::Config {
            tunnel_mode,
            public_base_url,
            language,
            show,
        } => {
            let mut changed = false;
            if let Some(lang) = language {
                let lang = lang.trim();
                cfg.language = if lang.is_empty() || lang.eq_ignore_ascii_case(LANG_AUTO) {
                    LANG_AUTO.to_string()
                } else if let Some(matched) = Locale::negotiate(lang) {
                    matched.tag().to_string()
                } else {
                    anyhow::bail!(
                        "unsupported language '{lang}'; available: auto, {}",
                        Locale::all()
                            .map(|l| l.tag())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                };
                changed = true;
            }
            if let Some(tm) = tunnel_mode {
                let mode: TunnelMode = tm.into();
                cfg.tunnel.enabled = mode != TunnelMode::None;
                cfg.tunnel.mode = mode;
                changed = true;
            }
            if let Some(url) = public_base_url {
                cfg.server.public_base_url = url;
                changed = true;
            }
            if changed {
                cfg.save()?;
                println!(
                    "Saved updated config to {}",
                    cfg.config_file_path().display()
                );
            }
            if show || !changed {
                let mut redacted_cfg = cfg.clone();
                let mask = |s: &str| -> String {
                    if s.is_empty() {
                        String::new()
                    } else {
                        "***REDACTED***".to_string()
                    }
                };
                redacted_cfg.auth.oauth_signing_secret =
                    mask(&redacted_cfg.auth.oauth_signing_secret);
                redacted_cfg.auth.static_client_secret =
                    mask(&redacted_cfg.auth.static_client_secret);
                redacted_cfg.auth.local_bearer_token = mask(&redacted_cfg.auth.local_bearer_token);
                redacted_cfg.tunnel.tsnet_auth_key = mask(&redacted_cfg.tunnel.tsnet_auth_key);
                redacted_cfg.tunnel.named_tunnel_token =
                    mask(&redacted_cfg.tunnel.named_tunnel_token);
                redacted_cfg.isolation.guest_agent_token =
                    mask(&redacted_cfg.isolation.guest_agent_token);
                println!("{}", serde_json::to_string_pretty(&redacted_cfg)?);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::{GuardStatus, IsolationMode};

    /// An option stands above the file for this run. The console must say so instead of taking a
    /// change that does nothing the person can see, or that undoes a stricter start.
    #[test]
    fn what_an_option_decided_is_locked_in_the_console() {
        let runtime = RuntimeState::new(IsolationMode::Host);
        let locks = |strict_approvals, no_guards, language| {
            let options = StartOptions {
                strict_approvals,
                no_guards,
                language,
            };
            let settings = console_settings(&AppConfig::default(), &runtime, &options);
            [
                "autonomous_mode",
                "control_guard.enable_human_yield",
                "control_guard.overlay.pointer",
                "language",
                "system_tools.enable_shell",
                // Needs no guards.
                "control_guard.look_only",
            ]
            .map(|key| settings.locked_by(key))
        };
        let flag = Some(LockedBy::CommandLine);
        assert_eq!(locks(false, false, LocaleSource::Config), [None; 6]);
        assert_eq!(
            locks(true, false, LocaleSource::System),
            [flag, None, None, None, None, None]
        );
        assert_eq!(
            locks(false, true, LocaleSource::Fallback),
            [None, flag, flag, None, None, None]
        );
        assert_eq!(
            locks(true, true, LocaleSource::CliFlag),
            [flag, flag, flag, flag, None, None]
        );
        assert_eq!(
            locks(false, false, LocaleSource::EnvVar)[3],
            Some(LockedBy::Environment)
        );
    }

    /// `deskuse serve --port 9000`, started a second time without the option, opened the page
    /// of a port nobody listens on.
    #[test]
    fn a_second_start_opens_the_console_that_is_there() {
        let dir = std::env::temp_dir().join(format!("deskuse-address-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let own = "http://127.0.0.1:8787/ui";
        assert_eq!(console_of_the_running_server(&dir, own), own);
        let file = dir.join(CONSOLE_ADDRESS_FILE);
        for running in ["http://127.0.0.1:9000/ui", "http://[::1]:9000/ui"] {
            std::fs::write(&file, format!("{running}\n")).unwrap();
            assert_eq!(console_of_the_running_server(&dir, own), running);
        }
        // Whatever else is written there is not opened.
        for other in [
            "https://example.com/ui",
            "http://example.com:80/ui",
            "http://127.0.0.1:9000@example.com:80/ui",
            "http://127.0.0.1:99999/ui",
            "file:///C:/Windows/notepad.exe",
            "",
        ] {
            std::fs::write(&file, other).unwrap();
            assert_eq!(console_of_the_running_server(&dir, own), own, "{other}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The banner printed "Emergency Stop: Ctrl+Alt+F12 / Ctrl+Alt+Pause" also with --no-guards
    /// and when Windows had refused the hotkeys. It names a key only when it is registered.
    #[test]
    fn banner_names_only_emergency_stop_hotkeys_that_are_registered() {
        let status = |guards_enabled, f12, pause| GuardStatus {
            guards_enabled,
            hotkey_registered: f12,
            pause_hotkey_registered: pause,
            hotkey_at_work: false,
        };
        let text = |guards_enabled, f12, pause| {
            emergency_stop_banner_text(status(guards_enabled, f12, pause))
        };
        let hooks_only = emergency_stop_banner_text(GuardStatus {
            hotkey_at_work: true,
            ..status(true, Some(false), Some(false))
        });
        assert!(
            hooks_only.contains("only while the AI works"),
            "{hooks_only}"
        );
        assert_eq!(
            text(true, Some(true), Some(true)),
            "Ctrl+Alt+F12 / Ctrl+Alt+Pause"
        );

        let off = text(false, Some(false), Some(false));
        assert!(off.contains("OFF (--no-guards)"), "{off}");
        assert!(!off.contains("Ctrl+Alt"), "{off}");

        let none = text(true, Some(false), Some(false));
        assert!(none.contains("NOT ACTIVE"), "{none}");
        assert!(!none.contains("Ctrl+Alt"), "{none}");

        let only_pause = text(true, Some(false), Some(true));
        assert!(only_pause.starts_with("Ctrl+Alt+Pause "), "{only_pause}");
        assert!(only_pause.contains("Ctrl+Alt+F12 is not available"));

        let only_f12 = text(true, Some(true), Some(false));
        assert!(only_f12.starts_with("Ctrl+Alt+F12 "), "{only_f12}");
        assert!(only_f12.contains("Ctrl+Alt+Pause is not available"));

        assert!(text(true, None, None).contains("not confirmed yet"));
    }

    /// From a security review: `chrome-uninstall` removed the extension but left
    /// the chrome_* tools switched on in config.json. The configuration here lives in a
    /// temporary folder.
    #[test]
    fn chrome_uninstall_turns_the_chrome_tools_off_in_the_saved_config() {
        let dir = std::env::temp_dir().join(format!(
            "deskuse-cli-uninstall-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut cfg = AppConfig {
            data_dir: dir.to_string_lossy().into_owned(),
            loaded_config_path: Some(path.clone()),
            ..AppConfig::default()
        };
        cfg.system_tools.enable_chrome_extension = true;

        assert!(turn_off_chrome_tools(&mut cfg).unwrap());
        assert!(!cfg.system_tools.enable_chrome_extension);
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["system_tools"]["enable_chrome_extension"], false);

        // Already off: nothing is written.
        std::fs::remove_file(&path).unwrap();
        assert!(!turn_off_chrome_tools(&mut cfg).unwrap());
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
