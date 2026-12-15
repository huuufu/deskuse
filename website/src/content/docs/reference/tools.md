---
title: "Tool reference: deskuse actions and the full tool list"
description: "Every action of the unified deskuse tool and all 35 tools shown with --full-tools: parameters, defaults, policy level and result format."
sidebar:
  label: Tools
  order: 10
---

By default DeskUse offers your AI client one MCP tool, `deskuse`, whose `action` parameter selects one of 36 operations; started with `--full-tools`, it lists 35 tools: `deskuse` plus 34 fine-grained tools.

This page documents version 2.1.1 and was checked against its source code. It describes each tool in its own words; the exact descriptions the server sends to the model are printed by [`deskuse tools`](./cli.md#tools). What each policy level means, and when a level asks for approval, is on the [policy reference](./policy.md). Error codes are explained on [Error codes](./error-codes.md).

## One tool or 35

| Mode | How you select it | `tools/list` returns |
| --- | --- | --- |
| Compact (default) | `"compact_tool_mode": true` in `config.json` (the default) | 1 tool: `deskuse` |
| Full | `deskuse serve --full-tools` for one run, or `"compact_tool_mode": false` | 35 tools: `deskuse`, 14 `desktop_*`, 5 shell and process, 5 `fs_*`, 6 `doc_*`, 4 `browser_*` |

- **The list is the same for every client and transport.** The server builds one tool list at startup from the configuration. stdio and HTTP clients, and every remote client, see the same list for the same `config.json`.
- **Compact mode hides names; it does not disable them.** In compact mode the 34 fine-grained names are absent from `tools/list`, but a `tools/call` that names one of them (for example `desktop_click`) is still dispatched and runs. Only the list differs between the modes.
- **The `deskuse` definition is identical in both modes.** In full mode `deskuse` is listed first, followed by the 34 fine-grained tools.
- **Two operations exist only inside `deskuse`:** `focus_window` and `batch`. There are no standalone tools with those names.
- **Group switches.** Four keys under `system_tools` in `config.json` remove a group from the full list and from the `action` values that `deskuse` advertises: `enable_shell` (5 tools), `enable_filesystem` (5), `enable_documents` (6), `enable_browser` (4). All are `true` by default. A call into a disabled group fails with `POLICY_DENIED: tool group '<group>' is disabled in config.json`. Exception: `sys_list_processes` has no such check and still runs when called by name with `enable_shell` set to `false`.
- **Chrome extension.** A fifth key, `enable_chrome_extension`, is `false` until [`deskuse chrome-install`](./cli.md#chrome-install-chrome-uninstall-chrome-status) sets it. It adds the `chrome_*` actions to `deskuse` and, in full mode, 17 `chrome_*` tools. `chrome_javascript` is an 18th that exists only with `system_tools.chrome_allow_javascript`, and `chrome_upload` is dropped when `enable_filesystem` is off. This page does not describe them; see the [Chrome extension guide](../guides/chrome-extension.md).
- The `tools` command prints the list for the loaded configuration; it has no `--full-tools` flag (see [`tools`](./cli.md#tools)).
- The server offers no MCP resources or prompts: `resources/list` and `prompts/list` return empty lists. The `initialize` result still advertises the `resources` and `prompts` capabilities (with `listChanged: false`), so a client may show empty sections for them.

### All tools at a glance

Policy level: L0 read-only, L1 low risk, L2 medium risk, L3 high risk (asks only with strict approvals), L4 always denied. Approvals are off by default (`autonomous_mode: true`), so L3 actions run without asking unless you start the server with `--strict-approvals`. A range such as "L1 to L4" means the policy engine decides per call. Details: [policy reference](./policy.md).

| Tool | `deskuse` action | Purpose | Policy level |
| --- | --- | --- | --- |
| [`deskuse`](#deskuse) | n/a | Runs any action below | per action |
| [`desktop_status`](#desktop_status) | `status` | Engine state, monitors, recent actions | L0 |
| [`desktop_list_windows`](#desktop_list_windows) | `list_windows` | List visible top-level windows | L0 |
| [`desktop_observe`](#desktop_observe) | `observe` | Screenshot with numbered elements | L0 |
| [`desktop_click`](#desktop_click) | `click` | Click an element or a point | L1 to L4 |
| [`desktop_type`](#desktop_type) | `type` | Type text | L1 to L4 |
| [`desktop_hotkey`](#desktop_hotkey) | `hotkey` | Press a key combination | L1 to L4 |
| [`desktop_scroll`](#desktop_scroll) | `scroll` | Scroll an element or a point | L1 (L4 for sensitive windows) |
| [`desktop_drag`](#desktop_drag) | `drag` | Drag between two points | L2 to L4 |
| [`desktop_window_control`](#desktop_window_control) | `window_control` | Focus, minimize, close, move, lock a window | L1; `close` L3; sensitive windows L4 |
| [`desktop_launch_app`](#desktop_launch_app) | `launch_app` | Start an app or open a URL | L1 to L4 |
| [`desktop_clipboard`](#desktop_clipboard) | `clipboard` | Read or write clipboard text | read L0; write L1 or L4 |
| [`desktop_wait`](#desktop_wait) | `wait` | Wait, or wait for a window title | L0 |
| [`desktop_switch_mode`](#desktop_switch_mode) | `switch_mode` | Change the isolation mode | L3; `sandbox` and `hyperv` denied unless configured |
| [`desktop_request_human`](#desktop_request_human) | `request_human` | Hand control to the person | L0 |
| [`shell_start`](#shell_start) | `shell_start` | Run a PowerShell or cmd command | L2 to L4 |
| [`shell_read`](#shell_read) | `shell_read` | Read a shell session's output | L0 |
| [`shell_input`](#shell_input) | `shell_input` | Write to a shell session's stdin | L2 to L4 |
| [`shell_kill`](#shell_kill) | `shell_kill` | End a shell session, or list sessions | L2; listing L0 |
| [`sys_list_processes`](#sys_list_processes) | `sys_list_processes` | List running processes | L0 |
| [`fs_list`](#fs_list) | `fs_list` | List a directory tree | L0 (no policy check) |
| [`fs_read`](#fs_read) | `fs_read` | Read a text file | L0 or L4 |
| [`fs_write`](#fs_write) | `fs_write` | Write or append a text file | L2 or L4 |
| [`fs_edit`](#fs_edit) | `fs_edit` | Replace exact text in a file | L2 or L4 |
| [`fs_search`](#fs_search) | `fs_search` | Search file contents | L0 or L4 |
| [`doc_excel_read`](#doc_excel_read) | `doc_excel_read` | Read a spreadsheet | L0 or L4 |
| [`doc_excel_write`](#doc_excel_write) | `doc_excel_write` | Create a new .xlsx file | L2 or L4 |
| [`doc_word_read`](#doc_word_read) | `doc_word_read` | Read a .docx file | L0 or L4 |
| [`doc_word_write`](#doc_word_write) | `doc_word_write` | Create a new .docx file | L2 or L4 |
| [`doc_pdf_read`](#doc_pdf_read) | `doc_pdf_read` | Extract text from a PDF | L0 or L4 |
| [`doc_csv_query`](#doc_csv_query) | `doc_csv_query` | Read and filter a CSV file | L0 or L4 |
| [`browser_list_tabs`](#browser_list_tabs) | `browser_list_tabs` | List tabs of a Chrome with a debugging port | L0 |
| [`browser_navigate`](#browser_navigate) | `browser_navigate` | Navigate a Chrome tab | L1 to L4 |
| [`browser_dom_snapshot`](#browser_dom_snapshot) | `browser_dom_snapshot` | Read page text and controls from a Chrome tab | L0 |
| [`browser_scrape`](#browser_scrape) | `browser_scrape` | Fetch a web page over HTTP without a browser | L0 |

## Calling `deskuse`

### `deskuse`

Runs one operation, selected by `action`, with the parameters of the tool that implements it.

- **Annotations:** `readOnlyHint` false, `destructiveHint` true, `idempotentHint` false, `openWorldHint` true.
- **Description:** besides the rules for GUI calls, the description sent to the model says which approval mode the server runs in: approval prompts off (the default), or strict approvals, where a high-risk call waits for the person and `APPROVAL_DENIED` or `APPROVAL_TIMEOUT` means it was not approved.
- **Required:** `action`. The schema marks every other parameter optional; what an action needs is checked when it runs (`INVALID_PARAMS` if missing).
- **Where the arguments go:** at the top level of `arguments`, or inside a `params` object. Both are merged; a key in `params` wins over the same key at the top level.
- **Renamed parameters:** `window_control` takes its operation in `window_action`, and `clipboard` takes `clipboard_action`, because `action` is already used. The fine-grained tools [`desktop_window_control`](#desktop_window_control) and [`desktop_clipboard`](#desktop_clipboard) call the same parameter `action`.
- **Everything else** is passed unchanged to the routed tool. The parameter tables under each tool below apply.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `action` | string | yes | | The operation; see the action table below. |
| `params` | object | no | | Optional container for the other arguments (not in the schema; accepted by the server). |
| `steps` | array of objects | no | | Only for `action: "batch"`; see [`batch`](#batch). |
| `window_action` | string: `focus`, `minimize`, `maximize`, `restore`, `close`, `move_resize`, `lock_target`, `unlock_target` | for `window_control` | | Passed to `desktop_window_control` as its `action`. |
| `clipboard_action` | string: `read`, `write` | no | `write` if `text` is given, else `read` | Passed to `desktop_clipboard` as its `action`. |
| all other parameters | | | | As documented for the routed tool. |

The `deskuse` schema advertises defaults for some shared parameters (`button` `left`, `clicks` 1, `prefer_cursorless` true, `clear_first` false, `press_enter` false, `direction` `down`, `amount` 4, `duration_ms` 280, `monitor_index` 0, `include_som` true, `draw_grid` false, `wait_after_ms` 180, `ms` 800, `shell` `powershell`, `interactive` false, `recent_limit` 12) and the ranges `clicks` 1 to 3, `amount` 1 to 20, `duration_ms` 60 to 3000 and `recent_limit` 1 to 50. They match the routed tools.

Example (`tools/call` parameters):

```json
{ "name": "deskuse", "arguments": { "action": "observe", "target_window": "Notepad" } }
```

The same call with the arguments in `params`:

```json
{ "name": "deskuse", "arguments": { "action": "observe", "params": { "target_window": "Notepad" } } }
```

#### Actions and accepted aliases

The schema's `action` list contains only the names in the first column (the shell, file, document and browser names only while their group is enabled). The aliases are accepted but not advertised. Alias matching is case-sensitive, except `batch`, `focus_window` and `focus`, which are matched case-insensitively. A value that is not in the table is passed through as a tool name; an unknown name returns `INVALID_PARAMS`.

| `action` | Aliases also accepted | Runs |
| --- | --- | --- |
| `observe` | `screenshot`, `screen`, `desktop_observe` | [`desktop_observe`](#desktop_observe) |
| `list_windows` | `windows`, `desktop_list_windows` | [`desktop_list_windows`](#desktop_list_windows) |
| `focus_window` | `focus` | built-in, see [`focus_window`](#focus_window) |
| `click` | `desktop_click` | [`desktop_click`](#desktop_click) |
| `type` | `input`, `type_text`, `desktop_type` | [`desktop_type`](#desktop_type) |
| `hotkey` | `key`, `keys`, `press`, `desktop_hotkey` | [`desktop_hotkey`](#desktop_hotkey) |
| `scroll` | `desktop_scroll` | [`desktop_scroll`](#desktop_scroll) |
| `drag` | `desktop_drag` | [`desktop_drag`](#desktop_drag) |
| `window_control` | `window`, `desktop_window_control` | [`desktop_window_control`](#desktop_window_control) |
| `launch_app` | `launch`, `open_app`, `desktop_launch_app` | [`desktop_launch_app`](#desktop_launch_app) |
| `clipboard` | `desktop_clipboard` | [`desktop_clipboard`](#desktop_clipboard) |
| `wait` | `sleep`, `desktop_wait` | [`desktop_wait`](#desktop_wait) |
| `batch` | | built-in, see [`batch`](#batch) |
| `status` | `desktop_status` | [`desktop_status`](#desktop_status) |
| `switch_mode` | `desktop_switch_mode` | [`desktop_switch_mode`](#desktop_switch_mode) |
| `request_human` | `desktop_request_human` | [`desktop_request_human`](#desktop_request_human) |
| `shell_start` | `shell`, `run`, `cmd`, `powershell` | [`shell_start`](#shell_start) |
| `shell_read`, `shell_input`, `shell_kill` | | the tool of the same name |
| `sys_list_processes` | `list_processes`, `processes` | [`sys_list_processes`](#sys_list_processes) |
| `fs_list`, `fs_read`, `fs_write`, `fs_edit`, `fs_search` | | the tool of the same name |
| `doc_excel_read`, `doc_excel_write`, `doc_word_read`, `doc_word_write`, `doc_pdf_read`, `doc_csv_query` | | the tool of the same name |
| `browser_list_tabs`, `browser_navigate`, `browser_dom_snapshot`, `browser_scrape` | | the tool of the same name |

### `focus_window`

Brings one window to the foreground and checks that it got there. Available only as a `deskuse` action (alias `focus`).

- **Policy level:** L1. Denied (`POLICY_DENIED`) for sensitive windows and for the server's own windows, console, sign-in page, consent and error pages, approval dialog and, in HTTP mode, the server's terminal.
- **Screenshot after the action:** yes by default.
- **Notable errors:** `INVALID_PARAMS` (neither parameter given), `FOCUS_FAILED`, `AMBIGUOUS`, `WINDOW_NOT_FOUND`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `target_window` | string | one of the two | | Title or process-name substring; must match exactly one visible window. Checked first. |
| `hwnd` | integer | one of the two | | Win32 window handle. |
| `return_screenshot` | boolean | no | `true` | Attach a screenshot after focusing. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot (0 to 3000). |
| `draw_grid` | boolean | no | `false` | Draw a coordinate grid on that screenshot. |

```json
{ "name": "deskuse", "arguments": { "action": "focus_window", "target_window": "Notepad" } }
```

### `batch`

Runs 1 to 25 steps in order in one call and returns one screenshot at the end. Available only as a `deskuse` action.

- **Policy level:** each step is checked like a single call; the batch itself is logged as L2.
- **Steps:** each step is an object with its own `action` (any action except `batch`; aliases work) and that action's parameters. Every step is dispatched through `deskuse`, so `window_action` and `clipboard_action` apply inside steps too.
- **Default target:** a `target_window` or `hwnd` given next to `steps` is copied into every step that has neither.
- **Screenshots:** steps do not return screenshots; one screenshot is attached after the last step (`return_screenshot` and `wait_after_ms` next to `steps` control it).
- **Stop checks:** the emergency stop, human takeover and human-yield state are checked before every step.
- **On failure** the batch stops at the failing step and returns `isError: true` with the step log; see [Batch failures](./error-codes.md#batch-failures). Steps already done are not undone.
- **Notable errors:** `INVALID_PARAMS` (`steps` missing, empty, longer than 25, or a nested `batch`).
- **Schema note:** the advertised step schema lists a subset of parameters (it has no `url`, `pattern`, `mode`, `prompt`, `offset`, `length`, `filter` or `limit`, for example). The server passes every key of a step through, but a client that validates arguments against the schema may reject the others.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `steps` | array of objects | yes | | 1 to 25 steps, each with a required `action`. |
| `target_window` | string | no | | Default target for steps without `target_window` or `hwnd`. |
| `hwnd` | integer | no | | Default window handle for steps without `target_window` or `hwnd`. |
| `return_screenshot` | boolean | no | `true` | Attach a screenshot after the batch. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot (0 to 3000). |

Success result (text item, inside the untrusted-content marker): `ok` true, `completed_steps`, `steps` (per step: `step`, `action`, `ok`, `summary`, and `output` with up to 500 characters of the step's text result).

```json
{ "name": "deskuse", "arguments": { "action": "batch", "target_window": "Notepad", "steps": [ { "action": "hotkey", "keys": ["ctrl", "a"] }, { "action": "type", "text": "Hello" }, { "action": "wait", "ms": 300 } ] } }
```

## Common parameters

These parameters mean the same thing on every tool that accepts them.

| Parameter | Type | Meaning |
| --- | --- | --- |
| `target_window` | string | Case-insensitive substring of a window title or process name. A sensitive window or one of the server's own windows is matched by its process name only. It must match exactly one visible window (none: `FOCUS_FAILED`; several: `AMBIGUOUS`, with up to six candidates and their `hwnd`). Before input, the server brings that window to the foreground and verifies it (two attempts), otherwise `FOCUS_FAILED`. |
| `hwnd` | integer | Exact Win32 window handle, from `list_windows` or an observation. Most tools use it only when `target_window` is not given; `window_control` uses `hwnd` first. Unknown handle: `WINDOW_NOT_FOUND`. |
| `element_id` | integer | Number of an element in an observation (the numbered marks). Valid while the observation is at most 60 seconds old and the live screen still matches; otherwise `STALE_ELEMENT`. Not in the observation: `ELEMENT_NOT_FOUND`. |
| `observation_id` | string | ID returned by `observe` or by any screenshot attached after an action. The server keeps the 24 most recent observations. Without it, the latest observation is used. Unknown or expired: `STALE_OBSERVATION_ID`. |
| `x`, `y`, `start_x`, `start_y`, `end_x`, `end_y` | number | Pixel coordinates in the returned screenshot image, mapped to screen coordinates through the observation named by `observation_id` (or the latest one). With no observation at all they are used as screen pixels. A point that is not on any monitor: `INVALID_PARAMS`. |
| `prefer_cursorless` | boolean | Default `true`. Try UI Automation first (Invoke, Toggle or Select for a single left click on an element; ValuePattern for typing) before moving the real mouse or sending keystrokes. |
| `return_screenshot` | boolean | Attach a screenshot after the action. Default `true` for click, type, hotkey, scroll, drag, focus and batch; see each tool for the others. |
| `wait_after_ms` | integer | Delay before that screenshot. Default 180, limited to 0 to 3000. |
| `reason` | string | Free text recorded in the action log and shown in the approval prompt when strict approvals are on. It does not change the policy decision. |

Before any GUI input (`click`, `type`, `hotkey`, `scroll`, `drag`) the server refuses the call with `USER_CONTROL` if you used the physical mouse or keyboard in the last `control_guard.human_yield_cooldown_ms` (1500 ms by default). See [human control](../concepts/human-control.md).

## Result format

Every `tools/call` returns a JSON-RPC result, also when the tool fails:

```json
{ "content": [ { "type": "text", "text": "..." } ], "isError": false }
```

- **Success:** `content` holds the tool's output. JSON output is pretty-printed into a `text` item.
- **Tool error:** `isError` is `true` and `content` holds one `text` item with pretty-printed JSON `{ "error": "<CODE>", "message": "<CODE>: <detail>", "elapsed_ms": <number> }`. The message is scrubbed like other text results, and any spelling of the untrusted-content marker tags in it is neutralized; it is not wrapped in the marker. Codes: [Error codes](./error-codes.md). A batch failure has a different shape (see [`batch`](#batch)).
- **Observation:** `desktop_observe` returns an `image` item (base64, JPEG unless `capture.image_format` is `PNG`) followed by a `text` item.
- **Screenshot after an action:** when attached, the result has an `image` item and a `text` item whose JSON adds `observation_id`, `image_size`, `capture_rect`, `visual_ms` and `foreground_window` (and `refocused_target_window` when the server had to switch focus) to the tool's own fields `ok`, `method` and `detail`. This screenshot has no numbered elements. It masks sensitive windows, and the password fields of the captured window (or of the foreground window): the server asks UI Automation for them and waits at most 400 ms. Without an answer in time it masks the password fields it saw in the same window during the last 60 seconds; if it saw none, the screenshot is sent without password masks.
- **Untrusted-content marker:** text that comes from the screen or the web is returned inside `<UNTRUSTED_DESKTOP_OBSERVATION>` and `</UNTRUSTED_DESKTOP_OBSERVATION>`: `status`, observations, window lists, clipboard reads, the results of `focus_window`, `click`, `type`, `hotkey`, `scroll`, `drag`, `window_control` (except `lock_target` and `unlock_target`), `launch_app`, `wait` and `batch` (with or without a screenshot), `browser_list_tabs`, `browser_navigate` with `new_tab`, `browser_dom_snapshot` and `browser_scrape`. Inside wrapped text, anything that reads as one of the two tags (any letter case, spacing or separator) has its `<` replaced by `&lt;`. File, document, shell and process results are not wrapped. See [privacy](../concepts/privacy.md).
- **Redaction:** known secret formats in text results are replaced by `[REDACTED:<RULE>]`; titles of sensitive windows are replaced by `[REDACTED_SENSITIVE_WINDOW]`.
- **Stopped states:** during an emergency stop, a human takeover or a human-yield pause, every tool except `desktop_status` (action `status`) returns `EMERGENCY_STOPPED`, `HUMAN_TAKEOVER` or `USER_CONTROL`.
- **Serialization:** GUI tools (`observe`, `click`, `type`, `hotkey`, `scroll`, `drag`, `window_control`, `launch_app`, `clipboard`, `focus_window`, `batch`) and `switch_mode` run one at a time across all clients. In stdio mode the server goes further and answers one request at a time, so a call that waits holds up every later call: see [Limits of stdio mode](../clients/index.md#limits-of-stdio-mode).

## Desktop tools

### `desktop_status`

Returns the engine state and recent activity. It is the only tool that works while the AI is stopped.

- **`deskuse` action:** `status`
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** JSON with `runtime` (`state`, `isolation_mode`, `locked_hwnd`, `public_url`, `tunnel_provider`, `tunnel`, `has_observation`, `latest_observation_ms`, `total_actions`, `user_yield_reason`, `recent_actions`), `isolation`, `monitors`, `tools_count`, `autonomous_mode`, `compact_tool_mode`, `uptime_sec`, inside the untrusted-content marker; `recent_actions` is scrubbed of secrets. The tunnel status `message` is always in English, whatever the UI language. In `isolation.backends`, `sandbox` and `hyperv` are `available: false` unless a guest agent is configured (see [`desktop_switch_mode`](#desktop_switch_mode)).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `recent_limit` | integer, 1 to 50 | no | `12` | How many of the most recent actions `recent_actions` holds. Values outside 1 to 50 are clamped. |

```json
{ "name": "deskuse", "arguments": { "action": "status" } }
```

### `desktop_list_windows`

Lists visible top-level windows.

- **`deskuse` action:** `list_windows`
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** `windows`, each with `hwnd`, `title`, `process_name`, `pid`, `rect` (left, top, right, bottom), `is_foreground`, `is_minimized`, `is_maximized`, `is_responding`. Titles of sensitive windows are `[REDACTED_SENSITIVE_WINDOW]`; other titles are scrubbed of secrets. With a `filter`, the result also has `filter` (as given, trimmed) and `total_windows` (the count before filtering). Wrapped in the untrusted-content marker.
- **Notable errors:** `INVALID_PARAMS` (`'filter' must be a string`, `'filter' is too long (at most 256 characters)`).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `filter` | string, at most 256 characters | no | | Only windows whose title or process name contains this text, ignoring case. Plain text, not a pattern. The filter sees the title as the result shows it (after redaction), so it cannot find text that redaction hides. Empty or only spaces: no filter. |

```json
{ "name": "deskuse", "arguments": { "action": "list_windows", "filter": "notepad" } }
```

### `desktop_observe`

Captures the screen or one window and returns it with numbered marks on the elements found by UI Automation, with Windows OCR as a fallback. How this works: [observation](../concepts/observation.md).

- **`deskuse` action:** `observe` (aliases `screenshot`, `screen`)
- **Policy level:** L0. Denied (`POLICY_DENIED`) when `hwnd` or `target_window` points at a sensitive window or at the server's own windows.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **What is captured:** the window given by `hwnd`; else the window locked with `window_control` `lock_target`; else monitor `monitor_index`. With `target_window`, that window is first brought to the foreground.
- **Result:** an `image` item, then a text item (inside the untrusted-content marker) with `observation_id`, `mode`, `image_size`, `capture_rect`, `active_window`, `redacted_regions`, `ocr_used`, `visual_hint`, `timing_ms`, `elements_count` and `elements`. Each element has `id`, `type`, `bbox` and `center` (image pixels), and when present `name`, `value` (never for password fields), `aid` (automation ID), `src` (when not from UI Automation, for example OCR) and `patterns`.
- **Notable errors:** `WINDOW_NOT_FOUND`, `FOCUS_FAILED`, `AMBIGUOUS`, `POLICY_DENIED`, `INTERNAL` (for example `BitBlt/GetDIBits captured 0 scanlines (screen locked or non-interactive session)`).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `hwnd` | integer | no | | Capture this window (its top-level window). |
| `target_window` | string | no | | Bring this window to the foreground before capturing. The capture still covers the whole monitor, not just this window. |
| `monitor_index` | integer | no | `0` | Monitor to capture (0-based) when no window is given or locked. |
| `include_som` | boolean | no | `true` | Draw the numbered marks. |
| `include_ocr` | boolean | no | automatic | `true` or `false` forces OCR on or off. Omitted: OCR runs when UI Automation finds fewer than `capture.ocr_min_uia_elements` (8) elements and `capture.enable_ocr_fallback` is on; with the fallback off, or `ocr_min_uia_elements` set to 0, it does not run. The description sent to the model states the same rule with the configured numbers. |
| `draw_grid` | boolean | no | `false` | Draw a coordinate grid on the image. |

```json
{ "name": "deskuse", "arguments": { "action": "observe", "target_window": "Notepad", "include_ocr": false } }
```

### `desktop_click`

Clicks an element by its number, or a point in the screenshot.

- **`deskuse` action:** `click`
- **Policy level:** L1; L3 for high-risk processes or element text (for example "Pay", "Delete", "Send"); L4 for sensitive windows, password fields and the rate limit. When both the element in the observation and the element now under the point are known, the stricter decision applies.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Checks before clicking:** human-yield cooldown; focus on the target; the point lies on a monitor; the window under the point is the expected window (not covered by another one); the element still matches (see `element_id`); the window is not one of the server's own.
- **Input:** a single left click on an element tries UI Automation Invoke, Toggle or Select first when `prefer_cursorless` is true; coordinate clicks, right, middle and double clicks use real mouse input.
- **Result:** `ok`, `method`, `detail`, plus a screenshot by default.
- **Notable errors:** `INVALID_PARAMS`, `ELEMENT_NOT_FOUND`, `STALE_ELEMENT`, `STALE_OBSERVATION_ID`, `FOCUS_FAILED`, `AMBIGUOUS`, `WINDOW_NOT_FOUND`, `POLICY_DENIED`, `USER_CONTROL`, `TIMEOUT`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `element_id` | integer | one of `element_id` or `x`+`y` | | Element number from an observation. |
| `x` | number | see above | | Screenshot X coordinate. |
| `y` | number | see above | | Screenshot Y coordinate. |
| `observation_id` | string | no | latest | Observation the element or coordinates refer to. |
| `target_window` | string | no | | Window to focus and verify first. |
| `hwnd` | integer | no | | Window handle to focus and verify first. |
| `button` | string: `left`, `right`, `middle` | no | `left` | Mouse button. |
| `clicks` | integer, 1 to 3 | no | `1` | Number of clicks. |
| `prefer_cursorless` | boolean | no | `true` | Try UI Automation before real input. |
| `return_screenshot` | boolean | no | `true` | Attach a screenshot after the click. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "click", "element_id": 7, "observation_id": "<observation_id>", "target_window": "Notepad" } }
```

### `desktop_type`

Types Unicode text into an element, at a point, or into the focused control.

- **`deskuse` action:** `type` (aliases `input`, `type_text`)
- **Policy level:** L1; L3 for example for terminals and administrator windows, or `press_enter` in a messaging app; L4 for text matching a deny pattern, password fields and sensitive windows. With `x` and `y` the click that focuses the point is checked as well. Also L3 when the call would activate a control whose name or automation ID matches a risk keyword: Enter (`press_enter`, or a line break in `text`) in the control typed into, or a target that is not a text field (or, with no target, such a focused control), which the server may click to focus or which a typed space or line break would press (rule `high_risk_element_key`).
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Where the text goes:** into the element `element_id`; else the server first clicks at `x`, `y`; else into the focused control of the foreground window. Without `target_window` or `hwnd`, typing into a browser window whose title shows an AI chat (Gemini, AI Studio, Claude, ChatGPT) is refused with `FOCUS_FAILED`.
- **Password fields:** the target is checked before typing. With `element_id` or `x`, `y` that is the control at the target point; without them, on the host desktop, the server asks UI Automation which control has the keyboard focus (it waits at most 400 ms). A password field is denied (`POLICY_DENIED`). If the focused control cannot be determined (the probe times out, UI Automation is unavailable or returns an error, or the control's password flag cannot be read), the call fails with `STALE_ELEMENT` and types nothing; observe again or target the field. If UI Automation answers that no control has the keyboard focus, the text is typed unchecked. Hotkeys and clipboard writes are not checked this way, so Ctrl+V into a focused password field is not stopped.
- **Result:** `ok`, `method`, `detail`, plus a screenshot by default.
- **Notable errors:** as for `desktop_click`, and `INVALID_PARAMS` when `text` is missing.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `text` | string | yes | | Text to type. |
| `element_id` | integer | no | | Element to type into. |
| `x` | number | no | | Click here first, then type (needs `y`). |
| `y` | number | no | | See `x`. |
| `observation_id` | string | no | latest | Observation the element or coordinates refer to. |
| `target_window` | string | no | | Window to focus and verify first. |
| `hwnd` | integer | no | | Window handle to focus and verify first. |
| `clear_first` | boolean | no | `false` | Clear the field before typing. |
| `press_enter` | boolean | no | `false` | Press Enter after typing. |
| `prefer_cursorless` | boolean | no | `true` | Try UI Automation ValuePattern before keystrokes. |
| `return_screenshot` | boolean | no | `true` | Attach a screenshot after typing. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "type", "text": "Hello from the AI", "target_window": "Notepad" } }
```

### `desktop_hotkey`

Presses a key combination in the foreground window.

- **`deskuse` action:** `hotkey` (aliases `key`, `keys`, `press`)
- **Policy level:** L1; L3 for keys listed as high-risk in the policy and for send keys in messaging apps; L4 for sensitive windows. With strict approvals, on the host desktop, a chord that contains Enter or Space (in any position) is also rated by the control that has the keyboard focus: L3 when its name or automation ID matches a risk keyword (rule `high_risk_element_key`; Space in a text field is not rated), and L3 when the focused control cannot be determined (rule `activation_key_unverified`, no "allow similar").
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Key names** (case-insensitive): `ctrl`/`control`, `lctrl`, `rctrl`, `shift`, `lshift`, `rshift`, `alt`/`menu`, `lalt`, `ralt`, `win`/`super`/`meta`/`cmd`/`lwin`, `rwin`, `enter`/`return`, `tab`, `space`, `esc`/`escape`, `backspace`/`bs`, `delete`/`del`, `insert`/`ins`, `home`, `end`, `pageup`/`pgup`, `pagedown`/`pgdn`, `up`, `down`, `left`, `right`, `pause`/`break`, `printscreen`/`prtsc`, `apps`/`context`, `f1` to `f12`, single letters and digits, and the punctuation keys `` - = [ ] \ ; ' , . / ` ``.
- **Input:** always real keystrokes.
- **Notable errors:** `INVALID_PARAMS` (missing or empty `keys`), `FOCUS_FAILED`, `AMBIGUOUS`, `POLICY_DENIED`, `USER_CONTROL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `keys` | array of strings (at least 1) | yes | | Keys pressed together, for example `["ctrl", "s"]`. A single string such as `"ctrl+s"` is also accepted, and items containing `+` are split. |
| `target_window` | string | no | | Window to focus and verify first. |
| `hwnd` | integer | no | | Window handle to focus and verify first. |
| `return_screenshot` | boolean | no | `true` | Attach a screenshot after the keys. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "hotkey", "keys": ["ctrl", "s"], "target_window": "Notepad" } }
```

### `desktop_scroll`

Scrolls an element with UI Automation, or turns the mouse wheel at a point.

- **`deskuse` action:** `scroll`
- **Policy level:** L1. No policy-engine evaluation (so no keyword rules and no rate limit); sensitive windows and the server's own windows are refused with `POLICY_DENIED`.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Input:** an element is scrolled with the UI Automation ScrollPattern when possible, otherwise with the mouse wheel at its center; with `x`, `y` the wheel is turned at that point; with neither, at the current pointer position. Without a point, the foreground window is checked against the policy.
- **Notable errors:** `ELEMENT_NOT_FOUND`, `STALE_ELEMENT`, `STALE_OBSERVATION_ID`, `FOCUS_FAILED`, `POLICY_DENIED`, `USER_CONTROL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `direction` | string: `up`, `down`, `left`, `right` | no | `down` | Scroll direction. |
| `amount` | integer, 1 to 20 | no | `4` | Wheel notches (clamped to 1 to 20 for wheel input). |
| `element_id` | integer | no | | Element to scroll. |
| `x` | number | no | | Point to scroll at (needs `y`). |
| `y` | number | no | | See `x`. |
| `observation_id` | string | no | latest | Observation the element or coordinates refer to. |
| `target_window` | string | no | | Window to focus and verify first. |
| `hwnd` | integer | no | | Window handle to focus and verify first. |
| `return_screenshot` | boolean | no | `true` | Attach a screenshot after scrolling. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot. |
| `reason` | string | no | | Accepted; not used by this tool. |

```json
{ "name": "deskuse", "arguments": { "action": "scroll", "direction": "down", "amount": 5, "target_window": "Notepad" } }
```

### `desktop_drag`

Drags with the mouse from one screenshot point to another.

- **`deskuse` action:** `drag`
- **Policy level:** at least L2; the windows under the start and end points are checked like clicks (L3 or L4 possible).
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Input:** always real mouse input. Both points must lie on a monitor and over a live window; the start point must be over the expected target window.
- **Notable errors:** `INVALID_PARAMS`, `STALE_ELEMENT`, `STALE_OBSERVATION_ID`, `FOCUS_FAILED`, `POLICY_DENIED`, `USER_CONTROL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start_x` | number | yes | | Start X in the screenshot. |
| `start_y` | number | yes | | Start Y in the screenshot. |
| `end_x` | number | yes | | End X in the screenshot. |
| `end_y` | number | yes | | End Y in the screenshot. |
| `observation_id` | string | no | latest | Observation the coordinates refer to. |
| `target_window` | string | no | | Window to focus and verify first. |
| `hwnd` | integer | no | | Window handle to focus and verify first. |
| `button` | string: `left`, `right`, `middle` | no | `left` | Mouse button held during the drag. |
| `duration_ms` | integer, 60 to 3000 | no | `280` | Length of the drag in milliseconds. Values outside the range are clamped to it. |
| `return_screenshot` | boolean | no | `true` | Attach a screenshot after the drag. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "drag", "start_x": 120, "start_y": 300, "end_x": 480, "end_y": 300, "target_window": "Paint" } }
```

### `desktop_window_control`

Focuses, minimizes, maximizes, restores, closes, moves or locks a window.

- **`deskuse` action:** `window_control` (alias `window`), with the operation in `window_action`.
- **Policy level:** L1; `close` is always L3 (it asks first only with strict approvals). The server's own windows and console are refused with `POLICY_DENIED`. On the host desktop, sensitive windows (password managers, credential and sign-in prompts, sensitive titles) are refused too, for every operation including `lock_target`: `window_control '<operation>' on blocked/sensitive window '[REDACTED_SENSITIVE_WINDOW]' (<program>) is forbidden.` These checks look at the window itself, its top-level window and the window that owns it, so a child control or an owned dialog of such a window is refused as well; a handle that cannot be described returns `WINDOW_NOT_FOUND` and nothing is done. `unlock_target` takes no window and always works.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **`lock_target`** makes later observations and after-action screenshots capture that window, and input calls without a target use it; **`unlock_target`** clears the lock (no window needed). Both return at once without a screenshot.
- **Screenshot after the action:** by default for `focus`, `maximize`, `restore` and `move_resize`; not for `minimize` and `close`.
- **Notable errors:** `INVALID_PARAMS` (missing operation or window), `WINDOW_NOT_FOUND`, `FOCUS_FAILED`, `AMBIGUOUS`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `action` | string: `focus`, `minimize`, `maximize`, `restore`, `close`, `move_resize`, `lock_target`, `unlock_target` | yes | | The operation. In `deskuse` this parameter is `window_action`. |
| `hwnd` | integer | one of the two, except for `unlock_target` | | Window handle. |
| `target_window` | string | see above | | Title or process-name substring. |
| `x` | integer | no | | New left edge, for `move_resize`. |
| `y` | integer | no | | New top edge, for `move_resize`. |
| `width` | integer | no | | New width, for `move_resize`. |
| `height` | integer | no | | New height, for `move_resize`. |
| `return_screenshot` | boolean | no | see above | Attach a screenshot after the action. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot. |
| `reason` | string | no | | Shown in the log and approval prompt (`close`). |

```json
{ "name": "deskuse", "arguments": { "action": "window_control", "window_action": "maximize", "target_window": "Notepad" } }
```

### `desktop_launch_app`

Starts an application or opens an `http` or `https` URL.

- **`deskuse` action:** `launch_app` (aliases `launch`, `open_app`)
- **Policy level:** L1 for web URLs and allow-listed apps; L3 for loopback URLs, script interpreters and script files, allow-listed apps with risky arguments, and apps not on the allow-list; L4 for deny patterns, the server's own secrets or console URL, blocked processes, and starting this program as a server or guest agent. The allow-list: [policy reference](./policy.md). With strict approvals the prompt shows the arguments whole up to 6,000 characters, a longer list with its first 4,000 and last 1,500 characters; the Windows dialog shows at most 900 characters of it.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Process tracking:** scripts, interpreters, apps not on the allow-list and allow-listed apps started with risky arguments are placed in a Job Object and ended by an emergency stop or a human takeover. Allow-listed apps and web URLs are not tracked and stay open.
- **Notable errors:** `INVALID_PARAMS`, `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`, `EMERGENCY_STOPPED`, `HUMAN_TAKEOVER`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `target` | string | yes | | App name, executable path, or `http(s)://` URL. |
| `args` | array of strings | no | | Command-line arguments. |
| `return_screenshot` | boolean | no | `false` | Attach a screenshot after launching. |
| `wait_after_ms` | integer | no | `180` | Delay before that screenshot. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "launch_app", "target": "notepad.exe", "return_screenshot": true, "wait_after_ms": 800 } }
```

### `desktop_clipboard`

Reads or writes clipboard text.

- **`deskuse` action:** `clipboard`, with the operation in `clipboard_action` (when omitted: `write` if `text` is given, else `read`).
- **Policy level:** read L0 (text redacted, wrapped in the untrusted-content marker); write L1, or L4 when the text matches a deny pattern or the rate limit is reached.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Result:** read returns the clipboard text; write returns `ok` and `chars`.
- **Notable errors:** `INVALID_PARAMS` (missing or unknown `action` when the tool is called directly, write without `text`), `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `action` | string: `read`, `write` | yes | | The operation. Missing or any other value: `INVALID_PARAMS`, nothing is read. In `deskuse` this parameter is `clipboard_action`, which may be omitted (see above). |
| `text` | string | for `write` | | Text to put on the clipboard. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "clipboard", "clipboard_action": "write", "text": "Meeting at 10:00" } }
```

### `desktop_wait`

Waits a fixed time, or until a window whose title contains a given text appears.

- **`deskuse` action:** `wait` (alias `sleep`)
- **Policy level:** L0. Refused while the AI is stopped.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** fixed wait: `waited_ms`. Window wait: on a match, `matched` true with `hwnd`, `title`, `process_name`, `is_responding` (inside the untrusted-content marker); on timeout, `matched` false and `timeout_ms`. A timeout is not an error.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `ms` | integer | no | `800` | Time to wait, limited to 50 to 15000. Ignored when `wait_for_window_title` is given. |
| `wait_for_window_title` | string | no | | Wait until a window title contains this text (case-insensitive for ASCII letters). Checked every 180 ms. Titles are compared after secret scrubbing; sensitive windows and the server's own windows never match. |
| `timeout_ms` | integer | no | `8000` | Maximum wait for the window, limited to 300 to 30000. |
| `return_screenshot` | boolean | no | `false` | Attach a screenshot after a fixed wait. |

```json
{ "name": "deskuse", "arguments": { "action": "wait", "wait_for_window_title": "Save As", "timeout_ms": 5000 } }
```

### `desktop_switch_mode`

Changes the isolation mode for later GUI calls and clears the cached observations. Only `host` is complete; read [isolation modes](../concepts/isolation-modes.md) before using the others.

- **`deskuse` action:** `switch_mode`
- **Policy level:** L3 (rule `isolation_mode_switch`): with strict approvals the person is asked every time, with no "allow similar"; with approval prompts off it runs without asking. Asking for the mode that is already active changes nothing (L0). Each switch counts toward the action rate limit and waits for running GUI calls.
- **Guest modes:** a switch to `sandbox` or `hyperv` is refused in every approval mode unless the person configured a guest agent: `isolation.default_mode` is a guest mode, or `isolation.guest_agent_host` in `config.json` is a plain host name or address that is not a loopback address. With the default `config.json` it is refused: `Switching to '<mode>' is refused: no guest agent has been configured by the person at the PC (isolation.guest_agent_host in config.json still points at this PC itself). The mode stays '<current>'.`
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Result:** a summary of the isolation backends.
- **Notable errors:** `INVALID_PARAMS` (missing or unknown `mode`), `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mode` | string: `host`, `vdesktop`, `sandbox`, `hyperv` | yes | | The new mode. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "switch_mode", "mode": "host" } }
```

### `desktop_request_human`

Hands control to the person, for example for a password, a CAPTCHA or a payment.

- **`deskuse` action:** `request_human`
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false. The call changes the engine state, so it is not marked read-only.
- **Effect:** switches the engine to human takeover. With strict approvals this also ends "allow similar" grants and denies approval prompts that are still waiting. Running shell sessions and tracked launched processes are ended. Every later call except `status` returns `HUMAN_TAKEOVER` until the person presses resume in the console or the tray. In stdio mode there is no console or tray, so the server must be restarted.
- **Result:** `status` `WAITING_FOR_HUMAN`, the `prompt`, and an instruction for the model to tell the person what to do and wait for their reply.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `prompt` | string | no | `Please complete this manual step.` | What the person should do. An empty or blank prompt also gets the default text. |

```json
{ "name": "deskuse", "arguments": { "action": "request_human", "prompt": "Please sign in to the bank website, then tell me when you are done." } }
```

## Shell and process tools

These tools are present when `system_tools.enable_shell` is `true` (the default). Commands run on the host with the rights of the Windows account that runs the server, also in the `sandbox` and `hyperv` isolation modes.

### `shell_start`

Runs a PowerShell, PowerShell 7 or cmd command. A command that is still running after `timeout_ms` keeps running in the background and is read with `shell_read`.

- **`deskuse` action:** `shell_start` (aliases `shell`, `run`, `cmd`, `powershell`)
- **Policy level:** L2; L3 for commands matching the policy's high-risk patterns, and for commands that send keyboard or mouse input or drive other windows (`input_control_shell_patterns`, asked every time with strict approvals, no "allow similar"); L4 for always-denied commands, for starting this program as a server or guest agent, and for a `cwd` inside the server's own data or configuration folder. With strict approvals the prompt shows the whole command up to 6,000 characters; a longer one is shown with its first 4,000 and last 1,500 characters and cannot be answered with "allow similar"; the Windows dialog shows at most 900 characters of it.
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Working folder:** `cwd`, or the server's current folder. If that folder is inside the server's data folder, the command runs in `%USERPROFILE%` (or the temp folder) instead, and the result contains `relocated_cwd`.
- **Result:** `session_id`, `running`, `exit_code`, `total_bytes`, `offset`, `returned_bytes`, `output` (first 16384 bytes, redacted), `truncated`. Each session keeps the last 512 KiB of output.
- **Stops:** an emergency stop or a human takeover ends the session and returns `EMERGENCY_STOPPED` or `HUMAN_TAKEOVER`.
- **Notable errors:** `INVALID_PARAMS`, `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`, `INTERNAL` (the shell could not be started).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `command` | string | yes | | The command line. |
| `shell` | string: `powershell`, `pwsh`, `cmd` | no | `powershell` | Which shell runs it. |
| `cwd` | string | no | server's folder | Working folder. |
| `interactive` | boolean | no | `false` | Open stdin for `shell_input`. When `false`, stdin is empty. |
| `timeout_ms` | integer | no | `system_tools.shell_default_timeout_sec` × 1000 (30000) | How long to wait before returning while the command keeps running (limited to 200 to 120000). |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "shell_start", "command": "Get-ChildItem $env:USERPROFILE\\Documents", "shell": "powershell" } }
```

### `shell_read`

Reads output of a running or finished shell session, by byte offset.

- **`deskuse` action:** `shell_read`
- **Policy level:** L0. Output is redacted before it is paged.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** as for `shell_start`.
- **Notable errors:** `INVALID_PARAMS` (unknown `session_id`).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `session_id` | string | yes | | From `shell_start`. |
| `offset` | integer | no | `0` | Byte offset to start reading. |
| `length` | integer | no | `16384` | Maximum bytes to return (limited to 256 to 65536). |

```json
{ "name": "deskuse", "arguments": { "action": "shell_read", "session_id": "<session_id>", "offset": 0 } }
```

### `shell_input`

Writes text to the stdin of a session started with `interactive: true`.

- **`deskuse` action:** `shell_input`
- **Policy level:** L2 to L4, with the rules of `shell_start`. The policy checks the current input line (text sent earlier without a line break plus the new text), so a command cannot be split across calls to avoid a rule. The approval prompt shows that line by the same 6,000-character rule; the Windows dialog shows at most 900 characters of it.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Input:** written as given; include `\n` to end a line.
- **Notable errors:** `INVALID_PARAMS` (unknown or ended session, or stdin closed because the session was not interactive), `TIMEOUT` (the process does not read its stdin), `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `session_id` | string | yes | | From `shell_start`. |
| `input` | string | yes | | Text to write. |
| `reason` | string | no | | Shown in the log and approval prompt (not in the fine-grained schema; read by the server). |

```json
{ "name": "deskuse", "arguments": { "action": "shell_input", "session_id": "<session_id>", "input": "y\n" } }
```

### `shell_kill`

Ends a shell session and its process tree, or lists the sessions when `session_id` is omitted.

- **`deskuse` action:** `shell_kill`
- **Policy level:** L2 when ending a session; L0 when listing.
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Result:** `killed` and `session_id`; or `sessions`, each with `session_id`, `command`, `shell`, `cwd`, `pid`, `started_at`, `running`, `exit_code`, `buffered_bytes`.
- **Notable errors:** `INVALID_PARAMS` (unknown session).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `session_id` | string | no | | Session to end. Omit to list sessions. |

```json
{ "name": "deskuse", "arguments": { "action": "shell_kill", "session_id": "<session_id>" } }
```

### `sys_list_processes`

Lists running processes with their memory use.

- **`deskuse` action:** `sys_list_processes` (aliases `list_processes`, `processes`)
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** `count` and `processes`, each with `pid`, `name`, `memory_kb`.
- **Group switch:** listed only while `enable_shell` is `true`, but runs when called by name even if it is `false`.
- **Notable errors:** `INTERNAL` (`tasklist` failed).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `filter` | string | no | | Process-name substring. |
| `limit` | integer | no | `80` | Maximum number of processes returned (limited to 1 to 500). |

```json
{ "name": "deskuse", "arguments": { "action": "sys_list_processes", "filter": "chrome" } }
```

## File tools

These tools are present when `system_tools.enable_filesystem` is `true` (the default). Paths are on the host. If `system_tools.allowed_roots` is set, writes outside those folders are denied; reads are not restricted by it.

### `fs_list`

Lists a directory tree, skipping files ignored by `.gitignore`.

- **`deskuse` action:** `fs_list`
- **Policy level:** L0. No policy check is made: any folder can be listed, including the server's data folder.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** `root`, `entries` (each `path`, `is_dir`, `size_bytes`, `depth`), `truncated`, `elapsed_ms`. Not redacted, not wrapped.
- **Notable errors:** `INVALID_PARAMS` (path does not exist).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | Folder to list. |
| `max_depth` | integer | no | `3` | How many levels deep (limited to 1 to 12). |
| `show_hidden` | boolean | no | `false` | Include hidden files. |
| `max_entries` | integer | no | `200` | Maximum entries returned (limited to 1 to 2000). |

```json
{ "name": "deskuse", "arguments": { "action": "fs_list", "path": "C:\\Work\\project", "max_depth": 2 } }
```

### `fs_read`

Reads a text file with line numbers.

- **`deskuse` action:** `fs_read`
- **Policy level:** L0; L4 for the server's own secret files and for device paths.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Size limit:** files larger than `system_tools.max_file_read_bytes` (2 MiB by default) are refused.
- **Result:** `path`, `total_lines`, `size_bytes`, `start_line`, `end_line`, `content` (redacted), `truncated`.
- **Notable errors:** `IO_ERROR` (for example the file does not exist), `INVALID_PARAMS` (a folder, or too large), `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | File to read. |
| `offset_line` | integer | no | `1` | First line (1-based). A negative number counts from the end, for example `-50` for the last 50 lines. |
| `limit_lines` | integer | no | `300` | Maximum lines returned (limited to 1 to 2000). |

```json
{ "name": "deskuse", "arguments": { "action": "fs_read", "path": "C:\\Work\\project\\notes.txt", "offset_line": -50 } }
```

### `fs_write`

Writes or appends UTF-8 text to a file. A full write replaces the file atomically.

- **`deskuse` action:** `fs_write`
- **Policy level:** L2; L4 for protected system paths, the server's own policy and configuration files, and paths outside `allowed_roots` when it is set.
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Result:** `ok`, `path`, `bytes_written`, `append`.
- **Notable errors:** `INVALID_PARAMS`, `IO_ERROR`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | File to write. |
| `content` | string | yes | | Text to write. |
| `append` | boolean | no | `false` | Append instead of replacing. |
| `reason` | string | no | | Shown in the log. |

```json
{ "name": "deskuse", "arguments": { "action": "fs_write", "path": "C:\\Work\\project\\todo.txt", "content": "Buy milk\n", "append": true } }
```

### `fs_edit`

Replaces an exact piece of text in a file and returns a diff.

- **`deskuse` action:** `fs_edit`
- **Policy level:** L2 or L4, as for `fs_write`.
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Result:** `path`, `replacements`, `diff_preview` (redacted like `fs_read` output).
- **Notable errors:** `INVALID_PARAMS` (`old_text` empty, not found, or found more than once without `replace_all`), `IO_ERROR`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | File to edit. |
| `old_text` | string | yes | | Exact text to find. |
| `new_text` | string | yes | | Replacement text. |
| `replace_all` | boolean | no | `false` | Replace every occurrence. Without it, `old_text` must occur exactly once. |
| `reason` | string | no | | Shown in the log. |

```json
{ "name": "deskuse", "arguments": { "action": "fs_edit", "path": "C:\\Work\\project\\config.ini", "old_text": "debug=false", "new_text": "debug=true" } }
```

### `fs_search`

Searches file contents under a folder, skipping files ignored by `.gitignore`.

- **`deskuse` action:** `fs_search`
- **Policy level:** L0; L4 when the folder itself is protected. The server's secret files (the set `fs_read` refuses, including the `config.json.tmp` save copy) are skipped before they are opened: they are not read, cannot match, are not counted in `files_scanned` and cannot set `truncated`. Matched lines are redacted.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** `root`, `pattern`, `matches` (each `path`, `line_number`, `line_text`), `files_scanned`, `truncated`, `elapsed_ms`.
- **Notable errors:** `INVALID_PARAMS` (empty pattern, invalid regex or glob), `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | Folder to search. |
| `pattern` | string | yes | | Text or regular expression. |
| `file_glob` | string | no | | Only files matching this glob, for example `*.rs`. |
| `is_regex` | boolean | no | `false` | Treat `pattern` as a regular expression. |
| `case_insensitive` | boolean | no | `true` | Ignore case. |
| `max_results` | integer, 1 to 500 | no | `system_tools.max_search_results` (150) | Maximum matches (limited to 1 to 500). The default sent in the schema is the configured value. |

```json
{ "name": "deskuse", "arguments": { "action": "fs_search", "path": "C:\\Work\\project", "pattern": "TODO", "file_glob": "*.md" } }
```

## Document tools

These tools are present when `system_tools.enable_documents` is `true` (the default). They work without Microsoft Office. The writers create new files and do not edit existing documents; a file that already exists at the given path is replaced without asking. Contents are redacted but not wrapped in the untrusted-content marker. Guide: [Excel, Word, PDF and CSV](../guides/office-documents.md).

### `doc_excel_read`

Reads rows from a `.xlsx`, `.xls`, `.xlsm` or `.ods` workbook.

- **`deskuse` action:** `doc_excel_read`
- **Policy level:** L0 or L4 (file read rules, as for `fs_read`).
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Limits:** files of at most 64 MiB; a zip-based workbook may have at most 10,000 entries that declare at most 256 MiB each and 512 MiB together; in an `.xlsx`, `.xlsm` or `.xlsb` file the used area of the sheet (including empty cells in between) may hold at most 5,000,000 cells. `.xls` and `.ods` workbooks have no cell limit; they are parsed in full, bounded only by the file-size limit.
- **Result:** `path`, `sheets`, `active_sheet`, `total_rows`, `total_cols`, `rows` (cells as text, redacted), `truncated`.
- **Notable errors:** `INVALID_PARAMS` (unknown sheet; a limit above is exceeded, for example `'<path>' is <n> bytes; this reader accepts files of at most 67108864 bytes` or `sheet '<name>' spans <n> cells (its used area, including empty cells in between); at most 5000000 are loaded`), `INTERNAL` (the file cannot be opened as a workbook), `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | Workbook to read. |
| `sheet` | string | no | first sheet | Sheet name. |
| `max_rows` | integer | no | `100` | Maximum rows returned (limited to 1 to 1000). |
| `filter_contains` | string | no | | Return only rows containing this text. |

```json
{ "name": "deskuse", "arguments": { "action": "doc_excel_read", "path": "C:\\Work\\sales.xlsx", "sheet": "2026", "max_rows": 50 } }
```

### `doc_excel_write`

Creates a `.xlsx` workbook with one sheet, bold headers and fitted column widths. Cells that parse as numbers are written as numbers.

- **`deskuse` action:** `doc_excel_write`
- **Policy level:** L2 or L4 (file write rules, as for `fs_write`).
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Result:** `ok`, `path`, `rows_written`.
- **Notable errors:** `INVALID_PARAMS` (missing `rows`), `INTERNAL`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | File to create. |
| `rows` | array of arrays of strings | yes | | Data rows. |
| `headers` | array of strings | no | | Header row, written in bold. |
| `sheet_name` | string | no | `Sheet1` | Name of the sheet. |

```json
{ "name": "deskuse", "arguments": { "action": "doc_excel_write", "path": "C:\\Work\\summary.xlsx", "headers": ["Item", "Amount"], "rows": [["Paper", "12.50"], ["Pens", "4"]] } }
```

### `doc_word_read`

Extracts the paragraph text of a `.docx` file.

- **`deskuse` action:** `doc_word_read`
- **Policy level:** L0 or L4 (file read rules).
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Limits:** files of at most 64 MiB; at most 10,000 zip entries that declare at most 256 MiB each and 512 MiB together; `word/document.xml` is unpacked up to 64 MiB, whatever its header declares, and may nest elements at most 256 levels deep.
- **Result:** `path`, `paragraph_count`, `text` (redacted), `truncated`.
- **Notable errors:** `INVALID_PARAMS` (not a valid `.docx`, or a limit above is exceeded, for example `word/document.xml is larger than 67108864 bytes when unpacked`), `IO_ERROR`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | Document to read. |
| `max_chars` | integer | no | `40000` | Maximum characters returned (limited to 512 to 200000). |

```json
{ "name": "deskuse", "arguments": { "action": "doc_word_read", "path": "C:\\Work\\letter.docx" } }
```

### `doc_word_write`

Creates a `.docx` file from a list of paragraphs, with an optional title.

- **`deskuse` action:** `doc_word_write`
- **Policy level:** L2 or L4 (file write rules).
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Result:** `ok`, `path`, `paragraphs_written`.
- **Notable errors:** `INVALID_PARAMS` (missing `paragraphs`), `IO_ERROR`, `INTERNAL`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | File to create. |
| `paragraphs` | array of strings | yes | | One string per paragraph. |
| `title` | string | no | | Title placed before the paragraphs. |

```json
{ "name": "deskuse", "arguments": { "action": "doc_word_write", "path": "C:\\Work\\minutes.docx", "title": "Minutes", "paragraphs": ["Attendees: 4", "Decision: ship on Friday"] } }
```

### `doc_pdf_read`

Extracts the page count and text of a PDF. There is no OCR: scanned pages return no text.

- **`deskuse` action:** `doc_pdf_read`
- **Policy level:** L0 or L4 (file read rules).
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Limits:** files of at most 256 MiB. Pages are read one by one, each with at most 32 MiB of unpacked content, and reading stops once `max_chars` is reached.
- **Result:** `path`, `total_pages`, `extracted_pages` (the pages that were actually read), `text` (redacted), `truncated`.
- **Notable errors:** `INVALID_PARAMS` (the PDF cannot be loaded, or it is larger than 256 MiB), `INTERNAL` (text extraction failed), `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | PDF to read. |
| `start_page` | integer | no | `1` | First page. |
| `end_page` | integer | no | last page | Last page. |
| `max_chars` | integer | no | `40000` | Maximum characters returned (limited to 512 to 200000). |

```json
{ "name": "deskuse", "arguments": { "action": "doc_pdf_read", "path": "C:\\Work\\manual.pdf", "start_page": 1, "end_page": 3 } }
```

### `doc_csv_query`

Reads a CSV file, optionally keeping only rows whose column contains a text.

- **`deskuse` action:** `doc_csv_query`
- **Policy level:** L0 or L4 (file read rules).
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Limits:** the file may have any size; a single record (one row, quoted fields included) of more than 16 MiB ends the query.
- **Result:** `path`, `headers`, `total_matched`, `rows` (redacted), `truncated`.
- **Notable errors:** `INVALID_PARAMS` (the file cannot be opened, cannot be read further, or has a record larger than 16 MiB: `CSV read failed: …`), `INTERNAL`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | CSV file to read. |
| `filter_column` | string | no | | Column to filter on. |
| `filter_contains` | string | no | | Keep rows containing this text. |
| `limit` | integer | no | `100` | Maximum rows returned (limited to 1 to 1000). |

```json
{ "name": "deskuse", "arguments": { "action": "doc_csv_query", "path": "C:\\Work\\orders.csv", "filter_column": "status", "filter_contains": "open" } }
```

## Browser tools

These tools are present when `system_tools.enable_browser` is `true` (the default). `browser_list_tabs`, `browser_navigate` and `browser_dom_snapshot` work only with a Chrome you started yourself with a remote-debugging port at `system_tools.chrome_cdp_url` (default `http://127.0.0.1:9222`); the server never starts Chrome that way. `browser_scrape` does not use Chrome. Guide: [Chrome through the debugging port](../guides/chrome-cdp.md).

### `browser_list_tabs`

Lists the open tabs of that Chrome. Tabs that show the server's console, local API or OAuth pages are left out.

- **`deskuse` action:** `browser_list_tabs`
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** `tabs`, each with `id`, `title`, `url` and `type` (always `page`). Titles and URLs are scrubbed of secrets, and the result is wrapped in the untrusted-content marker. A tab whose title matches a sensitive-title pattern is listed with the title `[REDACTED_SENSITIVE_WINDOW]`; its URL is still listed (scrubbed). The tab's DevTools WebSocket address is not included. With a `filter`, the result also has `filter` and `total_tabs` (the count before filtering).
- **Notable errors:** `INTERNAL` with the text `launch Chrome with --remote-debugging-port=9222` when Chrome cannot be reached; `INVALID_PARAMS` for a `filter` that is not a string or is longer than 256 characters.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `filter` | string, at most 256 characters | no | | Only tabs whose title or URL contains this text, ignoring case. Plain text, not a pattern; matched against the title and URL as listed. Empty or only spaces: no filter. |

```json
{ "name": "deskuse", "arguments": { "action": "browser_list_tabs", "filter": "example.com" } }
```

### `browser_navigate`

Opens a URL in an existing tab or in a new tab.

- **`deskuse` action:** `browser_navigate`
- **Policy level:** rated like opening the same address with `launch_app`. L1 for an `http://` or `https://` address that is not loopback; L3 for any other loopback address (asks first only with strict approvals, and an "allow similar" answer is not offered); L4 (`POLICY_DENIED`) for other schemes and for the server's own console, local API and OAuth addresses. Before rating, a host name is looked up with the system resolver for at most 1.5 seconds; a name that resolves to a loopback address is rated like a loopback address (the server's own port and the console, API and OAuth paths are denied with `Navigating the browser to the local control console/API endpoints is forbidden (the host name resolves to this PC).`). A name that does not resolve in time is rated by its text, and `example.com`, `example.net` and `example.org` are not looked up. Each call counts toward the action rate limit.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Result:** `ok` and `result`. With `new_tab`, `result` is the new tab (`id`, `title`, `url`, `type`, title and URL scrubbed) and the result is wrapped in the untrusted-content marker; otherwise `result` is the DevTools answer for the navigation.
- **Notable errors:** `INVALID_PARAMS`, `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`, `TIMEOUT` (a DevTools command took more than 10 seconds), `INTERNAL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `url` | string | yes | | Address to open. |
| `tab_id` | string | no | | Tab from `browser_list_tabs`. |
| `new_tab` | boolean | no | `false` | Open a new tab instead. |
| `reason` | string | no | | Shown in the log and approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "browser_navigate", "url": "https://example.com/", "new_tab": true } }
```

### `browser_dom_snapshot`

Reads the text and interactive elements of a tab from the page itself, without a screenshot.

- **`deskuse` action:** `browser_dom_snapshot`
- **Policy level:** L0. Every string is redacted; the result is wrapped in the untrusted-content marker.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Tab:** `tab_id`, or else the first tab that does not show the server's console, local API or OAuth pages.
- **Notable errors:** `POLICY_DENIED` (the tab shows the server's console, local API or OAuth pages; or its title matches a sensitive-title pattern, before or after the read: `Reading the content of a browser tab whose title marks it as sensitive is forbidden.`), `INVALID_PARAMS` (unknown `tab_id`), `TIMEOUT`, `INTERNAL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `tab_id` | string | no | | Tab from `browser_list_tabs`. |
| `max_chars` | integer | no | `12000` | Maximum characters returned. |

```json
{ "name": "deskuse", "arguments": { "action": "browser_dom_snapshot", "tab_id": "<tab_id>" } }
```

### `browser_scrape`

Fetches a web page with a plain HTTP GET (15-second timeout, no JavaScript) and returns its title, readable text and links.

- **`deskuse` action:** `browser_scrape`
- **Policy level:** L0. Only `http://` and `https://` URLs; loopback addresses are refused (`POLICY_DENIED`), also a host name that resolves to a loopback address when the connection is made, for the first request and every redirect (`Scraping local loopback addresses is forbidden (the host name resolves to this PC).`).
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Body limit:** at most 8 MiB of the response body are read; a longer body is cut there and `truncated` is `true`. A response that announces more than 64 MiB is refused with `INVALID_PARAMS`.
- **Result:** `url`, `status`, `title`, `text` (redacted), `links` (each `text`, `href`), `truncated`, wrapped in the untrusted-content marker.
- **Notable errors:** `INVALID_PARAMS`, `POLICY_DENIED`, `INTERNAL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `url` | string | yes | | Page to fetch. |
| `max_chars` | integer | no | `16000` | Maximum characters of text returned (limited to 512 to 100000). |

```json
{ "name": "deskuse", "arguments": { "action": "browser_scrape", "url": "https://example.com/" } }
```

## Calling a fine-grained tool directly

With `--full-tools`, or by name in compact mode, call a tool with the same parameters and no `action`. For `desktop_window_control` and `desktop_clipboard` the operation goes in `action`:

```json
{ "name": "desktop_window_control", "arguments": { "action": "maximize", "target_window": "Notepad" } }
```

## Annotations

Each definition carries MCP tool annotations. `idempotentHint` equals `readOnlyHint`, and `openWorldHint` is its opposite.

| `readOnlyHint` | `destructiveHint` | Tools |
| --- | --- | --- |
| true | false | `desktop_status`, `desktop_list_windows`, `desktop_observe`, `desktop_wait`, `shell_read`, `sys_list_processes`, `fs_list`, `fs_read`, `fs_search`, `doc_excel_read`, `doc_word_read`, `doc_pdf_read`, `doc_csv_query`, `browser_list_tabs`, `browser_dom_snapshot`, `browser_scrape` |
| false | false | `desktop_click`, `desktop_type`, `desktop_hotkey`, `desktop_scroll`, `desktop_drag`, `desktop_window_control`, `desktop_launch_app`, `desktop_clipboard`, `desktop_switch_mode`, `desktop_request_human`, `shell_input`, `browser_navigate` |
| false | true | `deskuse`, `shell_start`, `shell_kill`, `fs_write`, `fs_edit`, `doc_excel_write`, `doc_word_write` |

The server removes every `additionalProperties` key from the schemas before sending them, so that clients with strict schema validators accept them.

## Related pages

- [Error codes](./error-codes.md)
- [Policy reference](./policy.md)
- [Security model](../concepts/security-model.md): what runs without asking by default
- [Command-line reference](./cli.md) and [configuration reference](./config.md)
