//! Validates the translation catalogs in `<repo>/locales/*.json` and generates the tables that
//! `src/i18n.rs` includes.
//!
//! * `locales/en.json` is always embedded (default + universal fallback).
//! * `locales/<tag>.json` is embedded only when the cargo feature `locale-<tag in lowercase>` is
//!   enabled, so a single-locale build contains no other locale's text.
//! * A broken catalog fails the build here instead of misbehaving at runtime.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::Deserialize;

include!("src/i18n_shared.rs");

/// Flat `{"key": "text"}` object. Kept as a list so duplicate keys can be reported.
struct RawCatalog(Vec<(String, String)>);

impl<'de> Deserialize<'de> for RawCatalog {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CatalogVisitor;
        impl<'de> Visitor<'de> for CatalogVisitor {
            type Value = RawCatalog;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a flat JSON object whose keys and values are all strings")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawCatalog, A::Error> {
                let mut out = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, String>()? {
                    out.push((key, value));
                }
                Ok(RawCatalog(out))
            }
        }
        deserializer.deserialize_map(CatalogVisitor)
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("error: locale catalog check failed: {msg}");
    eprintln!("       (see locales/README.md)");
    std::process::exit(1);
}

fn feature_name(tag: &str) -> String {
    format!("locale-{}", tag.to_ascii_lowercase())
}

fn feature_env_var(tag: &str) -> String {
    format!(
        "CARGO_FEATURE_{}",
        feature_name(tag).to_ascii_uppercase().replace('-', "_")
    )
}

fn is_valid_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let Some(lang) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&lang.len()) || !lang.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn is_valid_key(key: &str) -> bool {
    let mut segments = 0;
    for seg in key.split('.') {
        segments += 1;
        if seg.is_empty()
            || !seg
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return false;
        }
    }
    segments >= 2
}

/// `{name}` placeholders used by a catalog text.
fn placeholders(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                if !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                {
                    out.insert(name.to_string());
                }
                rest = &after[close + 1..];
            }
            None => break,
        }
    }
    out
}

fn load_catalog(path: &Path, tag: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| fail(&format!("cannot read {}: {e}", path.display())));
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let raw: RawCatalog = serde_json::from_str(text)
        .unwrap_or_else(|e| fail(&format!("{tag}.json is not valid catalog JSON: {e}")));
    let mut map = BTreeMap::new();
    for (key, value) in raw.0 {
        if !is_valid_key(&key) {
            fail(&format!(
                "{tag}.json: invalid key '{key}' (use lowercase dotted keys like 'tray.menu.exit')"
            ));
        }
        if map.insert(key.clone(), value).is_some() {
            fail(&format!("{tag}.json: duplicate key '{key}'"));
        }
    }
    map
}

fn check_protected_titles(tag: &str, catalog: &BTreeMap<String, String>) {
    for key in PROTECTED_TITLE_KEYS {
        let Some(title) = catalog.get(*key) else {
            continue; // falls back to the English title, which is validated itself
        };
        if title.trim() != title
            || !title.starts_with(BRAND_TITLE_PREFIX)
            || title[BRAND_TITLE_PREFIX.len()..].trim().chars().count() < 2
        {
            fail(&format!(
                "{tag}.json: '{key}' must start with '{BRAND_TITLE_PREFIX}' followed by a \
                 translated name and have no leading/trailing spaces (got '{title}'). These \
                 titles are matched by the protected-control-window guard."
            ));
        }
    }
}

