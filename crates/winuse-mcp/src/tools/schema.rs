//! What the model is told about the tools: names, descriptions and parameters.

use std::sync::OnceLock;

use super::*;

/// Model-facing description of `include_ocr`. It must say what happens when the parameter is
/// left out, which is decided by `winuse_win32::should_run_ocr` from the capture settings.
pub(super) fn include_ocr_description(cfg: &AppConfig) -> String {
    let when_omitted = if cfg.capture.enable_ocr_fallback && cfg.capture.ocr_min_uia_elements > 0 {
        format!(
            "When omitted, OCR is skipped unless UI Automation finds fewer than {} elements with a name or a value, not counting the title bar, the menus and the scroll bars; then it runs automatically as a fallback.",
            cfg.capture.ocr_min_uia_elements
        )
    } else {
        "When omitted, OCR does not run (the automatic fallback is turned off in config.json)."
            .to_string()
    };
    format!(
        "WinRT offline OCR during observe: true always runs it, false never runs it. {when_omitted} Prefer visual inspection of the screenshot."
    )
}

/// What the unified tool's description says about approval prompts. It depends on the mode the
/// server runs in, because the two modes behave differently and the model plans around it:
/// with strict approvals a high-risk call blocks until the person answers.
pub(super) fn approval_mode_description(cfg: &AppConfig) -> &'static str {
    if cfg.autonomous_mode {
        "Approve once ('Always allow') in the client for uninterrupted automation: this server runs with its own approval prompts turned off, so it does not ask the person before an action (actions on its always-denied list return POLICY_DENIED)."
    } else {
        "Approve once ('Always allow') in the client so that it does not ask on every call. This server runs in strict approval mode: a high-risk action waits until the person at the PC approves it, and APPROVAL_DENIED or APPROVAL_TIMEOUT means it was not approved, so do not repeat that action unless the person asks (actions on the always-denied list return POLICY_DENIED)."
    }
}

/// What a window can be made to do.
pub(super) fn window_actions() -> Vec<&'static str> {
    let mut all = vec![
        "focus",
        "minimize",
        "maximize",
        "restore",
        "close",
        "move_resize",
    ];
    all.extend(WINDOW_PLACES);
    all.extend(["lock_target", "unlock_target"]);
    all
}

/// Kinds of control a call can ask for. More names are understood, these are enough.
const ROLES: [&str; 12] = [
    "button", "link", "field", "checkbox", "radio", "combobox", "tab", "menuitem", "item",
    "header", "slider", "text",
];

/// Several groups of properties as one.
fn merged(groups: &[Value]) -> serde_json::Map<String, Value> {
    groups
        .iter()
        .filter_map(Value::as_object)
        .flat_map(|group| group.clone())
        .collect()
}

/// The schema of a tool with these groups of parameters.
fn takes(groups: &[Value], required: &[&str]) -> Value {
    let mut schema = json!({ "type": "object", "properties": merged(groups) });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

/// How a call says which window it means.
fn window_args() -> Value {
    json!({
        "target_window": { "type": "string", "description": "Part of the window title or process name." },
        "hwnd": { "type": "integer" }
    })
}

/// For what can be done in a window without bringing it to the front.
fn background_arg() -> Value {
    json!({
        "background": { "type": "boolean", "default": false, "description": "Leave the window where it is, behind the person's own; they keep mouse, keyboard and focus. Needs target_window or hwnd. NOT_SUPPORTED: only real input does it, call again with background=false." }
    })
}

/// How a call says which control it means.
fn target_args() -> Value {
    json!({
        "find": { "type": "string", "description": "What the control says: its name, label or text. No observe needed first." },
        "role": { "type": "string", "enum": ROLES, "description": "With find: only this kind of control." },
        "near": { "type": "string", "description": "With find: text next to the wanted control, to tell twins apart." },
        "nth": { "type": "integer", "minimum": 1, "description": "With find: which one of several, in the order AMBIGUOUS and find list them." },
        "exact": { "type": "boolean", "default": false, "description": "With find: the whole name or column, not a part of it." },
        "element_id": { "type": "integer", "description": "Number of a control from observe." },
        "x": { "type": "number", "description": "In the pixels of the last picture." },
        "y": { "type": "number" },
        "observation_id": { "type": "string", "description": "The picture that element_id or x and y are from, when it is not the last one." }
    })
}

/// Both ends of a drag. Each is called like the target of a click, with a word in front.
fn ends_of_a_drag() -> Value {
    let mut all = serde_json::Map::new();
    for end in ["start_", "end_"] {
        for (name, what) in [
            ("find", json!({ "type": "string" })),
            ("near", json!({ "type": "string" })),
            ("nth", json!({ "type": "integer", "minimum": 1 })),
            ("role", json!({ "type": "string", "enum": ROLES })),
            ("element_id", json!({ "type": "integer" })),
            ("x", json!({ "type": "number" })),
            ("y", json!({ "type": "number" })),
        ] {
            all.insert(format!("{end}{name}"), what);
        }
    }
    all["start_x"]["description"] = json!("For drag, like x of a click: both ends can also be named (start_find, end_find with their own near, nth and role) or numbered (start_element_id, end_element_id).");
    Value::Object(all)
}

/// What every action on the desktop takes besides its own parameters.
fn answer_args() -> Value {
    json!({
        "return_screenshot": { "type": "boolean", "default": true },
        "wait_after_ms": { "type": "integer", "maximum": 3000, "description": "Take the screenshot after exactly this time instead of when the screen has come to rest." },
        "reason": { "type": "string" }
    })
}

/// Keys that are held during an action with the mouse.
fn modifier_args() -> Value {
    json!({
        "modifiers": { "type": "array", "items": { "type": "string", "enum": ["ctrl", "shift", "alt", "win"] }, "description": "Keys held during the action." }
    })
}

fn hold_arg() -> Value {
    json!({ "type": "integer", "minimum": 0, "maximum": HOLD_MS_MAX, "description": "Hold the button or the keys this long." })
}

/// The actions of the unified tool that this configuration offers. One that is turned off is
/// neither listed nor named.
pub(crate) fn allowed_actions(cfg: &AppConfig) -> Vec<&'static str> {
    let mut all = vec![
        "observe",
        "list_windows",
        "find",
        "focus_window",
        "click",
        "move",
        "type",
        "hotkey",
        "scroll",
        "drag",
        "window_control",
        "launch_app",
        "clipboard",
        "wait",
        "read",
        "zoom",
        "point",
        "notify",
        "batch",
        "status",
        "switch_mode",
        "request_human",
    ];
    let tools = &cfg.system_tools;
    if tools.enable_shell {
        all.extend([
            "shell_start",
            "shell_read",
            "shell_input",
            "shell_kill",
            "sys_list_processes",
        ]);
    }
    if tools.enable_filesystem {
        all.extend(["fs_list", "fs_read", "fs_write", "fs_edit", "fs_search"]);
    }
    if tools.enable_documents {
        all.extend([
            "doc_excel_read",
            "doc_excel_write",
            "doc_word_read",
            "doc_word_write",
            "doc_pdf_read",
            "doc_csv_query",
        ]);
    }
    if tools.enable_browser {
        all.extend([
            "browser_list_tabs",
            "browser_navigate",
            "browser_dom_snapshot",
            "browser_scrape",
        ]);
    }
    if tools.enable_chrome_extension {
        all.extend(chrome_ext::chrome_actions(cfg));
    }
    all
}

