use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Serialize;
use winuse_common::{WinUseError, WinUseResult};

pub const AUTOSTART_REG_VALUE_NAME: &str = "DeskUse";
#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const STARTUP_APPROVED_RUN_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[derive(Debug, Clone, Serialize)]
pub struct AutostartStatus {
    pub enabled: bool,
    pub approved: bool,
    pub target_exists: bool,
    pub matches_this_exe: bool,
    pub command: Option<String>,
    pub registry_key: String,
    pub value_name: String,
}

fn resolve_wscript_exe() -> String {
    if let Some(sys_root) = std::env::var_os("SystemRoot") {
        let candidate = PathBuf::from(sys_root).join("System32").join("wscript.exe");
        if candidate.exists() {
            return format!("\"{}\"", candidate.display());
        }
    }
    let fallback = Path::new(r"C:\Windows\System32\wscript.exe");
    if fallback.exists() {
        return format!("\"{}\"", fallback.display());
    }
    "wscript.exe".to_string()
}

/// The `--config <path>` value of a command line (without the program name), read the way the
/// CLI reads its global option: `--config <path>` or `--config=<path>`, anywhere before `--`.
fn config_arg_from<I: IntoIterator<Item = OsString>>(args: I) -> Option<PathBuf> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            return None;
        }
        if arg == "--config" {
            return args.next().filter(|v| !v.is_empty()).map(PathBuf::from);
        }
        if let Some(value) = arg.to_str().and_then(|s| s.strip_prefix("--config=")) {
            return (!value.is_empty()).then(|| PathBuf::from(value));
        }
    }
    None
}

/// The config file to put into the start-at-login command: the `--config` path of the command
/// line `args`, made absolute, unless it is the default location (then the plain command
/// already starts the same instance).
fn custom_config_for_autostart<I: IntoIterator<Item = OsString>>(
    args: I,
    default_config: &Path,
) -> Option<PathBuf> {
    let raw = config_arg_from(args)?;
    let absolute = std::path::absolute(&raw).unwrap_or(raw);
    (normalize_path_key(&absolute) != normalize_path_key(default_config)).then_some(absolute)
}

/// The custom config file this process runs with, if any.
fn custom_config_of_this_process() -> Option<PathBuf> {
    custom_config_for_autostart(
        std::env::args_os().skip(1),
        &winuse_common::default_data_dir().join("config.json"),
    )
}

/// Whether a `start-deskuse-autostart.vbs` passes its own arguments on to the program. The
/// script shipped since this change does; one from an older bundle starts the program with
/// fixed arguments and would drop `--config`.
fn launcher_script_forwards_arguments(script_text: &str) -> bool {
    script_text
        .to_ascii_lowercase()
        .contains("wscript.arguments")
}

/// Build the silent background command line registered under HKCU\...\Run.
/// Prefers sibling `start-deskuse-autostart.vbs` (runs completely console-less in tray)
/// invoked via full `System32\wscript.exe` path.
///
/// `config_path` is the custom `--config` file of the running instance (`None` for the default
/// location). It is part of the registered command, so the instance that starts at sign-in is
/// the one whose start-at-login switch was turned on, not the default configuration. The
/// launcher script is only used with a config path when it forwards arguments; otherwise the
/// program is registered directly, which keeps the config at the cost of a console window.
pub fn build_autostart_command(exe_path: &Path, config_path: Option<&Path>) -> String {
    let config_arg = config_path
        .map(|p| format!(" --config \"{}\"", p.display()))
        .unwrap_or_default();
    if let Some(dir) = exe_path.parent() {
        for vbs_name in ["start-deskuse-autostart.vbs", "start-winuse-autostart.vbs"] {
            let silent_vbs = dir.join(vbs_name);
            if silent_vbs.exists() {
                let forwards = config_path.is_none()
                    || std::fs::read_to_string(&silent_vbs)
                        .map(|text| launcher_script_forwards_arguments(&text))
                        .unwrap_or(false);
                if forwards {
                    let wscript = resolve_wscript_exe();
                    return format!("{wscript} //B \"{}\"{config_arg}", silent_vbs.display());
                }
            }
        }
    }
    format!("\"{}\"{config_arg} serve --silent", exe_path.display())
}

