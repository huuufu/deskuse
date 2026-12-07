use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use regex::Regex;
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex as AsyncMutex};
use winuse_common::{AppConfig, RuntimeState, TunnelMode, TunnelStateSnapshot, UiMessage};
use winuse_sys::ProcessJob;

const HEALTHY_RESET_SECS: u64 = 30;
const SYSTEM_TAILSCALE_CMD_TIMEOUT_SECS: u64 = 8;
const SYSTEM_TAILSCALE_STOP_TIMEOUT_SECS: u64 = 3;

#[derive(Debug, Clone)]
pub struct TunnelInfo {
    pub provider: String,
    pub phase: String,
    pub public_url: Option<String>,
    pub action_url: Option<String>,
    pub detail: String,
    pub permanent: bool,
}

#[derive(Debug, Deserialize)]
struct TsnetEvent {
    event: String,
    #[serde(default)]
    auth_url: Option<String>,
    #[serde(default)]
    enable_url: Option<String>,
    #[serde(default)]
    public_url: Option<String>,
    #[serde(default)]
    dns_name: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum SupervisedProvider {
    TsnetEmbedded,
    CloudflareQuick,
    CloudflareNamed,
}

struct ManagedChild {
    generation: u64,
    stop_tx: Option<oneshot::Sender<()>>,
    done_rx: Option<oneshot::Receiver<()>>,
}

/// Terminate a child process cleanly (closing stdin first so sidecars like `winuse-tsfunnel`
/// can exit gracefully), falling back to `start_kill()` + Job Object termination + `wait()`
/// so Windows file locks on `tsnet_state` are fully released before returning.
async fn terminate_and_reap(mut child: Child, stdin: Option<ChildStdin>, job: Option<&ProcessJob>) {
    drop(stdin);
    let exited = tokio::time::timeout(Duration::from_millis(600), child.wait()).await;
    if exited.is_err() {
        let _ = child.start_kill();
        if let Some(j) = job {
            j.terminate();
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    }
}

fn format_exit_status(status: &std::io::Result<std::process::ExitStatus>) -> String {
    match status {
        Ok(st) => st
            .code()
            .map(|c| format!("exit code {c}"))
            .unwrap_or_else(|| "terminated by signal".to_string()),
        Err(e) => format!("wait error: {e}"),
    }
}

fn restart_backoff_secs(attempt: u32) -> u64 {
    let shift = attempt.saturating_sub(1).min(4);
    (3u64 << shift).min(30)
}

/// Unified public HTTPS tunnel manager supporting:
/// 1) Auto (smart permanent-domain priority: Named -> System Tailscale if running -> Embedded driverless tsnet -> Quick)
/// 2) Embedded driverless tsnet Funnel (`winuse-tsfunnel.exe`, zero VPN install, fixed `*.ts.net`)
/// 3) Installed system Tailscale Funnel (`tailscale.exe`, fixed `*.ts.net`)
/// 4) Cloudflare Named Tunnel (`--token` with custom domain)
/// 5) Cloudflare Quick Tunnel (isolated HOME dir preventing stale `~/.cloudflared/config.yml` clashes)
pub struct TunnelManager {
    cfg: AppConfig,
    runtime: Arc<RuntimeState>,
    managed: Arc<Mutex<Option<ManagedChild>>>,
    started_system_funnel_exe: Mutex<Option<PathBuf>>,
    generation: Arc<AtomicU64>,
    lifecycle_lock: AsyncMutex<()>,
}

impl Drop for TunnelManager {
    fn drop(&mut self) {
        self.stop();
    }
}

impl TunnelManager {
    pub fn new(cfg: AppConfig, runtime: Arc<RuntimeState>) -> Arc<Self> {
        Arc::new(Self {
            cfg,
            runtime,
            managed: Arc::new(Mutex::new(None)),
            started_system_funnel_exe: Mutex::new(None),
            generation: Arc::new(AtomicU64::new(0)),
            lifecycle_lock: AsyncMutex::new(()),
        })
    }

    pub async fn start(self: &Arc<Self>) -> TunnelInfo {
        let _guard = self.lifecycle_lock.lock().await;
        self.start_locked().await
    }

    async fn start_locked(self: &Arc<Self>) -> TunnelInfo {
        if !self.cfg.tunnel.enabled || self.cfg.tunnel.mode == TunnelMode::None {
            self.stop_and_wait_internal().await;
            let static_url = if !self.cfg.server.public_base_url.trim().is_empty() {
                Some(
                    self.cfg
                        .server
                        .public_base_url
                        .trim()
                        .trim_end_matches('/')
                        .to_string(),
                )
            } else {
                None
            };
            let phase = if static_url.is_some() {
                "ready"
            } else {
                "idle"
            }
            .to_string();
            let permanent = static_url.is_some();
            let status = UiMessage::key(self.runtime.locale(), "tunnel.disabled");
            self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                provider: "none".into(),
                phase: phase.clone(),
                public_url: static_url.clone(),
                action_url: None,
                message: status.text.clone(),
                message_i18n: status.i18n,
                permanent,
            });
            return TunnelInfo {
                provider: "none".into(),
                phase,
                public_url: static_url,
                action_url: None,
                detail: status.text,
                permanent,
            };
        }

        match self.cfg.tunnel.mode {
            TunnelMode::Auto => self.start_auto_locked().await,
            TunnelMode::Tsnet => self.start_embedded_tsnet_locked(0).await,
            TunnelMode::Tailscale => self.start_system_tailscale_or_tsnet_locked().await,
            TunnelMode::Quick => self.start_cloudflare_quick_locked(0).await,
            TunnelMode::Named => self.start_cloudflare_named_locked(0).await,
            TunnelMode::None => TunnelInfo {
                provider: "none".into(),
                phase: "idle".into(),
                public_url: None,
                action_url: None,
                detail: "disabled".into(),
                permanent: false,
            },
        }
    }