/// Whether an action in the log has a name of this program, in whatever configuration. A client
/// can ask for an action of any name, and the log keeps the word it used.
pub(crate) fn is_known_action(name: &str) -> bool {
    static KNOWN: OnceLock<Vec<&'static str>> = OnceLock::new();
    let known = KNOWN.get_or_init(|| {
        let mut everything = AppConfig::default();
        let tools = &mut everything.system_tools;
        tools.enable_shell = true;
        tools.enable_filesystem = true;
        tools.enable_documents = true;
        tools.enable_browser = true;
        tools.enable_chrome_extension = true;
        tools.chrome_allow_javascript = true;
        let mut all = allowed_actions(&everything);
        // The short name of focus_window.
        all.push("focus");
        all
    });
    known.contains(&name)
}

pub(super) fn winuse_super_tool_def(cfg: &AppConfig) -> Value {
    let mut groups = vec!["GUI Computer Use (observe/find/focus_window/click/move/type/hotkey/scroll/drag/window_control/launch_app/clipboard/wait/read/zoom/point/notify/batch)"];
    if cfg.system_tools.enable_shell {
        groups.push(
            "Shell & Processes (shell_start/shell_read/shell_input/shell_kill/sys_list_processes)",
        );
    }
    if cfg.system_tools.enable_filesystem {
        groups.push("Filesystem (fs_list/fs_read/fs_write/fs_edit/fs_search)");
    }
    if cfg.system_tools.enable_documents {
        groups.push("Native Office/PDF/CSV (doc_excel_read/doc_excel_write/doc_word_read/doc_word_write/doc_pdf_read/doc_csv_query)");
    }
    if cfg.system_tools.enable_browser {
        groups.push(if cfg.system_tools.enable_chrome_extension {
            "Chrome CDP & Web Scrape (browser_list_tabs/browser_navigate/browser_dom_snapshot/browser_scrape; the first three only reach a separate Chrome started with --remote-debugging-port: for the person's own Chrome use the chrome_* actions)"
        } else {
            "Chrome CDP & Web Scrape (browser_list_tabs/browser_navigate/browser_dom_snapshot/browser_scrape)"
        });
    }
    let chrome_group = format!(
        "Person's own Chrome via the DeskUse extension, in the background without touching mouse or keyboard, only in tabs of the \"DeskUse\" tab group ({}; refs like e12 come from chrome_read_page/chrome_find, x/y from chrome_screenshot)",
        chrome_ext::chrome_actions(cfg).join("/")
    );
    if cfg.system_tools.enable_chrome_extension {
        groups.push(&chrome_group);
    }

    let chrome_actions = chrome_ext::chrome_actions(cfg);
    let allowed_actions = allowed_actions(cfg);
    // Of the chrome_* actions those that do something, to fill in a form with one call. What the
    // others return is too long for the report of a batch.
    let step_actions: Vec<&'static str> = allowed_actions
        .iter()
        .copied()
        .filter(|a| *a != "batch" && (!a.starts_with("chrome_") || chrome_ext::is_step(a)))
        .collect();

    let description = format!(
        "Unified all-in-one Windows 11 autonomous control tool ({}). {} \
Key rules for reliable GUI control: \
(1) Pass target_window (e.g. 'LINE', 'WeChat', 'Chrome', 'Notepad') or exact hwnd on click/type/hotkey/scroll/drag/batch: that window is brought to the front and checked before anything is sent, so a browser prompt cannot take the input. \
(2) Every GUI action automatically returns a fresh composited screenshot with an observation_id, taken when the screen has come to rest; do not observe or wait after it. 'screen' says whether anything changed and where, 'hit' what was hit. Numbers of the last observe stay valid; pass observation_id to use coordinates or element_id of an earlier picture. \
(3) Use action='batch' with steps:[...] to execute multi-step sequences (focus -> hotkey -> type -> wait) in a single call and receive the updated screenshot at the end. Between steps the screen is waited for. Steps that will be needed again: save_as keeps them once all have worked, recipe runs them later ('status' lists the recipes). \
(4) observe captures the whole monitor selected by monitor_index; target_window only brings that window to the foreground first. To capture a single window, pass hwnd or pin it with window_control lock_target. Its list and that of find say the state: checked (true, false, 'partly') of a box, selected of a radio button, tab or entry, open of a branch or section. \
(5) If you know what a control says, name it instead of observing first: click with find='Save'. role, near ('Delete' near 'Invoice 42') and nth tell twins apart; AMBIGUOUS lists them. An entry of a menu takes one call: click with menu='File > Save as'. scroll with find scrolls until it is in view. \
(6) Wait for what you expect, not for a time: wait with find, with wait_for_window_title, or until='rest' (gone=true: until it is gone). read returns the text of a window (a document, or what all controls of a form say) or of one control, also what is scrolled out of sight; zoom enlarges a small part of the screen. \
(7) background=true does it in target_window where that is, behind the person's own window: use it when they go on working at this PC. The picture then shows only that window.",
        groups.join(" | "),
        approval_mode_description(cfg)
    );

    let mut step_props = serde_json::Map::new();
    let step_chunks = [
        json!({
            "action": { "type": "string", "enum": step_actions, "description": "Sub-action to execute (nested batch is disallowed)." },
            "target_window": { "type": "string", "description": "Target window title or process substring." },
            "hwnd": { "type": "integer", "description": "Exact Win32 window handle (takes precedence over batch target_window)." },
            "observation_id": { "type": "string", "description": "Observation ID anchoring coordinates or element_id." },
            "element_id": { "type": "integer", "description": "SoM element ID from observe." },
            "find": { "type": "string", "description": "What the control says." },
            "role": { "type": "string", "enum": ROLES },
            "near": { "type": "string" },
            "nth": { "type": "integer", "minimum": 1 },
            "exact": { "type": "boolean" },
            "menu": { "type": "string", "description": "For click: 'File > Save as'." },
            "background": { "type": "boolean", "description": "Like background of the batch, for this step only." },
            "on_fail": { "type": "string", "enum": ["stop", "continue"], "description": "What the batch does when this step fails; stop by default." },
            "x": { "type": "number", "description": "Screenshot X coordinate." },
            "y": { "type": "number", "description": "Screenshot Y coordinate." },
            "button": { "type": "string", "enum": ["left", "right", "middle"] },
            "clicks": { "type": "integer", "minimum": 1, "maximum": 3 },
            "prefer_cursorless": { "type": "boolean" },
            "text": { "type": "string" },
            "clear_first": { "type": "boolean" },
            "press_enter": { "type": "boolean" },
            "keys": { "type": "array", "items": { "type": "string" } },
            "modifiers": { "type": "array", "items": { "type": "string" } },
            "hold_ms": { "type": "integer" },
            "repeat": { "type": "integer" },
            "direction": { "type": "string", "enum": ["up", "down", "left", "right"] },
            "amount": { "type": "integer", "minimum": 1, "maximum": 20 }
        }),
        ends_of_a_drag(),
        json!({
            "via": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } },
            "duration_ms": { "type": "integer", "minimum": DRAG_DURATION_MS_MIN, "maximum": DRAG_DURATION_MS_MAX },
            "width": { "type": "integer" },
            "height": { "type": "integer" },
            "window_action": { "type": "string", "enum": window_actions() },
            "clipboard_action": { "type": "string", "enum": ["read", "write"] },
            "target": { "type": "string" },
            "args": { "type": "array", "items": { "type": "string" } },
            "ms": { "type": "integer" },
            "wait_for_window_title": { "type": "string" },
            "until": { "type": "string", "enum": ["change", "rest"] },
            "gone": { "type": "boolean" },
            "timeout_ms": { "type": "integer" },
            "region": { "type": "array", "items": { "type": "number" } },
            "selection": { "type": "boolean" },
            "return_screenshot": { "type": "boolean" },
            "wait_after_ms": { "type": "integer" }
        }),
        json!({
            "command": { "type": "string" },
            "shell": { "type": "string", "enum": ["powershell", "pwsh", "cmd"] },
            "interactive": { "type": "boolean" },
            "cwd": { "type": "string" },
            "session_id": { "type": "string" },
            "input": { "type": "string" },
            "path": { "type": "string" },
            "content": { "type": "string" },
            "reason": { "type": "string" }
        }),
    ];
    for chunk in step_chunks {
        if let Value::Object(map) = chunk {
            step_props.extend(map);
        }
    }
    if cfg.system_tools.enable_filesystem {
        step_props.insert(
            "paths".into(),
            json!({ "type": "array", "items": { "type": "string" } }),
        );
    }
    let mut steps_in_chrome = "";
    if cfg.system_tools.enable_chrome_extension {
        steps_in_chrome = " With tab_id for the batch and ref for each step, chrome_form_input, chrome_click and the like fill in a form of a page in one call; the picture at the end shows the page.";
        let chrome_props = json!({
            "tab_id": { "type": "string", "description": "For chrome_* steps; that of the batch by default." },
            "ref": { "type": "string" },
            "value": { "type": "string" },
            "url": { "type": "string" },
            "history": { "type": "string", "enum": ["back", "forward", "reload"] },
            "accept": { "type": "boolean" }
        });
        if let Value::Object(map) = chrome_props {
            step_props.extend(map);
        }
    }
    let step_item_schema = json!({
        "type": "object",
        "required": ["action"],
        "properties": Value::Object(step_props)
    });

    let mut props = serde_json::Map::new();
    let chunks = [
        json!({
            "action": {
                "type": "string",
                "enum": allowed_actions,
                "description": "Operation to perform."
            },
            "target_window": {
                "type": "string",
                "description": "Window title or process name substring (e.g. 'LINE', 'WeChat', 'Notepad') to bring to foreground and verify before acting. For observe it only brings the window to the foreground: the screenshot still covers the whole monitor (monitor_index), not just that window."
            },
            "hwnd": { "type": "integer", "description": "Optional Win32 window handle. For observe: capture only this window." },
            "background": { "type": "boolean", "default": false, "description": "Leave the window where it is, behind the person's own: they keep the mouse, the keyboard and the focus. For observe, click, type, hotkey, scroll, read, zoom, wait, launch_app and batch (all steps). Needs target_window or hwnd. NOT_SUPPORTED means that only real input does it: call again with background=false." },
            "observation_id": { "type": "string", "description": "Optional observation_id from an earlier observe or post-action screenshot to anchor coordinates and element_id." },
            "steps": {
                "type": "array",
                "description": format!("For action='batch': ordered list of up to 50 sub-actions, e.g. [{{\"action\":\"focus_window\",\"target_window\":\"WeChat\"}},{{\"action\":\"hotkey\",\"keys\":[\"ctrl\",\"f\"]}},{{\"action\":\"type\",\"text\":\"Alice\"}},{{\"action\":\"click\",\"find\":\"Alice\",\"role\":\"item\"}}].{steps_in_chrome}"),
                "items": step_item_schema
            },
            "save_as": { "type": "string", "description": "For batch: keep the steps under this name once all of them have worked. Use find and target_window in them, not numbers or coordinates, and gaps like {{month}} for what is different every time." },
            "recipe": { "type": "string", "description": "For batch: run the steps that were kept under this name instead of steps." },
            "values": { "type": "object", "properties": { "example": { "type": "string" } }, "description": "For batch: what goes into the gaps of the steps, e.g. {\"month\": \"March\"}." },
            "find": { "type": "string", "description": "What a control says (name, label or text), instead of element_id or x and y. Capitals, '...' and shortcuts do not matter. For click, move, type, scroll (until it is in view), wait, read, zoom and find." },
            "role": { "type": "string", "enum": ROLES, "description": "With find: only this kind of control." },
            "near": { "type": "string", "description": "With find: text next to the wanted control, e.g. find='Delete', near='Invoice 42'." },
            "nth": { "type": "integer", "minimum": 1, "description": "With find: which one of several, in the order AMBIGUOUS and the find action list them." },
            "exact": { "type": "boolean", "default": false, "description": "With find: the whole name or column, not a part of it." },
            "menu": { "type": "string", "description": "For click, instead of find: the way to an entry in the menus of the window, e.g. 'File > Export as PDF'. Most menus need not be open for that, and it works with background. A way that ends at a menu tells what is in it. When a name has '>' in it: a list of the names." },
            "x": { "type": "number", "description": "Screenshot X coordinate (in returned image pixel space)." },
            "y": { "type": "number", "description": "Screenshot Y coordinate (in returned image pixel space)." },
            "element_id": { "type": "integer", "description": "Set-of-Mark element ID from observe." },
            "button": { "type": "string", "enum": ["left", "right", "middle"], "default": "left" },
            "clicks": { "type": "integer", "minimum": 1, "maximum": 3, "default": 1 },
            "prefer_cursorless": { "type": "boolean", "default": true },
            "modifiers": { "type": "array", "items": { "type": "string" }, "description": "Keys held during click, scroll and drag: ctrl, shift, alt, win." },
            "hold_ms": { "type": "integer", "minimum": 0, "maximum": HOLD_MS_MAX, "description": "For click and hotkey: hold the button or the keys this long." },
            "text": { "type": "string", "description": "Unicode text to type, to write to the clipboard, or to show to the person (notify, point). Typed into a drop-down list it chooses the entry that says it. A date is written as 2026-12-24, a time as 18:05." },
            "clear_first": { "type": "boolean", "default": false, "description": "For type: replace what is in the field. Otherwise the text is added at the end." },
            "press_enter": { "type": "boolean", "default": false },
            "keys": { "type": "array", "items": { "type": "string" }, "description": "Shortcut keys, e.g. ['ctrl','f'] or ['enter']." },
            "repeat": { "type": "integer", "minimum": 1, "maximum": REPEAT_MAX, "default": 1, "description": "For hotkey: press the keys this many times." },
            "direction": { "type": "string", "enum": ["up", "down", "left", "right"], "default": "down" },
            "amount": { "type": "integer", "minimum": 1, "maximum": 20, "default": 4, "description": "For scroll: notches of the wheel. Not needed with find." }
        }),
        ends_of_a_drag(),
        json!({
            "via": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "For drag: points to pass on the way, [[x, y], ...]." },
            "duration_ms": { "type": "integer", "minimum": DRAG_DURATION_MS_MIN, "maximum": DRAG_DURATION_MS_MAX, "default": DRAG_DURATION_MS_DEFAULT, "description": "Drag duration in ms; values outside the range are clamped." },
            "width": { "type": "integer" },
            "height": { "type": "integer" },
            "window_action": { "type": "string", "enum": window_actions() },
            "clipboard_action": { "type": "string", "enum": ["read", "write"], "description": "For clipboard: read or write. When omitted, the call writes if text or paths is given and reads otherwise. Reading also returns the names of copied files and a copied picture." },
            "seconds": { "type": "integer", "minimum": 1, "maximum": 30, "description": "For point: how long it stays (default 8)." },
            "target": { "type": "string", "description": "App name, executable path, or https:// URL for launch_app." },
            "args": { "type": "array", "items": { "type": "string" } },
            "monitor_index": { "type": "integer", "default": 0, "description": "For observe without hwnd: the monitor to capture (see status for the monitor list)." },
            "include_som": { "type": "boolean", "default": true },
            "include_ocr": { "type": "boolean", "description": include_ocr_description(cfg) },
            "draw_grid": { "type": "boolean", "default": false },
            "return_screenshot": { "type": "boolean", "description": "Attach fresh composited screenshot after GUI action (default true; false for the steps of a batch, for clipboard, and for a wait for a fixed time or a file)." },
            "wait_after_ms": { "type": "integer", "description": "Take the screenshot after exactly this many ms instead of when the screen has come to rest." },
            "ms": { "type": "integer", "description": "For wait: a fixed time (default 800, at most 15000). With until='rest': how long nothing may change (default 600)." },
            "wait_for_window_title": { "type": "string", "description": "For wait: until a window with this in its title is open." },
            "until": { "type": "string", "enum": ["change", "rest"], "description": "For wait: until something on the screen changes, or until nothing does any more." },
            "gone": { "type": "boolean", "default": false, "description": "For wait: until what find or wait_for_window_title names is no longer there." },
            "timeout_ms": { "type": "integer", "description": "For wait: give up with TIMEOUT after this (default 8000, at most 30000). For launch_app: how long to wait for its window (default 5000). For request_human: wait this long for the person to give control back (default 0, at most 600000). For shell_start: how long to wait for output." },
            "region": { "type": "array", "items": { "type": "number" }, "description": "For zoom: [left, top, right, bottom] in the pixels of the last picture." },
            "selection": { "type": "boolean", "default": false, "description": "For read: only what is selected in the control with the keyboard focus." },
            "level": { "type": "string", "enum": ["info", "success", "attention"], "description": "For notify." },
            "mode": { "type": "string", "enum": ["host", "vdesktop", "sandbox", "hyperv"] },
            "prompt": { "type": "string", "description": "For request_human: what the user needs to do (optional; a generic prompt is used when omitted)." },
            "reason": { "type": "string" }
        }),
        json!({
            "command": { "type": "string", "description": "PowerShell or CMD command for shell_start." },
            "shell": { "type": "string", "enum": ["powershell", "pwsh", "cmd"], "default": "powershell" },
            "interactive": { "type": "boolean", "default": false, "description": "Open piped stdin for shell_start (default false binds stdin to null)." },
            "cwd": { "type": "string" },
            "session_id": { "type": "string" },
            "offset": { "type": "integer", "description": "For shell_read and read: where to begin; for read a negative number counts from the end." },
            "length": { "type": "integer" },
            "input": { "type": "string" },
            "filter": { "type": "string", "description": "Case-insensitive substring filter for list_windows (title or process name), browser_list_tabs (title or URL) and sys_list_processes (process name)." },
            "limit": { "type": "integer" },
            "recent_limit": { "type": "integer", "minimum": 1, "maximum": STATUS_RECENT_ACTIONS_MAX, "default": STATUS_RECENT_ACTIONS_DEFAULT, "description": "For status: how many of the most recent actions to return." },
            "path": { "type": "string", "description": "File or directory path for fs_* and doc_* actions. For wait: until this file is complete, e.g. a download; its name may contain *." },
            "max_depth": { "type": "integer" },
            "show_hidden": { "type": "boolean" },
            "max_entries": { "type": "integer" },
            "offset_line": { "type": "integer" },
            "limit_lines": { "type": "integer" },
            "content": { "type": "string" },
            "append": { "type": "boolean" },
            "old_text": { "type": "string" },
            "new_text": { "type": "string" },
            "replace_all": { "type": "boolean" }
        }),
        json!({
            "pattern": { "type": "string" },
            "file_glob": { "type": "string" },
            "is_regex": { "type": "boolean" },
            "case_insensitive": { "type": "boolean" },
            "max_results": { "type": "integer" },
            "sheet": { "type": "string" },
            "sheet_name": { "type": "string" },
            "max_rows": { "type": "integer" },
            "filter_contains": { "type": "string" },
            "filter_column": { "type": "string" },
            "headers": { "type": "array", "items": { "type": "string" } },
            "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" } } },
            "title": { "type": "string" },
            "paragraphs": { "type": "array", "items": { "type": "string" } },
            "start_page": { "type": "integer" },
            "end_page": { "type": "integer" },
            "max_chars": { "type": "integer" },
            "url": { "type": "string" },
            "tab_id": { "type": "string" },
            "new_tab": { "type": "boolean" }
        }),
    ];
    for chunk in chunks {
        if let Value::Object(map) = chunk {
            props.extend(map);
        }
    }
    if cfg.system_tools.enable_filesystem {
        let upload = if chrome_actions.contains(&"chrome_upload") {
            "for chrome_upload, and "
        } else {
            ""
        };
        props.insert(
            "paths".into(),
            json!({
                "type": "array",
                "items": { "type": "string" },
                "description": format!("Absolute paths of local files: {upload}for clipboard to put them there; pasted into a chat or a mail they become attachments.")
            }),
        );
    }
    if cfg.system_tools.enable_chrome_extension {
        let chrome_props = json!({
            "new_window": { "type": "boolean", "description": "For chrome_open: open the tab in a new (unfocused) Chrome window." },
            "history": { "type": "string", "enum": ["back", "forward", "reload"], "description": "For chrome_navigate instead of url." },
            "wait": { "type": "string", "enum": ["interactive", "complete"], "description": format!("For chrome_open and chrome_navigate. {}", chrome_ext::WAIT_DESCRIPTION) },
            "ref": { "type": "string", "description": "Element ref (e.g. e12) from chrome_read_page or chrome_find." },
            "modifiers": { "type": "array", "items": { "type": "string" }, "description": "Keys held during click, scroll, drag and chrome_click: ctrl, shift, alt, win (chrome_click: meta)." },
            "scope": { "type": "string", "enum": ["interactive", "all"], "description": "For chrome_read_page." },
            "query": { "type": "string", "description": "For chrome_find: words to look for." },
            "value": { "type": "string", "description": "For chrome_form_input: text, option, or true/false." },
            "only_errors": { "type": "boolean", "description": "For chrome_console." },
            "clear": { "type": "boolean", "description": "For chrome_console / chrome_network: empty the record after reading." },
            "accept": { "type": "boolean", "description": "For chrome_dialog: true = OK, false = Cancel (text = the answer of a prompt)." }
        });
        if let Value::Object(map) = chrome_props {
            props.extend(map);
        }
        // Parameters of actions that may be turned off come with their action only.
        if chrome_actions.contains(&"chrome_javascript") {
            props.insert(
                "code".into(),
                json!({ "type": "string", "description": "For chrome_javascript." }),
            );
        }
    }

    let schema = json!({
        "type": "object",
        "required": ["action"],
        "properties": Value::Object(props)
    });

    tool_def("deskuse", &description, schema, false, true)
}

