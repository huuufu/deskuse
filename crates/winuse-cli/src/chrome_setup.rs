//! `deskuse chrome-install` / `chrome-uninstall` / `chrome-status`: set up the DeskUse Chrome
//! extension and its native messaging host for the current Windows user (no admin rights).
//!
//! The extension's files are embedded in this executable and written to
//! `%LOCALAPPDATA%\DeskUse\chrome-extension`, from where the person loads them once in
//! chrome://extensions ("Load unpacked"). The native messaging host manifest points Chrome at
//! this executable; Chrome starts it with the extension's origin as the first argument, which
//! `main` recognizes before anything else runs.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::json;
use winuse_browser::ext_bridge::{
    bridge_dir, ChromeExtClient, EXTENSION_ID, EXTENSION_IDS, NATIVE_HOST_NAME, STORE_EXTENSION_ID,
};

macro_rules! ext_file {
    ($rel:literal) => {
        (
            $rel,
            include_bytes!(concat!("../../../browser-extension/", $rel)) as &[u8],
        )
    };
}

const EXTENSION_FILES: &[(&str, &[u8])] = &[
    ext_file!("manifest.json"),
    ext_file!("background.js"),
    ext_file!("dom.js"),
    ext_file!("live.js"),
    ext_file!("popup.html"),
    ext_file!("popup.css"),
    ext_file!("popup.js"),
    ext_file!("_locales/en/messages.json"),
    ext_file!("_locales/zh_CN/messages.json"),
    ext_file!("_locales/zh_TW/messages.json"),
    ext_file!("_locales/ja/messages.json"),
    ext_file!("_locales/ko/messages.json"),
    ext_file!("_locales/es/messages.json"),
    ext_file!("_locales/pt_BR/messages.json"),
    ext_file!("_locales/de/messages.json"),
    ext_file!("icons/icon16.png"),
    ext_file!("icons/icon32.png"),
    ext_file!("icons/icon48.png"),
    ext_file!("icons/icon128.png"),
];

/// Per-user registry keys under HKCU where Chromium-based browsers look for native messaging
/// hosts.
const BROWSER_KEYS: &[(&str, &str)] = &[
    (
        "Google Chrome",
        r"Software\Google\Chrome\NativeMessagingHosts",
    ),
    (
        "Microsoft Edge",
        r"Software\Microsoft\Edge\NativeMessagingHosts",
    ),
    ("Chromium", r"Software\Chromium\NativeMessagingHosts"),
];

fn deskuse_local_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("DeskUse")
}

pub fn extension_dir() -> PathBuf {
    deskuse_local_dir().join("chrome-extension")
}

fn host_manifest_path() -> PathBuf {
    deskuse_local_dir()
        .join("chrome-host")
        .join(format!("{NATIVE_HOST_NAME}.json"))
}

fn reg(args: &[&str]) -> Result<bool> {
    let status = Command::new("reg.exe")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .context("running reg.exe")?;
    Ok(status.success())
}

