//! chrome_* tools: the person's own Chrome, through the DeskUse extension
//! (`browser-extension/`, set up with `deskuse chrome-install`).
//!
//! The extension acts in tabs of its "DeskUse" tab group in the background: input goes to the
//! page through Chrome's debugger, so the system mouse and keyboard focus stay with the person,
//! and these tools take neither the GUI lock nor part in human yield. Emergency stop and human
//! takeover still stop them.
//!
//! Every decision is taken here, not in the extension: before acting, the tool reads the tab's
//! current URL and title, refuses DeskUse's own console and OAuth pages, AI chat pages (input
//! there could approve the AI's own requests) and tabs whose title marks them as sensitive,
//! rates the action with the policy engine, and passes the checked origin (or, for a tab that
//! is not http(s), the exact URL) along so that the extension refuses to act if the tab has
//! moved to another page in between. Page text is scrubbed and marked as untrusted; password
//! fields are blacked out in screenshots.
//!
//! Frames from other sites: for a click and for the keyboard focus the extension reports the
//! element inside such frames, with the addresses of the frames around it (`frames`), or the
//! frame itself marked `frame_unresolved` when it cannot look into it. The site rules apply to
//! every one of those addresses, and the address list goes back to the extension with the
//! action, which refuses to act if the point or the focus has moved into other frames since.
//!
//! The element that was rated goes back with the action as well (`expect_element`: its ref, tag,
//! role, type and name). The extension looks again right before the press: when another element
//! lies at the point or has the focus by then, or the element says something else, nothing is
//! pressed and the call ends with `STALE_ELEMENT`.

use super::*;
use winuse_browser::ext_bridge::{bridge_error, BridgeErrorBody, ChromeExtClient};
use winuse_browser::is_protected_control_tab_url;
use winuse_common::{display_chord, key_name};

const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const LOAD_TIMEOUT: Duration = Duration::from_secs(45);
const JS_TIMEOUT: Duration = Duration::from_secs(60);
/// Screenshots wider than this are scaled down (coordinates are then given in the scaled image).
const MAX_SCREENSHOT_WIDTH: u32 = 1600;
const JPEG_QUALITY: u8 = 80;

/// Version of the request protocol between this server and the extension. The extension sends
/// its own with `tab_info`, `resolve`, `tabs_list`, `tab_create` and `hello`, and every tool call
/// starts with one of the first four. An older extension lacks the checks right before an
/// action that this server relies on: it is not driven at all.
const BRIDGE_PROTOCOL: u64 = 3;

const OLD_EXTENSION: &str = "The DeskUse extension in Chrome is older than this deskuse.exe and lacks safety checks that this version relies on, so the Chrome tools are refused. Ask the person to run `deskuse.exe chrome-install` again (it updates the extension and reloads it), then retry.";

/// Most console messages and network requests the extension keeps per tab.
const LOG_LIMIT: u64 = 500;
/// Longest `pattern` chrome_console accepts.
const CONSOLE_PATTERN_MAX_CHARS: usize = 500;

/// Tool names, in the order they are listed.
pub(super) const CHROME_ACTIONS: &[&str] = &[
    "chrome_tabs",
    "chrome_open",
    "chrome_navigate",
    "chrome_close",
    "chrome_screenshot",
    "chrome_read_page",
    "chrome_find",
    "chrome_get_text",
    "chrome_click",
    "chrome_type",
    "chrome_key",
    "chrome_scroll",
    "chrome_form_input",
    "chrome_upload",
    "chrome_javascript",
    "chrome_console",
    "chrome_network",
    "chrome_dialog",
];

/// Whether an action may be a step of a batch: it does something in a page that was read before.
pub(super) fn is_step(action: &str) -> bool {
    matches!(
        action,
        "chrome_navigate"
            | "chrome_click"
            | "chrome_type"
            | "chrome_key"
            | "chrome_scroll"
            | "chrome_form_input"
            | "chrome_upload"
            | "chrome_dialog"
    )
}

/// The chrome_* tools this configuration offers: `chrome_javascript` only with
/// `system_tools.chrome_allow_javascript`, `chrome_upload` (it reads local files) only with the
/// file tools.
pub(super) fn chrome_actions(cfg: &AppConfig) -> Vec<&'static str> {
    CHROME_ACTIONS
        .iter()
        .copied()
        .filter(|a| match *a {
            "chrome_javascript" => cfg.system_tools.chrome_allow_javascript,
            "chrome_upload" => cfg.system_tools.enable_filesystem,
            _ => true,
        })
        .collect()
}

/// The client a registry uses to reach the extension, and the folder of its own it got instead
/// of the PC's bridge folder, if it got one.
///
/// Only a server that runs with the person's configuration (read from config.json by the
/// loaders, the only code that can mark a configuration so, see `ConfigOrigin`) talks to the
/// extension connected on this PC. A configuration built in code, as every test builds one,
/// gets an empty folder of its own that no extension host writes to: such a test cannot reach
/// the person's Chrome, whatever its fields or the environment say. A test build of this crate
/// never uses the PC's folder at all.
pub(super) fn chrome_ext_client_for(
    cfg: &AppConfig,
) -> (ChromeExtClient, Option<std::path::PathBuf>) {
    if !cfg!(test) && cfg.origin.is_from_disk() {
        return (ChromeExtClient::new(), None);
    }
    let own = std::env::temp_dir().join(format!(
        "deskuse-no-chrome-bridge-{}",
        uuid::Uuid::new_v4().simple()
    ));
    (ChromeExtClient::with_dir(&own), Some(own))
}

/// What the schemas say about `wait` (see [`load_wait`]).
pub(super) const WAIT_DESCRIPTION: &str = "How far the page has to be when the call returns: complete (default) = loaded with its pictures and frames; interactive = the document is there and can be read and used, while the rest still loads.";

const COVERED_NOTE: &str = "The element you named is covered by another one (covered_by), and the click went to what lies on top of it. If that was not what you meant, close or move the covering element first (a banner, a dialog, a menu) and click again.";

const NOT_SCROLLED_NOTE: &str = "Nothing scrolled: this is the end in that direction, or there is nothing to scroll at this point. (A page that uses the wheel for something else has got it.)";

const PRESSES_ENDED_NOTE: &str = "After that press another control had the keyboard focus, or the page had made another one of it, so the remaining presses were not made. Look at the page before you go on.";

const OPENED_TABS_NOTE: &str =
    "The page opened these tabs in the DeskUse group, behind; use their tab_id.";

/// Does the call ask for a screenshot along with its answer? The extension then lets the page
/// show what the input did before it answers.
fn wants_picture(args: &Value) -> bool {
    args.get("return_screenshot")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

const DIALOG_NEXT: &str =
    "The page is blocked by this dialog until it is answered with chrome_dialog.";

fn url_host(raw: &str) -> String {
    url::Url::parse(raw.trim())
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

const BLOCKED_SITE: &str = "This site is on DeskUse's list of banking and payment sites (system_tools.chrome_blocked_sites in config.json): the Chrome tools neither read nor operate it. Ask the person to do this step.";

/// Hosts of AI chat apps. Input into such a page could answer the AI's own approval prompts,
/// so the chrome_* tools only read them.
const AI_CHAT_HOSTS: &[&str] = &[
    "gemini.google.com",
    "aistudio.google.com",
    "claude.ai",
    "chatgpt.com",
    "chat.openai.com",
    "copilot.microsoft.com",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Read,
    Act,
}

/// Why a page address may not be used, by the rules that go by address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SiteRefusal {
    /// DeskUse's own console, local API or sign-in pages.
    DeskUsePage,
    /// On `system_tools.chrome_blocked_sites`.
    BlockedSite,
    /// An AI chat page, for an action.
    AiChat,
}

impl SiteRefusal {
    /// The refusal of an embedded frame with such an address.
    fn frame_message(self) -> &'static str {
        match self {
            Self::DeskUsePage => "The target is inside an embedded frame that shows DeskUse's own control console or sign-in page, which the AI may not read or operate.",
            Self::BlockedSite => "The target is inside an embedded frame of a site on DeskUse's list of banking and payment sites (system_tools.chrome_blocked_sites in config.json): the Chrome tools do not operate it, inside another page either. Ask the person to do this step.",
            Self::AiChat => "The target is inside an embedded frame of an AI chat page. The chrome_* tools do not operate such pages: input there could answer the AI's own approval prompts.",
        }
    }
}

/// The address rules of the chrome_* tools: is `url` a page they may not use for `purpose`?
fn site_refusal(url: &str, port: u16, blocked: &[String], purpose: Use) -> Option<SiteRefusal> {
    if is_protected_control_tab_url(url, Some(port)) {
        return Some(SiteRefusal::DeskUsePage);
    }
    if winuse_common::host_is_blocked_site(&url_host(url), blocked) {
        return Some(SiteRefusal::BlockedSite);
    }
    if purpose == Use::Act && is_ai_chat_url(url) {
        return Some(SiteRefusal::AiChat);
    }
    None
}

/// What the extension must still find before it acts in a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TabPin {
    /// An http(s) tab: the same origin (a page may move within its own site).
    Origin(String),
    /// Any other tab (`about:blank`, a page without an address yet): the very same URL, since
    /// such a tab can turn into any site.
    Url(String),
}

impl TabPin {
    fn params(&self) -> Value {
        match self {
            Self::Origin(origin) => json!({ "expect_origin": origin }),
            Self::Url(url) => json!({ "expect_url": url }),
        }
    }
}

fn tab_pin(url: &str) -> TabPin {
    match http_origin(url) {
        Some(origin) => TabPin::Origin(origin),
        None => TabPin::Url(url.to_string()),
    }
}

/// A tab as checked before an action.
struct CheckedTab {
    id: i64,
    title: String,
    pin: TabPin,
    /// The extension's mark of the last stop when it described the tab. It changes with every
    /// stop, and the extension does nothing for a request that names an old one: what was
    /// checked before a stop is not done after it.
    stops: Option<String>,
}

impl CheckedTab {
    fn params(&self, mut extra: Value) -> Value {
        if let Some(obj) = extra.as_object_mut() {
            obj.insert("tab_id".into(), json!(self.id));
            if let Value::Object(pin) = self.pin.params() {
                obj.extend(pin);
            }
            if let Some(stops) = &self.stops {
                obj.insert("expect_stops".into(), json!(stops));
            }
        }
        extra
    }

    /// The site, as approval prompts name it.
    fn site(&self) -> String {
        match &self.pin {
            TabPin::Origin(origin) => origin.clone(),
            TabPin::Url(_) => "this page".into(),
        }
    }

    /// The window the policy engine rates the action in: Chrome, titled like the tab.
    fn as_window(&self) -> WindowInfo {
        WindowInfo {
            title: self.title.clone(),
            process_name: "chrome.exe".into(),
            class_name: "Chrome_WidgetWin_1".into(),
            is_visible: true,
            is_responding: true,
            ..Default::default()
        }
    }
}

/// The address and title of the tabs this server has judged last, by tab id.
///
/// A call names them to the extension, which can then look at the page in the same round trip
/// that says what the tab shows now (see [`ToolRegistry::chrome_resolve`]). They decide nothing:
/// they are judged again before they are named, and so is what the tab shows after that.
#[derive(Default)]
pub(super) struct SeenTabs(std::sync::Mutex<std::collections::HashMap<i64, SeenTab>>);

#[derive(Clone)]
struct SeenTab {
    url: String,
    title: String,
}

impl SeenTabs {
    /// More tabs than anyone works in at once; then the record starts anew.
    const MAX: usize = 200;

    fn note(&self, id: i64, url: &str, title: &str) {
        let mut tabs = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if tabs.len() >= Self::MAX && !tabs.contains_key(&id) {
            tabs.clear();
        }
        tabs.insert(
            id,
            SeenTab {
                url: url.to_string(),
                title: title.to_string(),
            },
        );
    }

    fn get(&self, id: i64) -> Option<SeenTab> {
        let tabs = self.0.lock().unwrap_or_else(|e| e.into_inner());
        tabs.get(&id).cloned()
    }
}

/// `scheme://host[:port]` of an http(s) URL, as a browser writes `location.origin`.
fn http_origin(raw: &str) -> Option<String> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    matches!(parsed.scheme(), "http" | "https").then(|| parsed.origin().ascii_serialization())
}

fn is_ai_chat_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    AI_CHAT_HOSTS
        .iter()
        .any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

/// Refuse an extension that does not speak this server's protocol (`res` is the answer of
/// `tab_info`, `tabs_list` or `tab_create`).
fn check_bridge_protocol(res: &Value) -> WinUseResult<()> {
    match res.get("bridge_protocol").and_then(|v| v.as_u64()) {
        Some(v) if v >= BRIDGE_PROTOCOL => Ok(()),
        _ => Err(WinUseError::NotSupported(OLD_EXTENSION.into())),
    }
}

/// An error the extension reported, as the tool returns it. The codes of the frame and focus
/// checks are mapped here; the others as the bridge maps them.
fn extension_error(body: &BridgeErrorBody) -> WinUseError {
    match body.code.as_str() {
        // The point or the focus is now in other frames than when DeskUse checked it.
        "FRAME_CHANGED" => WinUseError::StaleElement(body.message.clone()),
        // Another element is at the point, or has the focus, than the one that was rated.
        "ELEMENT_CHANGED" | "ELEMENT_RENAMED" => WinUseError::StaleElement(body.message.clone()),
        // The focus is in a frame the extension cannot look into.
        "FRAME_UNRESOLVED" => WinUseError::PolicyDenied(body.message.clone()),
        // This server asks for nothing that the extension of its version does not know.
        "UNKNOWN_METHOD" => WinUseError::NotSupported(OLD_EXTENSION.into()),
        _ => bridge_error(body),
    }
}

fn parse_tab_id(args: &Value) -> WinUseResult<i64> {
    let v = args
        .get("tab_id")
        .ok_or_else(|| WinUseError::InvalidParams("missing 'tab_id' (see chrome_tabs)".into()))?;
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        .ok_or_else(|| {
            WinUseError::InvalidParams(format!("'tab_id' must be a Chrome tab id number, got {v}"))
        })
}

/// `wait` of chrome_open and chrome_navigate: how far the page has to be when the call returns.
fn load_wait(args: &Value) -> WinUseResult<&'static str> {
    match str_arg(args, "wait") {
        None | Some("complete") => Ok("complete"),
        Some("interactive") => Ok("interactive"),
        Some(other) => Err(WinUseError::InvalidParams(format!(
            "'wait' must be interactive or complete, got '{other}'"
        ))),
    }
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// An element as the extension describes it, in the shape the policy engine rates.
fn element_node(desc: &Value) -> Option<ElementNode> {
    let d = desc.as_object()?;
    Some(ElementNode {
        name: d
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        control_type: d
            .get("role")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        automation_id: d
            .get("ref")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        is_password: d
            .get("is_password")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        is_enabled: !d.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false),
        is_interactive: true,
        source: "chrome".into(),
        ..Default::default()
    })
}

/// Where an element the extension described sits, as far as frames from other sites go.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct FramePath {
    /// Addresses of the frame documents from other sites around the element, outermost first,
    /// as each frame reported its own address (a frame's `src` attribute goes stale when the
    /// frame navigates).
    urls: Vec<String>,
    /// The element is a frame DeskUse could not look into (or the address list is malformed).
    unresolved: bool,
    /// The address such a frame's own document reported, when it could be read (the frame was
    /// rotated or scaled, still loading, or nested too deep to look further into).
    url: Option<String>,
    /// The `src` of such a frame, if it has one: all that is known of what it shows when even
    /// its address could not be read.
    src: Option<String>,
}

impl FramePath {
    /// Every address the site rules apply to.
    fn addresses(&self) -> impl Iterator<Item = &str> {
        self.urls
            .iter()
            .map(String::as_str)
            .chain(self.url.as_deref())
            .chain(self.src.as_deref())
    }
}

fn frame_path(desc: &Value) -> FramePath {
    let text = |key: &str| {
        desc.get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let mut path = FramePath {
        unresolved: desc
            .get("frame_unresolved")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        url: text("frame_url"),
        src: text("frame_src"),
        ..Default::default()
    };
    match desc.get("frames") {
        None | Some(Value::Null) => {}
        Some(Value::Array(list)) => {
            for item in list {
                match item.as_str() {
                    Some(url) => path.urls.push(url.to_string()),
                    // An address that is not text cannot be judged.
                    None => path.unresolved = true,
                }
            }
        }
        Some(_) => path.unresolved = true,
    }
    path
}

/// The first site rule an element's frames break, for `purpose`.
fn frame_refusal(
    path: &FramePath,
    port: u16,
    blocked: &[String],
    purpose: Use,
) -> Option<SiteRefusal> {
    path.addresses()
        .find_map(|url| site_refusal(url, port, blocked, purpose))
}

/// What the extension must find again right before it acts on the element described by
/// `desc`: the same frames around the point or the focus.
fn expect_frames(desc: &Value) -> Value {
    let path = frame_path(desc);
    json!({ "frames": path.urls, "unresolved": path.unresolved, "url": path.url, "src": path.src })
}

/// Which element the extension must still find there: the one that was rated, told by its tag,
/// role, name and input type (null when nothing was there). A name that is the element's own
/// editable text is left out: typing changes it. By its reference the extension can tell that it is
/// the same element with more text (see [`Acted::Renamed`]).
fn expect_element(desc: &Value) -> Value {
    if desc.is_null() {
        return Value::Null;
    }
    let name = if desc["name_is_text"] == true {
        Value::Null
    } else {
        json!(desc["name"].as_str().unwrap_or(""))
    };
    json!({
        "ref": desc["ref"],
        "tag": desc["tag"],
        "role": desc["role"],
        "type": desc["type"],
        "name": name,
    })
}

/// An element as the model gets to see it.
fn element_for_model(desc: &Value) -> Value {
    let mut shown = desc.clone();
    if let Some(fields) = shown.as_object_mut() {
        fields.remove("name_is_text");
    }
    shown
}

/// What became of an action on an element that was rated.
enum Acted {
    Done(Value),
    /// Nothing was done, because the same element has more text now than when it was rated. Many
    /// buttons show a tooltip inside themselves when the mouse arrives ("Save" becomes "Save
    /// Ctrl+S"). This is the element as it is now, to be rated and named once more.
    Renamed(Value),
}

/// Keys that only move the focus away or close something: allowed where typing is not.
fn is_move_away_key(keys: &[String]) -> bool {
    let lower: Vec<String> = keys.iter().map(|k| k.trim().to_ascii_lowercase()).collect();
    match lower.as_slice() {
        [key] => matches!(key.as_str(), "tab" | "escape" | "esc"),
        [modifier, key] => modifier == "shift" && key == "tab",
        _ => false,
    }
}

const PASSWORD_FOCUSED: &str = "A password field has the keyboard focus. DeskUse never types or presses keys in password fields (only Tab, Shift+Tab and Escape, which move away). Ask the person to enter passwords themselves.";

const FRAME_FOCUSED: &str = "The keyboard focus is inside an embedded frame that DeskUse cannot look into, so it cannot tell whether a password field has it. Only Tab, Shift+Tab and Escape are allowed there. Click the field you mean first (chrome_click), or ask the person.";

const REF_IS_FRAME: &str = "This ref is an embedded frame from another site, not a field: DeskUse cannot see which field inside it would get the text. Click the field inside the frame first (chrome_click with x/y from chrome_screenshot), then call chrome_type without ref.";

/// Why typing (`keys` None) or pressing `keys` where the element described by `desc` has the
/// keyboard focus is refused, if it is.
fn input_refusal(desc: &Value, keys: Option<&[String]>) -> Option<&'static str> {
    if keys.is_some_and(is_move_away_key) {
        return None;
    }
    let flag = |key: &str| desc.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    if flag("is_password") {
        return Some(PASSWORD_FOCUSED);
    }
    if flag("frame_unresolved") || flag("cross_origin_frame") || frame_path(desc).unresolved {
        return Some(FRAME_FOCUSED);
    }
    None
}

/// A click on a frame DeskUse could not look into: it cannot tell what the click presses, so
/// with strict approvals the person is asked every time, never covered by "allow similar" (as
/// the desktop tools treat Enter when the focused control cannot be determined). A refusal
/// stays a refusal.
fn with_unresolved_frame(decision: PolicyDecision, path: &FramePath) -> PolicyDecision {
    if !path.unresolved || decision.action == PolicyAction::Deny {
        return decision;
    }
    // The frame's own address when it could be read; else its src, which the page sets.
    let shown = match (&path.url, &path.src) {
        (Some(url), _) => truncate(url, 200),
        (None, Some(src)) => format!("its src is {}", truncate(src, 200)),
        (None, None) => "its address is unknown".into(),
    };
    PolicyDecision::approve(
        "chrome_frame_unresolved",
        format!(
            "DeskUse could not look into the embedded frame at this point ({shown}), so it cannot tell what the click will press."
        ),
        None,
    )
}

/// Why an embedded frame is blacked out of a screenshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameBlackout {
    DeskUsePage,
    BlockedSite,
    /// A web page DeskUse could not look into: password fields in it cannot be found.
    NotLookedInto,
}