/// Interpret Windows `Explorer\StartupApproved\Run` binary payload.
/// Missing entry means never disabled in Task Manager (`true`).
/// Leading byte `0x02` or `0x06` indicates enabled; `0x03`, `0x07`, `0x01`, etc. indicate disabled.
pub fn is_startup_approved_bytes(bytes: Option<&[u8]>) -> bool {
    match bytes {
        None => true,
        Some([]) => true,
        Some([first, ..]) => matches!(*first, 0x02 | 0x06),
    }
}

fn normalize_path_key(p: &Path) -> String {
    let resolved = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = resolved.to_string_lossy().replace('/', "\\");
    s.strip_prefix(r"\\?\")
        .unwrap_or(&s)
        .trim()
        .to_ascii_lowercase()
}

/// Extract the target script (`.vbs`) or executable (`.exe`) referenced by a `Run` command line.
fn extract_target_path_from_command(cmd: &str) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Collect quoted segments first.
    let mut quoted: Vec<&str> = Vec::new();
    let mut rest = trimmed;
    while let Some(start) = rest.find('"') {
        let after_start = &rest[start + 1..];
        let Some(end) = after_start.find('"') else {
            break;
        };
        quoted.push(&after_start[..end]);
        rest = &after_start[end + 1..];
    }

    // If invoked via wscript.exe, the second quoted path (or any `.vbs` token) is the launcher target.
    if let Some(vbs) = quoted
        .iter()
        .find(|s| s.to_ascii_lowercase().ends_with(".vbs"))
    {
        return Some(PathBuf::from(vbs));
    }
    if let Some(first_q) = quoted.first() {
        if !first_q.to_ascii_lowercase().ends_with("wscript.exe") {
            return Some(PathBuf::from(first_q));
        }
    }

    // Fallback for unquoted commands.
    for token in trimmed.split_whitespace() {
        let clean = token.trim_matches('"');
        let lower = clean.to_ascii_lowercase();
        if lower.ends_with(".vbs") {
            return Some(PathBuf::from(clean));
        }
    }
    trimmed
        .split_whitespace()
        .next()
        .map(|s| PathBuf::from(s.trim_matches('"')))
}