/// Write the extension and the host manifest, and register the host for Chrome, Edge and
/// Chromium.
pub async fn install() -> Result<()> {
    let ext_dir = extension_dir();
    for (rel, bytes) in EXTENSION_FILES {
        let path = ext_dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
    }

    let exe = std::env::current_exe().context("locating deskuse.exe")?;
    let manifest = json!({
        "name": NATIVE_HOST_NAME,
        "description": "DeskUse browser bridge",
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": EXTENSION_IDS
            .iter()
            .map(|id| format!("chrome-extension://{id}/"))
            .collect::<Vec<_>>(),
    });
    let manifest_path = host_manifest_path();
    if let Some(parent) = manifest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;

    let manifest_str = manifest_path.to_string_lossy().to_string();
    let mut registered = Vec::new();
    for (browser, key) in BROWSER_KEYS {
        let full = format!(r"HKCU\{key}\{NATIVE_HOST_NAME}");
        if reg(&[
            "add",
            &full,
            "/ve",
            "/t",
            "REG_SZ",
            "/d",
            &manifest_str,
            "/f",
        ])? {
            registered.push(*browser);
        }
    }

    println!("DeskUse browser bridge installed for this Windows user.");
    println!();
    println!("  Extension folder : {}", ext_dir.display());
    println!("  Extension ID     : {EXTENSION_ID} (loaded unpacked from the folder above)");
    println!("                     {STORE_EXTENSION_ID} (Chrome Web Store)");
    println!("  Native host      : {}", exe.display());
    println!("  Registered for   : {}", registered.join(", "));
    println!();
    println!("Load the extension once:");
    println!("  1. Open chrome://extensions in Chrome (edge://extensions in Edge).");
    println!("  2. Turn on \"Developer mode\" (top right).");
    println!("  3. Click \"Load unpacked\" and choose the extension folder above.");
    println!("If it is already loaded, click its reload button instead.");
    println!();
    // An extension that is already loaded and connected picks up the new files by itself:
    // ask it to reload, then wait for it to connect again (with a new host process).
    let client = ChromeExtClient::new();
    client.prune_stale_records();
    let before: Vec<u32> = client.host_records().iter().map(|r| r.pid).collect();
    if !before.is_empty() {
        let asked = client
            .call(
                "reload_extension",
                serde_json::Value::Null,
                Duration::from_secs(5),
            )
            .await;
        if let Err(e) = &asked {
            // An extension too old to reload itself, or one connected through the host of
            // another copy of deskuse.exe (this program does not talk to that one).
            println!("Could not ask the running extension to reload itself: click its reload button in chrome://extensions.");
            println!("  ({e})");
        } else {
            let mut back = false;
            for _ in 0..30 {
                tokio::time::sleep(Duration::from_millis(500)).await;
                if client
                    .host_records()
                    .iter()
                    .any(|r| !before.contains(&r.pid))
                {
                    back = true;
                    break;
                }
            }
            if back {
                println!("The extension was running: it reloaded itself with the new files and is connected again.");
            } else {
                println!("The extension was asked to reload but has not connected again: click its reload");
                println!("button in chrome://extensions (Developer mode must be on).");
            }
        }
        println!();
    }
    println!("DeskUse then works only in tabs of the \"DeskUse\" tab group. If deskuse.exe moves,");
    println!("run chrome-install again from the new place.");
    Ok(())
}

pub fn uninstall() -> Result<()> {
    for (_, key) in BROWSER_KEYS {
        let full = format!(r"HKCU\{key}\{NATIVE_HOST_NAME}");
        let _ = reg(&["delete", &full, "/f"]);
    }
    let _ = std::fs::remove_file(host_manifest_path());
    let ext_dir = extension_dir();
    if ext_dir.exists() {
        std::fs::remove_dir_all(&ext_dir)
            .with_context(|| format!("removing {}", ext_dir.display()))?;
    }
    println!("Removed the native messaging host registration and the extension folder.");
    // Discovery files of hosts that are gone are removed. A host of a running Chrome keeps its
    // file (removing it would cut off a connected extension under the host's feet); the host
    // removes it itself when Chrome closes the extension's port.
    let client = ChromeExtClient::new();
    let removed = client.prune_stale_records();
    if removed > 0 {
        println!(
            "Removed {removed} leftover discovery file(s) of bridge hosts that are no longer running from {}.",
            bridge_dir().display()
        );
    }
    let running = client.host_records().len();
    if running > 0 {
        println!(
            "{running} bridge host(s) of a running browser are still connected; they end when the extension is removed or the browser closes."
        );
    }
    println!("Remove \"DeskUse Browser Bridge\" in chrome://extensions as well.");
    Ok(())
}