/// Does a frame DeskUse could not look into stay visible in a screenshot? Only if its own
/// document reported an address that is no web page (`about:`, `data:`, `blob:`,
/// `javascript:`) and its src, if it has one, is none either (a frame still loading a web page
/// reports `about:blank`). Any other address (http(s), another extension's page, ...) may hold
/// password fields that could not be found. Without the frame's own address nothing reliable is
/// known: the page sets src, and can navigate a frame away from it.
fn unresolved_frame_stays_visible(url: Option<&str>, src: Option<&str>) -> bool {
    let no_web_page = |address: &str| {
        let scheme = address
            .split_once(':')
            .map(|(s, _)| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        matches!(scheme.as_str(), "about" | "data" | "blob" | "javascript")
    };
    url.is_some_and(no_web_page) && src.is_none_or(no_web_page)
}

/// Should this frame of a screenshot (as the extension lists them) be blacked out whole?
fn frame_blackout(frame: &Value, port: u16, blocked: &[String]) -> Option<FrameBlackout> {
    let text = |key: &str| {
        frame
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let url = text("url");
    let src = text("src");
    for address in url.into_iter().chain(src) {
        match site_refusal(address, port, blocked, Use::Read) {
            Some(SiteRefusal::DeskUsePage) => return Some(FrameBlackout::DeskUsePage),
            Some(SiteRefusal::BlockedSite) => return Some(FrameBlackout::BlockedSite),
            _ => {}
        }
    }
    let flag = |key: &str| frame.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    // Not even tried (too many frames, or out of time): its src says nothing reliable.
    if flag("skipped") {
        return Some(FrameBlackout::NotLookedInto);
    }
    if flag("unresolved") && !flag("pdf") && !unresolved_frame_stays_visible(url, src) {
        return Some(FrameBlackout::NotLookedInto);
    }
    None
}

/// The sentence a screenshot carries about what it hides, if it hides anything.
fn blackout_note(password_fields: usize, frames: &[FrameBlackout]) -> Option<String> {
    let count = |kind: FrameBlackout| frames.iter().filter(|f| **f == kind).count();
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    let mut parts = Vec::new();
    if password_fields > 0 {
        parts.push(plural(password_fields, "password field", "password fields"));
    }
    let blocked = count(FrameBlackout::BlockedSite);
    if blocked > 0 {
        parts.push(plural(
            blocked,
            "embedded frame of a blocked banking or payment site",
            "embedded frames of blocked banking or payment sites",
        ));
    }
    let own = count(FrameBlackout::DeskUsePage);
    if own > 0 {
        parts.push(plural(
            own,
            "embedded frame showing a DeskUse console or sign-in page",
            "embedded frames showing DeskUse console or sign-in pages",
        ));
    }
    let unknown = count(FrameBlackout::NotLookedInto);
    if unknown > 0 {
        parts.push(plural(
            unknown,
            "embedded frame DeskUse could not look into (it may hold a password field)",
            "embedded frames DeskUse could not look into (they may hold password fields)",
        ));
    }
    (!parts.is_empty()).then(|| {
        format!(
            "Black boxes in this screenshot hide, on purpose: {}. Do not try to reveal them; ask the person if you need what they show.",
            parts.join("; ")
        )
    })
}

/// A compiled chrome_console `pattern`. The regex crate runs in time linear in the text, so a
/// pattern cannot hang anything, and the size limits bound the compiled program.
fn console_pattern(raw: &str) -> WinUseResult<regex::Regex> {
    if raw.chars().count() > CONSOLE_PATTERN_MAX_CHARS {
        return Err(WinUseError::InvalidParams(format!(
            "'pattern' is longer than {CONSOLE_PATTERN_MAX_CHARS} characters"
        )));
    }
    regex::RegexBuilder::new(raw)
        .case_insensitive(true)
        .size_limit(1 << 20)
        .dfa_size_limit(1 << 20)
        .build()
        .map_err(|e| {
            WinUseError::InvalidParams(format!(
                "'pattern' is not a valid regular expression ({e}). Patterns use Rust regex syntax: no look-around and no back-references."
            ))
        })
}

/// The console messages whose text or source `re` matches, newest `limit` of them, and how
/// many matched in all.
fn filter_console_messages(
    messages: &[Value],
    re: Option<&regex::Regex>,
    limit: usize,
) -> (Vec<Value>, usize) {
    let field = |m: &Value, key: &str| {
        m.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let matched: Vec<&Value> = messages
        .iter()
        .filter(|m| {
            re.is_none_or(|re| re.is_match(&field(m, "text")) || re.is_match(&field(m, "source")))
        })
        .collect();
    let total = matched.len();
    let kept = matched[total.saturating_sub(limit)..]
        .iter()
        .map(|m| (*m).clone())
        .collect();
    (kept, total)
}

/// A path as programs other than Windows itself take it. `std::fs::canonicalize` gives
/// verbatim paths (`\\?\C:\...`, `\\?\UNC\server\share\...`); the same file without the
/// prefix is `C:\...` or `\\server\share\...`. A verbatim path of another kind (a volume GUID
/// path) has no plain form and stays as it is.
fn plain_path(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    const UNC: &str = r"\\?\UNC\";
    // `get`, not `[..]`: a path is not ASCII, and a byte offset inside a character would
    // panic (and a panic aborts the server).
    if let Some(rest) = text
        .get(..UNC.len())
        .filter(|head| head.eq_ignore_ascii_case(UNC))
        .and_then(|_| text.get(UNC.len()..))
    {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
            return rest.to_string();
        }
    }
    text
}

/// `text` with its middle replaced when it is long: the start and the end (a file name) stay.
fn cut_in_middle(text: &str, head: usize, tail: usize) -> String {
    let total = text.chars().count();
    if total <= head + tail + 3 {
        return text.to_string();
    }
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(total - tail).collect();
    format!("{start}...{end}")
}

/// Files an upload approval lists by name; more are counted.
const UPLOAD_LIST_MAX: usize = 20;

/// The files of an upload as the person who approves it sees them, one per line.
fn upload_file_list(paths: &[String], scrub: impl Fn(&str) -> String) -> String {
    let mut lines: Vec<String> = paths
        .iter()
        .take(UPLOAD_LIST_MAX)
        .map(|p| format!("  {}", cut_in_middle(&scrub(p), 60, 140)))
        .collect();
    if paths.len() > UPLOAD_LIST_MAX {
        lines.push(format!(
            "  ... and {} more files",
            paths.len() - UPLOAD_LIST_MAX
        ));
    }
    lines.join("\n")
}

const MODIFIERS: [(&str, u32); 4] = [("ctrl", 2), ("shift", 8), ("alt", 1), ("win", 4)];

fn modifier_bits(args: &Value) -> u32 {
    let names = args.get("modifiers").and_then(Value::as_array);
    let bit = |name: &str| {
        let name = key_name(name);
        MODIFIERS
            .iter()
            .find(|(m, _)| *m == name)
            .map(|(_, bit)| bit)
    };
    let given = names.into_iter().flatten().filter_map(Value::as_str);
    given.filter_map(bit).fold(0, |all, bit| all | bit)
}

/// The same as a question names them, ` with ctrl+shift`.
fn with_modifiers(args: &Value) -> String {
    let bits = modifier_bits(args);
    let held = MODIFIERS.iter().filter(|(_, bit)| bits & bit != 0);
    match held.map(|(name, _)| *name).collect::<Vec<_>>() {
        none if none.is_empty() => String::new(),
        held => format!(" with {}", held.join("+")),
    }
}

/// Which button a click presses, and how often.
fn click_of(args: &Value) -> (&str, u64) {
    let button = str_arg(args, "button").unwrap_or("left");
    let clicks = args.get("clicks").and_then(Value::as_u64).unwrap_or(1);
    (button, clicks.clamp(1, 3))
}

/// How often `chrome_key` presses its keys.
fn presses_of(args: &Value) -> u64 {
    let amount = args.get("amount").and_then(Value::as_u64).unwrap_or(1);
    amount.clamp(1, 20)
}

/// `e12`: a ref as chrome_read_page and chrome_find give them.
fn is_page_ref(s: &str) -> bool {
    s.len() > 1 && s.starts_with('e') && s[1..].bytes().all(|b| b.is_ascii_digit())
}

fn has_arg(obj: &serde_json::Map<String, Value>, key: &str) -> bool {
    match obj.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(_) => true,
    }
}

/// Copy the first non-empty string of `from` into `key` when `key` is not given.
fn fill_str(obj: &mut serde_json::Map<String, Value>, key: &str, from: &[&str]) {
    if has_arg(obj, key) {
        return;
    }
    let found = from.iter().find_map(|k| {
        obj.get(*k)
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
    });
    if let Some(v) = found {
        obj.insert(key.into(), json!(v));
    }
}

/// The chrome_* arguments, with the chrome-only parameters also taken from names that every
/// version of the `deskuse` tool's parameter list has.
///
/// Some AI clients keep the parameter list they fetched before the extension was switched on
/// and drop the arguments that copy lacks (`ref`, `query`, `code`, ...). Taking them from
/// `target`, `text`, `command` and the like keeps the chrome_* actions usable from such a
/// client; the error messages name these alternatives. An explicitly given parameter wins.
/// This runs before every check, so an alternative name is checked like the parameter itself.
fn chrome_arg_fallbacks(name: &str, args: &Value) -> Value {
    let mut out = args.clone();
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    // Only a ref-shaped `target` counts. An integer `element_id` is a number from the desktop's
    // observe and would point at an unrelated element of the page.
    if !has_arg(obj, "ref") {
        if let Some(t) = obj
            .get("target")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| is_page_ref(s))
        {
            let t = t.to_string();
            obj.insert("ref".into(), json!(t));
        }
    }
    match name {
        "chrome_find" => fill_str(obj, "query", &["text", "pattern"]),
        "chrome_javascript" => fill_str(obj, "code", &["command", "content", "text"]),
        "chrome_form_input" => fill_str(obj, "value", &["text"]),
        "chrome_click" if !has_arg(obj, "modifiers") => {
            if let Some(keys) = obj.get("keys").filter(|v| v.is_array()).cloned() {
                obj.insert("modifiers".into(), keys);
            }
        }
        "chrome_upload" if !has_arg(obj, "paths") => {
            if let Some(p) = obj
                .get("path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                let p = p.to_string();
                obj.insert("paths".into(), json!([p]));
            }
        }
        "chrome_navigate" if !has_arg(obj, "history") => {
            let step = obj
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| matches!(s.as_str(), "back" | "forward" | "reload"));
            if let Some(step) = step {
                obj.remove("url");
                obj.insert("history".into(), json!(step));
            }
        }
        "chrome_dialog" if obj.get("accept").and_then(|v| v.as_bool()).is_none() => {
            let accept = obj.get("input").and_then(|v| v.as_str()).and_then(|s| {
                match s.trim().to_ascii_lowercase().as_str() {
                    "ok" | "accept" | "yes" | "true" => Some(true),
                    "cancel" | "dismiss" | "no" | "false" => Some(false),
                    _ => None,
                }
            });
            if let Some(accept) = accept {
                obj.insert("accept".into(), json!(accept));
            }
        }
        _ => {}
    }
    out
}

/// What the log says about key presses in a tab. A character without Ctrl, Alt or Win is text
/// that is typed, which can be a password, and is not named.
fn pressed_in_tab(keys: &[String], tab_id: i64) -> String {
    match display_chord(keys) {
        Some(chord) => format!("pressed {chord} in Chrome tab {tab_id}"),
        None => format!("typed a character in Chrome tab {tab_id}"),
    }
}

const NO_TARGET: &str = "give 'ref' (like e12, from chrome_read_page / chrome_find; may also be given as 'target') or 'x' and 'y' (pixels of the latest chrome_screenshot)";

/// What `resolve` has to look for to find the point of a click or a scroll (`use_`): the element
/// `ref`, or `x`/`y` in pixels of the last screenshot, or, when neither is given, the middle of
/// the page.
fn point_lookup(use_: &str, args: &Value) -> WinUseResult<Value> {
    if let Some(r) = str_arg(args, "ref") {
        return Ok(json!({ "use": use_, "ref": r }));
    }
    match (parse_coord_f64(args, "x"), parse_coord_f64(args, "y")) {
        (Some(x), Some(y)) => {
            Ok(json!({ "use": use_, "x": x, "y": y, "max_width": MAX_SCREENSHOT_WIDTH }))
        }
        (None, None) if args.get("x").is_none() && args.get("y").is_none() => {
            Ok(json!({ "use": use_ }))
        }
        _ => Err(WinUseError::InvalidParams(NO_TARGET.into())),
    }
}

/// The names of the arguments a call carried, for an INVALID_PARAMS message: it shows which
/// parameters the client actually sent.
fn received_arg_names(args: &Value) -> String {
    let mut names: Vec<&str> = args
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default();
    names.sort_unstable();
    names.join(", ")
}

const JAVASCRIPT_OFF: &str = "chrome_javascript is turned off: DeskUse runs the AI's own JavaScript in the person's signed-in pages only if the person sets system_tools.chrome_allow_javascript to true in config.json. Do not try to get the same result another way (an address, a bookmarklet, the page's own scripts or console); ask the person to do the step, or to turn the setting on.";

const UPLOAD_NEEDS_FILES: &str = "chrome_upload reads local files, and the file tools are turned off in config.json (system_tools.enable_filesystem), so uploads are refused too. Ask the person to choose the file.";