fn rust_str(s: &str) -> String {
    format!("{s:?}")
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let locales_dir = manifest_dir.join("..").join("..").join("locales");
    println!("cargo:rerun-if-changed={}", locales_dir.display());
    println!("cargo:rerun-if-changed=src/i18n_shared.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_text = fs::read_to_string(manifest_dir.join("Cargo.toml")).unwrap_or_default();

    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    let entries = fs::read_dir(&locales_dir)
        .unwrap_or_else(|e| fail(&format!("cannot list {}: {e}", locales_dir.display())));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(tag) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if !is_valid_tag(&tag) {
            fail(&format!(
                "'{tag}.json' is not named after a BCP 47 language tag (examples: fr.json, pt-BR.json)"
            ));
        }
        println!("cargo:rerun-if-changed={}", path.display());
        files.insert(tag, path);
    }

    let Some(en_path) = files.remove(FALLBACK_LOCALE_TAG) else {
        fail("locales/en.json is missing (English is the required fallback catalog)");
    };
    let en = load_catalog(&en_path, FALLBACK_LOCALE_TAG);
    for key in PROTECTED_TITLE_KEYS {
        if !en.contains_key(*key) {
            fail(&format!("en.json must define '{key}'"));
        }
    }
    match en.get(NATIVE_NAME_KEY) {
        Some(name) if !name.trim().is_empty() => {}
        _ => fail(&format!("en.json must define '{NATIVE_NAME_KEY}'")),
    }
    check_protected_titles(FALLBACK_LOCALE_TAG, &en);

    // (tag, catalog, keys missing compared with en)
    let mut compiled: Vec<(String, BTreeMap<String, String>, Vec<String>)> =
        vec![(FALLBACK_LOCALE_TAG.to_string(), en.clone(), Vec::new())];

    for (tag, path) in &files {
        let feature = feature_name(tag);
        let declared = manifest_text
            .lines()
            .any(|line| line.trim_start().starts_with(&format!("{feature} =")));
        if !declared {
            fail(&format!(
                "locales/{tag}.json has no cargo feature. Add `{feature} = []` (and list it in \
                 `default`) under [features] in crates/winuse-common/Cargo.toml, then forward it \
                 from crates/winuse-cli/Cargo.toml."
            ));
        }
        // Validate every catalog, even one that is not embedded in this build.
        let catalog = load_catalog(path, tag);
        for (key, value) in &catalog {
            let Some(en_value) = en.get(key) else {
                fail(&format!(
                    "{tag}.json: unknown key '{key}' (it does not exist in en.json)"
                ));
            };
            let want = placeholders(en_value);
            let got = placeholders(value);
            if want != got {
                fail(&format!(
                    "{tag}.json: '{key}' must use the same {{placeholders}} as en.json \
                     (expected {want:?}, found {got:?})"
                ));
            }
        }
        if catalog
            .get(NATIVE_NAME_KEY)
            .is_some_and(|v| v.trim().is_empty())
        {
            fail(&format!(
                "{tag}.json: '{NATIVE_NAME_KEY}' must not be empty"
            ));
        }
        check_protected_titles(tag, &catalog);

        if env::var_os(feature_env_var(tag)).is_none() {
            continue;
        }
        let missing: Vec<String> = en
            .keys()
            .filter(|k| !catalog.contains_key(*k))
            .cloned()
            .collect();
        compiled.push((tag.clone(), catalog, missing));
    }

    let mut out = String::new();
    out.push_str(
        "// @generated by crates/winuse-common/build.rs from locales/*.json. Do not edit.\n\n",
    );
    out.push_str("pub(crate) static CATALOGS: &[CatalogData] = &[\n");
    for (tag, catalog, missing) in &compiled {
        // A catalog without its own native name is listed under its tag, never under "English".
        let native_name = catalog
            .get(NATIVE_NAME_KEY)
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| tag.clone());
        out.push_str("    CatalogData {\n");
        let _ = writeln!(out, "        tag: {},", rust_str(tag));
        let _ = writeln!(out, "        native_name: {},", rust_str(&native_name));
        out.push_str("        entries: &[\n");
        for (key, value) in catalog {
            let _ = writeln!(out, "            ({}, {}),", rust_str(key), rust_str(value));
        }
        out.push_str("        ],\n");
        out.push_str("        missing: &[\n");
        for key in missing {
            let _ = writeln!(out, "            {},", rust_str(key));
        }
        out.push_str("        ],\n");
        out.push_str("    },\n");
    }
    out.push_str("];\n\n");

    // Union of every protected title over ALL compiled catalogs, independent of the active locale.
    let mut titles: Vec<String> = Vec::new();
    for (_, catalog, _) in &compiled {
        for key in PROTECTED_TITLE_KEYS {
            let title = catalog
                .get(*key)
                .or_else(|| en.get(*key))
                .expect("validated above");
            if !titles.contains(title) {
                titles.push(title.clone());
            }
        }
    }
    for marker in LEGACY_PROTECTED_TITLE_MARKERS {
        if !titles.iter().any(|t| t == marker) {
            titles.push((*marker).to_string());
        }
    }
    out.push_str(
        "/// Complete list of protected control-plane / approval / OAuth window title markers: the\n\
         /// union over EVERY compiled locale catalog plus the legacy locale-independent markers.\n\
         /// It never depends on the active UI locale (the browser can switch language at any time).\n",
    );
    out.push_str("pub static PROTECTED_CONTROL_WINDOW_TITLES: &[&str] = &[\n");
    for title in &titles {
        let _ = writeln!(out, "    {},", rust_str(title));
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("locale_catalogs.rs"), out).expect("write locale_catalogs.rs");
}