/// Inspect a registered `Run` command string against disk existence and the currently running exe.
/// Returns `(target_exists, matches_this_exe)`.
pub fn inspect_autostart_command(cmd: &str, current_exe: Option<&Path>) -> (bool, bool) {
    let Some(target) = extract_target_path_from_command(cmd) else {
        return (false, false);
    };
    let is_vbs = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("vbs"))
        .unwrap_or(false);

    if is_vbs {
        let sibling_exe = target.parent().map(|p| {
            let new_exe = p.join("deskuse.exe");
            if new_exe.exists() {
                new_exe
            } else {
                let old_exe = p.join("gemini-winuse.exe");
                if old_exe.exists() {
                    old_exe
                } else {
                    new_exe
                }
            }
        });
        let target_exists =
            target.exists() && sibling_exe.as_ref().map(|p| p.exists()).unwrap_or(false);
        let matches = match (current_exe, sibling_exe.as_deref()) {
            (Some(cur), Some(sib)) => normalize_path_key(cur) == normalize_path_key(sib),
            _ => false,
        };
        (target_exists, matches)
    } else {
        let target_exists = target.exists();
        let matches = match current_exe {
            Some(cur) => normalize_path_key(cur) == normalize_path_key(&target),
            None => false,
        };
        (target_exists, matches)
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY,
        REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    };

    struct RegKeyGuard(HKEY);

    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = RegCloseKey(self.0);
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn get_autostart_command() -> Option<String> {
        unsafe {
            let subkey = to_wide(RUN_SUBKEY);
            let value_name = to_wide(AUTOSTART_REG_VALUE_NAME);
            let mut raw_hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_QUERY_VALUE,
                &mut raw_hkey,
            )
            .is_err()
            {
                return None;
            }
            let hkey = RegKeyGuard(raw_hkey);

            let mut val_type = REG_VALUE_TYPE(0);
            let mut byte_len: u32 = 0;
            let q1 = RegQueryValueExW(
                hkey.0,
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut val_type),
                None,
                Some(&mut byte_len),
            );
            if q1.is_err() || byte_len < 2 {
                return None;
            }

            let mut buf = vec![0u8; byte_len as usize];
            let q2 = RegQueryValueExW(
                hkey.0,
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr()),
                Some(&mut byte_len),
            );
            if q2.is_err() {
                return None;
            }

            let wide: Vec<u16> = buf[..byte_len as usize]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&w| w != 0)
                .collect();
            let s = String::from_utf16_lossy(&wide).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        }
    }

    pub fn is_startup_approved() -> bool {
        unsafe {
            let subkey = to_wide(STARTUP_APPROVED_RUN_SUBKEY);
            let value_name = to_wide(AUTOSTART_REG_VALUE_NAME);
            let mut raw_hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_QUERY_VALUE,
                &mut raw_hkey,
            )
            .is_err()
            {
                return true;
            }
            let hkey = RegKeyGuard(raw_hkey);

            let mut val_type = REG_VALUE_TYPE(0);
            let mut byte_len: u32 = 0;
            let q1 = RegQueryValueExW(
                hkey.0,
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut val_type),
                None,
                Some(&mut byte_len),
            );
            if q1.is_err() || byte_len == 0 || val_type != REG_BINARY {
                return true;
            }

            let mut buf = vec![0u8; byte_len as usize];
            let q2 = RegQueryValueExW(
                hkey.0,
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr()),
                Some(&mut byte_len),
            );
            if q2.is_err() {
                return true;
            }
            is_startup_approved_bytes(Some(&buf[..byte_len as usize]))
        }
    }

    fn clear_startup_approved_override() {
        unsafe {
            let subkey = to_wide(STARTUP_APPROVED_RUN_SUBKEY);
            let value_name = to_wide(AUTOSTART_REG_VALUE_NAME);
            let mut raw_hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut raw_hkey,
            )
            .is_err()
            {
                return;
            }
            let hkey = RegKeyGuard(raw_hkey);
            let _ = RegDeleteValueW(hkey.0, PCWSTR(value_name.as_ptr()));
        }
    }

    pub fn set_autostart_enabled(enable: bool) -> WinUseResult<AutostartStatus> {
        // Resolve current_exe before opening the registry handle (and Guard also ensures no leaks).
        let cmd_to_write = if enable {
            let exe = std::env::current_exe()
                .map_err(|e| WinUseError::Internal(format!("current_exe failed: {e}")))?;
            Some(build_autostart_command(
                &exe,
                custom_config_of_this_process().as_deref(),
            ))
        } else {
            None
        };

        unsafe {
            let subkey = to_wide(RUN_SUBKEY);
            let value_name = to_wide(AUTOSTART_REG_VALUE_NAME);
            let mut raw_hkey = HKEY::default();
            let open_res = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_QUERY_VALUE,
                None,
                &mut raw_hkey,
                None,
            );
            if open_res.is_err() {
                return Err(WinUseError::Internal(format!(
                    "failed opening HKCU Run registry key: {open_res:?}"
                )));
            }
            let hkey = RegKeyGuard(raw_hkey);

            if let Some(cmd) = cmd_to_write {
                let wide = to_wide(&cmd);
                let bytes: &[u8] =
                    std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                let set_r =
                    RegSetValueExW(hkey.0, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(bytes));
                if set_r.is_err() {
                    return Err(WinUseError::Internal(format!(
                        "failed writing autostart registry value: {set_r:?}"
                    )));
                }
                // Clear any stale Task Manager StartupApproved disabled flag so re-enabling takes effect.
                clear_startup_approved_override();
            } else {
                let del_r = RegDeleteValueW(hkey.0, PCWSTR(value_name.as_ptr()));
                if del_r.is_err() && del_r != ERROR_FILE_NOT_FOUND {
                    return Err(WinUseError::Internal(format!(
                        "failed removing autostart registry value: {del_r:?}"
                    )));
                }
            }
        }
        Ok(autostart_status())
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;

    pub fn get_autostart_command() -> Option<String> {
        None
    }

    pub fn is_startup_approved() -> bool {
        true
    }

    pub fn set_autostart_enabled(_enable: bool) -> WinUseResult<AutostartStatus> {
        Err(WinUseError::Internal(
            "Windows autostart is only supported on Windows".into(),
        ))
    }
}