    /// Signal the active managed child (if any) to terminate immediately without blocking.
    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        if let Some(mut m) = self.managed.lock().take() {
            if let Some(tx) = m.stop_tx.take() {
                let _ = tx.send(());
            }
        }
    }

    /// Signal the active managed child to terminate and await full process exit so all
    /// Windows file locks (e.g. `tsnet_state`) are released before proceeding.
    pub async fn stop_and_wait(&self) {
        let _guard = self.lifecycle_lock.lock().await;
        self.stop_and_wait_internal().await;
    }

    async fn stop_and_wait_internal(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        let prev = self.managed.lock().take();
        if let Some(mut m) = prev {
            if let Some(tx) = m.stop_tx.take() {
                let _ = tx.send(());
            }
            if let Some(rx) = m.done_rx.take() {
                let _ = tokio::time::timeout(Duration::from_secs(4), rx).await;
            }
        }
        // Only disable system Tailscale Funnel if THIS process enabled it.
        let ts_exe = self.started_system_funnel_exe.lock().take();
        if let Some(ts_exe) = ts_exe {
            let mut cmd = Command::new(&ts_exe);
            cmd.args(["funnel", "--https=443", "off"])
                .kill_on_drop(true);
            #[cfg(windows)]
            cmd.creation_flags(0x0800_0000);
            if tokio::time::timeout(
                Duration::from_secs(SYSTEM_TAILSCALE_STOP_TIMEOUT_SECS),
                cmd.output(),
            )
            .await
            .is_err()
            {
                tracing::warn!(
                    "Timed out disabling system Tailscale Funnel via {}",
                    ts_exe.display()
                );
            }
        }
    }

    /// Wipe local embedded tsnet state (to sign in with a different Tailscale account) and restart.
    /// Executes the teardown + wipe + restart inside a detached task so an HTTP client disconnect
    /// can NEVER cancel the reset halfway through and leave the tunnel stopped or partially wiped.
    pub async fn reset_tsnet_and_restart(self: &Arc<Self>) -> TunnelInfo {
        let mgr = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let _guard = mgr.lifecycle_lock.lock().await;
            mgr.stop_and_wait_internal().await;

            let state_dir = mgr.cfg.tsnet_state_dir();
            if state_dir.exists() {
                let mut last_err = None;
                for attempt in 0..5 {
                    match std::fs::remove_dir_all(&state_dir) {
                        Ok(()) => {
                            last_err = None;
                            break;
                        }
                        Err(e) => {
                            last_err = Some(e);
                            if attempt < 4 {
                                tokio::time::sleep(Duration::from_millis(150)).await;
                            }
                        }
                    }
                }
                if let Some(e) = last_err {
                    tracing::warn!(
                        "Failed cleanly removing tsnet_state directory ({}): {e}",
                        state_dir.display()
                    );
                }
            }

            mgr.start_embedded_tsnet_locked(0).await
        });

        match handle.await {
            Ok(info) => info,
            Err(e) => TunnelInfo {
                provider: "tsnet_embedded".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                detail: format!("tsnet reset task failed: {e}"),
                permanent: true,
            },
        }
    }

    fn schedule_auto_restart(
        weak_mgr: Weak<Self>,
        provider: SupervisedProvider,
        expected_gen: u64,
        next_attempt: u32,
    ) {
        let delay = restart_backoff_secs(next_attempt);
        tracing::warn!(
            "Tunnel sidecar ({provider:?}) exited unexpectedly; auto-restarting in {delay}s (attempt #{next_attempt})"
        );
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(delay)).await;
            let Some(mgr) = weak_mgr.upgrade() else {
                return;
            };
            if mgr.generation.load(Ordering::Acquire) != expected_gen {
                return;
            }
            let _guard = mgr.lifecycle_lock.lock().await;
            if mgr.generation.load(Ordering::Acquire) != expected_gen {
                return;
            }
            match provider {
                SupervisedProvider::TsnetEmbedded => {
                    let _ = mgr.start_embedded_tsnet_locked(next_attempt).await;
                }
                SupervisedProvider::CloudflareQuick => {
                    let _ = mgr.start_cloudflare_quick_locked(next_attempt).await;
                }
                SupervisedProvider::CloudflareNamed => {
                    let _ = mgr.start_cloudflare_named_locked(next_attempt).await;
                }
            }
        });
    }

    async fn start_auto_locked(self: &Arc<Self>) -> TunnelInfo {
        // 1. User explicitly configured a custom Cloudflare Named Tunnel token -> permanent custom domain.
        if !self.cfg.tunnel.named_tunnel_token.trim().is_empty() {
            return self.start_cloudflare_named_locked(0).await;
        }

        // 2. If user already has installed system Tailscale AND it is logged in & Running, reuse it seamlessly.
        if let Some(ts_path) = resolve_tailscale_exe(&self.cfg.tunnel.tailscale_path) {
            if is_system_tailscale_running(&ts_path).await {
                return self.start_system_tailscale_funnel(&ts_path).await;
            }
        }

        // 3. Zero-install driverless embedded tsnet Funnel (fixed *.ts.net, no VPN driver conflict).
        if resolve_tsnet_exe(&self.cfg).is_some() {
            return self.start_embedded_tsnet_locked(0).await;
        }

        // 4. Fallback to system Tailscale if installed (even if needing login), else Cloudflare Quick.
        if let Some(ts_path) = resolve_tailscale_exe(&self.cfg.tunnel.tailscale_path) {
            return self.start_system_tailscale_funnel(&ts_path).await;
        }

        self.start_cloudflare_quick_locked(0).await
    }

    async fn start_system_tailscale_or_tsnet_locked(self: &Arc<Self>) -> TunnelInfo {
        if let Some(ts_path) = resolve_tailscale_exe(&self.cfg.tunnel.tailscale_path) {
            return self.start_system_tailscale_funnel(&ts_path).await;
        }
        if resolve_tsnet_exe(&self.cfg).is_some() {
            tracing::info!(
                "System tailscale.exe not found; starting driverless embedded tsnet Funnel"
            );
            return self.start_embedded_tsnet_locked(0).await;
        }
        tracing::warn!(
            "Neither tailscale.exe nor deskuse-tsfunnel.exe found; falling back to Cloudflare Quick"
        );
        self.start_cloudflare_quick_locked(0).await
    }

    async fn start_embedded_tsnet_locked(self: &Arc<Self>, attempt: u32) -> TunnelInfo {
        self.stop_and_wait_internal().await;
        let my_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;

        let Some(sidecar_path) = resolve_tsnet_exe(&self.cfg) else {
            let status = UiMessage::key(self.runtime.locale(), "tunnel.sidecar_missing");
            self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                provider: "tsnet_embedded".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                message: status.text.clone(),
                message_i18n: status.i18n,
                permanent: true,
            });
            return TunnelInfo {
                provider: "tsnet_embedded".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                detail: status.text,
                permanent: true,
            };
        };

        let state_dir = self.cfg.tsnet_state_dir();
        let _ = std::fs::create_dir_all(&state_dir);
        let hostname = if self.cfg.tunnel.tsnet_hostname.trim().is_empty() {
            "deskuse".to_string()
        } else {
            self.cfg.tunnel.tsnet_hostname.trim().to_string()
        };
        let target = format!("http://127.0.0.1:{}", self.cfg.server.port);

        let mut cmd = Command::new(&sidecar_path);
        cmd.args([
            "--target",
            &target,
            "--hostname",
            &hostname,
            "--state-dir",
            &state_dir.to_string_lossy(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

        if !self.cfg.tunnel.tsnet_auth_key.trim().is_empty() {
            cmd.args(["--auth-key", self.cfg.tunnel.tsnet_auth_key.trim()]);
        }
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);

        let starting = UiMessage::key(self.runtime.locale(), "tunnel.tsnet_starting");
        self.runtime.set_tunnel_detail(TunnelStateSnapshot {
            provider: "tsnet_embedded".into(),
            phase: "starting".into(),
            public_url: None,
            action_url: None,
            message: starting.text,
            message_i18n: starting.i18n,
            permanent: true,
        });

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let msg = format!("failed spawning deskuse-tsfunnel.exe: {e}");
                self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: "tsnet_embedded".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    message: msg.clone(),
                    message_i18n: Default::default(),
                    permanent: true,
                });
                if self.cfg.tunnel.auto_restart {
                    Self::schedule_auto_restart(
                        Arc::downgrade(self),
                        SupervisedProvider::TsnetEmbedded,
                        my_gen,
                        attempt.saturating_add(1),
                    );
                }
                return TunnelInfo {
                    provider: "tsnet_embedded".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    detail: msg,
                    permanent: true,
                };
            }
        };

        let job = ProcessJob::new();
        if let (Some(ref j), Some(pid)) = (&job, child.id()) {
            j.assign_pid(pid);
        }

        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        let (done_tx, done_rx) = oneshot::channel::<()>();
        *self.managed.lock() = Some(ManagedChild {
            generation: my_gen,
            stop_tx: Some(stop_tx),
            done_rx: Some(done_rx),
        });

        let (tx, rx) = oneshot::channel::<TunnelInfo>();
        let tx_cell = Arc::new(Mutex::new(Some(tx)));
        let rt = Arc::clone(&self.runtime);
        let gen_ref = Arc::clone(&self.generation);
        let managed_ref = Arc::clone(&self.managed);
        let weak_mgr = Arc::downgrade(self);
        let auto_open = self.cfg.tunnel.auto_open_login_url;
        let auto_restart = self.cfg.tunnel.auto_restart;

        tokio::spawn(async move {
            let mut opened_urls: Vec<String> = Vec::new();
            let mut ready_since: Option<Instant> = None;
            let mut stopped_explicitly = false;

            if let Some(out_stream) = stdout {
                let mut reader = BufReader::new(out_stream);
                let mut line = String::new();
                loop {
                    tokio::select! {
                        _ = &mut stop_rx => {
                            stopped_explicitly = true;
                            break;
                        }
                        read_res = reader.read_line(&mut line) => {
                            match read_res {
                                Ok(0) | Err(_) => break,
                                Ok(_) => {
                                    if gen_ref.load(Ordering::Acquire) != my_gen {
                                        stopped_explicitly = true;
                                        break;
                                    }
                                    let trimmed = line.trim();
                                    if let Ok(ev) = serde_json::from_str::<TsnetEvent>(trimmed) {
                                        match ev.event.as_str() {
                                            "starting" => {
                                                let status = UiMessage::key(
                                                    rt.locale(),
                                                    "tunnel.tsnet_initializing",
                                                );
                                                rt.set_tunnel_detail(TunnelStateSnapshot {
                                                    provider: "tsnet_embedded".into(),
                                                    phase: "starting".into(),
                                                    public_url: None,
                                                    action_url: None,
                                                    message: status.text,
                                                    message_i18n: status.i18n,
                                                    permanent: true,
                                                });
                                            }
                                            "needs_login" => {
                                                let url = ev.auth_url.clone();
                                                let loc = rt.locale();
                                                let status =
                                                    UiMessage::key(loc, "tunnel.needs_login");
                                                let msg = status.text;
                                                rt.set_tunnel_detail(TunnelStateSnapshot {
                                                    provider: "tsnet_embedded".into(),
                                                    phase: "needs_login".into(),
                                                    public_url: None,
                                                    action_url: url.clone(),
                                                    message: msg.clone(),
                                                    message_i18n: status.i18n,
                                                    permanent: true,
                                                });
                                                if let Some(ref u) = url {
                                                    eprintln!("{} {u}", loc.t("cli.login_url"));
                                                    if auto_open && !opened_urls.contains(u) {
                                                        opened_urls.push(u.clone());
                                                        let _ = winuse_win32::launch_app_smart(u, &[]);
                                                    }
                                                }
                                                if let Some(sender) = tx_cell.lock().take() {
                                                    let _ = sender.send(TunnelInfo {
                                                        provider: "tsnet_embedded".into(),
                                                        phase: "needs_login".into(),
                                                        public_url: None,
                                                        action_url: url,
                                                        detail: msg,
                                                        permanent: true,
                                                    });
                                                }
                                            }
                                            "needs_funnel_enable" => {
                                                let url = ev.enable_url.clone();
                                                let loc = rt.locale();
                                                let status =
                                                    UiMessage::key(loc, "tunnel.needs_funnel");
                                                let msg = status.text;
                                                rt.set_tunnel_detail(TunnelStateSnapshot {
                                                    provider: "tsnet_embedded".into(),
                                                    phase: "needs_funnel_enable".into(),
                                                    public_url: None,
                                                    action_url: url.clone(),
                                                    message: msg.clone(),
                                                    message_i18n: status.i18n,
                                                    permanent: true,
                                                });
                                                if let Some(ref u) = url {
                                                    eprintln!("{} {u}", loc.t("cli.funnel_url"));
                                                    if auto_open && !opened_urls.contains(u) {
                                                        opened_urls.push(u.clone());
                                                        let _ = winuse_win32::launch_app_smart(u, &[]);
                                                    }
                                                }
                                                if let Some(sender) = tx_cell.lock().take() {
                                                    let _ = sender.send(TunnelInfo {
                                                        provider: "tsnet_embedded".into(),
                                                        phase: "needs_funnel_enable".into(),
                                                        public_url: None,
                                                        action_url: url,
                                                        detail: msg,
                                                        permanent: true,
                                                    });
                                                }
                                            }
                                            "issuing_cert" => {
                                                let domain_hint = ev
                                                    .dns_name
                                                    .as_deref()
                                                    .filter(|d| !d.is_empty())
                                                    .map(|d| format!(" ({d})"))
                                                    .unwrap_or_default();
                                                let status =
                                                    UiMessage::localized(rt.locale(), |l| {
                                                        l.tf(
                                                            "tunnel.issuing_cert",
                                                            &[("domain", &domain_hint)],
                                                        )
                                                    });
                                                let msg = status.text;
                                                rt.set_tunnel_detail(TunnelStateSnapshot {
                                                    provider: "tsnet_embedded".into(),
                                                    phase: "issuing_cert".into(),
                                                    public_url: None,
                                                    action_url: None,
                                                    message: msg.clone(),
                                                    message_i18n: status.i18n,
                                                    permanent: true,
                                                });
                                                eprintln!("[DeskUse] {msg}");
                                                if let Some(sender) = tx_cell.lock().take() {
                                                    let _ = sender.send(TunnelInfo {
                                                        provider: "tsnet_embedded".into(),
                                                        phase: "issuing_cert".into(),
                                                        public_url: None,
                                                        action_url: None,
                                                        detail: msg,
                                                        permanent: true,
                                                    });
                                                }
                                            }
                                            "cert_error" => {
                                                let status = match ev.message {
                                                    Some(raw) => UiMessage::plain(raw),
                                                    None => UiMessage::key(
                                                        rt.locale(),
                                                        "tunnel.cert_failed",
                                                    ),
                                                };
                                                let detail = status.text;
                                                tracing::warn!("deskuse-tsfunnel cert_error: {detail}");
                                                rt.set_tunnel_detail(TunnelStateSnapshot {
                                                    provider: "tsnet_embedded".into(),
                                                    phase: "error".into(),
                                                    public_url: None,
                                                    action_url: None,
                                                    message: detail.clone(),
                                                    message_i18n: status.i18n,
                                                    permanent: true,
                                                });
                                                if let Some(sender) = tx_cell.lock().take() {
                                                    let _ = sender.send(TunnelInfo {
                                                        provider: "tsnet_embedded".into(),
                                                        phase: "error".into(),
                                                        public_url: None,
                                                        action_url: None,
                                                        detail,
                                                        permanent: true,
                                                    });
                                                }
                                            }
                                            "ready" => {
                                                ready_since.get_or_insert_with(Instant::now);
                                                let pub_url = ev
                                                    .public_url
                                                    .map(|u| u.trim_end_matches('/').to_string());
                                                let loc = rt.locale();
                                                let status =
                                                    UiMessage::key(loc, "tunnel.tsnet_ready");
                                                let msg = status.text;
                                                rt.set_tunnel_detail(TunnelStateSnapshot {
                                                    provider: "tsnet_embedded".into(),
                                                    phase: "ready".into(),
                                                    public_url: pub_url.clone(),
                                                    action_url: None,
                                                    message: msg.clone(),
                                                    message_i18n: status.i18n,
                                                    permanent: true,
                                                });
                                                if let Some(ref u) = pub_url {
                                                    eprintln!(
                                                        "{} {u}/mcp",
                                                        loc.t("cli.mcp_url_ready")
                                                    );
                                                }
                                                if let Some(sender) = tx_cell.lock().take() {
                                                    let _ = sender.send(TunnelInfo {
                                                        provider: "tsnet_embedded".into(),
                                                        phase: "ready".into(),
                                                        public_url: pub_url,
                                                        action_url: None,
                                                        detail: msg,
                                                        permanent: true,
                                                    });
                                                }
                                            }
                                            "error" => {
                                                let status = match ev.message {
                                                    Some(raw) => UiMessage::plain(raw),
                                                    None => UiMessage::key(
                                                        rt.locale(),
                                                        "tunnel.tsnet_error",
                                                    ),
                                                };
                                                let msg = status.text;
                                                tracing::warn!("deskuse-tsfunnel error: {msg}");
                                                rt.set_tunnel_detail(TunnelStateSnapshot {
                                                    provider: "tsnet_embedded".into(),
                                                    phase: "error".into(),
                                                    public_url: None,
                                                    action_url: None,
                                                    message: msg.clone(),
                                                    message_i18n: status.i18n,
                                                    permanent: true,
                                                });
                                                if let Some(sender) = tx_cell.lock().take() {
                                                    let _ = sender.send(TunnelInfo {
                                                        provider: "tsnet_embedded".into(),
                                                        phase: "error".into(),
                                                        public_url: None,
                                                        action_url: None,
                                                        detail: msg,
                                                        permanent: true,
                                                    });
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                    line.clear();
                                }
                            }
                        }
                    }
                }
            } else {
                let _ = (&mut stop_rx).await;
                stopped_explicitly = true;
            }

            if stopped_explicitly || gen_ref.load(Ordering::Acquire) != my_gen {
                terminate_and_reap(child, stdin, job.as_ref()).await;
                let _ = done_tx.send(());
                return;
            }

            // Sidecar exited unexpectedly (stdout EOF). Reap exit code and update state.
            drop(stdin);
            let exit_res = child.wait().await;
            drop(job);
            let _ = done_tx.send(());

            // Clear our managed slot if it still points to this generation.
            {
                let mut slot = managed_ref.lock();
                if slot.as_ref().is_some_and(|m| m.generation == my_gen) {
                    *slot = None;
                }
            }

            if gen_ref.load(Ordering::Acquire) != my_gen {
                return;
            }

            let exit_desc = format_exit_status(&exit_res);
            let next_attempt = if ready_since
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(HEALTHY_RESET_SECS))
            {
                1
            } else {
                attempt.saturating_add(1)
            };
            let status = if auto_restart {
                let delay = restart_backoff_secs(next_attempt);
                UiMessage::localized(rt.locale(), |l| {
                    l.tf(
                        "tunnel.sidecar_exited_retry",
                        &[("exit", &exit_desc), ("sec", &delay)],
                    )
                })
            } else {
                UiMessage::localized(rt.locale(), |l| {
                    l.tf("tunnel.sidecar_exited", &[("exit", &exit_desc)])
                })
            };
            let msg = status.text;

            tracing::warn!("deskuse-tsfunnel exited unexpectedly: {exit_desc}");
            rt.set_tunnel_detail(TunnelStateSnapshot {
                provider: "tsnet_embedded".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                message: msg.clone(),
                message_i18n: status.i18n,
                permanent: true,
            });
            if let Some(sender) = tx_cell.lock().take() {
                let _ = sender.send(TunnelInfo {
                    provider: "tsnet_embedded".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    detail: msg,
                    permanent: true,
                });
            }

            if auto_restart {
                Self::schedule_auto_restart(
                    weak_mgr,
                    SupervisedProvider::TsnetEmbedded,
                    my_gen,
                    next_attempt,
                );
            }
        });

        // Wait briefly (up to 7s) for instant `ready` (cached cert) or immediate action/error,
        // without blocking the local /ui console.
        match tokio::time::timeout(Duration::from_secs(7), rx).await {
            Ok(Ok(info)) => info,
            _ => {
                let snap = self.runtime.tunnel_detail();
                TunnelInfo {
                    provider: snap.provider,
                    phase: snap.phase,
                    public_url: snap.public_url,
                    action_url: snap.action_url,
                    detail: if snap.message.is_empty() {
                        self.runtime
                            .locale()
                            .t("tunnel.connecting_background")
                            .into()
                    } else {
                        snap.message
                    },
                    permanent: true,
                }
            }
        }
    }

    async fn start_system_tailscale_funnel(&self, ts_path: &Path) -> TunnelInfo {
        self.stop_and_wait_internal().await;
        let dns_name = detect_tailscale_dns_name(ts_path).await;
        let target = format!("http://127.0.0.1:{}", self.cfg.server.port);

        let mut cmd = Command::new(ts_path);
        cmd.args(["funnel", "--bg", &target]).kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);

        match tokio::time::timeout(
            Duration::from_secs(SYSTEM_TAILSCALE_CMD_TIMEOUT_SECS),
            cmd.output(),
        )
        .await
        {
            Ok(Ok(out)) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                let combined = format!("{stdout}\n{stderr}");
                let public_url = extract_ts_https_url(&combined)
                    .or_else(|| dns_name.map(|d| format!("https://{d}")));

                if out.status.success() {
                    *self.started_system_funnel_exe.lock() = Some(ts_path.to_path_buf());
                    if let Some(ref url) = public_url {
                        let clean = url.trim_end_matches('/').to_string();
                        let status =
                            UiMessage::key(self.runtime.locale(), "tunnel.system_funnel_ready");
                        self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                            provider: "tailscale_funnel".into(),
                            phase: "ready".into(),
                            public_url: Some(clean.clone()),
                            action_url: None,
                            message: status.text.clone(),
                            message_i18n: status.i18n,
                            permanent: true,
                        });
                        return TunnelInfo {
                            provider: "tailscale_funnel".into(),
                            phase: "ready".into(),
                            public_url: Some(clean),
                            action_url: None,
                            detail: status.text,
                            permanent: true,
                        };
                    }
                }

                let action_url = extract_tailscale_action_url(&combined);
                let phase = if action_url
                    .as_deref()
                    .map(|u| u.contains("/f/funnel"))
                    .unwrap_or(false)
                {
                    "needs_funnel_enable"
                } else if action_url.is_some() {
                    "needs_login"
                } else {
                    "error"
                };

                tracing::warn!("tailscale funnel command returned non-zero: {combined}");
                self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: "tailscale_funnel".into(),
                    phase: phase.into(),
                    public_url: public_url.clone(),
                    action_url: action_url.clone(),
                    message: combined.trim().to_string(),
                    message_i18n: Default::default(),
                    permanent: true,
                });
                TunnelInfo {
                    provider: "tailscale_funnel".into(),
                    phase: phase.into(),
                    public_url,
                    action_url,
                    detail: combined.trim().to_string(),
                    permanent: true,
                }
            }
            Ok(Err(e)) => {
                let msg = format!("failed launching tailscale funnel: {e}");
                self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: "tailscale_funnel".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    message: msg.clone(),
                    message_i18n: Default::default(),
                    permanent: true,
                });
                TunnelInfo {
                    provider: "tailscale_funnel".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    detail: msg,
                    permanent: true,
                }
            }
            Err(_) => {
                let msg = format!(
                    "tailscale funnel timed out after {SYSTEM_TAILSCALE_CMD_TIMEOUT_SECS}s"
                );
                tracing::warn!("{msg}");
                self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: "tailscale_funnel".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    message: msg.clone(),
                    message_i18n: Default::default(),
                    permanent: true,
                });
                TunnelInfo {
                    provider: "tailscale_funnel".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    detail: msg,
                    permanent: true,
                }
            }
        }
    }

    async fn start_cloudflare_quick_locked(self: &Arc<Self>, attempt: u32) -> TunnelInfo {
        self.stop_and_wait_internal().await;
        let my_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;

        let Some(cf_path) = resolve_cloudflared_exe(&self.cfg.tunnel.cloudflared_path) else {
            self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                provider: "cloudflare_quick".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                message: "cloudflared.exe not found".into(),
                message_i18n: Default::default(),
                permanent: false,
            });
            return TunnelInfo {
                provider: "cloudflare_quick".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                detail: "cloudflared.exe not found".into(),
                permanent: false,
            };
        };

        // Isolate HOME / USERPROFILE so cloudflared NEVER loads stale ~/.cloudflared/config.yml!
        let isolated_home = self.cfg.data_dir_path().join("cf_quick_home");
        let _ = std::fs::create_dir_all(&isolated_home);

        let local_url = format!("http://127.0.0.1:{}", self.cfg.server.port);
        let mut cmd = Command::new(&cf_path);
        cmd.args([
            "tunnel",
            "--no-autoupdate",
            "--protocol",
            "http2",
            "--url",
            &local_url,
        ])
        .env("HOME", &isolated_home)
        .env("USERPROFILE", &isolated_home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let msg = format!("failed spawning cloudflared: {e}");
                self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: "cloudflare_quick".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    message: msg.clone(),
                    message_i18n: Default::default(),
                    permanent: false,
                });
                if self.cfg.tunnel.auto_restart {
                    Self::schedule_auto_restart(
                        Arc::downgrade(self),
                        SupervisedProvider::CloudflareQuick,
                        my_gen,
                        attempt.saturating_add(1),
                    );
                }
                return TunnelInfo {
                    provider: "cloudflare_quick".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    detail: msg,
                    permanent: false,
                };
            }
        };

        let job = ProcessJob::new();
        if let (Some(ref j), Some(pid)) = (&job, child.id()) {
            j.assign_pid(pid);
        }

        let stderr = child.stderr.take();
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        let (done_tx, done_rx) = oneshot::channel::<()>();
        *self.managed.lock() = Some(ManagedChild {
            generation: my_gen,
            stop_tx: Some(stop_tx),
            done_rx: Some(done_rx),
        });

        let (tx, rx) = oneshot::channel::<String>();
        let tx_cell = Arc::new(Mutex::new(Some(tx)));
        let rt = Arc::clone(&self.runtime);
        let gen_ref = Arc::clone(&self.generation);
        let managed_ref = Arc::clone(&self.managed);
        let weak_mgr = Arc::downgrade(self);
        let auto_restart = self.cfg.tunnel.auto_restart;

        tokio::spawn(async move {
            let re = Regex::new(r"https://[a-zA-Z0-9\-]+\.trycloudflare\.com").unwrap();
            let mut ready_since: Option<Instant> = None;
            let mut stopped_explicitly = false;

            if let Some(err_stream) = stderr {
                let mut reader = BufReader::new(err_stream);
                let mut line = String::new();
                loop {
                    tokio::select! {
                        _ = &mut stop_rx => {
                            stopped_explicitly = true;
                            break;
                        }
                        read_res = reader.read_line(&mut line) => {
                            match read_res {
                                Ok(0) | Err(_) => break,
                                Ok(_) => {
                                    if gen_ref.load(Ordering::Acquire) != my_gen {
                                        stopped_explicitly = true;
                                        break;
                                    }
                                    if let Some(m) = re.find(&line) {
                                        ready_since.get_or_insert_with(Instant::now);
                                        let url = m.as_str().to_string();
                                        let status = UiMessage::key(
                                            rt.locale(),
                                            "tunnel.cloudflare_quick_ready",
                                        );
                                        rt.set_tunnel_detail(TunnelStateSnapshot {
                                            provider: "cloudflare_quick".into(),
                                            phase: "ready".into(),
                                            public_url: Some(url.clone()),
                                            action_url: None,
                                            message: status.text,
                                            message_i18n: status.i18n,
                                            permanent: false,
                                        });
                                        if let Some(sender) = tx_cell.lock().take() {
                                            let _ = sender.send(url);
                                        }
                                    }
                                    line.clear();
                                }
                            }
                        }
                    }
                }
            } else {
                let _ = (&mut stop_rx).await;
                stopped_explicitly = true;
            }

            if stopped_explicitly || gen_ref.load(Ordering::Acquire) != my_gen {
                terminate_and_reap(child, None, job.as_ref()).await;
                let _ = done_tx.send(());
                return;
            }

            let exit_res = child.wait().await;
            drop(job);
            let _ = done_tx.send(());
            {
                let mut slot = managed_ref.lock();
                if slot.as_ref().is_some_and(|m| m.generation == my_gen) {
                    *slot = None;
                }
            }
            if gen_ref.load(Ordering::Acquire) != my_gen {
                return;
            }

            let exit_desc = format_exit_status(&exit_res);
            let next_attempt = if ready_since
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(HEALTHY_RESET_SECS))
            {
                1
            } else {
                attempt.saturating_add(1)
            };
            rt.set_tunnel_detail(TunnelStateSnapshot {
                provider: "cloudflare_quick".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                message: format!("cloudflared quick tunnel exited ({exit_desc})"),
                message_i18n: Default::default(),
                permanent: false,
            });
            if auto_restart {
                Self::schedule_auto_restart(
                    weak_mgr,
                    SupervisedProvider::CloudflareQuick,
                    my_gen,
                    next_attempt,
                );
            }
        });

        match tokio::time::timeout(Duration::from_secs(18), rx).await {
            Ok(Ok(url)) => TunnelInfo {
                provider: "cloudflare_quick".into(),
                phase: "ready".into(),
                public_url: Some(url),
                action_url: None,
                detail: "Cloudflare Quick Tunnel connected".into(),
                permanent: false,
            },
            _ => {
                let snap = self.runtime.tunnel_detail();
                TunnelInfo {
                    provider: "cloudflare_quick".into(),
                    phase: snap.phase,
                    public_url: snap.public_url,
                    action_url: None,
                    detail: if snap.message.is_empty() {
                        "Cloudflare Quick Tunnel starting in background".into()
                    } else {
                        snap.message
                    },
                    permanent: false,
                }
            }
        }
    }

    async fn start_cloudflare_named_locked(self: &Arc<Self>, attempt: u32) -> TunnelInfo {
        self.stop_and_wait_internal().await;
        let my_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;

        let Some(cf_path) = resolve_cloudflared_exe(&self.cfg.tunnel.cloudflared_path) else {
            return TunnelInfo {
                provider: "cloudflare_named".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                detail: "cloudflared.exe not found".into(),
                permanent: true,
            };
        };
        let token = self.cfg.tunnel.named_tunnel_token.trim();
        if token.is_empty() {
            return TunnelInfo {
                provider: "cloudflare_named".into(),
                phase: "error".into(),
                public_url: None,
                action_url: None,
                detail: "named_tunnel_token is empty".into(),
                permanent: true,
            };
        }

        let mut cmd = Command::new(&cf_path);
        cmd.args(["tunnel", "--no-autoupdate", "run", "--token", token])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);

        match cmd.spawn() {
            Ok(mut child) => {
                let job = ProcessJob::new();
                if let (Some(ref j), Some(pid)) = (&job, child.id()) {
                    j.assign_pid(pid);
                }

                let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
                let (done_tx, done_rx) = oneshot::channel::<()>();
                *self.managed.lock() = Some(ManagedChild {
                    generation: my_gen,
                    stop_tx: Some(stop_tx),
                    done_rx: Some(done_rx),
                });

                let rt = Arc::clone(&self.runtime);
                let gen_ref = Arc::clone(&self.generation);
                let managed_ref = Arc::clone(&self.managed);
                let weak_mgr = Arc::downgrade(self);
                let auto_restart = self.cfg.tunnel.auto_restart;

                tokio::spawn(async move {
                    let started_at = Instant::now();
                    tokio::select! {
                        _ = &mut stop_rx => {
                            terminate_and_reap(child, None, job.as_ref()).await;
                            let _ = done_tx.send(());
                        }
                        exit_res = child.wait() => {
                            drop(job);
                            let _ = done_tx.send(());
                            {
                                let mut slot = managed_ref.lock();
                                if slot.as_ref().is_some_and(|m| m.generation == my_gen) {
                                    *slot = None;
                                }
                            }
                            if gen_ref.load(Ordering::Acquire) != my_gen {
                                return;
                            }
                            let exit_desc = format_exit_status(&exit_res);
                            let next_attempt =
                                if started_at.elapsed() >= Duration::from_secs(HEALTHY_RESET_SECS) {
                                    1
                                } else {
                                    attempt.saturating_add(1)
                                };
                            rt.set_tunnel_detail(TunnelStateSnapshot {
                                provider: "cloudflare_named".into(),
                                phase: "error".into(),
                                public_url: None,
                                action_url: None,
                                message: format!("cloudflared named tunnel exited ({exit_desc})"),
                                message_i18n: Default::default(),
                                permanent: true,
                            });
                            if auto_restart {
                                Self::schedule_auto_restart(
                                    weak_mgr,
                                    SupervisedProvider::CloudflareNamed,
                                    my_gen,
                                    next_attempt,
                                );
                            }
                        }
                    }
                });

                let host = self.cfg.tunnel.public_hostname.trim();
                let public_url = if host.is_empty() {
                    None
                } else if host.starts_with("https://") {
                    Some(host.trim_end_matches('/').to_string())
                } else {
                    Some(format!("https://{}", host.trim_end_matches('/')))
                };
                let status = UiMessage::key(self.runtime.locale(), "tunnel.cloudflare_named_ready");
                self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: "cloudflare_named".into(),
                    phase: "ready".into(),
                    public_url: public_url.clone(),
                    action_url: None,
                    message: status.text,
                    message_i18n: status.i18n,
                    permanent: true,
                });
                TunnelInfo {
                    provider: "cloudflare_named".into(),
                    phase: "ready".into(),
                    public_url,
                    action_url: None,
                    detail: "Cloudflare Named Tunnel started".into(),
                    permanent: true,
                }
            }
            Err(e) => {
                let msg = format!("failed starting named tunnel: {e}");
                self.runtime.set_tunnel_detail(TunnelStateSnapshot {
                    provider: "cloudflare_named".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    message: msg.clone(),
                    message_i18n: Default::default(),
                    permanent: true,
                });
                if self.cfg.tunnel.auto_restart {
                    Self::schedule_auto_restart(
                        Arc::downgrade(self),
                        SupervisedProvider::CloudflareNamed,
                        my_gen,
                        attempt.saturating_add(1),
                    );
                }
                TunnelInfo {
                    provider: "cloudflare_named".into(),
                    phase: "error".into(),
                    public_url: None,
                    action_url: None,
                    detail: msg,
                    permanent: true,
                }
            }
        }
    }
}

