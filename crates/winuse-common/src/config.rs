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
    /// Immediately yield control to user upon detecting real physical mouse/keyboard input.
    pub enable_human_yield: bool,
    /// Show non-intrusive click-through amber border overlay during AI desktop control.
    pub enable_amber_border: bool,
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
            enable_human_yield: true,
            enable_amber_border: true,
            consent_countdown_sec: 0,
            human_yield_cooldown_ms: 1500,
            enable_global_hotkey: true,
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
    /// Legacy `winuse` alias and 34 individual tool names remain callable via `tools/call` for full backward compatibility.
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
}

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
            let raw_val: serde_json::Value = serde_json::from_str(&raw).with_context(|| {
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
            let raw_val: serde_json::Value = serde_json::from_str(&raw).with_context(|| {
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
        let body = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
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
