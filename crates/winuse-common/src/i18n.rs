//! Runtime internationalization.
//!
//! * Catalogs live in `<repo>/locales/<tag>.json` (flat `"key": "text"` JSON) and are validated
//!   and compiled in by `build.rs`. English (`en`) is always present and is the fallback for
//!   every missing key; other locales are gated by `locale-*` cargo features.
//! * The UI locale is chosen at runtime ([`resolve_locale`]) and passed around explicitly as a
//!   [`Locale`] value. There is deliberately no process-global "current locale".
//! * Text sent to the AI model is never localized: it always uses English.
//! * Anything matched against the desktop (protected window titles here, risk keywords in the
//!   policy) is the union over all compiled locales and never depends on the active locale.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize, Serializer};

include!("i18n_shared.rs");

pub(crate) struct CatalogData {
    tag: &'static str,
    native_name: &'static str,
    /// Sorted by key (byte order) so lookups can binary-search.
    entries: &'static [(&'static str, &'static str)],
    /// Keys of `en` that this catalog does not translate (they fall back to English).
    missing: &'static [&'static str],
}

include!(concat!(env!("OUT_DIR"), "/locale_catalogs.rs"));

/// Environment variable that selects the UI language (below `--lang`, above the config key).
pub const LANG_ENV_VAR: &str = "DESKUSE_LANG";
/// Legacy environment variable alias kept for backward compatibility.
pub const LEGACY_LANG_ENV_VAR: &str = "GEMINI_WINUSE_LANG";

/// Value of the `language` config key / `--lang` flag meaning "detect from Windows".
pub const LANG_AUTO: &str = "auto";

/// A compiled-in UI locale. Cheap to copy; obtain one from [`resolve_locale`],
/// [`Locale::negotiate`] or [`Locale::all`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Locale(u8);

impl Locale {
    /// English: always compiled in, the default and the universal fallback.
    pub const EN: Locale = Locale(0);

    fn data(self) -> &'static CatalogData {
        &CATALOGS[self.0 as usize]
    }

    /// Every locale compiled into this binary, English first.
    pub fn all() -> impl Iterator<Item = Locale> + Clone {
        (0..CATALOGS.len()).map(|idx| Locale(idx as u8))
    }

    /// BCP 47 tag of this locale, exactly as its catalog file is named (`en`, `ja`, `zh-CN`).
    pub fn tag(self) -> &'static str {
        self.data().tag
    }

    /// Name of the language in that language (falls back to the tag if the catalog has none).
    pub fn native_name(self) -> &'static str {
        self.data().native_name
    }

    /// Keys this catalog does not translate yet (served in English).
    pub fn missing_keys(self) -> &'static [&'static str] {
        self.data().missing
    }

    /// Exact (case-insensitive) tag match against the compiled locales.
    pub fn from_tag(tag: &str) -> Option<Locale> {
        let tag = tag.trim();
        Locale::all().find(|loc| loc.tag().eq_ignore_ascii_case(tag))
    }

    /// Closest compiled locale for a requested language tag, or `None` if nothing is close.
    ///
    /// Accepts BCP 47 (`ja-JP`), Windows (`zh-Hans-CN`) and POSIX (`ja_JP.UTF-8`) spellings.
    /// 1. exact tag match;
    /// 2. same primary language (`ja-JP` -> `ja`, `en-GB` -> `en`), where Chinese must also
    ///    agree on the script: `zh`, `zh-CN`, `zh-SG`, `zh-Hans-*` are Simplified and match
    ///    `zh-CN`; `zh-TW`, `zh-HK`, `zh-MO`, `zh-Hant-*` are Traditional and do NOT match a
    ///    Simplified catalog (they resolve further down the chain, normally to English, until a
    ///    Traditional catalog is added).
    pub fn negotiate(requested: &str) -> Option<Locale> {
        let want = LangTag::parse(requested)?;
        if let Some(exact) =
            Locale::all().find(|loc| loc.tag().eq_ignore_ascii_case(&want.normalized))
        {
            return Some(exact);
        }
        Locale::all().find(|loc| {
            LangTag::parse(loc.tag())
                .is_some_and(|have| have.language == want.language && have.script == want.script)
        })
    }

    /// Text of `key` in this locale only (no fallback).
    pub fn lookup(self, key: &str) -> Option<&'static str> {
        let entries = self.data().entries;
        entries
            .binary_search_by(|(k, _)| (*k).cmp(key))
            .ok()
            .map(|idx| entries[idx].1)
    }

    /// Text of `key` in this locale, falling back to English, then to the key itself.
    pub fn t(self, key: &'static str) -> &'static str {
        self.lookup(key)
            .or_else(|| Locale::EN.lookup(key))
            .unwrap_or(key)
    }

    /// Like [`Locale::t`], then replaces `{name}` placeholders with `args`.
    pub fn tf(self, key: &'static str, args: &[(&str, &dyn fmt::Display)]) -> String {
        format_template(self.t(key), args)
    }

    /// `(key, text)` pairs this catalog defines itself (no fallback entries).
    pub fn entries(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.data().entries.iter().copied()
    }
}