pub fn resolve_tsnet_exe(cfg: &AppConfig) -> Option<PathBuf> {
    let configured = cfg.tunnel.tsnet_path.trim();
    if !configured.is_empty() && Path::new(configured).exists() {
        return Some(PathBuf::from(configured));
    }
    for exe_name in ["deskuse-tsfunnel.exe", "winuse-tsfunnel.exe"] {
        if let Ok(cur_exe) = std::env::current_exe() {
            if let Some(dir) = cur_exe.parent() {
                let sibling = dir.join(exe_name);
                if sibling.exists() {
                    return Some(sibling);
                }
            }
        }
        let in_data_bin = cfg.bin_dir().join(exe_name);
        if in_data_bin.exists() {
            return Some(in_data_bin);
        }
        if let Some(found) = which_in_path(exe_name) {
            return Some(found);
        }
    }
    None
}

pub fn resolve_tailscale_exe(configured: &str) -> Option<PathBuf> {
    if !configured.trim().is_empty() && Path::new(configured.trim()).exists() {
        return Some(PathBuf::from(configured.trim()));
    }
    let candidates = [
        r"C:\Program Files\Tailscale\tailscale.exe",
        r"C:\Program Files (x86)\Tailscale\tailscale.exe",
    ];
    for c in candidates {
        if Path::new(c).exists() {
            return Some(PathBuf::from(c));
        }
    }
    which_in_path("tailscale.exe")
}