pub fn get_autostart_command() -> Option<String> {
    win_impl::get_autostart_command()
}

pub fn is_autostart_enabled() -> bool {
    autostart_status().enabled
}

pub fn autostart_status() -> AutostartStatus {
    let cmd = get_autostart_command();
    let approved = win_impl::is_startup_approved();
    let cur_exe = std::env::current_exe().ok();
    let (target_exists, matches_this_exe) = match cmd.as_deref() {
        Some(c) => inspect_autostart_command(c, cur_exe.as_deref()),
        None => (false, false),
    };
    let enabled = cmd.is_some() && approved && target_exists;

    AutostartStatus {
        enabled,
        approved,
        target_exists,
        matches_this_exe,
        command: cmd,
        registry_key: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".to_string(),
        value_name: AUTOSTART_REG_VALUE_NAME.to_string(),
    }
}

pub fn set_autostart_enabled(enable: bool) -> WinUseResult<AutostartStatus> {
    win_impl::set_autostart_enabled(enable)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The launcher script that release bundles place next to the program.
    const SHIPPED_AUTOSTART_LAUNCHER: &str =
        include_str!("../../../scripts/start-deskuse-autostart.vbs");

    #[test]
    fn builds_silent_vbs_command_when_present_else_exe_and_validates_targets() {
        let tmp = std::env::temp_dir().join(format!("winuse_as_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let fake_exe = tmp.join("deskuse.exe");
        std::fs::write(&fake_exe, b"exe").unwrap();

        let cmd1 = build_autostart_command(&fake_exe, None);
        assert!(cmd1.contains("deskuse.exe"));
        assert!(cmd1.contains("serve --silent"));
        assert_eq!(
            inspect_autostart_command(&cmd1, Some(&fake_exe)),
            (true, true)
        );

        let vbs = tmp.join("start-deskuse-autostart.vbs");
        std::fs::write(&vbs, "' silent launcher").unwrap();
        let cmd2 = build_autostart_command(&fake_exe, None);
        assert!(cmd2.to_ascii_lowercase().contains("wscript.exe"));
        assert!(cmd2.contains(" //B "));
        assert!(cmd2.contains("start-deskuse-autostart.vbs"));
        assert_eq!(
            inspect_autostart_command(&cmd2, Some(&fake_exe)),
            (true, true)
        );

        // If user moved/deleted folder, target_exists becomes false.
        let _ = std::fs::remove_dir_all(&tmp);
        assert_eq!(
            inspect_autostart_command(&cmd2, Some(&fake_exe)),
            (false, true)
        );
    }

    fn os(args: &[&str]) -> Vec<std::ffi::OsString> {
        args.iter().map(std::ffi::OsString::from).collect()
    }

    /// Start-at-login registered `serve --silent` without `--config`, so an instance that was
    /// started with its own config file came back at the next sign-in with the default
    /// configuration (other data folder, other tokens, default approval and tunnel settings).
    /// Only the command text is tested here; nothing touches the registry.
    #[test]
    fn autostart_command_carries_the_custom_config_path() {
        let tmp = std::env::temp_dir().join(format!("winuse_as_cfg_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let fake_exe = tmp.join("deskuse.exe");
        std::fs::write(&fake_exe, b"exe").unwrap();
        let config = tmp.join("my profile").join("config.json");

        // No custom config: exactly the command that was registered before.
        assert_eq!(
            build_autostart_command(&fake_exe, None),
            format!("\"{}\" serve --silent", fake_exe.display())
        );

        // Custom config, no launcher script: the path is quoted (it may contain spaces) and
        // comes before the subcommand, where the global `--config` option is accepted.
        let direct = build_autostart_command(&fake_exe, Some(&config));
        assert_eq!(
            direct,
            format!(
                "\"{}\" --config \"{}\" serve --silent",
                fake_exe.display(),
                config.display()
            )
        );
        assert_eq!(
            inspect_autostart_command(&direct, Some(&fake_exe)),
            (true, true)
        );

        // The launcher script shipped today forwards its arguments: the config path is
        // appended to the wscript command.
        let vbs = tmp.join("start-deskuse-autostart.vbs");
        std::fs::write(&vbs, SHIPPED_AUTOSTART_LAUNCHER).unwrap();
        let via_launcher = build_autostart_command(&fake_exe, Some(&config));
        assert!(via_launcher.to_ascii_lowercase().contains("wscript.exe"));
        assert!(via_launcher.ends_with(&format!(
            " //B \"{}\" --config \"{}\"",
            vbs.display(),
            config.display()
        )));
        assert_eq!(
            inspect_autostart_command(&via_launcher, Some(&fake_exe)),
            (true, true)
        );
        // Without a custom config the launcher command is unchanged.
        let plain = build_autostart_command(&fake_exe, None);
        assert!(plain.ends_with(&format!(" //B \"{}\"", vbs.display())));

        // An older launcher script (a new exe dropped into an old folder) ignores arguments.
        // Then the config must not be lost silently: the exe is registered directly.
        std::fs::write(
            &vbs,
            "Set sh = CreateObject(\"WScript.Shell\")\r\nsh.Run \"\"\"deskuse.exe\"\" serve --silent\", 0, False\r\n",
        )
        .unwrap();
        assert_eq!(build_autostart_command(&fake_exe, Some(&config)), direct);
        assert!(build_autostart_command(&fake_exe, None).contains("//B"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn shipped_launcher_script_forwards_its_arguments() {
        assert!(launcher_script_forwards_arguments(
            SHIPPED_AUTOSTART_LAUNCHER
        ));
        assert!(SHIPPED_AUTOSTART_LAUNCHER.contains("serve --silent"));
        assert!(!launcher_script_forwards_arguments(
            "sh.Run \"\"\"x.exe\"\" serve --silent\", 0, False"
        ));
    }

    #[test]
    fn config_option_is_read_from_the_command_line_like_the_cli_does() {
        assert_eq!(config_arg_from(os(&["serve", "--silent"])), None);
        assert_eq!(config_arg_from(os(&[])), None);
        assert_eq!(
            config_arg_from(os(&["--config", r"D:\portable\config.json", "serve"])),
            Some(PathBuf::from(r"D:\portable\config.json"))
        );
        // The option is global: it may follow the subcommand, and may use `=`.
        assert_eq!(
            config_arg_from(os(&[
                "serve",
                "--port",
                "19000",
                "--config",
                r"C:\a b\c.json"
            ])),
            Some(PathBuf::from(r"C:\a b\c.json"))
        );
        assert_eq!(
            config_arg_from(os(&["serve", r"--config=C:\x\c.json", "--silent"])),
            Some(PathBuf::from(r"C:\x\c.json"))
        );
        // Not an option value: after `--`, a dangling flag, an empty value, a look-alike.
        assert_eq!(
            config_arg_from(os(&["serve", "--", "--config", "x.json"])),
            None
        );
        assert_eq!(config_arg_from(os(&["serve", "--config"])), None);
        assert_eq!(config_arg_from(os(&["--config", ""])), None);
        assert_eq!(config_arg_from(os(&["--config="])), None);
        assert_eq!(config_arg_from(os(&["--configuration", "x.json"])), None);

        // A relative path is registered as an absolute one (sign-in starts elsewhere), and the
        // default location needs no option at all.
        let default_cfg = winuse_common::default_data_dir().join("config.json");
        assert_eq!(
            custom_config_for_autostart(os(&["serve"]), &default_cfg),
            None
        );
        assert_eq!(
            custom_config_for_autostart(
                vec!["--config".into(), default_cfg.clone().into_os_string()],
                &default_cfg
            ),
            None
        );
        let custom = custom_config_for_autostart(os(&["--config", "portable.json"]), &default_cfg)
            .expect("custom config");
        assert!(custom.is_absolute(), "{}", custom.display());
        assert!(custom.ends_with("portable.json"));
    }

    #[test]
    fn startup_approved_binary_flags_match_windows_semantics() {
        assert!(is_startup_approved_bytes(None));
        assert!(is_startup_approved_bytes(Some(&[
            0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ])));
        assert!(is_startup_approved_bytes(Some(&[0x06, 0, 0, 0])));
        assert!(!is_startup_approved_bytes(Some(&[
            0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ])));
        assert!(!is_startup_approved_bytes(Some(&[0x07, 0, 0, 0])));
    }
}