impl Default for Locale {
    fn default() -> Self {
        Locale::EN
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.tag())
    }
}

impl fmt::Debug for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Locale({})", self.tag())
    }
}

impl Serialize for Locale {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.tag())
    }
}

/// Minimal language-tag view used for matching: primary language plus, for Chinese only, the
/// (explicit or implied) script.
struct LangTag {
    normalized: String,
    language: String,
    script: &'static str,
}

impl LangTag {
    fn parse(raw: &str) -> Option<LangTag> {
        let trimmed = raw.trim();
        // POSIX style `ja_JP.UTF-8@modifier` -> `ja_JP`
        let head = trimmed.split(['.', '@']).next().unwrap_or("");
        let normalized = head.replace('_', "-");
        let mut parts = normalized.split('-');
        let language = parts.next()?.to_ascii_lowercase();
        if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        let mut explicit_script: Option<String> = None;
        let mut region: Option<String> = None;
        for part in parts {
            if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
                explicit_script.get_or_insert_with(|| part.to_ascii_lowercase());
            } else if (part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
                || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
            {
                region.get_or_insert_with(|| part.to_ascii_uppercase());
            }
        }
        let script = if language == "zh" {
            match explicit_script.as_deref() {
                Some("hant") => "hant",
                Some("hans") => "hans",
                _ => match region.as_deref() {
                    Some("TW") | Some("HK") | Some("MO") => "hant",
                    _ => "hans",
                },
            }
        } else {
            ""
        };
        Some(LangTag {
            normalized,
            language,
            script,
        })
    }
}

