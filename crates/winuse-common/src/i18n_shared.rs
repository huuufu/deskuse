// Shared between `build.rs` (catalog validation + code generation) and `i18n.rs` via `include!`.
// Keep this file free of `use` items and of anything that is not a plain constant.

/// Every security-sensitive window title starts with this brand prefix. `build.rs` rejects a
/// catalog whose protected title does not, so a translation can never produce an empty or
/// overly generic needle for the protected-control-window guard. The middle dot is part of the
/// prefix on purpose: "DeskUse · Console" does not occur in ordinary prose, so a docs
/// page or an issue that merely mentions the console is not mistaken for the console itself.
///
/// The prefix is also a protected needle by itself (`is_protected_control_window_title`): a
/// window whose title contains it is treated as one of the program's own surfaces whatever
/// follows, so do not use it for the title of anything the AI is meant to operate.
pub const BRAND_TITLE_PREFIX: &str = "DeskUse · ";

/// Catalog keys of the titles of DeskUse's own security-sensitive UI surfaces: control
/// console, auth bootstrap page, OAuth consent page, native approval dialog, and the terminal
/// window the server prints its banner (with the pairing code) and log to.
/// The value of each key in EVERY compiled catalog is a protected window title.
pub const PROTECTED_TITLE_KEYS: &[&str] = &[
    "title.console",
    "title.auth_bridge",
    "title.oauth_consent",
    "title.approval_dialog",
    "title.server_terminal",
];

/// Locale-independent protected title markers kept from earlier releases.
/// `"Gemini WinUse · "` and `"Gemini WinUse RS "` are the brand prefixes titles had before the
/// product was renamed to DeskUse: keeping them here ensures windows of an older copy that is
/// still running stay protected in every language it shipped in.
pub const LEGACY_PROTECTED_TITLE_MARKERS: &[&str] = &[
    "Gemini WinUse · ",
    "Gemini WinUse RS ",
    "Gemini WinUse RS OAuth",
    "Gemini WinUse OAuth",
];

/// Catalog key holding the name of a language in that language (shown in the language switcher).
pub const NATIVE_NAME_KEY: &str = "meta.native_name";

/// Tag of the always-compiled default / fallback locale.
pub const FALLBACK_LOCALE_TAG: &str = "en";