impl ToolRegistry {
    pub(super) async fn dispatch_chrome(
        &self,
        name: &str,
        args: &Value,
    ) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        ensure_enabled(self.cfg.system_tools.enable_chrome_extension, "chrome")?;
        self.chrome_ensure_not_stopped()?;
        // In a guest mode the desktop actions go to the guest, but the extension can only act
        // in the Chrome of this PC: what the AI would see and do there is not the guest's.
        if !self.is_host_desktop() {
            return Err(WinUseError::PolicyDenied(format!(
                "DeskUse is in {} isolation mode: desktop actions go to the guest, but the chrome_* tools would act in the person's own Chrome on this PC, outside the guest. They are refused until the mode is switched back to host (switch_mode); use the desktop tools inside the guest instead.",
                self.runtime.isolation_mode().as_str()
            )));
        }
        let filled = chrome_arg_fallbacks(name, args);
        self.dispatch_chrome_action(name, &filled)
            .await
            .map_err(|e| match e {
                WinUseError::InvalidParams(msg) => WinUseError::InvalidParams(format!(
                    "{msg} [arguments received: {}]",
                    received_arg_names(args)
                )),
                other => other,
            })
    }

    async fn dispatch_chrome_action(
        &self,
        name: &str,
        args: &Value,
    ) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        match name {
            "chrome_tabs" => self.chrome_tabs(args).await,
            "chrome_open" => self.chrome_open(args).await,
            "chrome_navigate" => self.chrome_navigate(args).await,
            "chrome_close" => self.chrome_close(args).await,
            "chrome_screenshot" => {
                let tab = self.chrome_check_tab(args, Use::Read).await?;
                let content = self.chrome_screenshot_content(&tab).await?;
                Ok((
                    content,
                    format!("Chrome screenshot of tab {}", tab.id),
                    RiskLevel::L0ReadOnly,
                ))
            }
            "chrome_read_page" => self.chrome_read_page(args).await,
            "chrome_find" => self.chrome_find(args).await,
            "chrome_get_text" => self.chrome_get_text(args).await,
            "chrome_click" => self.chrome_click(args).await,
            "chrome_type" => self.chrome_type(args).await,
            "chrome_key" => self.chrome_key(args).await,
            "chrome_scroll" => self.chrome_scroll(args).await,
            "chrome_form_input" => self.chrome_form_input(args).await,
            "chrome_upload" => self.chrome_upload(args).await,
            "chrome_javascript" => self.chrome_javascript(args).await,
            "chrome_console" => self.chrome_logs(args, "console_log").await,
            "chrome_network" => self.chrome_logs(args, "network_log").await,
            "chrome_dialog" => self.chrome_dialog(args).await,
            other => Err(WinUseError::InvalidParams(format!(
                "unknown Chrome action '{other}'. Valid: {}",
                chrome_actions(&self.cfg).join(", ")
            ))),
        }
    }

    /// Emergency stop and human takeover stop these tools too. A yield after physical input does
    /// not: they do not use the person's mouse or keyboard.
    fn chrome_ensure_not_stopped(&self) -> WinUseResult<()> {
        match self.runtime.state() {
            EngineState::EmergencyStopped => Err(WinUseError::EmergencyStopped),
            EngineState::HumanTakeover => Err(WinUseError::HumanTakeoverActive),
            _ => Ok(()),
        }
    }

    /// One request to the extension. A tool call takes several, and waits between them (for the
    /// person's approval, for a page): a stop in the meantime ends it here.
    async fn chrome_request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> WinUseResult<Result<Value, BridgeErrorBody>> {
        self.chrome_ensure_not_stopped()?;
        let reply = self.chrome.call_raw(method, params, timeout).await?;
        if reply.ok {
            return Ok(Ok(reply.result));
        }
        Ok(Err(reply.error.unwrap_or(BridgeErrorBody {
            code: "ERROR".into(),
            message: "the extension reported an error without details".into(),
            element: None,
        })))
    }

    /// An error the extension answered with, as the tool returns it.
    fn chrome_error(&self, error: &BridgeErrorBody) -> WinUseError {
        if error.code != "STOPPED" {
            return extension_error(error);
        }
        // A stop ended the call: say what stopped DeskUse, as the calls after it are told. The
        // person can have let DeskUse go on in the meantime.
        self.chrome_ensure_not_stopped().err().unwrap_or_else(|| {
            WinUseError::StaleElement(format!(
                "{} Look at the page again before you go on.",
                error.message
            ))
        })
    }

    async fn chrome_call(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> WinUseResult<Value> {
        self.chrome_request(method, params, timeout)
            .await?
            .map_err(|e| self.chrome_error(&e))
    }

    /// Carry out an action on an element that was rated. `again`: it is the second try. A page that
    /// changes the text again by then does not come to rest, and the model has to look at it.
    async fn chrome_act(&self, method: &str, params: Value, again: bool) -> WinUseResult<Acted> {
        match self.chrome_request(method, params, CALL_TIMEOUT).await? {
            Ok(res) => Ok(Acted::Done(res)),
            Err(BridgeErrorBody {
                code,
                element: Some(now),
                ..
            }) if code == "ELEMENT_RENAMED" && !again => {
                self.chrome_frame_guard(&now, Use::Act)?;
                Ok(Acted::Renamed(now))
            }
            Err(error) => Err(self.chrome_error(&error)),
        }
    }

    /// Refuse a tab DeskUse must not use, given its current URL and title.
    fn chrome_guard(&self, url: &str, title: &str, purpose: Use) -> WinUseResult<()> {
        let refusal = site_refusal(
            url,
            self.cfg.server.port,
            &self.cfg.system_tools.chrome_blocked_sites,
            purpose,
        );
        if refusal == Some(SiteRefusal::DeskUsePage) || is_protected_control_window_title(title) {
            return Err(WinUseError::PolicyDenied(
                "This tab shows DeskUse's own control console or sign-in page, which the AI may not read or operate.".into(),
            ));
        }
        if refusal == Some(SiteRefusal::BlockedSite) {
            return Err(WinUseError::PolicyDenied(BLOCKED_SITE.into()));
        }
        if self.policy.is_sensitive_window_title(title) {
            return Err(WinUseError::PolicyDenied(
                "This tab's title marks it as sensitive (for example a password manager or a recovery key); it cannot be read or operated.".into(),
            ));
        }
        if refusal == Some(SiteRefusal::AiChat) {
            return Err(WinUseError::PolicyDenied(
                "This tab is an AI chat page. The chrome_* tools only read such pages: input there could answer the AI's own approval prompts.".into(),
            ));
        }
        Ok(())
    }

    /// Apply the address rules to every frame an element sits in (see [`FramePath`]).
    fn chrome_frame_guard(&self, desc: &Value, purpose: Use) -> WinUseResult<()> {
        match frame_refusal(
            &frame_path(desc),
            self.cfg.server.port,
            &self.cfg.system_tools.chrome_blocked_sites,
            purpose,
        ) {
            Some(refusal) => Err(WinUseError::PolicyDenied(refusal.frame_message().into())),
            None => Ok(()),
        }
    }

    async fn chrome_check_tab(&self, args: &Value, purpose: Use) -> WinUseResult<CheckedTab> {
        let id = parse_tab_id(args)?;
        let info = self
            .chrome_call("tab_info", json!({ "tab_id": id }), CALL_TIMEOUT)
            .await?;
        check_bridge_protocol(&info)?;
        self.chrome_judge_tab(id, &info, purpose)
    }

    /// Apply the page rules to a tab as the extension has just described it (`facts`: its `url`
    /// and `title`).
    fn chrome_judge_tab(&self, id: i64, facts: &Value, purpose: Use) -> WinUseResult<CheckedTab> {
        let url = facts["url"].as_str().unwrap_or("");
        let title = facts["title"].as_str().unwrap_or("");
        self.chrome_guard(url, title, purpose)?;
        self.chrome_seen.note(id, url, title);
        Ok(CheckedTab {
            id,
            pin: tab_pin(url),
            title: title.to_string(),
            stops: facts["stops"].as_str().map(str::to_string),
        })
    }

    /// Check a tab before an action, and look up what the action needs (`lookup`, see `resolve` in
    /// the extension): the point, the element that is rated, the frames around it.
    ///
    /// One round trip does both when the tab still shows the page this server judged last: the
    /// request names that page, and the extension looks at no other. Otherwise the first answer
    /// only says what the tab shows; that is judged, and named in a second request. Whatever
    /// comes back is judged before it is used.
    async fn chrome_resolve(
        &self,
        args: &Value,
        lookup: Value,
    ) -> WinUseResult<(CheckedTab, Value)> {
        let id = parse_tab_id(args)?;
        let ask = |params: Value| self.chrome_call("resolve", params, CALL_TIMEOUT);
        let known = self
            .chrome_seen
            .get(id)
            .filter(|tab| self.chrome_guard(&tab.url, &tab.title, Use::Act).is_ok());
        let mut params = lookup.clone();
        params["tab_id"] = json!(id);
        if let (Some(tab), Some(params)) = (&known, params.as_object_mut()) {
            if let Value::Object(pin) = tab_pin(&tab.url).params() {
                params.extend(pin);
            }
            params.insert("expect_title".into(), json!(tab.title));
        }
        let first = ask(params).await?;
        check_bridge_protocol(&first)?;
        let tab = self.chrome_judge_tab(id, &first, Use::Act)?;
        if first["looked"] == true {
            return Ok((tab, first));
        }
        let second = ask(tab.params(lookup)).await?;
        check_bridge_protocol(&second)?;
        let tab = self.chrome_judge_tab(id, &second, Use::Act)?;
        if second["looked"] == true {
            return Ok((tab, second));
        }
        Err(WinUseError::StaleElement(
            "The tab is on its way to another page. Look at it again (chrome_screenshot or chrome_read_page) before you go on.".into(),
        ))
    }

    /// Judge what a read brought back: the page's own address and title, and the tab's as
    /// Chrome reported them afterwards (the tab may have moved on while it was read).
    fn chrome_guard_read_result(&self, id: i64, res: &Value) -> WinUseResult<()> {
        self.chrome_judge_tab(id, res, Use::Read)?;
        let now = json!({ "url": res["tab_url"], "title": res["tab_title"] });
        self.chrome_judge_tab(id, &now, Use::Read)?;
        Ok(())
    }

    /// What the model gets to know about a tab (scrubbed; a sensitive title is not shown).
    fn chrome_tab_for_model(&self, tab: &Value) -> Value {
        let url = tab["url"].as_str().unwrap_or("");
        let blocked = &self.cfg.system_tools.chrome_blocked_sites;
        if winuse_common::host_is_blocked_site(&url_host(url), blocked) {
            // The title of a bank can hold a balance, and an address a key.
            return json!({
                "tab_id": tab["tab_id"],
                "site": http_origin(url),
                "note": "This tab shows a site on the person's list of blocked sites. It cannot be read or used.",
            });
        }
        let title = tab["title"].as_str().unwrap_or("");
        let title = if self.policy.is_sensitive_window_title(title) {
            "[REDACTED_SENSITIVE_WINDOW]".to_string()
        } else {
            self.policy.redact_text(title)
        };
        let mut out = json!({
            "tab_id": tab["tab_id"],
            "title": title,
            "url": self.policy.redact_text(url),
        });
        if let Some(active) = tab.get("active").and_then(|v| v.as_bool()) {
            out["in_front_in_its_window"] = json!(active);
        }
        if let Some(loaded) = tab.get("loaded").and_then(|v| v.as_bool()) {
            out["loaded"] = json!(loaded);
            if !loaded {
                out["load_state"] = tab["load_state"].clone();
            }
        } else if tab["status"] == "loading" {
            out["loaded"] = json!(false);
        }
        out
    }

    /// The dialog that a page shows, as the model gets to know it. That of a blocked site can say
    /// what the site itself would.
    fn chrome_dialog_for_model(&self, res: &Value) -> Value {
        let dialog = &res["dialog"];
        let blocked = &self.cfg.system_tools.chrome_blocked_sites;
        let urls = [&dialog["url"], &res["url"], &res["tab_url"]];
        let mut urls = urls.into_iter().filter_map(Value::as_str);
        match urls.find(|url| winuse_common::host_is_blocked_site(&url_host(url), blocked)) {
            None => dialog.clone(),
            Some(url) => json!({
                "type": dialog["type"],
                "site": http_origin(url),
                "note": "The dialog of a site on the person's list of blocked sites. Only the person can read and answer it.",
            }),
        }
    }

    /// The tabs of `list` as the model gets to know them. DeskUse's own pages are not named.
    fn chrome_tabs_for_model(&self, list: &Value) -> Vec<Value> {
        let named = |t: &&Value| {
            !is_protected_control_tab_url(
                t["url"].as_str().unwrap_or(""),
                Some(self.cfg.server.port),
            ) && !is_protected_control_window_title(t["title"].as_str().unwrap_or(""))
        };
        let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
        list.iter()
            .filter(named)
            .map(|t| self.chrome_tab_for_model(t))
            .collect()
    }

    /// The tabs a page has opened that no answer has named yet: what the extension put into
    /// `res`, for the model.
    fn chrome_opened_tabs(&self, res: &Value) -> Option<Value> {
        let opened = self.chrome_tabs_for_model(&res["opened_tabs"]);
        (!opened.is_empty()).then(|| json!(opened))
    }

    /// Add them to the answer of a call that has no other place for them.
    fn push_opened_tabs(&self, content: &mut Vec<Value>, res: &Value) {
        if let Some(opened) = self.chrome_opened_tabs(res) {
            content.push(self.chrome_wrapped(
                &json!({ "opened_tabs": opened, "opened_note": OPENED_TABS_NOTE }),
            ));
        }
    }

    pub(super) fn chrome_wrapped(&self, payload: &Value) -> Value {
        let mut payload = payload.clone();
        redact_json_strings(&mut payload, &self.policy);
        raw_text_content(wrap_untrusted_screen_text(
            &serde_json::to_string(&payload).unwrap_or_default(),
        ))
    }

    fn chrome_rate_limit(&self) -> WinUseResult<()> {
        match self.policy.check_rate_limit() {
            Some(denied) => Err(WinUseError::PolicyDenied(denied.reason)),
            None => Ok(()),
        }
    }

    /// Rate a navigation to `url` like browser_navigate and launch_app rate one.
    async fn chrome_rate_url(
        &self,
        tool: &str,
        url: &str,
        reason: &str,
    ) -> WinUseResult<RiskLevel> {
        if !is_allowed_browser_url(url) {
            return Err(WinUseError::PolicyDenied(
                "Only http:// and https:// URLs can be opened (javascript:, data:, file: and chrome: are refused).".into(),
            ));
        }
        if is_local_control_url_for_port(url, self.cfg.server.port)
            || is_protected_control_tab_url(url, Some(self.cfg.server.port))
        {
            return Err(WinUseError::PolicyDenied(
                "Opening DeskUse's own control console or sign-in pages is refused.".into(),
            ));
        }
        if winuse_common::host_is_blocked_site(
            &url_host(url),
            &self.cfg.system_tools.chrome_blocked_sites,
        ) {
            return Err(WinUseError::PolicyDenied(BLOCKED_SITE.into()));
        }
        let resolves_to_this_pc = url_host_resolves_to_this_pc(url, NAVIGATE_RESOLVE_TIMEOUT)
            .await
            .unwrap_or(false);
        let decision = self
            .policy
            .evaluate_browser_navigate_resolved(url, resolves_to_this_pc);
        self.enforce_policy(
            decision,
            tool,
            &format!(
                "open '{}' in Chrome",
                truncate(&self.policy.redact_text(url), 200)
            ),
            reason,
            None,
        )
        .await
    }

    async fn chrome_tabs(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let filter = SubstringFilter::from_args(args)?;
        let res = self
            .chrome_call("tabs_list", json!({}), CALL_TIMEOUT)
            .await?;
        check_bridge_protocol(&res)?;
        let tabs: Vec<Value> = self
            .chrome_tabs_for_model(&res["tabs"])
            .into_iter()
            .filter(|t| {
                filter.as_ref().is_none_or(|f| {
                    f.matches(&[
                        t["title"].as_str().unwrap_or(""),
                        t["url"].as_str().unwrap_or(""),
                    ])
                })
            })
            .collect();
        let count = tabs.len();
        let mut payload = json!({
            "group": "DeskUse",
            "tabs": tabs,
            "note": "Only tabs in Chrome's \"DeskUse\" tab group can be used. Open one with chrome_open; the person can also drag a tab into the group.",
        });
        if let Some(f) = &filter {
            payload["filter"] = json!(f.shown);
        }
        Ok((
            vec![self.chrome_wrapped(&payload)],
            format!("listed {count} DeskUse Chrome tabs"),
            RiskLevel::L0ReadOnly,
        ))
    }

    async fn chrome_open(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let wait = load_wait(args)?;
        // An old extension is refused before it opens anything.
        let hello = self.chrome_call("hello", json!({}), CALL_TIMEOUT).await?;
        check_bridge_protocol(&hello)?;
        let new_window = args
            .get("new_window")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let url = str_arg(args, "url");
        let reason = str_arg(args, "reason").unwrap_or("open a Chrome tab");
        let risk = match url {
            Some(u) => self.chrome_rate_url("chrome_open", u, reason).await?,
            None => {
                self.chrome_rate_limit()?;
                RiskLevel::L1Low
            }
        };
        let tab = self
            .chrome_call(
                "tab_create",
                json!({ "url": url, "new_window": new_window, "wait": wait, "expect_stops": hello["stops"] }),
                LOAD_TIMEOUT,
            )
            .await?;
        check_bridge_protocol(&tab)?;
        if let Some(id) = tab["tab_id"].as_i64() {
            // Remembered if it may be used; what is told about it does not depend on that.
            let _ = self.chrome_judge_tab(id, &tab, Use::Read);
        }
        let payload = json!({ "ok": true, "tab": self.chrome_tab_for_model(&tab) });
        Ok((
            vec![self.chrome_wrapped(&payload)],
            format!("opened Chrome tab {}", tab["tab_id"]),
            risk,
        ))
    }

    async fn chrome_navigate(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let wait = load_wait(args)?;
        let tab = self.chrome_check_tab(args, Use::Act).await?;
        let reason = str_arg(args, "reason").unwrap_or("navigate a Chrome tab");
        let (params, risk) = if let Some(url) = str_arg(args, "url") {
            let risk = self.chrome_rate_url("chrome_navigate", url, reason).await?;
            (tab.params(json!({ "url": url, "wait": wait })), risk)
        } else {
            let history = str_arg(args, "history").unwrap_or("");
            if !matches!(history, "back" | "forward" | "reload") {
                return Err(WinUseError::InvalidParams(
                    "chrome_navigate needs 'url', or 'history': back, forward or reload (which may also be given as 'url')".into(),
                ));
            }
            self.chrome_rate_limit()?;
            (
                tab.params(json!({ "history": history, "wait": wait })),
                RiskLevel::L1Low,
            )
        };
        let res = self.chrome_call("navigate", params, LOAD_TIMEOUT).await?;
        // Where the tab ended up (redirects, history) is checked like any other tab, so that
        // the result never shows what DeskUse may not read.
        let tab_view = if self.chrome_judge_tab(tab.id, &res, Use::Read).is_ok() {
            self.chrome_tab_for_model(&res)
        } else {
            json!({ "tab_id": tab.id, "note": "the tab now shows a page DeskUse may not read" })
        };
        let mut payload = json!({ "ok": true, "tab": tab_view });
        if !res["dialog"].is_null() {
            payload["dialog_opened"] = self.chrome_dialog_for_model(&res);
            payload["next"] = json!(DIALOG_NEXT);
        }
        let mut content = vec![self.chrome_wrapped(&payload)];
        self.push_opened_tabs(&mut content, &res);
        Ok((content, format!("navigated Chrome tab {}", tab.id), risk))
    }

    async fn chrome_close(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let tab = self.chrome_check_tab(args, Use::Read).await?;
        self.chrome_rate_limit()?;
        self.chrome_call("tab_close", tab.params(json!({})), CALL_TIMEOUT)
            .await?;
        Ok((
            vec![text_content(json!({ "ok": true, "closed": tab.id }))],
            format!("closed Chrome tab {}", tab.id),
            RiskLevel::L1Low,
        ))
    }

    /// Screenshot of a tab's viewport: password fields blacked out (also inside frames from
    /// other sites), and frames that show a page DeskUse may not read, or that it could not
    /// look into, blacked out whole; scaled so that one image pixel is one CSS pixel (or less,
    /// for very wide viewports).
    async fn chrome_screenshot_content(&self, tab: &CheckedTab) -> WinUseResult<Vec<Value>> {
        let res = self
            .chrome_call(
                "screenshot",
                tab.params(json!({ "quality": JPEG_QUALITY, "max_width": MAX_SCREENSHOT_WIDTH })),
                CALL_TIMEOUT,
            )
            .await?;
        // The tab may have moved on while the screenshot was taken: judge what was captured.
        self.chrome_judge_tab(tab.id, &res, Use::Read)?;
        let data = res["data"].as_str().unwrap_or("").to_string();
        let bytes = B64
            .decode(&data)
            .map_err(|e| WinUseError::Internal(format!("screenshot is not base64: {e}")))?;
        let css_w = res["css_width"].as_f64().unwrap_or(0.0);
        let css_h = res["css_height"].as_f64().unwrap_or(0.0);
        let device_pixels = res["device_pixel_ratio"].as_f64().unwrap_or(1.0);
        let rect_of = |r: &Value| -> Option<[f64; 4]> {
            let a = r.as_array()?;
            Some([
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
                a.get(3)?.as_f64()?,
            ])
        };
        let mut rects: Vec<[f64; 4]> = res["password_rects"]
            .as_array()
            .map(|list| list.iter().filter_map(rect_of).collect())
            .unwrap_or_default();
        let password_fields = rects.len();
        let mut hidden_frames = Vec::new();
        for frame in res["frames"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let Some(why) = frame_blackout(
                frame,
                self.cfg.server.port,
                &self.cfg.system_tools.chrome_blocked_sites,
            ) else {
                continue;
            };
            match rect_of(&frame["rect"]) {
                Some(rect) => {
                    rects.push(rect);
                    hidden_frames.push(why);
                }
                // A frame that must be hidden but has no place: hide nothing of it would be
                // wrong, so do not show the screenshot at all.
                None => {
                    return Err(WinUseError::Internal(
                        "the extension reported an embedded frame without a place on the page"
                            .into(),
                    ))
                }
            }
        }
        let (data, width, height, scale) = tokio::task::spawn_blocking(move || {
            let shot = prepare_chrome_screenshot(&bytes, css_w, css_h, device_pixels, &rects)?;
            // Unchanged: the very text that came from the extension.
            let data = shot.jpeg.map(|jpeg| B64.encode(jpeg)).unwrap_or(data);
            Ok::<_, WinUseError>((data, shot.width, shot.height, shot.scale))
        })
        .await
        .map_err(|e| WinUseError::Internal(e.to_string()))??;
        let mut meta = json!({
            "tab": self.chrome_tab_for_model(&res),
            "image_width": width,
            "image_height": height,
            "coordinates": if (scale - 1.0).abs() < 1e-6 {
                "x/y for chrome_click and chrome_scroll are pixels of this image".to_string()
            } else {
                format!("this image is scaled; pass x/y as pixels of this image (DeskUse converts them; scale {scale:.4})")
            },
        });
        if let Some(note) = blackout_note(password_fields, &hidden_frames) {
            meta["blacked_out"] = json!({
                "password_fields": password_fields,
                "embedded_frames": hidden_frames.len(),
                "note": note,
            });
        }
        if let Some(opened) = self.chrome_opened_tabs(&res) {
            meta["opened_tabs"] = opened;
            meta["opened_note"] = json!(OPENED_TABS_NOTE);
        }
        Ok(vec![
            json!({ "type": "image", "data": data, "mimeType": "image/jpeg" }),
            self.chrome_wrapped(&meta),
        ])
    }

    /// CSS pixels per image pixel of the screenshots this server returns for a tab whose
    /// viewport is `css_w` wide.
    fn chrome_image_scale(css_w: f64) -> f64 {
        if css_w > MAX_SCREENSHOT_WIDTH as f64 {
            css_w / MAX_SCREENSHOT_WIDTH as f64
        } else {
            1.0
        }
    }

    /// Check the tab and find the point for `use_`, a click or a scroll: `x` and `y` in CSS
    /// pixels, the `element` there, and `covered_by` when it is not the one the call named.
    ///
    /// The input goes to the point, not to an element: what lies there is what is rated, even
    /// when the call named a ref (an overlay or an embedded frame from another site can cover
    /// it). The address rules apply to the frames at the point.
    async fn chrome_point(&self, use_: &str, args: &Value) -> WinUseResult<(CheckedTab, Value)> {
        let (tab, seen) = self.chrome_resolve(args, point_lookup(use_, args)?).await?;
        self.chrome_frame_guard(&seen["element"], Use::Act)?;
        if seen["x"].as_f64().is_none() || seen["y"].as_f64().is_none() {
            return Err(WinUseError::Internal(
                "the extension found no point on the page".into(),
            ));
        }
        Ok((tab, seen))
    }

    /// Check the tab and find what text would go into: the element `ref`, or without one the
    /// element with the keyboard focus.
    async fn chrome_field(&self, args: &Value) -> WinUseResult<(CheckedTab, Value)> {
        let lookup = match str_arg(args, "ref") {
            Some(r) => json!({ "use": "field", "ref": r }),
            None => json!({ "use": "focus" }),
        };
        let (tab, seen) = self.chrome_resolve(args, lookup).await?;
        let element = seen["element"].clone();
        self.chrome_frame_guard(&element, Use::Act)?;
        Ok((tab, element))
    }

    async fn chrome_after_action(
        &self,
        tab: &CheckedTab,
        args: &Value,
        res: &Value,
        detail: Value,
    ) -> WinUseResult<Vec<Value>> {
        let now = self.chrome_judge_tab(tab.id, res, Use::Read);
        let tab_view = if now.is_ok() {
            self.chrome_tab_for_model(res)
        } else {
            json!({ "tab_id": tab.id, "note": "the tab now shows a page DeskUse may not read" })
        };
        let mut payload = json!({ "ok": true, "action": detail, "tab": tab_view });
        if let Some(opened) = self.chrome_opened_tabs(res) {
            payload["opened_tabs"] = opened;
            payload["opened_note"] = json!(OPENED_TABS_NOTE);
        }
        let dialog_opened = !res["dialog"].is_null();
        if dialog_opened {
            payload["dialog_opened"] = self.chrome_dialog_for_model(res);
            payload["next"] = json!(DIALOG_NEXT);
        }
        let mut content = vec![self.chrome_wrapped(&payload)];
        if wants_picture(args) && !dialog_opened {
            let shot = match now {
                Ok(now) => self.chrome_picture_after(&now).await,
                Err(e) => Err(e),
            };
            match shot {
                Ok(mut shot) => content.append(&mut shot),
                Err(e) => content.push(text_content(json!({ "screenshot_error": e.to_string() }))),
            }
        }
        Ok(content)
    }

    /// A screenshot of the tab with this number.
    pub(super) async fn chrome_picture_of(&self, tab: &Value) -> WinUseResult<Vec<Value>> {
        let tab = self
            .chrome_check_tab(&json!({ "tab_id": tab }), Use::Read)
            .await?;
        self.chrome_picture_after(&tab).await
    }

    /// The screenshot that an action brings along. Its answer said which page the tab shows; if
    /// the tab has gone on to another site since, it is checked anew, once.
    async fn chrome_picture_after(&self, tab: &CheckedTab) -> WinUseResult<Vec<Value>> {
        match self.chrome_screenshot_content(tab).await {
            Err(WinUseError::StaleElement(_)) => {
                let now = self
                    .chrome_check_tab(&json!({ "tab_id": tab.id }), Use::Read)
                    .await?;
                self.chrome_screenshot_content(&now).await
            }
            shot => shot,
        }
    }

    async fn chrome_click(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        if str_arg(args, "ref").is_none() && (args.get("x").is_none() || args.get("y").is_none()) {
            return Err(WinUseError::InvalidParams(NO_TARGET.into()));
        }
        let (tab, seen) = self.chrome_point("click", args).await?;
        let mut element = seen["element"].clone();
        let (button, clicks) = click_of(args);
        let mut again = false;
        let (risk, res) = loop {
            let risk = self.chrome_rate_click(&tab, &element, args).await?;
            let params = tab.params(json!({
                "x": seen["x"],
                "y": seen["y"],
                "ref": str_arg(args, "ref"),
                "button": button,
                "click_count": clicks,
                "modifiers": modifier_bits(args),
                "expect_element": expect_element(&element),
                "expect_frames": expect_frames(&element),
                "picture_follows": wants_picture(args),
            }));
            match self.chrome_act("click", params, again).await? {
                Acted::Done(res) => break (risk, res),
                Acted::Renamed(now) => element = now,
            }
            again = true;
        };
        let mut done = json!({
            "clicked": element_for_model(&element),
            "css_x": seen["x"],
            "css_y": seen["y"],
        });
        if !seen["covered_by"].is_null() {
            done["covered_by"] = element_for_model(&seen["covered_by"]);
            done["note"] = json!(COVERED_NOTE);
        }
        let content = self.chrome_after_action(&tab, args, &res, done).await?;
        let what = self.about_element("on", &element);
        Ok((
            content,
            format!("clicked{what} in Chrome tab {}", tab.id),
            risk,
        ))
    }

    /// What is done something with, for a question or the log: ` on 'Pay'`. An embedded page that
    /// nobody could look into is told by its address; the page around it chose its name.
    fn about_element(&self, how: &str, element: &Value) -> String {
        let path = frame_path(element);
        if path.unresolved {
            let address = path.url.as_deref().or(path.src.as_deref()).unwrap_or("");
            let address = self.policy.redact_text(address);
            return format!(" in the frame '{}'", truncate(&address, 200));
        }
        let name = element_node(element).map(|e| self.policy.redact_text(&e.name));
        match name.as_deref().map(str::trim) {
            None | Some("") => String::new(),
            Some(name) => format!(" {how} '{}'", truncate(name, 80)),
        }
    }

    /// The same for a field that is filled in.
    fn about_field(&self, element: &Value) -> String {
        match self.about_element("the field", element) {
            none if none.is_empty() => " a form field".into(),
            named => named,
        }
    }

    /// Rate a click on `element`, and ask the person if it takes that.
    async fn chrome_rate_click(
        &self,
        tab: &CheckedTab,
        element: &Value,
        args: &Value,
    ) -> WinUseResult<RiskLevel> {
        let win = tab.as_window();
        let el = element_node(element);
        let decision = with_unresolved_frame(
            self.policy.evaluate_click(Some(&win), el.as_ref()),
            &frame_path(element),
        );
        let (button, clicks) = click_of(args);
        let (held, what) = (with_modifiers(args), self.about_element("on", element));
        self.enforce_policy(
            decision,
            "chrome_click",
            &format!("click {button} x{clicks}{held}{what} in Chrome"),
            str_arg(args, "reason").unwrap_or("click in a Chrome tab"),
            Some(&win),
        )
        .await
    }

    async fn chrome_type(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let press_enter = args
            .get("press_enter")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let r = str_arg(args, "ref");
        let (tab, mut element) = self.chrome_field(args).await?;
        if r.is_some() && element["cross_origin_frame"].as_bool() == Some(true) {
            return Err(WinUseError::PolicyDenied(REF_IS_FRAME.into()));
        }
        let mut again = false;
        let (risk, res) = loop {
            let risk = self
                .chrome_rate_type(&tab, &element, text, press_enter, args)
                .await?;
            let params = tab.params(json!({
                "text": text,
                "ref": r,
                "clear_first": args.get("clear_first").and_then(|v| v.as_bool()).unwrap_or(false),
                "press_enter": press_enter,
                "expect_element": expect_element(&element),
                "expect_frames": expect_frames(&element),
                "picture_follows": wants_picture(args),
            }));
            match self.chrome_act("type", params, again).await? {
                Acted::Done(res) => break (risk, res),
                Acted::Renamed(now) => element = now,
            }
            again = true;
        };
        let content = self
            .chrome_after_action(
                &tab,
                args,
                &res,
                json!({ "typed_characters": text.chars().count(), "into": element_for_model(&element) }),
            )
            .await?;
        let count = text.chars().count();
        let into = self.about_element("into", &element);
        let done = format!("typed {count} chars{into} in Chrome tab {}", tab.id);
        Ok((content, done, risk))
    }

    /// Rate text for `element`, and Enter after it, and ask the person if it takes that.
    async fn chrome_rate_type(
        &self,
        tab: &CheckedTab,
        element: &Value,
        text: &str,
        press_enter: bool,
        args: &Value,
    ) -> WinUseResult<RiskLevel> {
        if let Some(refusal) = input_refusal(element, None) {
            return Err(WinUseError::PolicyDenied(refusal.into()));
        }
        let win = tab.as_window();
        let el = element_node(element);
        let reason = str_arg(args, "reason").unwrap_or("type in a Chrome tab");
        let count = text.chars().count();
        let into = self.about_element("into", element);
        let risk = self
            .enforce_policy(
                self.policy
                    .evaluate_type(Some(&win), el.as_ref(), text, press_enter),
                "chrome_type",
                &format!("type {count} chars (enter={press_enter}){into} in Chrome"),
                reason,
                Some(&win),
            )
            .await?;
        let activates = el
            .filter(|_| press_enter)
            .and_then(|e| self.policy.evaluate_activation_key(&e));
        match activates {
            Some(decision) => {
                let on = self.about_element("on", element);
                let summary = format!("press enter{on} in Chrome");
                self.enforce_policy(decision, "chrome_type", &summary, reason, Some(&win))
                    .await
            }
            None => Ok(risk),
        }
    }

    async fn chrome_key(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let keys = parse_keys_arg(args.get("keys"))?;
        // Every key press goes to the focused element: a single character, Ctrl+V or Enter in
        // a password field is input into it like typing.
        // The keys go along for what the person is shown: this only looks.
        let lookup = json!({ "use": "focus", "keys": keys });
        let (tab, seen) = self.chrome_resolve(args, lookup).await?;
        let mut focused = seen["element"].clone();
        self.chrome_frame_guard(&focused, Use::Act)?;
        let combo = keys.join("+");
        let repeat = presses_of(args);
        let mut again = false;
        let (risk, res) = loop {
            let risk = self.chrome_rate_key(&tab, &focused, &keys, args).await?;
            let params = tab.params(json!({
                "keys": keys,
                "repeat": repeat,
                "expect_element": expect_element(&focused),
                "expect_frames": expect_frames(&focused),
                "picture_follows": wants_picture(args),
            }));
            match self.chrome_act("key", params, again).await? {
                Acted::Done(res) => break (risk, res),
                Acted::Renamed(now) => focused = now,
            }
            again = true;
        };
        let pressed = res["pressed"].as_u64().unwrap_or(repeat);
        let mut done = json!({ "pressed": combo, "times": pressed });
        if pressed < repeat && res["dialog"].is_null() {
            done["note"] = json!(PRESSES_ENDED_NOTE);
        }
        let content = self.chrome_after_action(&tab, args, &res, done).await?;
        Ok((content, pressed_in_tab(&keys, tab.id), risk))
    }

    /// Rate `keys` for the element `focused`, and ask the person if it takes that.
    async fn chrome_rate_key(
        &self,
        tab: &CheckedTab,
        focused: &Value,
        keys: &[String],
        args: &Value,
    ) -> WinUseResult<RiskLevel> {
        if let Some(refusal) = input_refusal(focused, Some(keys)) {
            return Err(WinUseError::PolicyDenied(refusal.into()));
        }
        let win = tab.as_window();
        let reason = str_arg(args, "reason").unwrap_or("press keys in a Chrome tab");
        let times = match presses_of(args) {
            1 => String::new(),
            n => format!(" x{n}"),
        };
        let on = self.about_element("on", focused);
        let summary = format!("press {}{times}{on} in Chrome", keys.join("+"));
        let decision = self.policy.evaluate_hotkey(Some(&win), keys);
        let risk = self
            .enforce_policy(decision, "chrome_key", &summary, reason, Some(&win))
            .await?;
        // Enter or Space presses a button, a link or a box like a click, in whatever chord.
        let activates = element_node(focused)
            .filter(|_| chord_activation(keys).is_some())
            .and_then(|e| self.policy.evaluate_activation_key(&e));
        match activates {
            Some(decision) => {
                self.enforce_policy(decision, "chrome_key", &summary, reason, Some(&win))
                    .await
            }
            None => Ok(risk),
        }
    }

    async fn chrome_scroll(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let (tab, seen) = self.chrome_point("scroll", args).await?;
        self.chrome_rate_limit()?;
        let amount = args
            .get("amount")
            .and_then(|v| v.as_f64())
            .unwrap_or(3.0)
            .clamp(1.0, 20.0);
        let step = 100.0 * amount;
        let (dx, dy) = match str_arg(args, "direction").unwrap_or("down") {
            "up" => (0.0, -step),
            "left" => (-step, 0.0),
            "right" => (step, 0.0),
            _ => (0.0, step),
        };
        let res = self
            .chrome_call(
                "scroll",
                tab.params(json!({
                    "x": seen["x"],
                    "y": seen["y"],
                    "delta_x": dx,
                    "delta_y": dy,
                    "picture_follows": wants_picture(args),
                })),
                CALL_TIMEOUT,
            )
            .await?;
        let mut done = json!({
            "scrolled": { "delta_x": dx, "delta_y": dy },
            "method": res["method"],
        });
        // Not known for a frame from another site.
        if let Some(moved) = res["moved"].as_bool() {
            done["moved"] = json!(moved);
            if !moved {
                done["note"] = json!(NOT_SCROLLED_NOTE);
            }
        }
        let content = self.chrome_after_action(&tab, args, &res, done).await?;
        Ok((
            content,
            format!("scrolled Chrome tab {}", tab.id),
            RiskLevel::L1Low,
        ))
    }

    async fn chrome_read_page(
        &self,
        args: &Value,
    ) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let tab = self.chrome_check_tab(args, Use::Read).await?;
        let scope = match str_arg(args, "scope") {
            Some("all") => "all",
            _ => "interactive",
        };
        let max_chars = args
            .get("max_chars")
            .and_then(|v| v.as_u64())
            .unwrap_or(20_000)
            .clamp(1_000, 100_000);
        let res = self
            .chrome_call(
                "read_page",
                tab.params(
                    json!({ "scope": scope, "ref": str_arg(args, "ref"), "max_chars": max_chars }),
                ),
                CALL_TIMEOUT,
            )
            .await?;
        self.chrome_guard_read_result(tab.id, &res)?;
        let text = format!(
            "Tab {} · {}\nURL: {}\nscope: {} · elements: {} · viewport {}x{} · scrolled to y={} of {}{}\nUse [eN] refs with chrome_click / chrome_type / chrome_form_input / chrome_scroll.\n\n{}",
            tab.id,
            res["title"].as_str().unwrap_or(""),
            res["url"].as_str().unwrap_or(""),
            scope,
            res["elements"],
            res["viewport"]["width"],
            res["viewport"]["height"],
            res["viewport"]["scroll_y"],
            res["viewport"]["page_height"],
            if res["truncated"].as_bool().unwrap_or(false) { " · TRUNCATED (raise max_chars or pass ref to read a part)" } else { "" },
            res["tree"].as_str().unwrap_or(""),
        );
        let safe = wrap_untrusted_screen_text(&self.policy.redact_text(&text));
        let mut content = vec![raw_text_content(safe)];
        self.push_opened_tabs(&mut content, &res);
        Ok((
            content,
            format!("read Chrome tab {}", tab.id),
            RiskLevel::L0ReadOnly,
        ))
    }

    async fn chrome_find(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let tab = self.chrome_check_tab(args, Use::Read).await?;
        let query = str_arg(args, "query").ok_or_else(|| {
            WinUseError::InvalidParams(
                "missing 'query': the words to look for (may also be given as 'text')".into(),
            )
        })?;
        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(20)
            .clamp(1, 50);
        let res = self
            .chrome_call(
                "find",
                tab.params(json!({ "query": query, "limit": limit })),
                CALL_TIMEOUT,
            )
            .await?;
        self.chrome_guard_read_result(tab.id, &res)?;
        let lines: Vec<String> = res["matches"]
            .as_array()
            .map(|m| {
                m.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let text = format!(
            "Tab {} · {}\nURL: {}\nElements matching \"{}\" (best first): {}\n\n{}",
            tab.id,
            res["title"].as_str().unwrap_or(""),
            res["url"].as_str().unwrap_or(""),
            query,
            lines.len(),
            if lines.is_empty() {
                "(none: try other words, or chrome_read_page)".to_string()
            } else {
                lines.join("\n")
            },
        );
        let safe = wrap_untrusted_screen_text(&self.policy.redact_text(&text));
        let mut content = vec![raw_text_content(safe)];
        self.push_opened_tabs(&mut content, &res);
        Ok((
            content,
            format!("searched Chrome tab {}", tab.id),
            RiskLevel::L0ReadOnly,
        ))
    }

    async fn chrome_get_text(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let tab = self.chrome_check_tab(args, Use::Read).await?;
        let max_chars = args
            .get("max_chars")
            .and_then(|v| v.as_u64())
            .unwrap_or(20_000)
            .clamp(500, 200_000);
        let res = self
            .chrome_call(
                "get_text",
                tab.params(json!({ "max_chars": max_chars })),
                CALL_TIMEOUT,
            )
            .await?;
        self.chrome_guard_read_result(tab.id, &res)?;
        let text = format!(
            "Tab {} · {}\nURL: {}{}\n\n{}",
            tab.id,
            res["title"].as_str().unwrap_or(""),
            res["url"].as_str().unwrap_or(""),
            if res["truncated"].as_bool().unwrap_or(false) {
                "\n(TRUNCATED at max_chars)"
            } else {
                ""
            },
            res["text"].as_str().unwrap_or(""),
        );
        let safe = wrap_untrusted_screen_text(&self.policy.redact_text(&text));
        let mut content = vec![raw_text_content(safe)];
        self.push_opened_tabs(&mut content, &res);
        Ok((
            content,
            format!("read text of Chrome tab {}", tab.id),
            RiskLevel::L0ReadOnly,
        ))
    }

    async fn chrome_form_input(
        &self,
        args: &Value,
    ) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let r = str_arg(args, "ref").ok_or_else(|| {
            WinUseError::InvalidParams(
                "missing 'ref' (like e12, from chrome_read_page / chrome_find; may also be given as 'target')".into(),
            )
        })?;
        let value = match args.get("value") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => {
                return Err(WinUseError::InvalidParams(
                    "missing 'value' (may also be given as 'text')".into(),
                ))
            }
        };
        let (tab, mut element) = self.chrome_field(args).await?;
        let mut again = false;
        let (risk, res) = loop {
            let risk = self
                .chrome_rate_form_input(&tab, &element, &value, args)
                .await?;
            let params = tab.params(json!({
                "ref": r,
                "value": value,
                "expect_element": expect_element(&element),
            }));
            match self.chrome_act("form_input", params, again).await? {
                Acted::Done(res) => break (risk, res),
                Acted::Renamed(now) => element = now,
            }
            again = true;
        };
        let mut payload = json!({ "ok": true, "element": element_for_model(&res["element"]) });
        if !res["dialog"].is_null() {
            payload["dialog_opened"] = self.chrome_dialog_for_model(&res);
            payload["next"] = json!(DIALOG_NEXT);
        }
        let mut content = vec![self.chrome_wrapped(&payload)];
        self.push_opened_tabs(&mut content, &res);
        Ok((
            content,
            format!("set{} in Chrome tab {}", self.about_field(&element), tab.id),
            risk,
        ))
    }

    /// Rate `value` for the form field `element`, and ask the person if it takes that.
    async fn chrome_rate_form_input(
        &self,
        tab: &CheckedTab,
        element: &Value,
        value: &str,
        args: &Value,
    ) -> WinUseResult<RiskLevel> {
        let win = tab.as_window();
        let el = element_node(element);
        let reason = str_arg(args, "reason").unwrap_or("fill in a form field in Chrome");
        let what = self.about_field(element);
        let risk = self
            .enforce_policy(
                self.policy
                    .evaluate_type(Some(&win), el.as_ref(), value, false),
                "chrome_form_input",
                &format!("set{what} in Chrome"),
                reason,
                Some(&win),
            )
            .await?;
        // Ticking a box is a click on it ("Delete my account").
        let Some(box_) =
            el.filter(|e| matches!(e.control_type.as_str(), "checkbox" | "radio" | "switch"))
        else {
            return Ok(risk);
        };
        self.enforce_policy(
            self.policy.evaluate_click(Some(&win), Some(&box_)),
            "chrome_form_input",
            &format!(
                "tick '{}' in Chrome",
                truncate(&self.policy.redact_text(&box_.name), 80)
            ),
            reason,
            Some(&win),
        )
        .await
    }

    async fn chrome_upload(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        if !self.cfg.system_tools.enable_filesystem {
            return Err(WinUseError::PolicyDenied(UPLOAD_NEEDS_FILES.into()));
        }
        let tab = self.chrome_check_tab(args, Use::Act).await?;
        let r = str_arg(args, "ref").ok_or_else(|| {
            WinUseError::InvalidParams(
                "missing 'ref' of the file input (may also be given as 'target')".into(),
            )
        })?;
        let paths: Vec<String> = args
            .get("paths")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|p| p.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if paths.is_empty() {
            return Err(WinUseError::InvalidParams(
                "missing 'paths' (absolute paths of local files; one file may also be given as 'path')".into(),
            ));
        }
        // What is checked is what is sent: the resolved path of each file, not the text the
        // model gave (a link swapped in after the check would otherwise send another file).
        let mut full = Vec::new();
        for p in &paths {
            let path = Path::new(p);
            if !path.is_absolute() {
                return Err(WinUseError::InvalidParams(format!(
                    "'{p}' is not an absolute path"
                )));
            }
            let canon = std::fs::canonicalize(path)
                .map_err(|e| WinUseError::InvalidParams(format!("cannot open '{p}': {e}")))?;
            if !canon.is_file() {
                return Err(WinUseError::InvalidParams(format!("'{p}' is not a file")));
            }
            // A file the AI may not read may not leave the PC through a web page either.
            let decision = self.policy.evaluate_fs_read(&canon);
            if decision.action == PolicyAction::Deny {
                return Err(WinUseError::PolicyDenied(decision.reason));
            }
            full.push(plain_path(&canon));
        }
        let site = tab.site();
        // Asked every time, with the files named: one approval must not cover other files.
        let decision = PolicyDecision::approve(
            "chrome_upload",
            format!("Upload {} local file(s) to {site}", full.len()),
            None,
        );
        let risk = self
            .enforce_policy(
                decision,
                "chrome_upload",
                &format!(
                    "upload {} file(s) to {}:\n{}",
                    full.len(),
                    truncate(&self.policy.redact_text(&site), 120),
                    upload_file_list(&full, |p| self.policy.redact_text(p))
                ),
                str_arg(args, "reason").unwrap_or("upload files in Chrome"),
                Some(&tab.as_window()),
            )
            .await?;
        self.chrome_rate_limit()?;
        let res = self
            .chrome_call(
                "upload",
                tab.params(json!({ "ref": r, "paths": full })),
                CALL_TIMEOUT,
            )
            .await?;
        let mut content = vec![self.chrome_wrapped(
            &json!({ "ok": true, "files": res["files"], "element": res["element"] }),
        )];
        self.push_opened_tabs(&mut content, &res);
        Ok((
            content,
            format!("uploaded {} file(s) in Chrome tab {}", paths.len(), tab.id),
            risk,
        ))
    }

    async fn chrome_javascript(
        &self,
        args: &Value,
    ) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        if !self.cfg.system_tools.chrome_allow_javascript {
            return Err(WinUseError::PolicyDenied(JAVASCRIPT_OFF.into()));
        }
        let tab = self.chrome_check_tab(args, Use::Act).await?;
        let code = args
            .get("code")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                WinUseError::InvalidParams("missing 'code' (may also be given as 'command')".into())
            })?;
        self.chrome_rate_limit()?;
        let site = tab.site();
        // Script in a signed-in page can do anything the person can do on that site. The
        // person sees the whole script, as a shell command is shown, and is asked every time.
        let (shown_code, _) = approval_text(code);
        let decision = PolicyDecision::approve(
            "chrome_javascript",
            format!("Run JavaScript in {site} with the person's sign-in"),
            None,
        );
        let risk = self
            .enforce_policy(
                decision,
                "chrome_javascript",
                &format!("run JavaScript in {}:\n{shown_code}", truncate(&site, 80)),
                str_arg(args, "reason").unwrap_or("run JavaScript in Chrome"),
                Some(&tab.as_window()),
            )
            .await?;
        let res = self
            .chrome_call("evaluate", tab.params(json!({ "code": code })), JS_TIMEOUT)
            .await?;
        let mut value = res["value"].clone();
        let shown = serde_json::to_string(&value).unwrap_or_default();
        if shown.len() > 30_000 {
            value = json!(format!(
                "{}… (truncated, {} characters)",
                truncate(&shown, 30_000),
                shown.len()
            ));
        }
        let mut payload = json!({ "ok": true, "type": res["type"], "value": value });
        if !res["dialog"].is_null() {
            payload["dialog_opened"] = self.chrome_dialog_for_model(&res);
            payload["next"] = json!(DIALOG_NEXT);
        }
        let mut content = vec![self.chrome_wrapped(&payload)];
        self.push_opened_tabs(&mut content, &res);
        Ok((
            content,
            format!("ran JavaScript in Chrome tab {}", tab.id),
            risk,
        ))
    }

    async fn chrome_dialog(&self, args: &Value) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let tab = self.chrome_check_tab(args, Use::Act).await?;
        let accept = args
            .get("accept")
            .and_then(|v| v.as_bool())
            .ok_or_else(|| {
                WinUseError::InvalidParams(
                    "missing 'accept' (true = OK, false = Cancel; may also be given as 'input': ok or cancel)".into(),
                )
            })?;
        let info = self
            .chrome_call("dialog_info", tab.params(json!({})), CALL_TIMEOUT)
            .await?;
        let dialog = &info["dialog"];
        if dialog.is_null() {
            return Err(WinUseError::InvalidParams(
                "this tab shows no dialog".into(),
            ));
        }
        let message = dialog["message"].as_str().unwrap_or("").to_string();
        let win = tab.as_window();
        // OK on "Delete this item?" is the click that deletes it: rate it like a click on a
        // control with that text. Cancel only closes the dialog.
        let risk = if accept {
            // A frame from another site can open the dialog: its address is the frame's.
            if let Some(refusal) = site_refusal(
                dialog["url"].as_str().unwrap_or(""),
                self.cfg.server.port,
                &self.cfg.system_tools.chrome_blocked_sites,
                Use::Act,
            ) {
                return Err(WinUseError::PolicyDenied(format!(
                    "{} (The dialog comes from that frame; chrome_dialog can still answer it with accept false.)",
                    refusal.frame_message()
                )));
            }
            let el = ElementNode {
                name: truncate(&message, 300),
                control_type: "dialog".into(),
                source: "chrome".into(),
                is_enabled: true,
                is_interactive: true,
                ..Default::default()
            };
            self.enforce_policy(
                self.policy.evaluate_click(Some(&win), Some(&el)),
                "chrome_dialog",
                &format!(
                    "answer OK to \"{}\" in Chrome",
                    truncate(&self.policy.redact_text(&message), 120)
                ),
                str_arg(args, "reason").unwrap_or("answer a page dialog in Chrome"),
                Some(&win),
            )
            .await?
        } else {
            self.chrome_rate_limit()?;
            RiskLevel::L1Low
        };
        let res = self
            .chrome_call(
                "dialog",
                tab.params(json!({
                    "accept": accept,
                    "expect_dialog": {
                        "type": dialog["type"],
                        "message": dialog["message"],
                        "url": dialog["url"],
                    },
                    "prompt_text": args.get("text").and_then(|v| v.as_str()),
                    "picture_follows": wants_picture(args),
                })),
                CALL_TIMEOUT,
            )
            .await?;
        let content = self
            .chrome_after_action(
                &tab,
                args,
                &res,
                json!({ "answered": res["answered"], "accepted": accept }),
            )
            .await?;
        Ok((
            content,
            format!("answered a dialog in Chrome tab {}", tab.id),
            risk,
        ))
    }

    async fn chrome_logs(
        &self,
        args: &Value,
        method: &str,
    ) -> WinUseResult<(Vec<Value>, String, RiskLevel)> {
        let tab = self.chrome_check_tab(args, Use::Read).await?;
        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(100)
            .clamp(1, LOG_LIMIT);
        // The console pattern is a regular expression: it is applied here, never in the
        // extension, where a pattern with catastrophic backtracking would hang the service
        // worker (and with it the person's Stop button). The network pattern is a substring.
        let console_re = match (method, str_arg(args, "pattern")) {
            ("console_log", Some(p)) => Some(console_pattern(p)?),
            _ => None,
        };
        let mut params = json!({
            "only_errors": args.get("only_errors").and_then(|v| v.as_bool()).unwrap_or(false),
            "clear": args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false),
            "limit": if console_re.is_some() { LOG_LIMIT } else { limit },
        });
        if method == "network_log" {
            params["pattern"] = json!(str_arg(args, "pattern"));
        }
        let mut res = self
            .chrome_call(method, tab.params(params), CALL_TIMEOUT)
            .await?;
        self.chrome_guard(
            res["url"].as_str().unwrap_or(""),
            res["title"].as_str().unwrap_or(""),
            Use::Read,
        )?;
        if let Some(re) = &console_re {
            let all = res["messages"].as_array().cloned().unwrap_or_default();
            let (kept, total) = filter_console_messages(&all, Some(re), limit as usize);
            res["messages"] = json!(kept);
            res["total"] = json!(total);
        }
        // The answer goes to the model as it is, but for these.
        let opened = self.chrome_opened_tabs(&res);
        if let Some(fields) = res.as_object_mut() {
            fields.remove("opened_tabs");
        }
        if let Some(opened) = opened {
            res["opened_tabs"] = opened;
            res["opened_note"] = json!(OPENED_TABS_NOTE);
        }
        if res["started_now"].as_bool().unwrap_or(false) {
            res["note"] = json!("Recording started with this call; it covers what happens from now on (reload the page to see its loading). It stops 20 seconds after DeskUse's last call on this tab.");
        }
        Ok((
            vec![self.chrome_wrapped(&res)],
            format!("read {method} of Chrome tab {}", tab.id),
            RiskLevel::L0ReadOnly,
        ))
    }
}

