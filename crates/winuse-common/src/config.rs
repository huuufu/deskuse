use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rand::distributions::Alphanumeric;
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::models::IsolationMode;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub public_base_url: String,
    pub allowed_origins: Vec<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 18765,
            public_base_url: String::new(),
            allowed_origins: vec![
                "https://gemini.google.com".to_string(),
                "https://aistudio.google.com".to_string(),
                "http://127.0.0.1".to_string(),
                "http://localhost".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    pub require_auth: bool,
    pub oauth_signing_secret: String,
    pub static_client_id: String,
    pub static_client_secret: String,
    pub local_bearer_token: String,
    pub access_token_ttl_sec: u64,
    pub refresh_token_ttl_sec: u64,
    pub require_pairing_code: bool,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            require_auth: true,
            oauth_signing_secret: random_token(48),
            static_client_id: format!("winuse-{}", random_hex(16)),
            static_client_secret: random_token(32),
            local_bearer_token: format!("wu_{}", random_token(36)),
            access_token_ttl_sec: 43200,
            refresh_token_ttl_sec: 2_592_000,
            require_pairing_code: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TunnelMode {
    /// Default order, preferring an address that stays the same between runs:
    /// 1) Cloudflare Named (if token configured)
    /// 2) Installed System Tailscale (if running)
    /// 3) Embedded driverless tsnet Funnel (no VPN client to install, stable *.ts.net address)
    #[default]
    Auto,
    /// Force embedded driverless tsnet Funnel (no Tailscale client or VPN driver needed)
    #[serde(alias = "tsnet_embedded", alias = "embedded")]
    Tsnet,
    /// Use system tailscale.exe Funnel (falls back to embedded tsnet if not installed)
    #[serde(alias = "tailscale_funnel", alias = "funnel")]
    Tailscale,
    #[serde(alias = "cloudflare_quick")]
    Quick,
    #[serde(alias = "cloudflare_named")]
    Named,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TunnelConfig {
    pub enabled: bool,
    pub mode: TunnelMode,
    pub cloudflared_path: String,
    pub tailscale_path: String,
    pub tsnet_path: String,
    pub tsnet_hostname: String,
    pub tsnet_auth_key: String,
    pub auto_open_login_url: bool,
    pub named_tunnel_token: String,
    pub public_hostname: String,
    pub auto_restart: bool,
}

impl Default for TunnelConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: TunnelMode::Auto,
            cloudflared_path: String::new(),
            tailscale_path: String::new(),
            tsnet_path: String::new(),
            tsnet_hostname: "deskuse".to_string(),
            tsnet_auth_key: String::new(),
            auto_open_login_url: true,
            named_tunnel_token: String::new(),
            public_hostname: String::new(),
            auto_restart: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureConfig {
    pub max_image_edge: u32,
    pub image_format: String,
    pub jpeg_quality: u8,
    pub som_max_elements: usize,
    pub enable_ocr_fallback: bool,
    pub ocr_min_uia_elements: usize,
    pub uia_max_depth: u32,
    pub uia_timeout_sec: f64,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            max_image_edge: 1280,
            image_format: "JPEG".to_string(),
            jpeg_quality: 78,
            som_max_elements: 120,
            enable_ocr_fallback: true,
            ocr_min_uia_elements: 8,
            uia_max_depth: 14,
            uia_timeout_sec: 2.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IsolationConfig {
    pub default_mode: IsolationMode,
    pub hyperv_vm_name: String,
    pub guest_agent_host: String,
    pub guest_agent_port: u16,
    pub guest_agent_token: String,
    pub sandbox_shared_dir: String,
    pub vdesktop_name: String,
}

impl Default for IsolationConfig {
    fn default() -> Self {
        Self {
            default_mode: IsolationMode::Host,
            hyperv_vm_name: String::new(),
            guest_agent_host: "127.0.0.1".to_string(),
            guest_agent_port: 18945,
            guest_agent_token: random_token(32),
            sandbox_shared_dir: String::new(),
            vdesktop_name: "DeskUseDesktop".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlGuardConfig {
    /// The AI may look, but not change anything: no mouse, no keyboard, no windows, no
    /// programs, no commands, no files, nothing in the browser.
    pub look_only: bool,
    /// Work with a window where it is, behind the person's own, whenever a call names one and it
    /// can be done without the mouse and the keyboard. Otherwise the window comes to the front.
    pub prefer_background: bool,
    /// Immediately yield control to user upon detecting real physical mouse/keyboard input.
    pub enable_human_yield: bool,
    /// Input that another program sends counts like that of the person at the PC. For people
    /// who use this PC through remote-control software or an input aid; a program that
    /// automates something else would interrupt the AI too. It never counts as a sign that a
    /// person is at the PC.
    pub count_remote_input: bool,
    /// Seconds without physical input after which such a pause ends by itself (0 = only when
    /// the person resumes). A takeover and an emergency stop never end by themselves.
    pub resume_after_idle_sec: u32,
    /// Light up the edges of the screens while the AI is in control.
    pub enable_amber_border: bool,
    /// What else is drawn on the desktop while the AI works.
    pub overlay: OverlayConfig,
    /// Optional countdown seconds before first desktop control turn (0 = immediate).
    pub consent_countdown_sec: u32,
    /// Cooldown window (ms) after user input before AI can automatically resume.
    pub human_yield_cooldown_ms: u64,
    /// Register the global emergency-stop hotkeys (Ctrl+Alt+F12 / Ctrl+Alt+Pause).
    pub enable_global_hotkey: bool,
}

impl Default for ControlGuardConfig {
    fn default() -> Self {
        Self {
            look_only: false,
            prefer_background: false,
            enable_human_yield: true,
            count_remote_input: false,
            resume_after_idle_sec: 10,
            enable_amber_border: true,
            overlay: OverlayConfig::default(),
            consent_countdown_sec: 0,
            human_yield_cooldown_ms: 1500,
            enable_global_hotkey: true,
        }
    }
}

/// The live overlay: what the person at the PC sees of the AI's work. Everything here is
/// drawing only; no setting changes what the AI may do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    /// The AI's own pointer with its light and label, the click rings, and the frame around
    /// the control it is about to use.
    pub pointer: bool,
    /// The pill at the top of the screen that says what happens, with the buttons that end a
    /// pause.
    pub status: bool,
    /// Seconds everything stays on the screen after the last action.
    pub linger_sec: u32,
    /// `auto` follows the animation setting of Windows, `full` always moves, `reduced` never
    /// does.
    pub motion: String,
    /// Show the overlay in screen recordings and screen sharing too. DeskUse's own
    /// screenshots never contain it.
    pub show_in_recordings: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            pointer: true,
            status: true,
            linger_sec: 12,
            motion: "auto".to_string(),
            show_in_recordings: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemToolsConfig {
    pub enable_shell: bool,
    pub enable_filesystem: bool,
    pub enable_documents: bool,
    pub enable_browser: bool,
    pub shell_default_timeout_sec: u64,
    pub max_file_read_bytes: usize,
    pub max_search_results: usize,
    pub allowed_roots: Vec<String>,
    pub chrome_cdp_url: String,
    /// The chrome_* tools, which work in the person's own Chrome through the DeskUse extension
    /// (`deskuse chrome-install`). Off unless turned on: with them, every connected AI client
    /// can act on the sites that Chrome profile is signed in to.
    pub enable_chrome_extension: bool,
    /// Sites the chrome_* tools neither read nor operate (banking, payment, crypto exchanges).
    /// `example.com` matches that host and its subdomains; `*word*` matches any host that
    /// contains `word`.
    pub chrome_blocked_sites: Vec<String>,
    /// `chrome_javascript`: the AI's own JavaScript in the person's signed-in pages. Off unless
    /// turned on: such a script can read password fields (also what Chrome filled in), tokens in
    /// storage and cookies that scripts may read, and do anything the person can do on the
    /// site, which makes the element-level rules of the other chrome_* tools moot.
    pub chrome_allow_javascript: bool,
}

/// Default `chrome_blocked_sites`: money moves on these sites.
pub fn default_chrome_blocked_sites() -> Vec<String> {
    [
        "*bank*",
        "paypal.com",
        "alipay.com",
        "tenpay.com",
        "pay.weixin.qq.com",
        "dashboard.stripe.com",
        "wise.com",
        "payoneer.com",
        "revolut.com",
        "venmo.com",
        "cash.app",
        "paypay.ne.jp",
        "smbc.co.jp",
        "mufg.jp",
        "netbk.co.jp",
        "jp-bank.japanpost.jp",
        "icbc.com.cn",
        "ccb.com",
        "abchina.com",
        "boc.cn",
        "cmbchina.com",
        "95559.com.cn",
        "binance.com",
        "coinbase.com",
        "okx.com",
        "bybit.com",
        "kraken.com",
        "bitflyer.com",
        "coincheck.com",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Is `host` covered by one of the `chrome_blocked_sites` entries?
pub fn host_is_blocked_site(host: &str, entries: &[String]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    entries.iter().any(|entry| {
        let e = entry.trim().to_ascii_lowercase();
        if let Some(word) = e.strip_prefix('*').and_then(|w| w.strip_suffix('*')) {
            !word.is_empty() && host.contains(word)
        } else {
            let e = e.trim_start_matches("*.").trim_end_matches('.');
            !e.is_empty() && (host == e || host.ends_with(&format!(".{e}")))
        }
    })
}

impl Default for SystemToolsConfig {
    fn default() -> Self {
        Self {
            enable_shell: true,
            enable_filesystem: true,
            enable_documents: true,
            enable_browser: true,
            shell_default_timeout_sec: 30,
            max_file_read_bytes: 2 * 1024 * 1024,
            max_search_results: 150,
            allowed_roots: Vec::new(),
            chrome_cdp_url: "http://127.0.0.1:9222".to_string(),
            enable_chrome_extension: false,
            chrome_blocked_sites: default_chrome_blocked_sites(),
            chrome_allow_javascript: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub data_dir: String,
    pub policy_path: String,
    pub server: ServerConfig,
    pub auth: AuthConfig,
    pub tunnel: TunnelConfig,
    pub capture: CaptureConfig,
    pub isolation: IsolationConfig,
    pub control_guard: ControlGuardConfig,
    pub system_tools: SystemToolsConfig,
    /// Approval prompts off (true = high-risk actions run without asking; only the always-denied L4 rules apply).
    pub autonomous_mode: bool,
    /// Expose a single unified tool (`deskuse`) in `tools/list` so web clients only ask "Always allow" ONCE for all capabilities.
    /// Legacy `winuse` alias and 40 individual tool names remain callable via `tools/call` for full backward compatibility.
    pub compact_tool_mode: bool,
    pub auto_open_pip: bool,
    pub start_minimized: bool,
    pub log_level: String,
    /// UI language as a BCP 47 tag (`en`, `ja`, `zh-CN`, ...) or `auto` to follow the Windows
    /// display language. `--lang` and `DESKUSE_LANG` take precedence; an unsupported value
    /// falls back to the closest compiled locale and finally to English.
    pub language: String,
    /// Runtime-only flag set when an older config.json without `autonomous_mode` was loaded.
    #[serde(skip)]
    pub legacy_autonomous_upgraded: bool,
    /// Runtime-only record of the exact config file path loaded/created (for `--config` isolation).
    #[serde(skip)]
    pub loaded_config_path: Option<PathBuf>,
    /// Runtime-only: whether this configuration was read by [`AppConfig::load_or_create`] or
    /// [`AppConfig::load_readonly`] (see [`ConfigOrigin`]).
    #[serde(skip)]
    pub origin: ConfigOrigin,
}

/// Where a configuration came from. Only the loaders can mark one as read from disk; any other
/// code (every test included) can only make the default, "made in code". The tool registry
/// connects to the Chrome extension of the PC only for a configuration read from disk, so that
/// no configuration built in code, whatever its fields say, can reach the person's Chrome.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConfigOrigin {
    from_disk: bool,
}

impl ConfigOrigin {
    pub fn is_from_disk(&self) -> bool {
        self.from_disk
    }
}

const FROM_DISK: ConfigOrigin = ConfigOrigin { from_disk: true };

impl Default for AppConfig {
    fn default() -> Self {
        let data_dir = default_data_dir();
        let policy_path = data_dir.join("policy.yaml");
        let sandbox_shared_dir = data_dir.join("sandbox_share");
        let isolation = IsolationConfig {
            sandbox_shared_dir: sandbox_shared_dir.to_string_lossy().to_string(),
            ..Default::default()
        };

        Self {
            data_dir: data_dir.to_string_lossy().to_string(),
            policy_path: policy_path.to_string_lossy().to_string(),
            server: ServerConfig::default(),
            auth: AuthConfig::default(),
            tunnel: TunnelConfig::default(),
            capture: CaptureConfig::default(),
            isolation,
            control_guard: ControlGuardConfig::default(),
            system_tools: SystemToolsConfig::default(),
            autonomous_mode: true,
            compact_tool_mode: true,
            auto_open_pip: true,
            start_minimized: false,
            log_level: "INFO".to_string(),
            language: crate::i18n::LANG_AUTO.to_string(),
            legacy_autonomous_upgraded: false,
            loaded_config_path: None,
            origin: ConfigOrigin::default(),
        }
    }
}

impl AppConfig {
    pub fn data_dir_path(&self) -> PathBuf {
        PathBuf::from(&self.data_dir)
    }

    pub fn config_file_path(&self) -> PathBuf {
        self.loaded_config_path
            .clone()
            .unwrap_or_else(|| self.data_dir_path().join("config.json"))
    }

    pub fn oauth_store_path(&self) -> PathBuf {
        self.data_dir_path().join("oauth").join("store.json")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.data_dir_path().join("exports")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir_path().join("logs")
    }

    pub fn tsnet_state_dir(&self) -> PathBuf {
        self.data_dir_path().join("tsnet_state")
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.data_dir_path().join("bin")
    }

    fn config_parent_dir(config_path: &Path) -> PathBuf {
        let raw_parent = match config_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        };
        if raw_parent.is_absolute() {
            raw_parent
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(&raw_parent))
                .unwrap_or(raw_parent)
        }
    }

    /// Read-only config loader for diagnostic / packaging subcommands (`build-skill`,
    /// `tools`, `doctor`, `autostart`, `benchmark`). Reads an existing config file if
    /// present, otherwise returns in-memory defaults without creating directories or
    /// writing `config.json` into `%LOCALAPPDATA%\DeskUse`.
    pub fn load_readonly(custom_path: Option<&Path>) -> Result<Self> {
        let config_path = match custom_path {
            Some(p) => p.to_path_buf(),
            None => default_data_dir().join("config.json"),
        };

        if config_path.exists() {
            let raw = fs::read_to_string(&config_path)
                .with_context(|| format!("failed reading config at {}", config_path.display()))?;
            let raw_val: serde_json::Value = parse_json(&raw).with_context(|| {
                format!("failed parsing config JSON at {}", config_path.display())
            })?;
            let had_autonomous_key = raw_val
                .as_object()
                .map(|m| m.contains_key("autonomous_mode"))
                .unwrap_or(false);
            let has_explicit_data_dir = raw_val
                .get("data_dir")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty());
            let has_explicit_policy_path = raw_val
                .get("policy_path")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty());
            let has_explicit_sandbox_dir = raw_val
                .get("isolation")
                .and_then(|i| i.get("sandbox_shared_dir"))
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty());

            let mut parsed: AppConfig = serde_json::from_value(raw_val).with_context(|| {
                format!("failed decoding config JSON at {}", config_path.display())
            })?;
            if !had_autonomous_key {
                parsed.legacy_autonomous_upgraded = true;
            }
            if (custom_path.is_some() && !has_explicit_data_dir) || parsed.data_dir.is_empty() {
                let parent = Self::config_parent_dir(&config_path);
                parsed.data_dir = parent.to_string_lossy().to_string();
            }
            if (custom_path.is_some() && !has_explicit_policy_path) || parsed.policy_path.is_empty()
            {
                parsed.policy_path = parsed
                    .data_dir_path()
                    .join("policy.yaml")
                    .to_string_lossy()
                    .to_string();
            }
            if custom_path.is_some() && !has_explicit_sandbox_dir {
                parsed.isolation.sandbox_shared_dir = parsed
                    .data_dir_path()
                    .join("sandbox_share")
                    .to_string_lossy()
                    .to_string();
            }
            parsed.loaded_config_path = Some(config_path);
            parsed.origin = FROM_DISK;
            Ok(parsed)
        } else {
            let mut fresh = AppConfig::default();
            if custom_path.is_some() {
                let parent = Self::config_parent_dir(&config_path);
                fresh.data_dir = parent.to_string_lossy().to_string();
                fresh.policy_path = parent.join("policy.yaml").to_string_lossy().to_string();
                fresh.isolation.sandbox_shared_dir =
                    parent.join("sandbox_share").to_string_lossy().to_string();
            }
            fresh.loaded_config_path = Some(config_path);
            fresh.origin = FROM_DISK;
            Ok(fresh)
        }
    }

    pub fn load_or_create(custom_path: Option<&Path>) -> Result<Self> {
        let config_path = match custom_path {
            Some(p) => p.to_path_buf(),
            None => default_data_dir().join("config.json"),
        };

        let mut dirty = !config_path.exists();
        let mut cfg = if config_path.exists() {
            let raw = fs::read_to_string(&config_path)
                .with_context(|| format!("failed reading config at {}", config_path.display()))?;
            let raw_val: serde_json::Value = parse_json(&raw).with_context(|| {
                format!("failed parsing config JSON at {}", config_path.display())
            })?;
            let had_autonomous_key = raw_val
                .as_object()
                .map(|m| m.contains_key("autonomous_mode"))
                .unwrap_or(false);
            let has_explicit_data_dir = raw_val
                .get("data_dir")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty());
            let has_explicit_policy_path = raw_val
                .get("policy_path")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty());
            let has_explicit_sandbox_dir = raw_val
                .get("isolation")
                .and_then(|i| i.get("sandbox_shared_dir"))
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty());

            let mut parsed: AppConfig = serde_json::from_value(raw_val).with_context(|| {
                format!("failed decoding config JSON at {}", config_path.display())
            })?;
            if !had_autonomous_key {
                parsed.legacy_autonomous_upgraded = true;
            }
            if custom_path.is_some() && !has_explicit_data_dir {
                let parent = Self::config_parent_dir(&config_path);
                parsed.data_dir = parent.to_string_lossy().to_string();
                dirty = true;
            }
            if custom_path.is_some() && !has_explicit_policy_path {
                parsed.policy_path = parsed
                    .data_dir_path()
                    .join("policy.yaml")
                    .to_string_lossy()
                    .to_string();
                dirty = true;
            }
            if custom_path.is_some() && !has_explicit_sandbox_dir {
                parsed.isolation.sandbox_shared_dir = parsed
                    .data_dir_path()
                    .join("sandbox_share")
                    .to_string_lossy()
                    .to_string();
                dirty = true;
            }
            parsed
        } else {
            let mut fresh = AppConfig::default();
            if custom_path.is_some() {
                let parent = Self::config_parent_dir(&config_path);
                fresh.data_dir = parent.to_string_lossy().to_string();
                fresh.policy_path = parent.join("policy.yaml").to_string_lossy().to_string();
                fresh.isolation.sandbox_shared_dir =
                    parent.join("sandbox_share").to_string_lossy().to_string();
            }
            fresh
        };

        if cfg.data_dir.is_empty() {
            cfg.data_dir = if custom_path.is_some() {
                Self::config_parent_dir(&config_path)
                    .to_string_lossy()
                    .to_string()
            } else {
                default_data_dir().to_string_lossy().to_string()
            };
            dirty = true;
        }
        if cfg.policy_path.is_empty() {
            cfg.policy_path = cfg
                .data_dir_path()
                .join("policy.yaml")
                .to_string_lossy()
                .to_string();
            dirty = true;
        }
        cfg.loaded_config_path = Some(config_path.clone());
        cfg.origin = FROM_DISK;
        if cfg.auth.oauth_signing_secret.is_empty() {
            cfg.auth.oauth_signing_secret = random_token(48);
            dirty = true;
        }
        if cfg.auth.static_client_id.is_empty() {
            cfg.auth.static_client_id = format!("winuse-{}", random_hex(16));
            dirty = true;
        }
        if cfg.auth.static_client_secret.is_empty() {
            cfg.auth.static_client_secret = random_token(32);
            dirty = true;
        }
        if cfg.auth.local_bearer_token.is_empty() {
            cfg.auth.local_bearer_token = format!("wu_{}", random_token(36));
            dirty = true;
        }
        if cfg.isolation.guest_agent_token.is_empty() {
            cfg.isolation.guest_agent_token = random_token(32);
            dirty = true;
        }

        cfg.ensure_dirs()?;
        if dirty {
            cfg.save_to(&config_path)?;
        }
        Ok(cfg)
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        let base = self.data_dir_path();
        fs::create_dir_all(&base)?;
        fs::create_dir_all(base.join("oauth"))?;
        fs::create_dir_all(base.join("logs"))?;
        fs::create_dir_all(base.join("exports"))?;
        if !self.isolation.sandbox_shared_dir.is_empty() {
            let _ = fs::create_dir_all(&self.isolation.sandbox_shared_dir);
        }
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        let path = self.config_file_path();
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        replace_config_file(path, &serde_json::to_string_pretty(self)?)
    }
}

/// Write the file as a whole, so that nobody ever reads half of it. The copy that is written
/// first holds every secret of the configuration, so it does not stay when it cannot take the
/// place of the file (another program has it open, or it is read-only).
pub fn replace_config_file(path: &Path, body: &str) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let done = fs::write(&tmp, body).and_then(|()| fs::rename(&tmp, path));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done.with_context(|| format!("failed writing config at {}", path.display()))
}