/// Upper bound `fs_search` applies to `max_results` (see `winuse_sys::fs_search`).
pub(super) const FS_SEARCH_MAX_RESULTS_CAP: usize = 500;

/// Number of matches `fs_search` returns when the call gives no `max_results`: the configured
/// `system_tools.max_search_results`, within the bounds the search applies anyway. The schema
/// advertises this same number, so what the model is told is what it gets.
pub(super) fn fs_search_default_max_results(cfg: &AppConfig) -> usize {
    cfg.system_tools
        .max_search_results
        .clamp(1, FS_SEARCH_MAX_RESULTS_CAP)
}

pub(super) fn build_tool_definitions(cfg: &AppConfig) -> Vec<Value> {
    if cfg.compact_tool_mode {
        return vec![winuse_super_tool_def(cfg)];
    }

    let mut defs = vec![
        winuse_super_tool_def(cfg),
        // 20 GUI Computer Use tools
        tool_def("desktop_status", "Inspect DeskUse engine state, isolation backends, monitor topology, capture timings, and recent actions.", json!({"type":"object","properties":{"recent_limit":{"type":"integer","minimum":1,"maximum":STATUS_RECENT_ACTIONS_MAX,"default":STATUS_RECENT_ACTIONS_DEFAULT,"description":"How many of the most recent actions to return."}}}), true, false),
        tool_def("desktop_list_windows", "List visible top-level windows with hwnd, title, process name, bounding rect, and responsiveness.", json!({"type":"object","properties":{"filter":{"type":"string","description":"Optional case-insensitive substring: only windows whose title or process name contains it are listed."}}}), true, false),
        tool_def("desktop_observe", "Screen/window capture (including popup/dropdown overlays) + UIA controls + optional offline WinRT OCR + PII redaction + Set-of-Mark numbered screenshot. Captures the whole monitor selected by monitor_index unless hwnd is given or a window is pinned with lock_target; target_window only brings that window to the foreground before the capture. The list of controls says which box is checked (true, false, 'partly'), which radio button, tab or entry is selected, and which branch or section is open.", json!({"type":"object","properties":{"hwnd":{"type":"integer","description":"Capture only this window."},"target_window":{"type":"string","description":"Window title or process name substring to bring to the foreground before capturing. The screenshot still covers the whole monitor (monitor_index), not just that window."},"monitor_index":{"type":"integer","default":0,"description":"Monitor to capture when no hwnd is given (see desktop_status for the monitor list)."},"include_som":{"type":"boolean","default":true},"include_ocr":{"type":"boolean","description":include_ocr_description(cfg)},"draw_grid":{"type":"boolean","default":false},"background":{"type":"boolean","default":false,"description":"With hwnd or target_window: a picture of that window where it is, without bringing it to the front, also when others lie over it."}},"additionalProperties":false}), true, false),
        tool_def("desktop_find", "List the controls of a window that say something, the best fit first, without touching anything: type, name, value, place, and its state as in observe. Also finds text that is only in the pixels.", takes(&[target_args(), window_args()], &["find"]), true, false),
        tool_def("desktop_read", "Read the text of a window (a page, a document, the output of a terminal; of a form what all its fields and buttons say, with an open dialog before them), of one control, or of what is selected, also what is scrolled out of sight. PII-redacted.", takes(&[target_args(), window_args(), json!({
            "selection": { "type": "boolean", "default": false, "description": "Only what is selected in the control with the keyboard focus." },
            "offset": { "type": "integer", "description": "Where to begin; a negative number counts from the end. A terminal is read from its end by default." },
            "max_chars": { "type": "integer", "default": 8000, "maximum": 40000 }
        }), background_arg()], &[]), true, false),
        tool_def("desktop_zoom", "A small part of the screen, enlarged, for what is too small to read in a screenshot. x and y of the next call can be given in the pixels of this picture.", takes(&[json!({
            "region": { "type": "array", "items": { "type": "number" }, "description": "[left, top, right, bottom] in the pixels of the last picture." }
        }), target_args(), window_args(), background_arg()], &[]), true, false),
        tool_def("desktop_click", "Click a control by what it says (find), an entry of a menu by the way to it (menu), a control by its SoM element_id, or a point at screenshot coordinates (x, y). Verifies target_window foreground focus and returns a fresh post-action screenshot by default.", takes(&[target_args(), window_args(), json!({
            "menu": { "type": "string", "description": "Instead of find: the way to an entry in the menus of the window, e.g. 'File > Export as PDF'. Most menus need not be open for that, and it works with background. A way that ends at a menu tells what is in it. When a name has '>' in it: a list of the names." },
            "button": { "type": "string", "enum": ["left", "right", "middle"], "default": "left" },
            "clicks": { "type": "integer", "minimum": 1, "maximum": 3, "default": 1 },
            "hold_ms": hold_arg(),
            "prefer_cursorless": { "type": "boolean", "default": true }
        }), modifier_args(), background_arg(), answer_args()], &[]), false, false),
        tool_def("desktop_move", "Rest the mouse pointer on something without clicking, for menus and hints that open by themselves. Returns a fresh post-action screenshot by default.", takes(&[target_args(), window_args(), answer_args()], &[]), false, false),
        tool_def("desktop_type", "Type Unicode text (CJK/English/Emoji) into a field named with find, an element_id, an optional (x, y) point, or the focused input. In a drop-down list the entry that says the text is chosen. A date is written as 2026-12-24, a time as 18:05, both as 2026-12-24T18:05. Verifies target_window focus and returns a fresh post-action screenshot by default.", takes(&[json!({
            "text": { "type": "string" },
            "clear_first": { "type": "boolean", "default": false, "description": "Replace what is in the field. Otherwise the text is added at the end." },
            "press_enter": { "type": "boolean", "default": false },
            "prefer_cursorless": { "type": "boolean", "default": true }
        }), target_args(), window_args(), background_arg(), answer_args()], &["text"]), false, false),
        tool_def("desktop_hotkey", "Send a keyboard shortcut chord (e.g. ['ctrl','f'], ['ctrl','c'], ['enter']), once, several times or held. Verifies target_window focus and returns a fresh post-action screenshot by default.", takes(&[json!({
            "keys": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
            "repeat": { "type": "integer", "minimum": 1, "maximum": REPEAT_MAX, "default": 1 },
            "hold_ms": hold_arg()
        }), window_args(), background_arg(), answer_args()], &["keys"]), false, false),
        tool_def("desktop_scroll", "Scroll an element via UIA ScrollPattern or mouse wheel at (x, y), or with find until something is in view. Returns a fresh post-action screenshot by default.", takes(&[json!({
            "direction": { "type": "string", "enum": ["up", "down", "left", "right"], "default": "down" },
            "amount": { "type": "integer", "minimum": 1, "maximum": 20, "default": 4, "description": "Notches of the wheel. Not needed with find." }
        }), target_args(), window_args(), modifier_args(), background_arg(), answer_args(), json!({
            "find": { "type": "string", "description": "Scroll until this is in view, instead of by an amount." }
        })], &[]), false, false),
        tool_def("desktop_drag", "Drag smoothly from one place to another: screenshot coordinates (start_x, start_y) and (end_x, end_y), or controls named with start_find and end_find. Yields on physical user input and returns a fresh post-action screenshot.", takes(&[json!({
            "via": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "Points to pass on the way, [[x, y], ...]." },
            "observation_id": { "type": "string" },
            "button": { "type": "string", "enum": ["left", "right", "middle"], "default": "left" },
            "duration_ms": { "type": "integer", "minimum": DRAG_DURATION_MS_MIN, "maximum": DRAG_DURATION_MS_MAX, "default": DRAG_DURATION_MS_DEFAULT, "description": "Drag duration in ms; values outside the range are clamped." }
        }), ends_of_a_drag(), window_args(), modifier_args(), answer_args()], &[]), false, false),
        tool_def("desktop_window_control", "Control a window by hwnd or target_window: focus, minimize, maximize, restore, close, move_resize, put it into a half or a quarter of the screen, in the middle or on the next monitor, lock_target, unlock_target.", json!({"type":"object","properties":{"hwnd":{"type":"integer"},"target_window":{"type":"string"},"action":{"type":"string","enum":window_actions()},"x":{"type":"integer"},"y":{"type":"integer"},"width":{"type":"integer"},"height":{"type":"integer"},"return_screenshot":{"type":"boolean"},"wait_after_ms":{"type":"integer"},"reason":{"type":"string"}},"required":["action"],"additionalProperties":false}), false, false),
        tool_def("desktop_launch_app", "Launch a Windows app (MSIX-safe de-elevated launch via explorer.exe when needed) or open an https:// URL. Waits for its window and returns it with a screenshot.", takes(&[json!({
            "target": { "type": "string" },
            "args": { "type": "array", "items": { "type": "string" } },
            "timeout_ms": { "type": "integer", "default": 5000, "maximum": 30000, "description": "How long to wait for the window; 0 returns at once." },
            "background": { "type": "boolean", "default": false, "description": "Its window opens behind the person's own, and they keep the focus." }
        }), answer_args()], &["target"]), false, false),
        tool_def("desktop_clipboard", "Read the Windows clipboard (text PII-redacted, the names of copied files, or a copied picture), or put text or files there. Files that are pasted into a chat or a mail become attachments.", json!({"type":"object","properties":{"action":{"type":"string","enum":["read","write"]},"text":{"type":"string"},"paths":{"type":"array","items":{"type":"string"},"description":"Absolute paths of files, instead of text."},"reason":{"type":"string"}},"required":["action"],"additionalProperties":false}), false, false),
        tool_def("desktop_wait", "Wait until something is there (find), until a window is open (wait_for_window_title), until a file is complete (path), until the screen changes or is at rest (until), or for a fixed time (ms). With gone, until it is no longer there. Ends with TIMEOUT when it does not happen.", takes(&[target_args(), window_args(), json!({
            "wait_for_window_title": { "type": "string" },
            "path": { "type": "string", "description": "Absolute path of a file; its name may contain *." },
            "until": { "type": "string", "enum": ["change", "rest"] },
            "gone": { "type": "boolean", "default": false },
            "ms": { "type": "integer", "description": "A fixed time (default 800, at most 15000). With until='rest': how long nothing may change (default 600)." },
            "timeout_ms": { "type": "integer", "default": 8000, "maximum": 30000 },
            "return_screenshot": { "type": "boolean", "description": "Default true, false for a fixed time or a file." }
        }), background_arg()], &[]), true, false),
        tool_def("desktop_point", "Show the person at the PC where something is: the drawn pointer goes there and a frame marks it, with a few words if text is given. Nothing is clicked or moved.", takes(&[target_args(), window_args(), json!({
            "text": { "type": "string", "description": "What to say about it, a few words." },
            "seconds": { "type": "integer", "minimum": 1, "maximum": 30, "default": 8 }
        })], &[]), true, false),
        tool_def("desktop_notify", "Show the person at the PC one short line in the status pill, for example how far a longer task is.", takes(&[json!({
            "text": { "type": "string", "description": "One line, at most 90 characters are shown." },
            "level": { "type": "string", "enum": ["info", "success", "attention"], "default": "info" }
        })], &["text"]), false, false),
        tool_def("desktop_switch_mode", "Switch isolation mode between host, vdesktop, sandbox, and hyperv. A high-risk action: with strict approvals the person is asked every time. sandbox and hyperv are refused (POLICY_DENIED) unless the person configured a guest agent on another machine in config.json.", json!({"type":"object","properties":{"mode":{"type":"string","enum":["host","vdesktop","sandbox","hyperv"]},"reason":{"type":"string"}},"required":["mode"],"additionalProperties":false}), false, false),
        // Not read-only: the call starts a human takeover, which refuses every further action
        // until the person resumes and ends session grants.
        tool_def("desktop_request_human", "Pause automation and hand control to the human user (for CAPTCHAs, passwords, 2FA, or payments). This starts a human takeover (a state change, not a read): the server refuses AI actions until the user resumes AI control.", json!({"type":"object","properties":{"prompt":{"type":"string","description":"What the user needs to do; it is shown on their screen. Optional: a generic prompt is used when omitted."},"timeout_ms":{"type":"integer","default":0,"maximum":600000,"description":"Wait this long for the user to give control back; the answer is then RESUMED."}},"additionalProperties":false}), false, false),
    ];

    if cfg.system_tools.enable_shell {
        defs.extend([
            tool_def("shell_start", "Run a UTF-8 PowerShell or CMD command under local security policy. Long commands stay alive in background and return a session_id.", json!({"type":"object","properties":{"command":{"type":"string"},"shell":{"type":"string","enum":["powershell","pwsh","cmd"],"default":"powershell"},"interactive":{"type":"boolean","default":false},"cwd":{"type":"string"},"timeout_ms":{"type":"integer","default":30000},"reason":{"type":"string"}},"required":["command"],"additionalProperties":false}), false, true),
            tool_def("shell_read", "Read paginated output from an active or completed background shell session.", json!({"type":"object","properties":{"session_id":{"type":"string"},"offset":{"type":"integer","default":0},"length":{"type":"integer","default":16384}},"required":["session_id"],"additionalProperties":false}), true, false),
            tool_def("shell_input", "Write text to stdin of a running shell session.", json!({"type":"object","properties":{"session_id":{"type":"string"},"input":{"type":"string"}},"required":["session_id","input"],"additionalProperties":false}), false, false),
            tool_def("shell_kill", "Terminate a shell session tree by session_id, or omit session_id to list all active sessions.", json!({"type":"object","properties":{"session_id":{"type":"string"}},"additionalProperties":false}), false, true),
            tool_def("sys_list_processes", "List running Windows processes with PID and memory usage (optional name substring filter).", json!({"type":"object","properties":{"filter":{"type":"string"},"limit":{"type":"integer","default":80}},"additionalProperties":false}), true, false),
        ]);
    }

    if cfg.system_tools.enable_filesystem {
        defs.extend([
            tool_def("fs_list", "List directory tree respecting .gitignore with depth and entry limits.", json!({"type":"object","properties":{"path":{"type":"string"},"max_depth":{"type":"integer","default":3},"show_hidden":{"type":"boolean","default":false},"max_entries":{"type":"integer","default":200}},"required":["path"],"additionalProperties":false}), true, false),
            tool_def("fs_read", "Read a file with line numbers; pass negative offset_line (e.g. -50) for tail-style reading.", json!({"type":"object","properties":{"path":{"type":"string"},"offset_line":{"type":"integer","default":1},"limit_lines":{"type":"integer","default":300}},"required":["path"],"additionalProperties":false}), true, false),
            tool_def("fs_write", "Atomically write or append UTF-8 text to a file (protected Windows system paths are blocked).", json!({"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"},"append":{"type":"boolean","default":false},"reason":{"type":"string"}},"required":["path","content"],"additionalProperties":false}), false, true),
            tool_def("fs_edit", "Surgical exact-match text replacement in a file with unified diff preview.", json!({"type":"object","properties":{"path":{"type":"string"},"old_text":{"type":"string"},"new_text":{"type":"string"},"replace_all":{"type":"boolean","default":false},"reason":{"type":"string"}},"required":["path","old_text","new_text"],"additionalProperties":false}), false, true),
            tool_def("fs_search", "Recursive file/code search respecting .gitignore.", json!({"type":"object","properties":{"path":{"type":"string"},"pattern":{"type":"string"},"file_glob":{"type":"string"},"is_regex":{"type":"boolean","default":false},"case_insensitive":{"type":"boolean","default":true},"max_results":{"type":"integer","minimum":1,"maximum":FS_SEARCH_MAX_RESULTS_CAP,"default":fs_search_default_max_results(cfg)}},"required":["path","pattern"],"additionalProperties":false}), true, false),
        ]);
    }

    if cfg.system_tools.enable_documents {
        defs.extend([
            tool_def("doc_excel_read", "Natively read/filter Excel workbooks (.xlsx/.xls/.xlsm/.ods) without opening Excel.", json!({"type":"object","properties":{"path":{"type":"string"},"sheet":{"type":"string"},"max_rows":{"type":"integer","default":100},"filter_contains":{"type":"string"}},"required":["path"],"additionalProperties":false}), true, false),
            tool_def("doc_excel_write", "Natively create a formatted .xlsx workbook with bold headers and auto-fit columns.", json!({"type":"object","properties":{"path":{"type":"string"},"sheet_name":{"type":"string","default":"Sheet1"},"headers":{"type":"array","items":{"type":"string"}},"rows":{"type":"array","items":{"type":"array","items":{"type":"string"}}}},"required":["path","rows"],"additionalProperties":false}), false, true),
            tool_def("doc_word_read", "Extract paragraphs natively from a .docx Word document.", json!({"type":"object","properties":{"path":{"type":"string"},"max_chars":{"type":"integer","default":40000}},"required":["path"],"additionalProperties":false}), true, false),
            tool_def("doc_word_write", "Create a valid OpenXML .docx document natively.", json!({"type":"object","properties":{"path":{"type":"string"},"title":{"type":"string"},"paragraphs":{"type":"array","items":{"type":"string"}}},"required":["path","paragraphs"],"additionalProperties":false}), false, true),
            tool_def("doc_pdf_read", "Extract page count and text natively from a PDF file.", json!({"type":"object","properties":{"path":{"type":"string"},"start_page":{"type":"integer","default":1},"end_page":{"type":"integer"},"max_chars":{"type":"integer","default":40000}},"required":["path"],"additionalProperties":false}), true, false),
            tool_def("doc_csv_query", "Parse and filter CSV files natively by column and keyword.", json!({"type":"object","properties":{"path":{"type":"string"},"filter_column":{"type":"string"},"filter_contains":{"type":"string"},"limit":{"type":"integer","default":100}},"required":["path"],"additionalProperties":false}), true, false),
        ]);
    }

    if cfg.system_tools.enable_browser {
        defs.extend([
            tool_def("browser_list_tabs", "List open tabs in the user's running Chrome session (via CDP on configured port).", json!({"type":"object","properties":{"filter":{"type":"string","description":"Optional case-insensitive substring: only tabs whose title or URL contains it are listed."}}}), true, false),
            tool_def("browser_navigate", "Navigate an existing Chrome tab or open a new tab via CDP.", json!({"type":"object","properties":{"url":{"type":"string"},"tab_id":{"type":"string"},"new_tab":{"type":"boolean","default":false},"reason":{"type":"string"}},"required":["url"],"additionalProperties":false}), false, false),
            tool_def("browser_dom_snapshot", "Read structured DOM text and interactive elements directly from a signed-in Chrome tab without pixels.", json!({"type":"object","properties":{"tab_id":{"type":"string"},"max_chars":{"type":"integer","default":12000}},"additionalProperties":false}), true, false),
            tool_def("browser_scrape", "Browserless HTTP webpage scraper extracting clean title, readable text, and links.", json!({"type":"object","properties":{"url":{"type":"string"},"max_chars":{"type":"integer","default":16000}},"required":["url"],"additionalProperties":false}), true, false),
        ]);
    }

    if cfg.system_tools.enable_chrome_extension {
        // The debugging-port tools stay, but the model should not pick them for the person's
        // own Chrome.
        for d in defs.iter_mut() {
            if matches!(
                d["name"].as_str(),
                Some("browser_list_tabs" | "browser_navigate" | "browser_dom_snapshot")
            ) {
                let text = format!(
                    "{} Only for a separate Chrome started with --remote-debugging-port; for the person's own Chrome use the chrome_* tools.",
                    d["description"].as_str().unwrap_or("")
                );
                d["description"] = json!(text);
            }
        }
        defs.extend(chrome_ext::chrome_tool_definitions(cfg));
    }

    defs
}

/// Recursively strip `additionalProperties` and ensure no object schema has empty `properties`
/// so both compact (`winuse`) and `--full-tools` definitions pass Gemini's strict JSON Schema validator.
pub(super) fn sanitize_schema_for_gemini(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.remove("additionalProperties");
            if map.get("type").and_then(|t| t.as_str()) == Some("object") {
                let is_empty = map
                    .get("properties")
                    .and_then(|p| p.as_object())
                    .map(|o| o.is_empty())
                    .unwrap_or(true);
                if is_empty {
                    map.insert(
                        "properties".into(),
                        json!({
                            "reason": {
                                "type": "string",
                                "description": "Optional brief reason for this call."
                            }
                        }),
                    );
                }
            }
            for child in map.values_mut() {
                sanitize_schema_for_gemini(child);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                sanitize_schema_for_gemini(child);
            }
        }
        _ => {}
    }
}

pub(super) fn tool_def(
    name: &str,
    description: &str,
    mut schema: Value,
    read_only: bool,
    destructive: bool,
) -> Value {
    sanitize_schema_for_gemini(&mut schema);
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
            "idempotentHint": read_only,
            "openWorldHint": !read_only
        }
    })
}