pub fn resolve_cloudflared_exe(configured: &str) -> Option<PathBuf> {
    if !configured.trim().is_empty() && Path::new(configured.trim()).exists() {
        return Some(PathBuf::from(configured.trim()));
    }
    let candidates = [
        r"C:\Program Files (x86)\cloudflared\cloudflared.exe",
        r"C:\Program Files\cloudflared\cloudflared.exe",
    ];
    for c in candidates {
        if Path::new(c).exists() {
            return Some(PathBuf::from(c));
        }
    }
    which_in_path("cloudflared.exe")
}

fn which_in_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

pub async fn is_system_tailscale_running(ts_path: &Path) -> bool {
    let mut cmd = Command::new(ts_path);
    cmd.args(["status", "--json"]).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let Ok(Ok(out)) = tokio::time::timeout(
        Duration::from_secs(SYSTEM_TAILSCALE_CMD_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    else {
        return false;
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return false;
    };
    val.get("BackendState")
        .and_then(|v| v.as_str())
        .map(|s| s.eq_ignore_ascii_case("Running"))
        .unwrap_or(false)
}

pub async fn detect_tailscale_dns_name(ts_path: &Path) -> Option<String> {
    let mut cmd = Command::new(ts_path);
    cmd.args(["status", "--json"]).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(
        Duration::from_secs(SYSTEM_TAILSCALE_CMD_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    .ok()?
    .ok()?;
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    val.pointer("/Self/DNSName")
        .and_then(|v| v.as_str())
        .map(|s| s.trim_end_matches('.').to_string())
        .filter(|s| !s.is_empty())
}

fn extract_ts_https_url(text: &str) -> Option<String> {
    let re = Regex::new(r"https://[a-zA-Z0-9\.\-]+\.ts\.net").ok()?;
    re.find(text).map(|m| m.as_str().to_string())
}

fn extract_tailscale_action_url(text: &str) -> Option<String> {
    let re = Regex::new(r"https://login\.tailscale\.com/[a-zA-Z0-9\.\-/_?=&%]+").ok()?;
    re.find(text).map(|m| m.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_and_url_extractors_work() {
        assert_eq!(restart_backoff_secs(1), 3);
        assert_eq!(restart_backoff_secs(2), 6);
        assert_eq!(restart_backoff_secs(3), 12);
        assert_eq!(restart_backoff_secs(4), 24);
        assert_eq!(restart_backoff_secs(5), 30);
        assert_eq!(restart_backoff_secs(10), 30);
        assert_eq!(
            extract_ts_https_url("Available at https://gemini-winuse.tail-example.ts.net/ ok"),
            Some("https://gemini-winuse.tail-example.ts.net".to_string())
        );
        assert_eq!(
            extract_tailscale_action_url(
                "Enable at https://login.tailscale.com/f/funnel?node=abc123"
            ),
            Some("https://login.tailscale.com/f/funnel?node=abc123".to_string())
        );
    }

    #[tokio::test]
    async fn stop_and_wait_is_safe_when_idle_and_none_mode_returns_idle() {
        let mut cfg = AppConfig::default();
        cfg.tunnel.enabled = false;
        cfg.tunnel.mode = TunnelMode::None;
        let rt = RuntimeState::new(cfg.isolation.default_mode);
        let mgr = TunnelManager::new(cfg, Arc::clone(&rt));
        let info = mgr.start().await;
        assert_eq!(info.phase, "idle");
        mgr.stop_and_wait().await;
        assert_eq!(rt.tunnel_detail().phase, "idle");
    }
}