/// A screenshot as the model gets it.
struct PreparedScreenshot {
    /// The new JPEG; none when the extension's own is fine as it is.
    jpeg: Option<Vec<u8>>,
    width: u32,
    height: u32,
    /// CSS pixels per image pixel.
    scale: f64,
}

/// Black out password fields and hidden frames in the extension's JPEG, and scale it to CSS
/// pixels (at most MAX_SCREENSHOT_WIDTH wide). A picture with nothing to hide that has that size
/// already is not decoded: it stays as Chrome made it.
///
/// Chrome makes it either at that size or with every device pixel, `device_pixels` to a CSS pixel.
/// A picture of any other size does not show the page as it was measured (the person has zoomed it
/// or changed the size of the window since), and what has to be hidden is not where it should be:
/// such a picture is refused.
fn prepare_chrome_screenshot(
    bytes: &[u8],
    css_w: f64,
    css_h: f64,
    device_pixels: f64,
    hidden_rects: &[[f64; 4]],
) -> WinUseResult<PreparedScreenshot> {
    let unreadable =
        |e: image::ImageError| WinUseError::Internal(format!("cannot decode the screenshot: {e}"));
    let (iw, ih) =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg)
            .into_dimensions()
            .map_err(unreadable)?;
    let css_w = if css_w > 0.0 { css_w } else { iw as f64 };
    let css_h = if css_h > 0.0 { css_h } else { ih as f64 };
    let scale = ToolRegistry::chrome_image_scale(css_w);
    let target_w = (css_w / scale).round().max(1.0) as u32;
    let target_h = (css_h / scale).round().max(1.0) as u32;
    // Chrome rounds the size of a scaled capture its own way.
    let fits = iw.abs_diff(target_w) <= 1 && ih.abs_diff(target_h) <= 1;
    // The page reports whole CSS pixels, so with every device pixel it can be off by one of those.
    let off = |pixels: u32, css: f64| (f64::from(pixels) - css * device_pixels).abs();
    let slack = device_pixels.max(1.0).ceil() + 1.0;
    if !fits && (off(iw, css_w) > slack || off(ih, css_h) > slack) {
        return Err(WinUseError::StaleElement(
            "the page changed its size while the screenshot was taken; take it again".into(),
        ));
    }
    if fits && hidden_rects.is_empty() {
        return Ok(PreparedScreenshot {
            jpeg: None,
            width: iw,
            height: ih,
            scale,
        });
    }
    let mut rgb = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
        .map_err(unreadable)?
        .to_rgb8();
    // Device pixels per CSS pixel, from the image itself (the capture may differ by a pixel).
    let ratio_x = iw as f64 / css_w;
    let ratio_y = ih as f64 / css_h;
    for r in hidden_rects {
        let pad = 2.0;
        let x0 = ((r[0] - pad) * ratio_x).floor().max(0.0) as u32;
        let y0 = ((r[1] - pad) * ratio_y).floor().max(0.0) as u32;
        let x1 = (((r[0] + r[2] + pad) * ratio_x).ceil().max(0.0) as u32).min(iw);
        let y1 = (((r[1] + r[3] + pad) * ratio_y).ceil().max(0.0) as u32).min(ih);
        for y in y0..y1 {
            for x in x0..x1 {
                rgb.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
    }
    let out = if fits {
        rgb
    } else {
        image::imageops::resize(
            &rgb,
            target_w,
            target_h,
            image::imageops::FilterType::Triangle,
        )
    };
    let mut jpeg = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY);
    enc.encode_image(&out)
        .map_err(|e| WinUseError::Internal(format!("cannot encode the screenshot: {e}")))?;
    Ok(PreparedScreenshot {
        jpeg: Some(jpeg),
        width: out.width(),
        height: out.height(),
        scale,
    })
}