/// Windows PowerShell 5.1 and some editors put a byte order mark at the beginning of a file.
fn parse_json(text: &str) -> serde_json::Result<serde_json::Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
}

pub fn default_data_dir() -> PathBuf {
    for env_key in ["DESKUSE_DATA_DIR", "GEMINI_WINUSE_DATA_DIR"] {
        if let Ok(override_dir) = std::env::var(env_key) {
            if !override_dir.trim().is_empty() {
                return PathBuf::from(override_dir);
            }
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DeskUse")
}

pub fn random_token(len: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

pub fn random_hex(len: usize) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| HEX[rng.gen_range(0..16)] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_python_config_json() {
        let legacy = r#"{
          "data_dir": "C:\\Users\\Alice\\AppData\\Local\\GeminiWinUse",
          "policy_path": "C:\\Users\\Alice\\AppData\\Local\\GeminiWinUse\\policy.yaml",
          "server": { "host": "127.0.0.1", "port": 18765, "public_base_url": "" },
          "auth": { "require_auth": true, "oauth_signing_secret": "abc" },
          "tunnel": { "enabled": true, "mode": "quick", "cloudflared_path": "C:\\cf.exe" },
          "capture": { "max_image_edge": 1440, "jpeg_quality": 86 },
          "isolation": { "default_mode": "host" }
        }"#;
        let cfg: AppConfig = serde_json::from_str(legacy).expect("must parse legacy json");
        assert_eq!(cfg.server.port, 18765);
        assert_eq!(cfg.tunnel.mode, TunnelMode::Quick);
        assert!(cfg.control_guard.enable_human_yield);
        assert!(cfg.system_tools.enable_shell);
        // Configs written before runtime i18n have no `language` key: follow the OS language.
        assert_eq!(cfg.language, "auto");
        let with_lang: AppConfig = serde_json::from_str(r#"{ "language": "ja" }"#).unwrap();
        assert_eq!(with_lang.language, "ja");
    }

    #[test]
    fn a_config_with_a_byte_order_mark_is_read() {
        let dir = std::env::temp_dir().join(format!("winuse_mark_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "\u{feff}{ \"language\": \"ja\" }").unwrap();
        for load in [AppConfig::load_readonly, AppConfig::load_or_create] {
            assert_eq!(load(Some(&path)).unwrap().language, "ja");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// The copy that is written before the file is replaced has the bearer token in it.
    #[test]
    fn a_failed_save_leaves_no_copy_of_the_secrets() {
        let dir = std::env::temp_dir().join(format!("deskuse-save-{}", random_hex(16)));
        let path = dir.join("config.json");
        let copy = dir.join("config.json.tmp");
        let cfg = AppConfig::default();
        cfg.save_to(&path).unwrap();
        assert!(path.is_file() && !copy.exists());
        // A folder cannot be replaced by a file.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(cfg.save_to(&path).is_err());
        assert!(!copy.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_config_without_the_chrome_javascript_switch_loads_with_it_off() {
        // A config.json written before the switch existed, with the extension turned on.
        let older = r#"{ "system_tools": { "enable_chrome_extension": true, "chrome_blocked_sites": ["example.com"] } }"#;
        let cfg: AppConfig = serde_json::from_str(older).expect("must parse");
        assert!(cfg.system_tools.enable_chrome_extension);
        assert!(!cfg.system_tools.chrome_allow_javascript);
        assert_eq!(cfg.system_tools.chrome_blocked_sites, vec!["example.com"]);
        assert!(!SystemToolsConfig::default().chrome_allow_javascript);
        let on: AppConfig =
            serde_json::from_str(r#"{ "system_tools": { "chrome_allow_javascript": true } }"#)
                .unwrap();
        assert!(on.system_tools.chrome_allow_javascript);
        // Written back, the switch is in the file, so that the person can find it.
        let text = serde_json::to_string(&AppConfig::default()).unwrap();
        assert!(text.contains("\"chrome_allow_javascript\":false"), "{text}");
        // Only the loaders mark a configuration as the person's own.
        assert!(AppConfig::default().loaded_config_path.is_none());
    }

    #[test]
    fn only_the_loaders_mark_a_configuration_as_read_from_disk() {
        // Made in code, parsed from text, or with a file path set by hand: made in code.
        assert!(!AppConfig::default().origin.is_from_disk());
        let parsed: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(!parsed.origin.is_from_disk());
        let by_hand = AppConfig {
            loaded_config_path: Some(std::env::temp_dir().join("config.json")),
            ..AppConfig::default()
        };
        assert!(!by_hand.origin.is_from_disk());
        // Read by a loader (a configuration in a temporary folder, read only).
        let tmp = std::env::temp_dir().join(format!("winuse_cfg_origin_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join("custom.json");
        fs::write(&path, "{}").unwrap();
        let loaded = AppConfig::load_readonly(Some(&path)).unwrap();
        assert!(loaded.origin.is_from_disk());
        assert!(loaded.clone().origin.is_from_disk());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn custom_config_without_data_dir_isolates_to_config_parent() {
        let tmp = std::env::temp_dir().join(format!("winuse_cfg_iso_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let cfg_path = tmp.join("custom.json");
        fs::write(
            &cfg_path,
            r#"{ "server": { "host": "127.0.0.1", "port": 29999 }, "tunnel": { "mode": "none" } }"#,
        )
        .unwrap();

        let ro = AppConfig::load_readonly(Some(&cfg_path)).unwrap();
        assert_eq!(ro.data_dir_path(), tmp);
        assert_eq!(ro.config_file_path(), cfg_path);
        assert_eq!(PathBuf::from(&ro.policy_path), tmp.join("policy.yaml"));
        assert_eq!(ro.oauth_store_path(), tmp.join("oauth").join("store.json"));
        assert_eq!(
            PathBuf::from(&ro.isolation.sandbox_shared_dir),
            tmp.join("sandbox_share")
        );

        let rw = AppConfig::load_or_create(Some(&cfg_path)).unwrap();
        assert_eq!(rw.data_dir_path(), tmp);
        assert_eq!(rw.config_file_path(), cfg_path);
        assert_eq!(PathBuf::from(&rw.policy_path), tmp.join("policy.yaml"));
        assert!(tmp.join("oauth").exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