/// Replace `{name}` placeholders in a single pass. Unknown placeholders are left untouched and
/// substituted values are never re-scanned.
pub fn format_template(template: &str, args: &[(&str, &dyn fmt::Display)]) -> String {
    use fmt::Write as _;

    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &after[..close];
        match args.iter().find(|(arg_name, _)| *arg_name == name) {
            Some((_, value)) => {
                let _ = write!(out, "{value}");
            }
            None => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Where the active UI locale came from (highest priority first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocaleSource {
    /// `--lang <tag>`
    CliFlag,
    /// `DESKUSE_LANG` (or legacy `GEMINI_WINUSE_LANG`)
    EnvVar,
    /// `"language"` in config.json
    Config,
    /// Windows display language of the current user
    System,
    /// Nothing matched: English
    Fallback,
}

impl LocaleSource {
    pub fn as_str(self) -> &'static str {
        match self {
            LocaleSource::CliFlag => "cli_flag",
            LocaleSource::EnvVar => "env",
            LocaleSource::Config => "config",
            LocaleSource::System => "system",
            LocaleSource::Fallback => "fallback",
        }
    }
}

/// Inputs of [`resolve_locale`], in priority order.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocaleRequest<'a> {
    pub cli_flag: Option<&'a str>,
    pub env_var: Option<&'a str>,
    pub config: Option<&'a str>,
    /// Preferred Windows UI languages of the user, most preferred first.
    pub system: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLocale {
    pub locale: Locale,
    pub source: LocaleSource,
    /// Explicit requests that named a language this binary has no close catalog for.
    pub unsupported: Vec<(LocaleSource, String)>,
}

/// Resolve the UI locale: `--lang` > `DESKUSE_LANG` > config `language` > Windows UI
/// language > English. An empty value or `auto` means "not set". A value that names a language
/// without a close catalog is recorded in `unsupported` and the next source is tried, so the
/// result is always a usable locale and this never fails.
pub fn resolve_locale(req: &LocaleRequest<'_>) -> ResolvedLocale {
    let mut unsupported = Vec::new();
    let explicit = [
        (LocaleSource::CliFlag, req.cli_flag),
        (LocaleSource::EnvVar, req.env_var),
        (LocaleSource::Config, req.config),
    ];
    for (source, value) in explicit {
        let Some(value) = value.map(str::trim) else {
            continue;
        };
        if value.is_empty() || value.eq_ignore_ascii_case(LANG_AUTO) {
            continue;
        }
        match Locale::negotiate(value) {
            Some(locale) => {
                return ResolvedLocale {
                    locale,
                    source,
                    unsupported,
                }
            }
            None => unsupported.push((source, value.to_string())),
        }
    }
    for tag in req.system {
        if let Some(locale) = Locale::negotiate(tag) {
            return ResolvedLocale {
                locale,
                source: LocaleSource::System,
                unsupported,
            };
        }
    }
    ResolvedLocale {
        locale: Locale::EN,
        source: LocaleSource::Fallback,
        unsupported,
    }
}

/// A human-facing message rendered in every compiled locale, so that each surface (the browser
/// with its own language switcher, the tray, the CLI) can show it in its own language.
/// Serializes as `{"en": "...", "ja": "..."}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LocalizedText(BTreeMap<String, String>);

impl LocalizedText {
    /// Render the message once per compiled locale.
    pub fn render(render: impl Fn(Locale) -> String) -> Self {
        Self(
            Locale::all()
                .map(|loc| (loc.tag().to_string(), render(loc)))
                .collect(),
        )
    }

    /// The catalog text of `key` in every compiled locale.
    pub fn key(key: &'static str) -> Self {
        Self::render(|loc| loc.t(key).to_string())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, locale: Locale) -> Option<&str> {
        self.0.get(locale.tag()).map(String::as_str)
    }

    /// The English rendering (the only one ever sent to the AI model).
    pub fn english(&self) -> Option<&str> {
        self.get(Locale::EN)
    }

    /// Text for `locale`, falling back to English, then to an empty string.
    pub fn resolve(&self, locale: Locale) -> &str {
        self.get(locale).or_else(|| self.english()).unwrap_or("")
    }

    pub fn as_map(&self) -> &BTreeMap<String, String> {
        &self.0
    }
}

/// A human-facing message: `text` in the server's UI locale plus, when it comes from the
/// catalogs, the same message in every compiled locale (`i18n`). Raw technical diagnostics
/// (process output, protocol errors) are English only and carry an empty `i18n`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiMessage {
    pub text: String,
    pub i18n: LocalizedText,
}

impl UiMessage {
    /// An English-only diagnostic.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            i18n: LocalizedText::default(),
        }
    }

    /// Render the message for every compiled locale; `text` is the rendering for `locale`.
    pub fn localized(locale: Locale, render: impl Fn(Locale) -> String) -> Self {
        let i18n = LocalizedText::render(render);
        Self {
            text: i18n.resolve(locale).to_string(),
            i18n,
        }
    }

    /// The catalog text of `key`.
    pub fn key(locale: Locale, key: &'static str) -> Self {
        Self::localized(locale, |loc| loc.t(key).to_string())
    }
}

impl From<String> for UiMessage {
    fn from(text: String) -> Self {
        Self::plain(text)
    }
}

impl From<&str> for UiMessage {
    fn from(text: &str) -> Self {
        Self::plain(text)
    }
}