pub async fn status() -> Result<()> {
    let client = ChromeExtClient::new();
    client.prune_stale_records();
    let records = client.host_records();
    println!("Discovery folder: {}", bridge_dir().display());
    if records.is_empty() {
        println!("No running bridge host: the extension is not connected (is Chrome running with the extension loaded?).");
        return Ok(());
    }
    for r in &records {
        println!("Host pid {} pipe {}", r.pid, r.pipe);
    }
    match client
        .call("hello", serde_json::Value::Null, Duration::from_secs(5))
        .await
    {
        Ok(v) => println!(
            "Extension answered:\n{}",
            serde_json::to_string_pretty(&v).unwrap_or_default()
        ),
        Err(e) => println!("Extension did not answer: {e}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_manifest_has_the_key_of_the_fixed_extension_id() {
        use base64::Engine as _;
        use sha2::Digest as _;
        let manifest: serde_json::Value =
            serde_json::from_slice(EXTENSION_FILES[0].1).expect("manifest.json parses");
        let key = manifest["key"].as_str().expect("manifest has a key");
        let der = base64::engine::general_purpose::STANDARD
            .decode(key)
            .expect("key is base64");
        let digest = sha2::Sha256::digest(&der);
        let id: String = digest[..16]
            .iter()
            .flat_map(|b| [b >> 4, b & 0x0f])
            .map(|n| (b'a' + n) as char)
            .collect();
        assert_eq!(id, EXTENSION_ID);
    }

    /// What `chrome-install` writes is the folder in the repository, file by file: a script that
    /// is added there and forgotten here would be missing on every PC.
    #[test]
    fn every_file_of_the_extension_is_embedded() {
        fn files(dir: &std::path::Path, base: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("the folder exists") {
                let path = entry.expect("entry").path();
                if path.is_dir() {
                    files(&path, base, found);
                } else {
                    let rel = path.strip_prefix(base).expect("below the folder");
                    found.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../browser-extension");
        let mut found = Vec::new();
        files(&folder, &folder, &mut found);
        found.sort();
        let mut embedded: Vec<String> = EXTENSION_FILES
            .iter()
            .map(|(name, _)| name.to_string())
            .collect();
        embedded.sort();
        assert_eq!(embedded, found);
    }

    /// The two scripts of the extension know each other by a number: background.js sends dom.js
    /// again to a page that holds another version of it.
    #[test]
    fn the_extension_scripts_agree_on_their_version() {
        let number = |file: &str, before: &str| -> u32 {
            let bytes = EXTENSION_FILES
                .iter()
                .find(|(name, _)| *name == file)
                .expect("embedded")
                .1;
            let text = std::str::from_utf8(bytes).expect("UTF-8");
            let rest = text.split_once(before).expect(before).1;
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().expect("a number")
        };
        assert_eq!(
            number("background.js", "const DOM_VERSION = "),
            number("dom.js", "const VERSION = ")
        );
        assert_eq!(
            number("background.js", "const LIVE_VERSION = "),
            number("live.js", "const VERSION = ")
        );
    }

    #[test]
    fn every_locale_of_the_extension_is_embedded_and_has_the_english_keys() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../browser-extension/_locales");
        let keys = |bytes: &[u8]| -> Vec<String> {
            let v: serde_json::Value = serde_json::from_slice(bytes).expect("messages.json parses");
            let mut k: Vec<String> = v.as_object().expect("an object").keys().cloned().collect();
            k.sort();
            k
        };
        let english = keys(&std::fs::read(dir.join("en/messages.json")).expect("en exists"));
        let mut seen = 0;
        for entry in std::fs::read_dir(&dir).expect("_locales exists") {
            let locale = entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .to_string();
            let rel = format!("_locales/{locale}/messages.json");
            let embedded = EXTENSION_FILES
                .iter()
                .find(|(n, _)| *n == rel)
                .unwrap_or_else(|| panic!("{rel} is not embedded"));
            assert_eq!(keys(embedded.1), english, "{rel} has other keys than en");
            seen += 1;
        }
        assert_eq!(seen, 8, "the README's eight languages");
    }
}