/// Model-facing tool definitions of the chrome_* tools this configuration offers (full tool
/// mode).
pub(super) fn chrome_tool_definitions(cfg: &AppConfig) -> Vec<Value> {
    let offered = chrome_actions(cfg);
    let tab = json!({ "type": "string", "description": "Chrome tab id from chrome_tabs or chrome_open." });
    let reason = json!({ "type": "string" });
    let shot = json!({ "type": "boolean", "default": false, "description": "Also return a screenshot of the tab after the action." });
    let wait = json!({ "type": "string", "enum": ["interactive", "complete"], "default": "complete", "description": WAIT_DESCRIPTION });
    vec![
        tool_def("chrome_tabs", "List the tabs of the \"DeskUse\" tab group in the person's own Chrome (signed in to their sites). Chrome tools work only in those tabs, in the background: the person's mouse, keyboard and windows are not touched.", json!({"type":"object","properties":{"filter":{"type":"string","description":"Optional case-insensitive substring of title or URL."}}}), true, false),
        tool_def("chrome_open", "Open a new tab in the DeskUse tab group of the person's Chrome, in the background (it does not come to the front), and wait for it to load.", json!({"type":"object","properties":{"url":{"type":"string","description":"http(s) URL; omit for an empty tab."},"new_window":{"type":"boolean","default":false,"description":"Open it in a new Chrome window (not focused) instead of the person's current window."},"wait":wait,"reason":reason}}), false, false),
        tool_def("chrome_navigate", "Load a URL in a DeskUse tab, or go back, forward or reload, and wait for the page to load.", json!({"type":"object","properties":{"tab_id":tab,"url":{"type":"string"},"history":{"type":"string","enum":["back","forward","reload"]},"wait":wait,"reason":reason},"required":["tab_id"]}), false, false),
        tool_def("chrome_close", "Close a DeskUse tab.", json!({"type":"object","properties":{"tab_id":tab},"required":["tab_id"]}), false, false),
        tool_def("chrome_screenshot", "Screenshot of a DeskUse tab's visible area. Password fields are blacked out, and so are embedded frames that show a blocked site or that DeskUse could not look into; the result says what is hidden. x/y of chrome_click and chrome_scroll are pixels of this image. Not available while the tab's Chrome window is minimized.", json!({"type":"object","properties":{"tab_id":tab},"required":["tab_id"]}), true, false),
        tool_def("chrome_read_page", "Read a DeskUse tab's page as a list of elements with refs ([e12] button \"Send\"). scope 'interactive' (default) lists controls and headings; 'all' adds the page's text in a tree. Pass ref to read only below that element. Embedded frames from other sites are not read (use chrome_screenshot and x/y for them).", json!({"type":"object","properties":{"tab_id":tab,"scope":{"type":"string","enum":["interactive","all"],"default":"interactive"},"ref":{"type":"string"},"max_chars":{"type":"integer","default":20000}},"required":["tab_id"]}), true, false),
        tool_def("chrome_find", "Find elements in a DeskUse tab whose label, text, placeholder or link contains the given words; returns them with refs, best match first.", json!({"type":"object","properties":{"tab_id":tab,"query":{"type":"string"},"limit":{"type":"integer","default":20}},"required":["tab_id","query"]}), true, false),
        tool_def("chrome_get_text", "Read the main text of a DeskUse tab's page (article or main content, else the whole page).", json!({"type":"object","properties":{"tab_id":tab,"max_chars":{"type":"integer","default":20000}},"required":["tab_id"]}), true, false),
        tool_def("chrome_click", "Click an element (ref) or a point (x, y in pixels of the latest chrome_screenshot) in a DeskUse tab. The page gets a real click; the person's mouse does not move.", json!({"type":"object","properties":{"tab_id":tab,"ref":{"type":"string"},"x":{"type":"number"},"y":{"type":"number"},"button":{"type":"string","enum":["left","right","middle"],"default":"left"},"clicks":{"type":"integer","minimum":1,"maximum":3,"default":1},"modifiers":{"type":"array","items":{"type":"string","enum":["ctrl","shift","alt","meta"]}},"return_screenshot":shot,"reason":reason},"required":["tab_id"]}), false, false),
        tool_def("chrome_type", "Type text in a DeskUse tab: into the element ref (focused first) or into the focused element. Password fields are refused.", json!({"type":"object","properties":{"tab_id":tab,"text":{"type":"string"},"ref":{"type":"string"},"clear_first":{"type":"boolean","default":false},"press_enter":{"type":"boolean","default":false},"return_screenshot":shot,"reason":reason},"required":["tab_id","text"]}), false, false),
        tool_def("chrome_key", "Press a key or shortcut in a DeskUse tab, e.g. ['Enter'], ['ctrl','a'], ['Escape'], ['ArrowDown']. While a password field has the focus only Tab, Shift+Tab and Escape are pressed.", json!({"type":"object","properties":{"tab_id":tab,"keys":{"type":"array","items":{"type":"string"},"minItems":1},"amount":{"type":"integer","minimum":1,"maximum":20,"default":1,"description":"How many times to press it."},"return_screenshot":shot,"reason":reason},"required":["tab_id","keys"]}), false, false),
        tool_def("chrome_scroll", "Scroll a DeskUse tab with the mouse wheel at an element (ref), a point (x, y) or the middle of the page.", json!({"type":"object","properties":{"tab_id":tab,"direction":{"type":"string","enum":["up","down","left","right"],"default":"down"},"amount":{"type":"integer","minimum":1,"maximum":20,"default":3},"ref":{"type":"string"},"x":{"type":"number"},"y":{"type":"number"},"return_screenshot":shot},"required":["tab_id"]}), false, false),
        tool_def("chrome_form_input", "Set a form field by ref: text of an input or textarea, the option of a select (value or visible text), or true/false for a checkbox or radio button. Password fields are refused.", json!({"type":"object","properties":{"tab_id":tab,"ref":{"type":"string"},"value":{"type":"string"},"reason":reason},"required":["tab_id","ref","value"]}), false, false),
        tool_def("chrome_upload", "Choose local files for a file input (input type=file, by ref) in a DeskUse tab, without a file dialog.", json!({"type":"object","properties":{"tab_id":tab,"ref":{"type":"string"},"paths":{"type":"array","items":{"type":"string"},"minItems":1,"description":"Absolute paths of local files."},"reason":reason},"required":["tab_id","ref","paths"]}), false, true),
        tool_def("chrome_javascript", "Run JavaScript in a DeskUse tab's page (top-level await allowed) and return the value of the last expression. It runs with the person's sign-in to that site.", json!({"type":"object","properties":{"tab_id":tab,"code":{"type":"string"},"reason":reason},"required":["tab_id","code"]}), false, true),
        tool_def("chrome_console", "Console messages and JavaScript errors of a DeskUse tab. Recording starts with the first call on the tab.", json!({"type":"object","properties":{"tab_id":tab,"pattern":{"type":"string","description":"Regular expression (case-insensitive, Rust regex syntax: no look-around or back-references) that the message or its source must match."},"only_errors":{"type":"boolean","default":false},"clear":{"type":"boolean","default":false},"limit":{"type":"integer","default":100}},"required":["tab_id"]}), true, false),
        tool_def("chrome_network", "Network requests of a DeskUse tab (method, URL, status, type). Recording starts with the first call on the tab.", json!({"type":"object","properties":{"tab_id":tab,"pattern":{"type":"string","description":"Substring of the URL."},"clear":{"type":"boolean","default":false},"limit":{"type":"integer","default":100}},"required":["tab_id"]}), true, false),
        tool_def("chrome_dialog", "Answer the alert, confirm, prompt or leave-page dialog that a DeskUse tab's page opened (the page is blocked until it is answered). accept true = OK, false = Cancel; text = the answer of a prompt.", json!({"type":"object","properties":{"tab_id":tab,"accept":{"type":"boolean"},"text":{"type":"string"},"reason":reason},"required":["tab_id","accept"]}), false, false),
    ]
    .into_iter()
    .filter(|d| d["name"].as_str().is_some_and(|n| offered.contains(&n)))
    .collect()
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::super::tests::{chrome_registry, result_json, FakeExtension};
    use super::*;

    /// The log is shown in the console. A password can be typed one key press at a time.
    #[test]
    fn a_pressed_character_is_not_named_in_the_log() {
        let said = |keys: &[&str]| {
            let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
            pressed_in_tab(&keys, 7)
        };
        assert_eq!(said(&["ctrl", "a"]), "pressed Ctrl + A in Chrome tab 7");
        assert_eq!(said(&["enter"]), "pressed Enter in Chrome tab 7");
        for typed in [&["q"][..], &["shift", "q"]] {
            assert_eq!(said(typed), "typed a character in Chrome tab 7");
        }
    }

    #[test]
    fn origins_match_what_a_browser_reports() {
        assert_eq!(
            http_origin("https://Example.com/a?b").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            http_origin("http://127.0.0.1:18765/ui").as_deref(),
            Some("http://127.0.0.1:18765")
        );
        assert_eq!(
            http_origin("https://example.com:443/").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(http_origin("about:blank"), None);
        assert_eq!(http_origin("file:///C:/x.html"), None);
    }

    #[test]
    fn ai_chat_pages_are_recognized_by_host() {
        assert!(is_ai_chat_url("https://gemini.google.com/app/123"));
        assert!(is_ai_chat_url("https://claude.ai/chat/x"));
        assert!(is_ai_chat_url("https://chatgpt.com/"));
        assert!(!is_ai_chat_url("https://example.com/claude.ai"));
        assert!(!is_ai_chat_url("https://notclaude.ai/"));
    }

    #[test]
    fn banking_and_payment_sites_are_blocked_by_default() {
        let list = winuse_common::default_chrome_blocked_sites();
        let blocked = |u: &str| winuse_common::host_is_blocked_site(&url_host(u), &list);
        assert!(blocked("https://www.paypal.com/myaccount"));
        assert!(blocked("https://direct.smbc.co.jp/aib/"));
        assert!(blocked("https://www.rakuten-bank.co.jp/"));
        assert!(blocked("https://accounts.binance.com/en/login"));
        assert!(blocked("https://dashboard.stripe.com/"));
        assert!(!blocked("https://stripe.com/docs"));
        assert!(!blocked("https://example.com/"));
        assert!(!blocked("about:blank"));
        assert!(!winuse_common::host_is_blocked_site("paypal.com", &[]));
    }

    #[test]
    fn tab_ids_are_accepted_as_numbers_or_strings() {
        assert_eq!(parse_tab_id(&json!({"tab_id": 12})).unwrap(), 12);
        assert_eq!(parse_tab_id(&json!({"tab_id": " 34 "})).unwrap(), 34);
        assert!(parse_tab_id(&json!({"tab_id": "abc"})).is_err());
        assert!(parse_tab_id(&json!({})).is_err());
    }

    #[test]
    fn a_client_with_an_old_parameter_list_can_still_give_every_chrome_argument() {
        let f = chrome_arg_fallbacks;
        // ref from a ref-shaped target only, never from a desktop element number.
        assert_eq!(f("chrome_click", &json!({"target": " e12 "}))["ref"], "e12");
        assert!(f("chrome_click", &json!({"target": "Add to cart"}))
            .get("ref")
            .is_none());
        assert!(f("chrome_click", &json!({"element_id": 12}))
            .get("ref")
            .is_none());
        assert!(f("chrome_click", &json!({"target": "e"}))
            .get("ref")
            .is_none());
        assert_eq!(
            f("chrome_click", &json!({"ref": "e3", "target": "e9"}))["ref"],
            "e3"
        );
        assert_eq!(
            f("chrome_click", &json!({"keys": ["ctrl"]}))["modifiers"],
            json!(["ctrl"])
        );
        assert_eq!(f("chrome_type", &json!({"target": "e7"}))["ref"], "e7");
        assert_eq!(
            f("chrome_find", &json!({"text": "加入购物车"}))["query"],
            "加入购物车"
        );
        assert_eq!(
            f("chrome_find", &json!({"query": "a", "text": "b"}))["query"],
            "a"
        );
        assert_eq!(
            f("chrome_find", &json!({"pattern": "cart"}))["query"],
            "cart"
        );
        // text is what chrome_type types: it does not become a query elsewhere.
        assert!(f("chrome_type", &json!({"text": "x"}))
            .get("query")
            .is_none());
        assert_eq!(
            f("chrome_javascript", &json!({"command": "document.title"}))["code"],
            "document.title"
        );
        assert_eq!(f("chrome_form_input", &json!({"text": "2"}))["value"], "2");
        assert_eq!(
            f("chrome_upload", &json!({"path": "C:\\a.txt"}))["paths"],
            json!(["C:\\a.txt"])
        );
        let back = f("chrome_navigate", &json!({"url": "Back"}));
        assert_eq!(back["history"], "back");
        assert!(back.get("url").is_none());
        let page = f(
            "chrome_navigate",
            &json!({"url": "https://example.com/back"}),
        );
        assert_eq!(page["url"], "https://example.com/back");
        assert!(page.get("history").is_none());
        assert_eq!(f("chrome_dialog", &json!({"input": "OK"}))["accept"], true);
        assert_eq!(
            f("chrome_dialog", &json!({"input": "cancel"}))["accept"],
            false
        );
        assert!(f("chrome_dialog", &json!({"input": "maybe"}))
            .get("accept")
            .is_none());
        assert_eq!(
            f("chrome_dialog", &json!({"accept": false, "input": "ok"}))["accept"],
            false
        );
        assert_eq!(
            received_arg_names(&json!({"tab_id": 1, "action": "chrome_find"})),
            "action, tab_id"
        );
    }

    /// A white 8x8 picture, as the extension sends pictures.
    #[cfg(windows)]
    fn tiny_jpeg() -> String {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
            .encode_image(&image::RgbImage::from_pixel(
                8,
                8,
                image::Rgb([255, 255, 255]),
            ))
            .unwrap();
        B64.encode(bytes)
    }

    #[test]
    fn screenshots_black_out_password_fields_and_come_back_in_css_pixels() {
        // 200x100 CSS viewport captured at device pixel ratio 2.
        let src = image::RgbImage::from_pixel(400, 200, image::Rgb([255, 255, 255]));
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
            .encode_image(&src)
            .unwrap();
        // The same picture taken at the size that is needed: nothing is scaled, all else holds.
        let small = image::RgbImage::from_pixel(200, 100, image::Rgb([255, 255, 255]));
        let mut small_bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut small_bytes, 95)
            .encode_image(&small)
            .unwrap();
        for bytes in [bytes, small_bytes] {
            let hidden = [[50.0, 20.0, 40.0, 10.0]];
            let shot = prepare_chrome_screenshot(&bytes, 200.0, 100.0, 2.0, &hidden).unwrap();
            assert_eq!((shot.width, shot.height), (200, 100));
            assert!((shot.scale - 1.0).abs() < 1e-9);
            let out = image::load_from_memory(&shot.jpeg.expect("a new picture"))
                .unwrap()
                .to_rgb8();
            assert_eq!(out.dimensions(), (200, 100));
            assert!(
                out.get_pixel(70, 25)[0] < 40,
                "password field is not blacked out"
            );
            assert!(
                out.get_pixel(10, 80)[0] > 200,
                "the rest of the page is changed"
            );
        }
    }

    /// Nothing to hide and the right size: the picture stays as Chrome made it. Anything else
    /// must not slip through that way.
    #[test]
    fn a_screenshot_that_needs_no_change_is_passed_on_as_it_came() {
        let jpeg = |w, h| {
            let mut bytes = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
                .encode_image(&image::RgbImage::new(w, h))
                .unwrap();
            bytes
        };
        // At a scale of 125 % Chrome's picture can be a pixel off: its real size is reported.
        for (w, h) in [(1229, 700), (1228, 701)] {
            let shot = prepare_chrome_screenshot(&jpeg(w, h), 1229.0, 700.0, 1.25, &[]).unwrap();
            assert!(shot.jpeg.is_none(), "{w}x{h}");
            assert_eq!((shot.width, shot.height), (w, h));
        }
        let wide = prepare_chrome_screenshot(&jpeg(1600, 500), 3200.0, 1000.0, 1.0, &[]).unwrap();
        assert!(wide.jpeg.is_none());
        assert!((wide.scale - 2.0).abs() < 1e-9);
        // Too large, or something to hide, however small.
        let large = prepare_chrome_screenshot(&jpeg(1536, 875), 1229.0, 700.0, 1.25, &[]).unwrap();
        assert!(large.jpeg.is_some());
        let hidden = [[5.0, 5.0, 1.0, 1.0]];
        let hidden =
            prepare_chrome_screenshot(&jpeg(1229, 700), 1229.0, 700.0, 1.25, &hidden).unwrap();
        assert!(hidden.jpeg.is_some());
        // No picture at all is an error, not something to pass on.
        assert!(prepare_chrome_screenshot(b"<html>", 10.0, 10.0, 1.0, &[]).is_err());
    }

    /// From a security review: at a page zoom of 125 % Chrome had drawn the page at another size
    /// than it was asked for, and the black boxes lay beside the password fields.
    #[test]
    fn a_screenshot_of_another_size_than_the_page_is_refused() {
        let shot = |w, h, css_w, css_h, device_pixels| {
            let mut bytes = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
                .encode_image(&image::RgbImage::new(w, h))
                .unwrap();
            prepare_chrome_screenshot(&bytes, css_w, css_h, device_pixels, &[])
                .map(|_| ())
                .map_err(|e| e.code())
        };
        for zoomed in [
            shot(809, 415, 1011.0, 519.0, 1.25),
            shot(1975, 1014, 1580.0, 811.0, 1.6),
            shot(561, 288, 842.0, 432.0, 3.0),
            shot(1264, 700, 1264.0, 649.0, 1.0),
        ] {
            assert_eq!(zoomed, Err("STALE_ELEMENT"));
        }
        // As measured in Chrome at these zooms: the page rounds its own size.
        for (w, h, css_w, css_h, device_pixels) in [
            (1264, 649, 1580.0, 811.0, 0.8),
            (1264, 649, 1149.0, 590.0, 1.1),
            (2528, 1298, 842.0, 432.0, 3.0),
            (2528, 1298, 1011.0, 519.0, 2.5),
        ] {
            assert_eq!(shot(w, h, css_w, css_h, device_pixels), Ok(()), "{css_w}");
        }
    }

    #[test]
    fn wide_viewports_are_scaled_down_and_report_the_scale() {
        let src = image::RgbImage::from_pixel(3200, 1000, image::Rgb([255, 255, 255]));
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
            .encode_image(&src)
            .unwrap();
        let shot = prepare_chrome_screenshot(&bytes, 3200.0, 1000.0, 1.0, &[]).unwrap();
        assert_eq!(shot.width, MAX_SCREENSHOT_WIDTH);
        assert_eq!(shot.height, 500);
        assert!((shot.scale - 2.0).abs() < 1e-9);
    }

    #[test]
    fn every_chrome_tool_has_a_definition_and_a_compact_action() {
        let mut all = AppConfig::default();
        all.system_tools.chrome_allow_javascript = true;
        let names = |cfg: &AppConfig| -> Vec<String> {
            chrome_tool_definitions(cfg)
                .iter()
                .filter_map(|d| d["name"].as_str().map(str::to_string))
                .collect()
        };
        assert_eq!(names(&all), CHROME_ACTIONS);
        assert_eq!(chrome_actions(&all), CHROME_ACTIONS);
        // Off by default: chrome_javascript is neither defined nor an action.
        let default = AppConfig::default();
        assert!(!names(&default).contains(&"chrome_javascript".to_string()));
        assert_eq!(names(&default), chrome_actions(&default));
        assert_eq!(names(&default).len(), CHROME_ACTIONS.len() - 1);
        // chrome_upload reads local files: it goes with the file tools.
        let mut no_files = all.clone();
        no_files.system_tools.enable_filesystem = false;
        assert!(!chrome_actions(&no_files).contains(&"chrome_upload"));
        assert_eq!(names(&no_files), chrome_actions(&no_files));
    }

    fn cfg_port() -> u16 {
        AppConfig::default().server.port
    }

    #[test]
    fn the_site_rules_apply_to_every_frame_an_element_sits_in() {
        let port = cfg_port();
        let blocked = winuse_common::default_chrome_blocked_sites();
        let path = |desc: Value| frame_path(&desc);
        let refusal =
            |desc: Value, purpose: Use| frame_refusal(&path(desc), port, &blocked, purpose);
        // An element of the page itself: no frames, nothing to refuse.
        assert_eq!(
            path(json!({"role": "button", "name": "Pay"})),
            FramePath::default()
        );
        assert_eq!(refusal(json!({"role": "button"}), Use::Act), None);
        // A payment frame inside an ordinary page, at any depth.
        assert_eq!(
            refusal(
                json!({"role": "button", "frames": ["https://shop.example/widget", "https://www.paypal.com/checkout"]}),
                Use::Act
            ),
            Some(SiteRefusal::BlockedSite)
        );
        // DeskUse's own console embedded somewhere.
        assert_eq!(
            refusal(
                json!({"frames": [format!("http://127.0.0.1:{port}/ui/")]}),
                Use::Read
            ),
            Some(SiteRefusal::DeskUsePage)
        );
        // AI chat frames may be looked at, not operated.
        let chat = json!({"frames": ["https://claude.ai/embed"]});
        assert_eq!(refusal(chat.clone(), Use::Act), Some(SiteRefusal::AiChat));
        assert_eq!(refusal(chat, Use::Read), None);
        // A frame that could not be looked into is judged by its src.
        let unresolved = json!({"role": "iframe", "frame_unresolved": true, "frame_src": "https://secure.paypal.com/x"});
        assert!(path(unresolved.clone()).unresolved);
        assert_eq!(
            refusal(unresolved, Use::Act),
            Some(SiteRefusal::BlockedSite)
        );
        // ... and by its own address when that could be read, whatever its src says.
        let lying_src = json!({"frame_unresolved": true, "frame_url": "https://www.paypal.com/pay", "frame_src": "about:blank"});
        assert_eq!(refusal(lying_src, Use::Act), Some(SiteRefusal::BlockedSite));
        // A malformed address list counts as a frame that could not be looked into.
        assert!(path(json!({"frames": [3]})).unresolved);
        assert!(path(json!({"frames": "https://x.example"})).unresolved);
        // The messages say that it is an embedded frame.
        for r in [
            SiteRefusal::DeskUsePage,
            SiteRefusal::BlockedSite,
            SiteRefusal::AiChat,
        ] {
            assert!(r.frame_message().contains("embedded frame"));
        }
    }

    #[test]
    fn the_frames_that_were_checked_go_back_to_the_extension() {
        assert_eq!(
            expect_frames(&json!({"role": "textbox"})),
            json!({"frames": [], "unresolved": false, "url": null, "src": null})
        );
        assert_eq!(
            expect_frames(
                &json!({"frames": ["https://a.example/x"], "frame_unresolved": true, "frame_url": "https://c.example/", "frame_src": " https://b.example/ "})
            ),
            json!({"frames": ["https://a.example/x"], "unresolved": true, "url": "https://c.example/", "src": "https://b.example/"})
        );
    }

    #[test]
    fn keys_and_typing_are_refused_in_password_fields_except_keys_that_move_away() {
        let keys = |list: &[&str]| list.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        let password = json!({"role": "textbox", "is_password": true});
        for refused in [
            keys(&["a"]),
            keys(&["ctrl", "v"]),
            keys(&["Enter"]),
            keys(&["space"]),
            keys(&["Backspace"]),
            keys(&["shift", "a"]),
            keys(&["ctrl", "Tab"]),
            keys(&["alt", "Escape"]),
        ] {
            assert_eq!(
                input_refusal(&password, Some(&refused)),
                Some(PASSWORD_FOCUSED),
                "{refused:?}"
            );
        }
        for allowed in [
            keys(&["Tab"]),
            keys(&["shift", "tab"]),
            keys(&["Escape"]),
            keys(&["esc"]),
        ] {
            assert_eq!(
                input_refusal(&password, Some(&allowed)),
                None,
                "{allowed:?}"
            );
        }
        // Typing is never a key that moves away.
        assert_eq!(input_refusal(&password, None), Some(PASSWORD_FOCUSED));
        // A frame that could not be looked into may hold a password field.
        let unknown =
            json!({"role": "iframe", "frame_unresolved": true, "frame_src": "https://x.example"});
        assert_eq!(input_refusal(&unknown, None), Some(FRAME_FOCUSED));
        assert_eq!(
            input_refusal(&unknown, Some(&keys(&["v"]))),
            Some(FRAME_FOCUSED)
        );
        assert_eq!(input_refusal(&unknown, Some(&keys(&["Tab"]))), None);
        // An ordinary field, also inside a resolved frame, takes input.
        let field = json!({"role": "textbox", "frames": ["https://x.example"]});
        assert_eq!(input_refusal(&field, None), None);
        assert_eq!(input_refusal(&field, Some(&keys(&["ctrl", "v"]))), None);
        assert_eq!(input_refusal(&Value::Null, Some(&keys(&["a"]))), None);
    }

    #[test]
    fn a_click_into_a_frame_that_could_not_be_looked_into_is_asked_every_time() {
        let path = |desc: Value| frame_path(&desc);
        let low = PolicyDecision::allow(RiskLevel::L1Low, "standard_click", "ok");
        // Resolved frames keep the element's own rating.
        let resolved =
            with_unresolved_frame(low.clone(), &path(json!({"frames": ["https://x.example"]})));
        assert_eq!(resolved.action, PolicyAction::Allow);
        let unresolved =
            path(json!({"frame_unresolved": true, "frame_src": "https://x.example/f"}));
        let asked = with_unresolved_frame(low.clone(), &unresolved);
        assert_eq!(asked.action, PolicyAction::Approve);
        assert_eq!(asked.grant_scope_key, None, "no 'allow similar' for it");
        assert!(asked.reason.contains("its src is https://x.example/f"));
        // The person is shown the frame's own address when it is known (the page sets src).
        let known = path(
            json!({"frame_unresolved": true, "frame_url": "https://real.example/", "frame_src": "about:blank"}),
        );
        let asked = with_unresolved_frame(low, &known);
        assert!(
            asked.reason.contains("(https://real.example/)"),
            "{}",
            asked.reason
        );
        // A refusal stays a refusal.
        let deny = PolicyDecision::deny("x", "no");
        assert_eq!(
            with_unresolved_frame(deny, &unresolved).action,
            PolicyAction::Deny
        );
    }

    #[test]
    fn screenshots_hide_frames_of_blocked_sites_and_web_frames_that_could_not_be_looked_into() {
        let port = cfg_port();
        let blocked = winuse_common::default_chrome_blocked_sites();
        let judge = |frame: Value| frame_blackout(&frame, port, &blocked);
        let rect = json!([10, 10, 100, 50]);
        // Looked into, ordinary site: shown (its password fields come as rectangles).
        assert_eq!(
            judge(json!({"rect": rect, "url": "https://maps.example/embed"})),
            None
        );
        // A blocked site or DeskUse's own page: hidden, by the frame's own address or its src.
        assert_eq!(
            judge(json!({"rect": rect, "url": "https://www.paypal.com/sdk"})),
            Some(FrameBlackout::BlockedSite)
        );
        assert_eq!(
            judge(json!({"rect": rect, "unresolved": true, "src": "https://www.paypal.com/sdk"})),
            Some(FrameBlackout::BlockedSite)
        );
        assert_eq!(
            judge(json!({"rect": rect, "url": format!("http://localhost:{port}/oauth/authorize")})),
            Some(FrameBlackout::DeskUsePage)
        );
        // Could not be looked into: a web page is hidden, a frame without a web page is not.
        assert_eq!(
            judge(json!({"rect": rect, "unresolved": true, "src": "https://widgets.example/w"})),
            Some(FrameBlackout::NotLookedInto)
        );
        assert_eq!(
            judge(
                json!({"rect": rect, "unresolved": true, "url": "https://widgets.example/w", "src": "about:blank"})
            ),
            Some(FrameBlackout::NotLookedInto)
        );
        assert_eq!(
            judge(
                json!({"rect": rect, "unresolved": true, "src": "chrome-extension://abc/menu.html"})
            ),
            Some(FrameBlackout::NotLookedInto)
        );
        // Frames not even tried (too many, out of time) are hidden whatever their src says.
        assert_eq!(
            judge(json!({"rect": rect, "unresolved": true, "skipped": true, "src": "about:blank"})),
            Some(FrameBlackout::NotLookedInto)
        );
        assert_eq!(
            judge(json!({"rect": rect, "unresolved": true, "skipped": true})),
            Some(FrameBlackout::NotLookedInto)
        );
        // Without the frame's own address its src proves nothing (the page sets it, and can
        // navigate the frame away): hidden.
        for unknown in [
            json!({"rect": rect, "unresolved": true}),
            json!({"rect": rect, "unresolved": true, "src": ""}),
            json!({"rect": rect, "unresolved": true, "src": "data:text/html,x"}),
            json!({"rect": rect, "unresolved": true, "src": "about:blank"}),
        ] {
            assert_eq!(
                judge(unknown.clone()),
                Some(FrameBlackout::NotLookedInto),
                "{unknown}"
            );
        }
        // Still loading a web page: it reports about:blank, its src is where it goes.
        assert_eq!(
            judge(
                json!({"rect": rect, "unresolved": true, "url": "about:blank", "src": "https://widgets.example/login"})
            ),
            Some(FrameBlackout::NotLookedInto)
        );
        for harmless in [
            json!({"rect": rect, "unresolved": true, "url": "about:blank"}),
            json!({"rect": rect, "unresolved": true, "url": "about:srcdoc", "src": ""}),
            json!({"rect": rect, "unresolved": true, "url": "data:text/html,x", "src": "data:text/html,x"}),
            json!({"rect": rect, "unresolved": true, "url": "blob:https://a.example/1"}),
            json!({"rect": rect, "unresolved": true, "src": "https://a.example/doc.pdf", "pdf": true}),
        ] {
            assert_eq!(judge(harmless.clone()), None, "{harmless}");
        }
    }

    #[test]
    fn a_screenshot_says_what_it_hides_and_why() {
        assert_eq!(blackout_note(0, &[]), None);
        let note = blackout_note(
            2,
            &[
                FrameBlackout::BlockedSite,
                FrameBlackout::NotLookedInto,
                FrameBlackout::NotLookedInto,
            ],
        )
        .unwrap();
        assert!(note.contains("2 password fields"), "{note}");
        assert!(
            note.contains("1 embedded frame of a blocked banking or payment site"),
            "{note}"
        );
        assert!(
            note.contains("2 embedded frames DeskUse could not look into"),
            "{note}"
        );
        assert!(note.contains("on purpose"), "{note}");
        let one = blackout_note(1, &[FrameBlackout::DeskUsePage]).unwrap();
        assert!(one.contains("1 password field;"), "{one}");
        assert!(one.contains("DeskUse console"), "{one}");
    }

    #[test]
    fn an_extension_without_the_current_protocol_is_refused() {
        for old in [
            json!({"tab_id": 1, "url": "https://x.example"}),
            json!({"bridge_protocol": 1}),
            json!({"bridge_protocol": "2"}),
            Value::Null,
        ] {
            let err = check_bridge_protocol(&old).unwrap_err();
            assert_eq!(err.code(), "NOT_SUPPORTED");
            assert!(err.to_string().contains("chrome-install"), "{err}");
        }
        assert!(check_bridge_protocol(&json!({"bridge_protocol": BRIDGE_PROTOCOL})).is_ok());
        assert!(check_bridge_protocol(&json!({"bridge_protocol": BRIDGE_PROTOCOL + 1})).is_ok());
    }

    #[test]
    fn the_new_extension_errors_map_to_tool_errors() {
        let e = |code: &str| {
            extension_error(&BridgeErrorBody {
                code: code.into(),
                message: "m".into(),
                element: None,
            })
            .code()
            .to_string()
        };
        assert_eq!(e("FRAME_CHANGED"), "STALE_ELEMENT");
        assert_eq!(e("ELEMENT_CHANGED"), "STALE_ELEMENT");
        assert_eq!(e("ELEMENT_RENAMED"), "STALE_ELEMENT");
        assert_eq!(e("FRAME_UNRESOLVED"), "POLICY_DENIED");
        assert_eq!(e("UNKNOWN_METHOD"), "NOT_SUPPORTED");
        assert_eq!(e("PASSWORD_FIELD"), "POLICY_DENIED");
        assert_eq!(e("TAB_CHANGED"), "STALE_ELEMENT");
        assert_eq!(e("WHATEVER"), "INTERNAL");
    }

    /// The stop reaches the extension while a call runs there: the call ends with what stopped
    /// it, not with an error that reads like a fault of the page.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_call_that_a_stop_ended_says_what_stopped_it() {
        // The last one: stopped, and already let go on again.
        for code in ["EMERGENCY_STOPPED", "HUMAN_TAKEOVER", "STALE_ELEMENT"] {
            let (reg, runtime) = chrome_registry(|_| {});
            let _extension = FakeExtension::start(&reg, move |method, _| match method {
                "tab_info" => Ok(fake_tab("https://example.com/")),
                "read_page" => {
                    match code {
                        "EMERGENCY_STOPPED" => {
                            runtime.trigger_emergency_stop("test");
                        }
                        "HUMAN_TAKEOVER" => runtime.set_human_takeover(true),
                        _ => {}
                    }
                    Err("STOPPED")
                }
                _ => Ok(json!({})),
            })
            .await;
            let res = reg.call("chrome_read_page", json!({ "tab_id": 1 })).await;
            assert_eq!(result_json(&res)["error"], code);
        }
    }

    /// A stop can come at any time, also between two requests of one call: then nothing more is
    /// sent, neither another look nor the action.
    #[cfg(windows)]
    #[tokio::test]
    async fn nothing_is_sent_after_a_stop() {
        type Stop = fn(&RuntimeState);
        let stops: [(&str, Stop); 2] = [
            ("EMERGENCY_STOPPED", |r| {
                r.trigger_emergency_stop("test");
            }),
            ("HUMAN_TAKEOVER", |r| r.set_human_takeover(true)),
        ];
        for (error, stop) in stops {
            // The stop comes with the answer to the first request.
            for (tool, looked) in [
                ("chrome_click", true),
                ("chrome_click", false),
                ("chrome_type", true),
                ("chrome_key", true),
                ("chrome_scroll", true),
                ("chrome_form_input", true),
                ("chrome_navigate", true),
                ("chrome_close", true),
                ("chrome_dialog", true),
                ("chrome_open", true),
                ("chrome_read_page", true),
            ] {
                let (reg, runtime) = chrome_registry(|_| {});
                let mut extension = FakeExtension::start(&reg, move |method, _| {
                    if method != "stop_all" {
                        stop(&runtime);
                    }
                    Ok(with(
                        fake_tab("https://example.com/"),
                        json!({ "looked": looked, "x": 1, "y": 1, "element": { "ref": "e1", "role": "textbox", "tag": "input", "name": "City" } }),
                    ))
                })
                .await;
                let args = json!({ "tab_id": 1, "ref": "e1", "text": "a", "value": "a", "keys": ["a"], "history": "reload", "accept": true });
                let res = reg.call(tool, args).await;
                assert_eq!(result_json(&res)["error"], error, "{tool}: {res}");
                let asked = extension.asked();
                let sent: Vec<&str> = methods(&asked)
                    .into_iter()
                    .filter(|m| *m != "stop_all")
                    .collect();
                assert_eq!(sent.len(), 1, "{tool}: {sent:?}");
            }
        }
    }

    /// A stop that the person has ended again since is known to the extension only: what it said
    /// about its last stop goes along with every request that builds on that answer.
    #[cfg(windows)]
    #[tokio::test]
    async fn an_action_names_the_stop_that_its_check_was_made_after() {
        let (reg, _) = chrome_registry(|_| {});
        let count = std::sync::atomic::AtomicUsize::new(0);
        let mut extension = FakeExtension::start(&reg, move |method, params| {
            // Every answer has a mark of its own, so that it can be told which one comes back.
            let mark = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(with(
                fake_tab("https://example.com/"),
                json!({
                    "stops": format!("mark {mark}"),
                    "looked": !params["expect_origin"].is_null(),
                    "x": 1, "y": 1, "element": { "role": "button", "tag": "button", "name": "Go" },
                    "dialog": if method == "dialog_info" { json!({ "type": "alert", "message": "Hello" }) } else { Value::Null },
                    "data": tiny_jpeg(), "css_width": 8, "css_height": 8,
                }),
            ))
        })
        .await;
        for (tool, args) in [
            (
                "chrome_click",
                json!({ "x": 1, "y": 1, "return_screenshot": true }),
            ),
            ("chrome_open", json!({})),
            ("chrome_dialog", json!({ "accept": true })),
        ] {
            let res = reg.call(tool, with(args, json!({ "tab_id": 1 }))).await;
            assert_ne!(res["isError"], true, "{tool}: {res}");
        }
        let marks: Vec<(String, Value)> = extension
            .asked()
            .into_iter()
            .map(|(method, params)| (method, params["expect_stops"].clone()))
            .collect();
        let named = |method: &str, mark: Value| (method.to_string(), mark);
        assert_eq!(
            marks,
            [
                named("resolve", Value::Null),
                named("resolve", json!("mark 0")),
                named("click", json!("mark 1")),
                named("screenshot", json!("mark 2")),
                named("hello", Value::Null),
                named("tab_create", json!("mark 4")),
                named("tab_info", Value::Null),
                named("dialog_info", json!("mark 6")),
                named("dialog", json!("mark 6")),
            ]
        );
    }

    /// `wait` reaches the extension as given, and the answer says when the page still loads or
    /// asks something.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_navigation_waits_as_long_as_the_call_says() {
        let (reg, _) = chrome_registry(|_| {});
        let mut extension = FakeExtension::start(&reg, |method, params| {
            let tab = |extra: Value| Ok(with(fake_tab("https://example.com/"), extra));
            match (method, params["wait"].as_str()) {
                ("navigate" | "tab_create", Some("interactive")) => {
                    tab(json!({ "loaded": false, "load_state": "interactive" }))
                }
                ("navigate", _) if params["history"] == "back" => tab(json!({
                    "loaded": false,
                    "load_state": "loading",
                    "dialog": { "type": "beforeunload", "message": "" },
                })),
                ("navigate" | "tab_create", _) => {
                    tab(json!({ "loaded": true, "load_state": "complete" }))
                }
                _ => tab(json!({})),
            }
        })
        .await;
        let early = reg
            .call(
                "chrome_navigate",
                json!({ "tab_id": 1, "history": "reload", "wait": "interactive" }),
            )
            .await;
        let tab = &result_json(&early)["tab"];
        assert_eq!(tab["loaded"], false);
        assert_eq!(tab["load_state"], "interactive");
        let whole = reg
            .call(
                "chrome_navigate",
                json!({ "tab_id": 1, "history": "reload" }),
            )
            .await;
        let tab = &result_json(&whole)["tab"];
        assert_eq!(tab["loaded"], true);
        assert!(tab.get("load_state").is_none(), "{tab}");
        let asked = reg
            .call("chrome_navigate", json!({ "tab_id": 1, "history": "back" }))
            .await;
        let asked = result_json(&asked);
        assert_eq!(asked["dialog_opened"]["type"], "beforeunload");
        assert_eq!(asked["next"], DIALOG_NEXT);
        let opened = reg.call("chrome_open", json!({})).await;
        assert_eq!(result_json(&opened)["tab"]["loaded"], true);
        let waits: Vec<Value> = extension
            .asked()
            .into_iter()
            .filter(|(method, _)| matches!(method.as_str(), "navigate" | "tab_create"))
            .map(|(_, params)| params["wait"].clone())
            .collect();
        assert_eq!(waits, ["interactive", "complete", "complete", "complete"]);
        // A value the schema does not have is the caller's mistake; nothing is asked.
        for name in ["chrome_open", "chrome_navigate"] {
            let res = reg
                .call(name, json!({ "tab_id": 1, "wait": "forever" }))
                .await;
            assert_eq!(result_json(&res)["error"], "INVALID_PARAMS", "{name}");
        }
    }

    /// A tab as the extension describes it.
    #[cfg(windows)]
    fn fake_tab(url: &str) -> Value {
        json!({ "tab_id": 1, "url": url, "title": "Example", "bridge_protocol": BRIDGE_PROTOCOL })
    }

    /// `base` with the fields of `extra`.
    #[cfg(windows)]
    fn with(mut base: Value, extra: Value) -> Value {
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        base
    }

    /// The JSON of every text part of a tool result.
    #[cfg(windows)]
    fn all_json(res: &Value) -> Vec<Value> {
        let parts = res["content"].as_array().unwrap();
        parts
            .iter()
            .filter(|part| part["text"].as_str().is_some_and(|t| t.contains('{')))
            .map(|part| result_json(&json!({ "content": [part] })))
            .collect()
    }

    /// A tab that a page opened is named in whatever answer the extension puts it into, with its
    /// title and address scrubbed like any other.
    #[cfg(windows)]
    #[tokio::test]
    async fn every_answer_passes_on_the_tabs_a_page_opened() {
        let (reg, _) = chrome_registry(|c| c.system_tools.chrome_allow_javascript = true);
        let _extension = FakeExtension::start(&reg, |method, _| {
            let tab = fake_tab("https://example.com/");
            if matches!(method, "tab_info" | "resolve") {
                let found =
                    json!({ "looked": true, "x": 1, "y": 1, "element": { "role": "button" } });
                return Ok(with(tab, found));
            }
            let opened = json!([{ "tab_id": 2, "url": "https://example.com/new", "title": "New" }]);
            let shot = json!({ "data": tiny_jpeg(), "css_width": 8, "css_height": 8 });
            Ok(with(with(tab, shot), json!({ "opened_tabs": opened })))
        })
        .await;
        for (tool, args) in [
            ("chrome_click", json!({ "x": 1, "y": 1 })),
            ("chrome_type", json!({ "text": "a" })),
            ("chrome_key", json!({ "keys": ["a"] })),
            ("chrome_scroll", json!({})),
            ("chrome_form_input", json!({ "ref": "e1", "value": "a" })),
            ("chrome_javascript", json!({ "code": "1" })),
            ("chrome_navigate", json!({ "history": "reload" })),
            ("chrome_screenshot", json!({})),
            ("chrome_read_page", json!({})),
            ("chrome_find", json!({ "query": "a" })),
            ("chrome_get_text", json!({})),
            ("chrome_console", json!({})),
            ("chrome_network", json!({})),
        ] {
            let res = reg.call(tool, with(args, json!({ "tab_id": 1 }))).await;
            let named: Vec<Value> = all_json(&res)
                .into_iter()
                .filter_map(|part| part.get("opened_tabs").cloned())
                .collect();
            assert_eq!(
                named,
                [json!([{ "tab_id": 2, "url": "https://example.com/new", "title": "New" }])],
                "{tool}: {res}"
            );
        }
    }

    /// A form took a turn of the model for every field.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_form_is_filled_in_with_one_call_and_the_page_shown_at_the_end() {
        let (reg, _) = chrome_registry(|_| {});
        let mut extension = FakeExtension::start(&reg, |method, _| {
            let tab = fake_tab("https://example.com/");
            let found = json!({
                "looked": true, "x": 1, "y": 1,
                "element": { "ref": "e4", "tag": "input", "role": "textbox", "name": "City" }
            });
            let shot = json!({ "data": tiny_jpeg(), "css_width": 8, "css_height": 8 });
            Ok(match method {
                "tab_info" => tab,
                "resolve" => with(tab, found),
                _ => with(with(tab, shot), found),
            })
        })
        .await;
        let form = |last: &str| {
            json!({ "action": "batch", "tab_id": 1, "steps": [
                { "action": "chrome_form_input", "ref": "e4", "value": "Osaka" },
                { "action": "chrome_form_input", "ref": "e5", "value": "Ada" },
                { "action": last, "ref": "e9" },
            ]})
        };
        let res = reg.call("deskuse", form("chrome_click")).await;
        assert_eq!(res["isError"], false, "{res}");
        let parts = res["content"].as_array().unwrap();
        assert_eq!(all_json(&res)[0]["completed_steps"], 3, "{res}");
        let pictures = parts.iter().filter(|part| part["type"] == "image").count();
        assert_eq!(pictures, 1, "{res}");
        assert!(all_json(&res)[0].get("foreground_window").is_none());
        let asked = extension.asked();
        let asked = methods(&asked);
        let form_calls = asked.iter().filter(|m| **m == "form_input").count();
        assert_eq!(
            (form_calls, asked.last()),
            (2, Some(&"screenshot")),
            "{asked:?}"
        );

        // The page is also shown when a step fails there.
        let res = reg.call("deskuse", form("chrome_key")).await;
        assert_eq!(res["isError"], true, "{res}");
        assert_eq!(all_json(&res)[0]["failed_step"], 3, "{res}");
        assert_eq!(extension.asked().last().unwrap().0, "screenshot");
    }

    /// DeskUse's own pages are named to the AI neither in the list of tabs nor as a tab that a
    /// page has opened.
    #[cfg(windows)]
    #[tokio::test]
    async fn the_tabs_of_deskuse_itself_are_never_named() {
        let (reg, _) = chrome_registry(|_| {});
        let console = json!({
            "tab_id": 2,
            "url": format!("http://127.0.0.1:{}/ui/?token=abc", cfg_port()),
            "title": "Console",
        });
        for others in [
            vec![],
            vec![with(
                fake_tab("https://example.com/new"),
                json!({ "tab_id": 3 }),
            )],
        ] {
            let tabs: Vec<Value> = std::iter::once(console.clone())
                .chain(others.clone())
                .collect();
            let _extension = FakeExtension::start(&reg, move |method, _| {
                let named = if method == "tabs_list" {
                    json!({ "tabs": tabs })
                } else {
                    json!({ "opened_tabs": tabs, "tab_url": "https://example.com/" })
                };
                Ok(with(fake_tab("https://example.com/"), named))
            })
            .await;
            for tool in ["chrome_tabs", "chrome_read_page", "chrome_console"] {
                let res = reg.call(tool, json!({ "tab_id": 1 })).await;
                assert_ne!(res["isError"], true, "{tool}: {res}");
                let text = res["content"].to_string();
                assert!(!text.contains("token=abc"), "{tool}: {text}");
                assert_eq!(
                    text.contains("https://example.com/new"),
                    !others.is_empty(),
                    "{tool}: {text}"
                );
                if others.is_empty() && tool != "chrome_tabs" {
                    assert!(!text.contains(OPENED_TABS_NOTE), "{tool}: {text}");
                }
            }
        }
    }

    /// An extension that looks at the page `url` only when the request names it, as the real one
    /// does. `element` is what it finds there; `log` hears of every look and every action.
    #[cfg(windows)]
    fn careful_extension(
        url: &'static str,
        element: Value,
    ) -> impl Fn(&str, &Value) -> crate::tools::tests::FakeAnswer {
        move |method, params| {
            let tab = fake_tab(url);
            if method != "resolve" {
                return Ok(tab);
            }
            let named = params["expect_origin"]
                .as_str()
                .is_some_and(|origin| url.starts_with(origin))
                && (params["expect_title"].is_null() || params["expect_title"] == tab["title"]);
            if !named {
                return Ok(with(tab, json!({ "looked": false })));
            }
            Ok(with(
                tab,
                json!({ "looked": true, "x": 40, "y": 20, "element": element }),
            ))
        }
    }

    #[cfg(windows)]
    fn methods(asked: &[(String, Value)]) -> Vec<&str> {
        asked.iter().map(|(method, _)| method.as_str()).collect()
    }

    /// One look before the click when the tab still shows what this server judged last, two when
    /// it has not judged the tab yet. The first request then names no page, and the extension
    /// must not touch one.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_click_takes_two_round_trips_in_a_tab_that_is_known() {
        let (reg, _) = chrome_registry(|_| {});
        let button = json!({ "ref": "e7", "role": "button", "name": "Next", "tag": "button" });
        let mut extension = FakeExtension::start(
            &reg,
            careful_extension("https://example.com/a", button.clone()),
        )
        .await;
        let click = json!({ "tab_id": 1, "ref": "e7" });
        let res = reg.call("chrome_click", click.clone()).await;
        assert_eq!(result_json(&res)["action"]["clicked"], button);
        let asked = extension.asked();
        assert_eq!(methods(&asked), ["resolve", "resolve", "click"]);
        for key in ["expect_origin", "expect_url", "expect_title"] {
            assert!(asked[0].1.get(key).is_none(), "{:?}", asked[0]);
        }
        assert_eq!(asked[1].1["expect_origin"], "https://example.com");
        assert_eq!(asked[2].1["expect_origin"], "https://example.com");
        assert_eq!(
            (&asked[2].1["x"], &asked[2].1["y"]),
            (&json!(40), &json!(20))
        );

        reg.call("chrome_click", click).await;
        let asked = extension.asked();
        assert_eq!(methods(&asked), ["resolve", "click"]);
        assert_eq!(asked[0].1["expect_title"], "Example");

        // The other tools that act ask the same way, each for what it needs.
        for (tool, args, lookup) in [
            (
                "chrome_click",
                json!({ "x": 5, "y": 6 }),
                json!({ "use": "click", "x": 5.0, "y": 6.0, "max_width": MAX_SCREENSHOT_WIDTH }),
            ),
            ("chrome_scroll", json!({}), json!({ "use": "scroll" })),
            (
                "chrome_scroll",
                json!({ "ref": "e7" }),
                json!({ "use": "scroll", "ref": "e7" }),
            ),
            (
                "chrome_type",
                json!({ "text": "a", "ref": "e7" }),
                json!({ "use": "field", "ref": "e7" }),
            ),
            (
                "chrome_type",
                json!({ "text": "a" }),
                json!({ "use": "focus" }),
            ),
            (
                "chrome_key",
                json!({ "keys": ["a"] }),
                json!({ "use": "focus", "keys": ["a"] }),
            ),
            (
                "chrome_form_input",
                json!({ "ref": "e7", "value": "a" }),
                json!({ "use": "field", "ref": "e7" }),
            ),
        ] {
            let res = reg.call(tool, with(args, json!({ "tab_id": 1 }))).await;
            assert_ne!(res["isError"], true, "{tool}: {res}");
            let asked = extension.asked();
            assert_eq!(asked.len(), 2, "{tool}: {asked:?}");
            assert_eq!(asked[0].0, "resolve", "{tool}");
            let expected = with(
                lookup,
                json!({ "tab_id": 1, "expect_origin": "https://example.com", "expect_title": "Example" }),
            );
            assert_eq!(asked[0].1, expected, "{tool}");
        }
    }

    /// An address can lead on to a blocked site, whose title and address were told.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_tab_with_a_blocked_site_is_not_described() {
        let (reg, _) = chrome_registry(|cfg| {
            cfg.system_tools.chrome_blocked_sites = vec!["bank.example".into()];
        });
        let bank = json!({
            "tab_id": 1,
            "url": "https://www.bank.example/account?key=abc",
            "title": "Balance: 1234",
            "bridge_protocol": BRIDGE_PROTOCOL,
        });
        let _extension = FakeExtension::start(&reg, move |method, _| match method {
            "hello" => Ok(json!({ "bridge_protocol": BRIDGE_PROTOCOL })),
            "tabs_list" => Ok(json!({ "bridge_protocol": BRIDGE_PROTOCOL, "tabs": [bank] })),
            "tab_info" => Ok(json!({
                "tab_id": 1,
                "url": "https://example.com/",
                "title": "Example",
                "bridge_protocol": BRIDGE_PROTOCOL,
            })),
            _ => {
                let mut res = bank.clone();
                res["dialog"] = json!({
                    "type": "alert",
                    "message": "Your balance is 1234",
                    "url": bank["url"],
                });
                Ok(res)
            }
        })
        .await;
        for (tool, args) in [
            ("chrome_open", json!({ "url": "https://example.com/" })),
            ("chrome_tabs", json!({})),
            (
                "chrome_navigate",
                json!({ "tab_id": 1, "url": "https://example.com/" }),
            ),
        ] {
            let told = result_json(&reg.call(tool, args).await).to_string();
            assert!(told.contains("https://www.bank.example"), "{tool}: {told}");
            assert!(
                !told.contains("1234") && !told.contains("abc"),
                "{tool}: {told}"
            );
        }
    }

    /// A page the AI may not use is refused before the extension looks at it, and before
    /// anything is sent to it, also when the tab showed an ordinary page a moment ago.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_page_that_may_not_be_used_is_refused_before_it_is_looked_at() {
        let (reg, _) = chrome_registry(|_| {});
        for known in [false, true] {
            for (page, title) in [
                ("https://www.paypal.com/pay", "Pay"),
                ("https://claude.ai/chat", "Chat"),
                ("https://example.com/", "My password manager"),
            ] {
                if known {
                    reg.chrome_seen.note(1, "https://example.com/", "Example");
                }
                let mut extension = FakeExtension::start(&reg, move |method, _| match method {
                    "resolve" => Ok(json!({
                        "tab_id": 1,
                        "url": page,
                        "title": title,
                        "bridge_protocol": BRIDGE_PROTOCOL,
                        "looked": false,
                    })),
                    _ => Ok(json!({})),
                })
                .await;
                for (tool, args) in [
                    ("chrome_click", json!({ "tab_id": 1, "ref": "e1" })),
                    ("chrome_type", json!({ "tab_id": 1, "text": "a" })),
                    ("chrome_key", json!({ "tab_id": 1, "keys": ["a"] })),
                    ("chrome_scroll", json!({ "tab_id": 1 })),
                    (
                        "chrome_form_input",
                        json!({ "tab_id": 1, "ref": "e1", "value": "a" }),
                    ),
                ] {
                    let res = reg.call(tool, args).await;
                    assert_eq!(result_json(&res)["error"], "POLICY_DENIED", "{tool} {page}");
                    assert_eq!(methods(&extension.asked()), ["resolve"], "{tool} {page}");
                }
            }
        }
        // What was remembered is judged again too: an AI chat page may be read, so it can be in
        // the record, but no request to act on it names it.
        reg.chrome_seen.note(1, "https://claude.ai/chat", "Chat");
        let mut extension = FakeExtension::start(
            &reg,
            careful_extension("https://claude.ai/chat", json!({ "role": "button" })),
        )
        .await;
        let res = reg
            .call("chrome_click", json!({ "tab_id": 1, "ref": "e1" }))
            .await;
        assert_eq!(result_json(&res)["error"], "POLICY_DENIED");
        let asked = extension.asked();
        assert_eq!(methods(&asked), ["resolve"]);
        assert!(asked[0].1.get("expect_origin").is_none(), "{asked:?}");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_tab_that_keeps_moving_is_not_acted_on() {
        let (reg, _) = chrome_registry(|_| {});
        let mut extension = FakeExtension::start(&reg, |_, _| {
            Ok(with(
                fake_tab("https://example.com/"),
                json!({ "looked": false }),
            ))
        })
        .await;
        let res = reg
            .call("chrome_click", json!({ "tab_id": 1, "x": 1, "y": 1 }))
            .await;
        assert_eq!(result_json(&res)["error"], "STALE_ELEMENT");
        assert_eq!(methods(&extension.asked()), ["resolve", "resolve"]);
    }

    /// What was rated is what the extension must find again, and the model hears when another
    /// element got the click than the one it named.
    #[cfg(windows)]
    #[tokio::test]
    async fn the_rated_element_goes_along_with_the_action() {
        let (reg, _) = chrome_registry(|_| {});
        let cover = json!({ "role": "button", "tag": "button", "name": "Accept all" });
        let extension = careful_extension("https://example.com/", cover.clone());
        let mut extension = FakeExtension::start(&reg, move |method, params| {
            let answer = extension(method, params)?;
            Ok(if method == "resolve" && params["use"] == "click" {
                with(
                    answer,
                    json!({ "covered_by": { "role": "dialog", "tag": "div", "name": "Cookies" } }),
                )
            } else {
                answer
            })
        })
        .await;
        let rated = json!({ "ref": null, "tag": "button", "role": "button", "type": null, "name": "Accept all" });
        for (tool, args, action) in [
            ("chrome_click", json!({ "ref": "e7" }), "click"),
            ("chrome_type", json!({ "ref": "e7", "text": "a" }), "type"),
            ("chrome_key", json!({ "keys": ["a"] }), "key"),
            (
                "chrome_form_input",
                json!({ "ref": "e7", "value": "a" }),
                "form_input",
            ),
        ] {
            let res = reg.call(tool, with(args, json!({ "tab_id": 1 }))).await;
            let asked = extension.asked();
            let (method, params) = asked.last().unwrap();
            assert_eq!(method, action);
            assert_eq!(params["expect_element"], rated, "{tool}");
            assert_eq!(params["ref"].is_null(), tool == "chrome_key", "{tool}");
            if tool == "chrome_click" {
                let done = &result_json(&res)["action"];
                assert_eq!(done["clicked"], cover);
                assert_eq!(done["covered_by"]["name"], "Cookies");
                assert_eq!(done["note"], COVERED_NOTE);
            }
        }
    }

    /// Buttons that show a tooltip inside themselves when the mouse arrives, as the extension
    /// reports them: it finds `texts`, one after the other, in the element of each action.
    #[cfg(windows)]
    fn renaming_extension(
        texts: &'static [&'static str],
    ) -> impl Fn(&str, &Value) -> crate::tools::tests::FakeAnswer {
        let shown = std::sync::atomic::AtomicUsize::new(0);
        move |method, params| {
            let tab = fake_tab("https://example.com/");
            let element = |name: &str| json!({ "ref": "e1", "tag": "button", "role": "button", "name": name });
            if method == "resolve" {
                let found = json!({ "looked": true, "x": 1, "y": 1, "element": element(texts[0]) });
                return Ok(with(tab, found));
            }
            let next = shown.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            let now = texts[next.min(texts.len() - 1)];
            Ok(if params["expect_element"]["name"] == now {
                tab
            } else {
                json!({ "error": { "code": "ELEMENT_RENAMED", "message": "m", "element": element(now) } })
            })
        }
    }

    /// An element with more text than before is rated once more, with that text, and then named so
    /// to the extension. A page that goes on changing it is left alone.
    #[cfg(windows)]
    #[tokio::test]
    async fn an_element_that_shows_more_text_is_rated_again() {
        for (tool, args, action) in [
            ("chrome_click", json!({ "ref": "e1" }), "click"),
            ("chrome_type", json!({ "ref": "e1", "text": "a" }), "type"),
            ("chrome_key", json!({ "keys": ["Enter"] }), "key"),
            (
                "chrome_form_input",
                json!({ "ref": "e1", "value": "a" }),
                "form_input",
            ),
        ] {
            let call = with(args, json!({ "tab_id": 1 }));
            let named = |asked: Vec<(String, Value)>| -> Vec<Value> {
                asked
                    .into_iter()
                    .filter(|(method, _)| method == action)
                    .map(|(_, params)| params["expect_element"]["name"].clone())
                    .collect()
            };
            let (reg, _) = chrome_registry(|_| {});
            let mut extension =
                FakeExtension::start(&reg, renaming_extension(&["Save", "Save Ctrl+S"])).await;
            let res = reg.call(tool, call.clone()).await;
            assert_ne!(res["isError"], true, "{tool}: {res}");
            assert_eq!(named(extension.asked()), ["Save", "Save Ctrl+S"], "{tool}");
            if tool == "chrome_click" {
                assert_eq!(
                    result_json(&res)["action"]["clicked"]["name"],
                    "Save Ctrl+S"
                );
            }

            let (reg, _) = chrome_registry(|_| {});
            let mut extension =
                FakeExtension::start(&reg, renaming_extension(&["Save", "Save 1", "Save 12"]))
                    .await;
            let res = reg.call(tool, call.clone()).await;
            assert_eq!(result_json(&res)["error"], "STALE_ELEMENT", "{tool}");
            assert_eq!(named(extension.asked()), ["Save", "Save 1"], "{tool}");
        }
    }

    /// Answers every approval that `reg` asks for with no, and tells what was asked.
    #[cfg(windows)]
    async fn denied(reg: &Arc<ToolRegistry>, tool: &str, args: Value) -> Vec<String> {
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let answering = {
            let (reg, asked) = (Arc::clone(reg), Arc::clone(&asked));
            tokio::spawn(async move {
                loop {
                    for ticket in reg.approvals.list_pending() {
                        asked.lock().unwrap().push(ticket.summary.clone());
                        reg.approvals.resolve(
                            &ticket.ticket_id,
                            winuse_common::ApprovalDecisionKind::Deny,
                            None,
                            600,
                        );
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
        };
        let res = reg.call(tool, args).await;
        answering.abort();
        let asked = asked.lock().unwrap().clone();
        assert_eq!(asked.is_empty(), res["isError"] != true, "{tool}: {res}");
        asked
    }

    /// From a security review: "Go" that turned into "Go and delete my account" when the mouse
    /// arrived was pressed with the rating of "Go", and Enter with a modifier was not rated at all.
    #[cfg(windows)]
    #[tokio::test]
    async fn the_person_is_asked_about_what_is_pressed_in_the_end() {
        let strict = || chrome_registry(|cfg| cfg.autonomous_mode = false).0;
        let reg = strict();
        let mut extension = FakeExtension::start(
            &reg,
            renaming_extension(&["Go", "Go and delete my account"]),
        )
        .await;
        let asked = denied(&reg, "chrome_click", json!({ "tab_id": 1, "ref": "e1" })).await;
        assert_eq!(
            asked,
            ["click left x1 on 'Go and delete my account' in Chrome"]
        );
        assert_eq!(methods(&extension.asked()), ["resolve", "click"]);

        for (keys, question) in [
            (
                json!(["Enter"]),
                Some("press Enter x3 on 'Delete file' in Chrome"),
            ),
            (
                json!(["ctrl", "Return"]),
                Some("press ctrl+Return x3 on 'Delete file' in Chrome"),
            ),
            (
                json!(["shift", "space"]),
                Some("press shift+space x3 on 'Delete file' in Chrome"),
            ),
            (json!(["ArrowDown"]), None),
            (json!(["ctrl", "a"]), None),
        ] {
            let reg = strict();
            let mut extension =
                FakeExtension::start(&reg, renaming_extension(&["Delete file"])).await;
            let args = json!({ "tab_id": 1, "keys": keys, "amount": 3 });
            let asked = denied(&reg, "chrome_key", args).await;
            assert_eq!(asked, Vec::from_iter(question), "{keys}");
            let sent = extension.asked().iter().any(|(method, _)| method == "key");
            assert_eq!(sent, question.is_none(), "{keys}");
        }
    }

    /// The question about a click into a frame that nobody could look into was "click '' in
    /// Chrome", and the address stood nowhere.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_question_about_an_embedded_page_has_its_address() {
        let (reg, _) = chrome_registry(|cfg| cfg.autonomous_mode = false);
        let frame = json!({
            "tag": "iframe", "name": "Harmless", "frame_unresolved": true,
            "frame_src": "https://pay.example/card?token=1"
        });
        let page = careful_extension("https://example.com/", frame);
        let _extension = FakeExtension::start(&reg, page).await;
        let click = json!({ "tab_id": 1, "x": 5, "y": 5, "clicks": 2, "modifiers": ["shift"] });
        let asked = denied(&reg, "chrome_click", click).await;
        assert_eq!(asked.len(), 1);
        let question = &asked[0];
        assert!(
            question.starts_with("click left x2 with shift in the frame 'https://pay.example/card"),
            "{question}"
        );
    }

    /// The answer says how often a key was pressed: the page may have moved the focus on.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_row_of_presses_that_ended_early_is_told() {
        for (pressed, note) in [(1, true), (3, false)] {
            let (reg, _) = chrome_registry(|_| {});
            let page = careful_extension(
                "https://example.com/",
                json!({ "ref": "e1", "name": "Next" }),
            );
            let _extension = FakeExtension::start(&reg, move |method, params| {
                Ok(with(page(method, params)?, json!({ "pressed": pressed })))
            })
            .await;
            let args = json!({ "tab_id": 1, "keys": ["Enter"], "amount": 3 });
            let done = result_json(&reg.call("chrome_key", args).await)["action"].clone();
            assert_eq!(done["times"], pressed);
            assert_eq!(done["note"] == PRESSES_ENDED_NOTE, note, "{done}");
        }
    }

    /// OK is rated by the text of the dialog, so the answer names that dialog to the extension.
    #[cfg(windows)]
    #[tokio::test]
    async fn the_rated_dialog_goes_along_with_the_answer() {
        let (reg, _) = chrome_registry(|_| {});
        let dialog = json!({ "type": "confirm", "message": "Leave?", "default_prompt": "", "url": "https://example.com/a" });
        let shown = dialog.clone();
        let mut extension = FakeExtension::start(&reg, move |method, _| {
            let open = if method == "dialog_info" {
                shown.clone()
            } else {
                Value::Null
            };
            Ok(with(
                fake_tab("https://example.com/"),
                json!({ "dialog": open }),
            ))
        })
        .await;
        for accept in [true, false] {
            let args = json!({ "tab_id": 1, "accept": accept });
            let res = reg.call("chrome_dialog", args).await;
            assert_ne!(res["isError"], true, "{res}");
            let asked = extension.asked();
            let (method, params) = asked.last().unwrap();
            assert_eq!(method, "dialog");
            for key in ["type", "message", "url"] {
                assert_eq!(params["expect_dialog"][key], dialog[key], "{key}");
            }
        }
    }

    #[test]
    fn an_element_is_told_by_what_was_rated() {
        let field = json!({ "ref": "e4", "tag": "input", "role": "textbox", "name": "City", "type": "text", "value": "Osaka", "editable": true });
        assert_eq!(
            expect_element(&field),
            json!({ "ref": "e4", "tag": "input", "role": "textbox", "name": "City", "type": "text" })
        );
        // Nothing at the point, or no focus: that is what must still be so.
        assert_eq!(expect_element(&Value::Null), Value::Null);
        // The name of a text area made of page content is what is typed into it.
        let editor =
            json!({ "tag": "div", "role": "textbox", "name": "Dear", "name_is_text": true });
        assert_eq!(expect_element(&editor)["name"], Value::Null);
        assert_eq!(
            element_for_model(&editor),
            json!({ "tag": "div", "role": "textbox", "name": "Dear" })
        );
        assert_eq!(element_for_model(&Value::Null), Value::Null);
    }

    /// The model hears when a scroll moved nothing, so that it does not go on scrolling at the
    /// end of a page. Inside a frame from another site nobody can tell.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_scroll_says_whether_anything_moved() {
        let (reg, _) = chrome_registry(|_| {});
        for (moved, shown, noted) in [
            (json!(true), json!(true), false),
            (json!(false), json!(false), true),
            (Value::Null, Value::Null, false),
        ] {
            let page = careful_extension("https://example.com/", Value::Null);
            let _extension = FakeExtension::start(&reg, move |method, params| {
                let answer = json!({ "method": "wheel", "moved": moved });
                Ok(match method {
                    "scroll" => with(fake_tab("https://example.com/"), answer),
                    _ => page(method, params)?,
                })
            })
            .await;
            let res = reg.call("chrome_scroll", json!({ "tab_id": 1 })).await;
            let done = &result_json(&res)["action"];
            assert_eq!(done["moved"], shown);
            assert_eq!(done["note"] == NOT_SCROLLED_NOTE, noted, "{done}");
        }
    }

    /// An extension of an older version does not know `resolve`, or answers without the number
    /// of this protocol: the person is told to update it.
    #[cfg(windows)]
    #[tokio::test]
    async fn an_older_extension_is_refused_before_an_action() {
        let (reg, _) = chrome_registry(|_| {});
        for answer in [
            Err("UNKNOWN_METHOD"),
            Ok(json!({ "url": "https://example.com/", "bridge_protocol": 2, "looked": true })),
        ] {
            let mut extension = FakeExtension::start(&reg, move |_, _| answer.clone()).await;
            let res = reg
                .call("chrome_click", json!({ "tab_id": 1, "x": 1, "y": 1 }))
                .await;
            assert_eq!(result_json(&res)["error"], "NOT_SUPPORTED");
            assert!(res.to_string().contains("chrome-install"), "{res}");
            assert_eq!(methods(&extension.asked()), ["resolve"]);
        }
    }

    #[test]
    fn the_record_of_tabs_does_not_grow_without_end() {
        let seen = SeenTabs::default();
        for id in 0..(3 * SeenTabs::MAX as i64) {
            seen.note(id, "https://example.com/", "t");
            assert_eq!(seen.get(id).unwrap().title, "t");
        }
        assert!(seen.0.lock().unwrap().len() <= SeenTabs::MAX);
    }

    /// The screenshot that comes with an action is taken of the page the action's answer names;
    /// only when the tab has gone on to another site is it looked at again first.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_screenshot_after_an_action_takes_no_extra_look_at_the_tab() {
        for moved in [false, true] {
            let (reg, _) = chrome_registry(|_| {});
            let mut extension = FakeExtension::start(&reg, move |method, params| {
                let first = params["expect_origin"] != "https://next.example";
                match method {
                    "screenshot" if moved && first => Err("TAB_CHANGED"),
                    "screenshot" => Ok(with(
                        fake_tab("https://next.example/"),
                        json!({ "data": tiny_jpeg(), "css_width": 8, "css_height": 8 }),
                    )),
                    "tab_info" if !first || moved => Ok(fake_tab("https://next.example/")),
                    _ => Ok(with(
                        fake_tab("https://example.com/"),
                        json!({ "looked": true, "element": { "role": "textbox" } }),
                    )),
                }
            })
            .await;
            let res = reg
                .call(
                    "chrome_key",
                    json!({ "tab_id": 1, "keys": ["a"], "return_screenshot": true }),
                )
                .await;
            assert!(res.to_string().contains("image/jpeg"), "{moved}: {res}");
            let asked = extension.asked();
            let key = asked.iter().position(|(m, _)| m == "key").unwrap();
            assert_eq!(asked[key].1["picture_follows"], true);
            let after: Vec<&str> = asked[key + 1..].iter().map(|(m, _)| m.as_str()).collect();
            if moved {
                assert_eq!(after, ["screenshot", "tab_info", "screenshot"]);
            } else {
                assert_eq!(after, ["screenshot"]);
            }
        }
    }

    #[test]
    fn tabs_that_are_not_http_are_pinned_to_their_exact_address() {
        let params = |url: &str| {
            CheckedTab {
                id: 7,
                title: String::new(),
                pin: tab_pin(url),
                stops: None,
            }
            .params(json!({"x": 1}))
        };
        let web = params("https://example.com/a?b");
        assert_eq!(web["expect_origin"], "https://example.com");
        assert!(web.get("expect_url").is_none());
        assert_eq!(web["tab_id"], 7);
        assert_eq!(web["x"], 1);
        for other in ["about:blank", "", "data:text/html,x", "chrome://newtab/"] {
            let p = params(other);
            assert_eq!(p["expect_url"], other, "{other}");
            assert!(p.get("expect_origin").is_none(), "{other}");
        }
    }

    #[test]
    fn the_console_pattern_is_a_linear_time_regex_applied_here() {
        let messages = vec![
            json!({"level": "log", "text": "Loaded Widget", "source": "https://a.example/app.js:1"}),
            json!({"level": "error", "text": "boom", "source": "https://cdn.example/lib.js:9"}),
            json!({"level": "log", "text": "second widget", "source": ""}),
            json!({"level": "log", "text": "other", "source": "https://cdn.example/x.js:2"}),
        ];
        // Case-insensitive, on the text or the source; `limit` keeps the newest matches and
        // `total` counts them all.
        let re = console_pattern("widget").unwrap();
        let (kept, total) = filter_console_messages(&messages, Some(&re), 1);
        assert_eq!(total, 2);
        assert_eq!(kept, vec![messages[2].clone()]);
        let re = console_pattern(r"cdn\.example").unwrap();
        assert_eq!(filter_console_messages(&messages, Some(&re), 10).1, 2);
        let (all, total) = filter_console_messages(&messages, None, 3);
        assert_eq!((all.len(), total), (3, 4));
        // A pattern that backtracks catastrophically in a backtracking engine is answered at
        // once on a long line.
        let re = console_pattern("(a+)+$").unwrap();
        let long = vec![json!({"text": format!("{}!", "a".repeat(100_000))})];
        let t0 = std::time::Instant::now();
        assert_eq!(filter_console_messages(&long, Some(&re), 10).1, 0);
        assert!(t0.elapsed() < Duration::from_secs(2));
        // Invalid, unsupported or oversized patterns are the caller's mistake.
        for bad in [
            "(",
            r"(\w+)\1",
            "(?=a)b",
            &"a".repeat(CONSOLE_PATTERN_MAX_CHARS + 1),
        ] {
            assert_eq!(
                console_pattern(bad).unwrap_err().code(),
                "INVALID_PARAMS",
                "{bad}"
            );
        }
        assert_eq!(
            console_pattern("a{1000}{1000}").unwrap_err().code(),
            "INVALID_PARAMS"
        );
    }

    #[test]
    fn uploads_send_the_checked_path_without_the_verbatim_prefix() {
        assert_eq!(
            plain_path(Path::new(r"\\?\C:\Users\a\b.txt")),
            r"C:\Users\a\b.txt"
        );
        assert_eq!(
            plain_path(Path::new(r"\\?\UNC\server\share\b.txt")),
            r"\\server\share\b.txt"
        );
        assert_eq!(
            plain_path(Path::new(r"\\?\unc\server\share\b.txt")),
            r"\\server\share\b.txt"
        );
        assert_eq!(plain_path(Path::new(r"C:\plain\b.txt")), r"C:\plain\b.txt");
        // A volume path has no plain form: it stays verbatim.
        let volume = r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\b.txt";
        assert_eq!(plain_path(Path::new(volume)), volume);
    }

    #[test]
    fn paths_with_characters_beyond_ascii_lose_the_prefix_without_a_panic() {
        // The 8th byte (the length of the UNC prefix) falls inside the first non-ASCII
        // character of these paths.
        assert_eq!(
            plain_path(Path::new(r"\\?\C:\書類\a.txt")),
            r"C:\書類\a.txt"
        );
        assert_eq!(
            plain_path(Path::new(r"\\?\D:\データ\x.txt")),
            r"D:\データ\x.txt"
        );
        assert_eq!(
            plain_path(Path::new(r"\\?\UNC\srv\共有\a.txt")),
            r"\\srv\共有\a.txt"
        );
        for odd in [r"\\?\é", r"\\?\ÜNC\x", r"\\?\U€", "書類", "", r"\\?\"] {
            assert_eq!(plain_path(Path::new(odd)), odd);
        }
    }

    #[test]
    fn upload_approvals_cut_long_paths_by_characters() {
        let long = format!(r"C:\{}\報告書.pdf", "フォルダ\\".repeat(60));
        let shown = cut_in_middle(&long, 60, 140);
        assert!(
            shown.ends_with("報告書.pdf") && shown.starts_with(r"C:\フォルダ"),
            "{shown}"
        );
        assert_eq!(shown.chars().count(), 60 + 3 + 140);
        let list = upload_file_list(std::slice::from_ref(&long), |p| p.to_string());
        assert!(list.contains("報告書.pdf"), "{list}");
    }

    #[test]
    fn an_upload_approval_names_every_file() {
        let paths: Vec<String> = (0..3).map(|i| format!(r"C:\data\file{i}.pdf")).collect();
        let list = upload_file_list(&paths, |p| p.to_string());
        for p in &paths {
            assert!(list.contains(p.as_str()), "{list}");
        }
        // Long paths keep their start and their file name; many files are counted.
        let long = format!(r"C:\{}\report-final.pdf", "deep\\".repeat(80));
        let shown = upload_file_list(std::slice::from_ref(&long), |p| p.to_string());
        assert!(
            shown.contains("report-final.pdf") && shown.contains(r"C:\deep"),
            "{shown}"
        );
        assert!(shown.chars().count() < 220, "{shown}");
        let many: Vec<String> = (0..25).map(|i| format!(r"C:\f{i}")).collect();
        let shown = upload_file_list(&many, |p| p.to_string());
        assert!(
            shown.contains(r"C:\f19") && !shown.contains(r"C:\f20"),
            "{shown}"
        );
        assert!(shown.contains("and 5 more files"), "{shown}");
        // Paths are scrubbed like other text the person is shown.
        let scrubbed = upload_file_list(&paths[..1], |_| "[REDACTED]".to_string());
        assert!(scrubbed.contains("[REDACTED]") && !scrubbed.contains("file0"));
    }

    #[test]
    fn a_test_build_never_uses_the_bridge_folder_of_this_pc() {
        let mut cfg = AppConfig::default();
        cfg.system_tools.enable_chrome_extension = true;
        // Even a configuration that says it was read from a file.
        cfg.loaded_config_path = Some(std::env::temp_dir().join("config.json"));
        let (client, own) = chrome_ext_client_for(&cfg);
        let own = own.expect("a folder of its own");
        assert!(own
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("deskuse-no-chrome-bridge-"));
        assert!(!own.exists());
        assert!(client.host_records().is_empty());
        assert_ne!(own, winuse_browser::ext_bridge::bridge_dir());
        // Two registries never share one.
        assert_ne!(chrome_ext_client_for(&cfg).1.unwrap(), own);
        // Not even a configuration really read from disk (here a temporary one).
        let tmp = std::env::temp_dir().join(format!(
            "deskuse-cfg-origin-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join("config.json");
        std::fs::write(
            &path,
            r#"{"system_tools":{"enable_chrome_extension":true}}"#,
        )
        .unwrap();
        let loaded = AppConfig::load_readonly(Some(&path)).unwrap();
        assert!(loaded.origin.is_from_disk());
        assert!(chrome_ext_client_for(&loaded).1.is_some());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn unresolved_frames_stay_visible_only_when_their_own_address_is_no_web_page() {
        let visible = unresolved_frame_stays_visible;
        // The frame's own address is unknown: whatever src says, it is not trusted.
        assert!(!visible(None, None));
        assert!(!visible(None, Some("data:text/html,x")));
        for no_web_page in [
            "about:blank",
            "about:srcdoc",
            "data:text/html,x",
            "blob:https://a/1",
            "javascript:void(0)",
            "DATA:x",
        ] {
            assert!(visible(Some(no_web_page), None), "{no_web_page}");
            assert!(
                visible(Some(no_web_page), Some("about:blank")),
                "{no_web_page}"
            );
            // On its way to a web page.
            assert!(
                !visible(Some(no_web_page), Some("https://a.example/")),
                "{no_web_page}"
            );
        }
        for web_page in [
            "https://a.example",
            "http://a",
            "chrome-extension://x/y",
            "file:///C:/x",
            "nonsense",
        ] {
            assert!(!visible(Some(web_page), None), "{web_page}");
        }
    }
}