impl fmt::Display for UiMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Texts for a web page as JSON: `{fallback, locales: [{tag, name}], catalogs: {tag: {key: text}}}`.
///
/// `locales` lists every compiled locale, for the language switcher. `catalogs` has the texts
/// of `embedded` for the keys `wanted` accepts; a text that is not translated is there in
/// English, so one catalog is always enough to show the page. Escape the result before it goes
/// into a page.
pub fn web_catalogs_json(embedded: &[Locale], wanted: impl Fn(&str) -> bool) -> String {
    let locales: Vec<serde_json::Value> = Locale::all()
        .map(|loc| serde_json::json!({ "tag": loc.tag(), "name": loc.native_name() }))
        .collect();
    let mut catalogs = serde_json::Map::new();
    for loc in embedded {
        let texts: serde_json::Map<String, serde_json::Value> = Locale::EN
            .entries()
            .filter(|(key, _)| wanted(key))
            .map(|(key, english)| {
                let text = loc.lookup(key).unwrap_or(english);
                (key.to_string(), serde_json::Value::from(text))
            })
            .collect();
        catalogs.insert(loc.tag().to_string(), serde_json::Value::Object(texts));
    }
    serde_json::json!({
        "fallback": FALLBACK_LOCALE_TAG,
        "locales": locales,
        "catalogs": catalogs,
    })
    .to_string()
}

/// Returns true if a browser/desktop window title is one of DeskUse's own
/// security-sensitive surfaces: control console, sign-in page, OAuth consent or error page,
/// approval dialog.
///
/// A title is protected when it contains
/// * the brand prefix [`BRAND_TITLE_PREFIX`] (`DeskUse · `), whatever follows it. Every
///   title the program sets starts with it, in every locale, so the check does not depend on
///   the words after the prefix: a page whose name was replaced (for example by a browser
///   that translated it into a language the program has no catalog for) keeps its protection
///   as long as the prefix is still there; or
/// * one of the full catalog titles or legacy markers in `PROTECTED_CONTROL_WINDOW_TITLES`
///   (the markers cover the windows of versions from before the rename).
///
/// ASCII letter case is ignored. A title in which the prefix itself is gone (rewritten by a
/// browser extension, or a browser window the user gave a name of their own) is NOT
/// recognized: the title is all this check can see.
pub fn is_protected_control_window_title(title: &str) -> bool {
    let title_l = title.to_ascii_lowercase();
    title_l.contains(&BRAND_TITLE_PREFIX.to_ascii_lowercase())
        || PROTECTED_CONTROL_WINDOW_TITLES
            .iter()
            .any(|needle| title_l.contains(&needle.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_first_complete_and_the_fallback() {
        assert_eq!(Locale::EN.tag(), FALLBACK_LOCALE_TAG);
        assert_eq!(Locale::all().next(), Some(Locale::EN));
        assert_eq!(Locale::default(), Locale::EN);
        assert!(Locale::EN.missing_keys().is_empty());
        assert_eq!(Locale::EN.native_name(), "English");
        // Unknown keys never panic: they render as the key itself.
        assert_eq!(Locale::EN.t("no.such.key"), "no.such.key");
        for loc in Locale::all() {
            // Every key a catalog lacks is served from English.
            for key in loc.missing_keys() {
                assert!(loc.lookup(key).is_none());
                assert!(Locale::EN.lookup(key).is_some(), "{key} must exist in en");
            }
            // A catalog never silently inherits the English language name.
            if loc != Locale::EN {
                assert_ne!(loc.native_name(), "English", "{loc}");
            }
            assert!(!loc.native_name().trim().is_empty());
        }
    }

    #[test]
    fn compiled_locales_follow_cargo_features() {
        assert_eq!(
            cfg!(feature = "locale-ja"),
            Locale::from_tag("ja").is_some()
        );
        assert_eq!(
            cfg!(feature = "locale-zh-cn"),
            Locale::from_tag("zh-CN").is_some()
        );
        let expected =
            1 + cfg!(feature = "locale-ja") as usize + cfg!(feature = "locale-zh-cn") as usize;
        assert_eq!(Locale::all().count(), expected);
    }

    /// Security invariant: the titles of the console, auth bridge, OAuth consent page and native
    /// approval dialog of EVERY compiled locale are protected at the same time, whatever the
    /// active locale is. A new catalog is covered automatically; one with an empty or generic
    /// title cannot pass (an empty needle would make `contains` match every window).
    #[test]
    fn every_catalog_title_is_protected_in_every_locale() {
        for loc in Locale::all() {
            for key in PROTECTED_TITLE_KEYS {
                let title = loc.t(key);
                assert_ne!(title, *key, "{loc}: {key} has no text");
                assert!(
                    title.starts_with(BRAND_TITLE_PREFIX)
                        && title.len() >= BRAND_TITLE_PREFIX.len() + 2
                        && title.trim() == title,
                    "{loc}: '{title}' ({key}) must be '{BRAND_TITLE_PREFIX}<name>'"
                );
                assert!(
                    PROTECTED_CONTROL_WINDOW_TITLES.contains(&title),
                    "{loc}: '{title}' ({key}) is missing from PROTECTED_CONTROL_WINDOW_TITLES"
                );
                for decorated in [
                    title.to_string(),
                    format!("{title} - Google Chrome"),
                    format!("{} — Mozilla Firefox", title.to_ascii_uppercase()),
                ] {
                    assert!(
                        is_protected_control_window_title(&decorated),
                        "{loc}: window title '{decorated}' must be protected"
                    );
                }
            }
        }
        for marker in LEGACY_PROTECTED_TITLE_MARKERS {
            assert!(is_protected_control_window_title(&format!(
                "{marker} - Edge"
            )));
        }
        // No needle may be empty or so generic that unrelated windows match: each one is either
        // a legacy marker or the brand prefix plus a translated name. (Derived from the shared
        // constants, so renaming the product or rewording a title needs no change here.)
        for needle in PROTECTED_CONTROL_WINDOW_TITLES {
            let is_legacy = LEGACY_PROTECTED_TITLE_MARKERS.contains(needle);
            let is_branded = needle.starts_with(BRAND_TITLE_PREFIX)
                && needle.chars().count() >= BRAND_TITLE_PREFIX.chars().count() + 2;
            assert!(
                is_legacy || is_branded,
                "protected title needle '{needle}' is too generic"
            );
        }
        let bare_product_name = BRAND_TITLE_PREFIX.trim_end();
        for unrelated in [
            "",
            "Untitled - Notepad",
            "Example Domain",
            bare_product_name,
        ] {
            assert!(
                !is_protected_control_window_title(unrelated),
                "'{unrelated}' must not be treated as a protected control window"
            );
        }
    }

    /// Security review S-03: only the exact catalog titles were protected, so the console in a
    /// language the program has no catalog for (a browser that translates the page shows
    /// "DeskUse · Konsole") was an ordinary window: not masked, clickable. The brand
    /// prefix is now protected by itself, whatever follows it.
    #[test]
    fn a_title_that_keeps_the_brand_prefix_is_protected_whatever_follows_it() {
        for title in [
            "DeskUse \u{b7} Konsole - Google Chrome",
            "DeskUse \u{b7} Consola - Google Chrome",
            "DeskUse \u{b7} \u{cf58}\u{c194} - Google Chrome",
            "DeskUse \u{b7} Verbindungsanfrage \u{2013} Microsoft Edge",
            "DeskUse \u{b7} Solicitud de conexi\u{f3}n - Google Chrome",
            "DeskUse \u{b7} Demande de connexion - Google Chrome",
            "DeskUse \u{b7} \u{41a}\u{43e}\u{43d}\u{441}\u{43e}\u{43b}\u{44c} - Google Chrome",
            "(2) DESKUSE \u{b7} anything at all \u{2014} Mozilla Firefox",
            "deskuse \u{b7} x",
            // The bare prefix, as a window shows it when the name after it is empty.
            "DeskUse \u{b7} ",
            "DeskUse \u{b7}  - Google Chrome",
            // Pre-rename Gemini WinUse prefix stays protected too.
            "Gemini WinUse \u{b7} Konsole - Google Chrome",
        ] {
            assert!(
                is_protected_control_window_title(title),
                "'{title}' must be protected"
            );
        }
        // The titles of every catalog still are (and of the error page, which is not in
        // PROTECTED_TITLE_KEYS but starts with the prefix like the others).
        for loc in Locale::all() {
            for key in [
                "title.console",
                "title.auth_bridge",
                "title.oauth_consent",
                "title.oauth_error",
                "title.approval_dialog",
            ] {
                let title = loc.t(key);
                assert!(title.starts_with(BRAND_TITLE_PREFIX), "{loc}: {key}");
                assert!(is_protected_control_window_title(&format!(
                    "(1) {title} - Google Chrome"
                )));
            }
        }
        // What the title check cannot see, stated so that nobody assumes more: a title
        // without the prefix. (The product name alone, another separator, a translated
        // product name, a window the user named.)
        for title in [
            "DeskUse",
            "DeskUse \u{b7}",
            "DeskUse - Console - Google Chrome",
            "DeskUse | Docs",
            "Security model | DeskUse",
            "Gemini WinUse",
            "Gemini WinUse \u{b7}",
            "Gemini WinUse - Console - Google Chrome",
            "Gemini WinUse | Docs",
            "Security model | Gemini WinUse",
            "Work",
        ] {
            assert!(
                !is_protected_control_window_title(title),
                "'{title}' is not expected to match"
            );
        }
    }

    #[test]
    fn negotiation_picks_the_closest_locale_and_never_panics() {
        assert_eq!(Locale::negotiate("en"), Some(Locale::EN));
        assert_eq!(Locale::negotiate("EN-us"), Some(Locale::EN));
        assert_eq!(Locale::negotiate("en_GB.UTF-8"), Some(Locale::EN));
        for junk in [
            "",
            "   ",
            "auto",
            "x",
            "C",
            "POSIX",
            "12345",
            "--",
            "日本語",
            "fr",
            "klingon",
        ] {
            assert_eq!(Locale::negotiate(junk), None, "'{junk}'");
        }
        if let Some(ja) = Locale::from_tag("ja") {
            for tag in ["ja", "JA", "ja-JP", "ja_JP", "ja-JP.UTF-8", " ja-jp "] {
                assert_eq!(Locale::negotiate(tag), Some(ja), "'{tag}'");
            }
        } else {
            assert_eq!(Locale::negotiate("ja-JP"), None);
        }
        if let Some(zh) = Locale::from_tag("zh-CN") {
            for tag in [
                "zh-CN",
                "zh-cn",
                "zh",
                "zh-SG",
                "zh-Hans",
                "zh-Hans-CN",
                "zh_CN.UTF-8",
                "zh-Hans-HK",
            ] {
                assert_eq!(Locale::negotiate(tag), Some(zh), "'{tag}'");
            }
        }
        // Traditional Chinese never maps to a Simplified catalog.
        for tag in [
            "zh-TW",
            "zh-HK",
            "zh-MO",
            "zh-Hant",
            "zh-Hant-TW",
            "zh-Hant-CN",
        ] {
            assert_eq!(Locale::negotiate(tag), None, "'{tag}'");
        }
    }

    #[test]
    fn resolution_order_is_flag_env_config_system_then_english() {
        let system = vec!["ja-JP".to_string(), "en-US".to_string()];
        let other = Locale::all().find(|l| *l != Locale::EN);

        // Nothing set, no system language: English.
        let r = resolve_locale(&LocaleRequest::default());
        assert_eq!((r.locale, r.source), (Locale::EN, LocaleSource::Fallback));

        // The flag wins over everything.
        let r = resolve_locale(&LocaleRequest {
            cli_flag: Some("en"),
            env_var: other.map(|l| l.tag()),
            config: other.map(|l| l.tag()),
            system: &system,
        });
        assert_eq!((r.locale, r.source), (Locale::EN, LocaleSource::CliFlag));

        // env beats config, config beats system.
        let r = resolve_locale(&LocaleRequest {
            cli_flag: None,
            env_var: Some("en-US"),
            config: other.map(|l| l.tag()),
            system: &system,
        });
        assert_eq!((r.locale, r.source), (Locale::EN, LocaleSource::EnvVar));
        let r = resolve_locale(&LocaleRequest {
            cli_flag: Some(""),
            env_var: Some("AUTO"),
            config: Some("en"),
            system: &system,
        });
        assert_eq!((r.locale, r.source), (Locale::EN, LocaleSource::Config));

        // "auto" / empty fall through to the Windows UI language list (first match wins).
        let r = resolve_locale(&LocaleRequest {
            cli_flag: None,
            env_var: None,
            config: Some("auto"),
            system: &system,
        });
        assert_eq!(r.source, LocaleSource::System);
        assert_eq!(r.locale, Locale::from_tag("ja").unwrap_or(Locale::EN));
        assert!(r.unsupported.is_empty());

        // Unsupported explicit values are reported and skipped, never fatal.
        let r = resolve_locale(&LocaleRequest {
            cli_flag: Some("xx-YY"),
            env_var: Some("zh-TW"),
            config: Some("???"),
            system: &["fr-FR".to_string()],
        });
        assert_eq!((r.locale, r.source), (Locale::EN, LocaleSource::Fallback));
        assert_eq!(
            r.unsupported,
            vec![
                (LocaleSource::CliFlag, "xx-YY".to_string()),
                (LocaleSource::EnvVar, "zh-TW".to_string()),
                (LocaleSource::Config, "???".to_string()),
            ]
        );
    }

    #[test]
    fn templates_substitute_named_placeholders_in_one_pass() {
        assert_eq!(
            format_template("a {x} b {y}{x}", &[("x", &1), ("y", &"{x}")]),
            "a 1 b {x}1"
        );
        assert_eq!(format_template("{unknown} {", &[("x", &1)]), "{unknown} {");
        assert_eq!(format_template("no placeholders", &[]), "no placeholders");
        for loc in Locale::all() {
            let msg = loc.tf("oauth.err.rate_limited", &[("sec", &42)]);
            assert!(msg.contains("42") && !msg.contains("{sec}"), "{loc}: {msg}");
        }
    }

    #[test]
    fn localized_text_and_web_export_cover_every_compiled_locale() {
        let text = LocalizedText::key("tunnel.starting");
        assert_eq!(text.as_map().len(), Locale::all().count());
        assert_eq!(text.english(), Some(Locale::EN.t("tunnel.starting")));
        for loc in Locale::all() {
            assert_eq!(text.resolve(loc), loc.t("tunnel.starting"));
        }
        assert_eq!(LocalizedText::default().resolve(Locale::EN), "");
        assert_eq!(
            serde_json::to_value(&text).unwrap()["en"],
            Locale::EN.t("tunnel.starting")
        );

        // A page gets the languages and the keys it asks for, and nothing else.
        let everywhere: Vec<Locale> = Locale::all().collect();
        for embedded in [&everywhere[..], &[Locale::EN]] {
            let json = web_catalogs_json(embedded, |key| key.starts_with("title."));
            let web: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert_eq!(web["fallback"], "en");
            assert_eq!(web["locales"].as_array().unwrap().len(), everywhere.len());
            assert_eq!(web["catalogs"].as_object().unwrap().len(), embedded.len());
            for loc in embedded {
                let cat = web["catalogs"][loc.tag()].as_object().unwrap();
                assert!(!cat.is_empty());
                assert!(cat.keys().all(|key| key.starts_with("title.")));
                // Never a hole: what is not translated is there in English.
                for (key, text) in cat {
                    let english = Locale::EN.lookup(key).unwrap();
                    assert_eq!(text, loc.lookup(key).unwrap_or(english), "{loc} {key}");
                }
            }
        }
    }
}
