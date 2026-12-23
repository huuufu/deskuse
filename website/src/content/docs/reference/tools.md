---
title: "Tool reference: deskuse actions and the full tool list"
description: "Every action of the unified deskuse tool and all 41 tools shown with --full-tools: parameters, defaults, policy level, answers and errors."
sidebar:
  label: Tools
  order: 10
---

By default DeskUse offers your AI client one MCP tool, `deskuse`, whose `action` parameter selects one of 42 operations; started with `--full-tools`, it lists 41 tools: `deskuse` plus 40 fine-grained tools.

This page documents version 2.2.0 and was checked against its source code. It describes each tool in its own words; the exact descriptions the server sends to the model are printed by [`deskuse tools`](./cli.md#tools). What each policy level means, and when a level asks for approval, is on the [policy reference](./policy.md). Error codes are explained on [Error codes](./error-codes.md).

<a id="one-tool-or-35"></a>

## One tool or 41

| Mode | How you select it | `tools/list` returns |
| --- | --- | --- |
| Compact (default) | `"compact_tool_mode": true` in `config.json` (the default) | 1 tool: `deskuse` |
| Full | `deskuse serve --full-tools` for one run, or `"compact_tool_mode": false` | 41 tools: `deskuse`, 20 `desktop_*`, 5 shell and process, 5 `fs_*`, 6 `doc_*`, 4 `browser_*` |

- **The list is the same for every client and transport.** The server builds one tool list at startup from the configuration. stdio and HTTP clients, and every remote client, see the same list for the same `config.json`.
- **Compact mode hides names; it does not disable them.** In compact mode the 40 fine-grained names are absent from `tools/list`, but a `tools/call` that names one of them (for example `desktop_click`) is still dispatched and runs. Only the list differs between the modes.
- **The `deskuse` definition is identical in both modes.** In full mode `deskuse` is listed first, followed by the 40 fine-grained tools.
- **Two operations exist only inside `deskuse`:** `focus_window` and `batch`. There are no standalone tools with those names.
- **Group switches.** Four keys under `system_tools` in `config.json` remove a group from the full list and from the `action` values that `deskuse` advertises: `enable_shell` (5 tools), `enable_filesystem` (5), `enable_documents` (6), `enable_browser` (4). All are `true` by default. A call into a disabled group fails with `POLICY_DENIED: tool group '<group>' is disabled in config.json`. `enable_filesystem` also covers `wait` with `path` and `clipboard` with `paths`. Exception: `sys_list_processes` has no such check and still runs when called by name with `enable_shell` set to `false`.
- **Chrome extension.** A fifth key, `enable_chrome_extension`, is `false` until [`deskuse chrome-install`](./cli.md#chrome-install-chrome-uninstall-chrome-status) sets it. It adds the `chrome_*` actions to `deskuse` and, in full mode, 17 `chrome_*` tools. `chrome_javascript` is an 18th that exists only with `system_tools.chrome_allow_javascript`, and `chrome_upload` is dropped when `enable_filesystem` is off. This page does not describe them; see the [Chrome extension guide](../guides/chrome-extension.md).
- The `tools` command prints the list for the loaded configuration; it has no `--full-tools` flag (see [`tools`](./cli.md#tools)).
- The server offers no MCP resources or prompts: `resources/list` and `prompts/list` return empty lists. The `initialize` result still advertises the `resources` and `prompts` capabilities (with `listChanged: false`), so a client may show empty sections for them.

### All tools at a glance

Policy level: L0 read-only, L1 low risk, L2 medium risk, L3 high risk (asks only with strict approvals), L4 always denied. Approvals are off by default (`autonomous_mode: true`), so L3 actions run without asking unless you start the server with `--strict-approvals`. A range such as "L1 to L4" means the policy engine decides per call. Details: [policy reference](./policy.md).

| Tool | `deskuse` action | Purpose | Policy level |
| --- | --- | --- | --- |
| [`deskuse`](#deskuse) | n/a | Runs any action below | per action |
| [`desktop_status`](#desktop_status) | `status` | Engine state, monitors, recipes, recent actions | L0 |
| [`desktop_list_windows`](#desktop_list_windows) | `list_windows` | List visible top-level windows | L0 |
| [`desktop_observe`](#desktop_observe) | `observe` | Screenshot with numbered elements | L0 |
| [`desktop_find`](#desktop_find) | `find` | List the controls that say something | L0 |
| [`desktop_read`](#desktop_read) | `read` | Read the text of a window, a control or a selection | L0 |
| [`desktop_zoom`](#desktop_zoom) | `zoom` | Enlarge a part of the screen | L0 |
| [`desktop_click`](#desktop_click) | `click` | Click a control or a point, or choose an entry of a menu | L1 to L4 |
| [`desktop_move`](#desktop_move) | `move` | Rest the pointer on something without clicking | L1 (L4 for sensitive windows) |
| [`desktop_type`](#desktop_type) | `type` | Type text | L1 to L4 |
| [`desktop_hotkey`](#desktop_hotkey) | `hotkey` | Press a key combination | L1 to L4 |
| [`desktop_scroll`](#desktop_scroll) | `scroll` | Scroll by an amount, or until something is in view | L1 (L4 for sensitive windows) |
| [`desktop_drag`](#desktop_drag) | `drag` | Drag between two controls or points | L2 to L4 |
| [`desktop_window_control`](#desktop_window_control) | `window_control` | Focus, minimize, close, move, arrange, lock a window | L1; `close` L3; sensitive windows L4 |
| [`desktop_launch_app`](#desktop_launch_app) | `launch_app` | Start an app or open a URL, and wait for its window | L1 to L4 |
| [`desktop_clipboard`](#desktop_clipboard) | `clipboard` | Read the clipboard, or put text or files there | read L0; write L1 or L4 |
| [`desktop_wait`](#desktop_wait) | `wait` | Wait for a control, a window, a file, a change, or a time | L0 (L4 for protected files) |
| [`desktop_point`](#desktop_point) | `point` | Show the person where something is | L0 |
| [`desktop_notify`](#desktop_notify) | `notify` | Show the person one line in the status pill | L0 |
| [`desktop_switch_mode`](#desktop_switch_mode) | `switch_mode` | Change the isolation mode | L3; `sandbox` and `hyperv` denied unless configured |
| [`desktop_request_human`](#desktop_request_human) | `request_human` | Hand control to the person | L0 |
| [`shell_start`](#shell_start) | `shell_start` | Run a PowerShell or cmd command | L2 to L4 |
| [`shell_read`](#shell_read) | `shell_read` | Read a shell session's output | L0 |
| [`shell_input`](#shell_input) | `shell_input` | Write to a shell session's stdin | L2 to L4 |
| [`shell_kill`](#shell_kill) | `shell_kill` | End a shell session, or list sessions | L2; listing L0 |
| [`sys_list_processes`](#sys_list_processes) | `sys_list_processes` | List running processes | L0 |
| [`fs_list`](#fs_list) | `fs_list` | List a directory tree | L0 (no policy check) |
| [`fs_read`](#fs_read) | `fs_read` | Read a text file | L0 or L4 |
| [`fs_write`](#fs_write) | `fs_write` | Write or append a text file | L2 to L4 |
| [`fs_edit`](#fs_edit) | `fs_edit` | Replace exact text in a file | L2 to L4 |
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
| `steps`, `save_as`, `recipe`, `values` | | no | | Only for `action: "batch"`; see [`batch`](#batch). |
| `window_action` | string; the operations of [`desktop_window_control`](#desktop_window_control) | for `window_control` | | Passed to `desktop_window_control` as its `action`. |
| `clipboard_action` | string: `read`, `write` | no | `write` if `text` or `paths` is given, else `read` | Passed to `desktop_clipboard` as its `action`. |
| all other parameters | | | | As documented for the routed tool. |

The `deskuse` schema advertises these defaults for shared parameters. They match the routed tools.

| Advertised | Values |
| --- | --- |
| Defaults | `background` false, `exact` false, `button` `left`, `clicks` 1, `prefer_cursorless` true, `clear_first` false, `press_enter` false, `repeat` 1, `direction` `down`, `amount` 4, `duration_ms` 280, `monitor_index` 0, `include_som` true, `draw_grid` false, `gone` false, `selection` false, `shell` `powershell`, `interactive` false, `recent_limit` 12 |
| Ranges | `nth` 1 or more, `clicks` 1 to 3, `hold_ms` 0 to 10000, `repeat` 1 to 50, `amount` 1 to 20, `duration_ms` 60 to 3000, `seconds` 1 to 30, `recent_limit` 1 to 50 |

Example (`tools/call` parameters):

```json
{ "name": "deskuse", "arguments": { "action": "click", "find": "Save", "target_window": "Notepad" } }
```

The same call with the arguments in `params`:

```json
{ "name": "deskuse", "arguments": { "action": "click", "params": { "find": "Save", "target_window": "Notepad" } } }
```

#### Actions and accepted aliases

The schema's `action` list contains only the names in the first column (the shell, file, document and browser names only while their group is enabled). The aliases are accepted but not advertised. Capital letters do not matter. A value that is not in the table is passed through as a tool name; an unknown name returns `INVALID_PARAMS`, and the message lists the actions there are.

| `action` | Aliases also accepted | Runs |
| --- | --- | --- |
| `observe` | `screenshot`, `screen`, `desktop_observe` | [`desktop_observe`](#desktop_observe) |
| `list_windows` | `windows`, `desktop_list_windows` | [`desktop_list_windows`](#desktop_list_windows) |
| `find` | `desktop_find` | [`desktop_find`](#desktop_find) |
| `focus_window` | `focus` | built-in, see [`focus_window`](#focus_window) |
| `click` | `desktop_click` | [`desktop_click`](#desktop_click) |
| `move` | `hover`, `mouse_move`, `desktop_move` | [`desktop_move`](#desktop_move) |
| `type` | `input`, `type_text`, `desktop_type` | [`desktop_type`](#desktop_type) |
| `hotkey` | `key`, `keys`, `press`, `desktop_hotkey` | [`desktop_hotkey`](#desktop_hotkey) |
| `scroll` | `desktop_scroll` | [`desktop_scroll`](#desktop_scroll) |
| `drag` | `desktop_drag` | [`desktop_drag`](#desktop_drag) |
| `window_control` | `window`, `desktop_window_control` | [`desktop_window_control`](#desktop_window_control) |
| `launch_app` | `launch`, `open_app`, `desktop_launch_app` | [`desktop_launch_app`](#desktop_launch_app) |
| `clipboard` | `desktop_clipboard` | [`desktop_clipboard`](#desktop_clipboard) |
| `wait` | `sleep`, `wait_for`, `desktop_wait` | [`desktop_wait`](#desktop_wait) |
| `read` | `read_text`, `get_text`, `desktop_read` | [`desktop_read`](#desktop_read) |
| `zoom` | `desktop_zoom` | [`desktop_zoom`](#desktop_zoom) |
| `point` | `show`, `desktop_point` | [`desktop_point`](#desktop_point) |
| `notify` | `say`, `desktop_notify` | [`desktop_notify`](#desktop_notify) |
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
- **Answer:** `ok`, `method`, `detail`, and a screenshot by default; see [The answer to an action](#the-answer-to-an-action).
- **Notable errors:** `INVALID_PARAMS` (neither parameter given), `FOCUS_FAILED`, `AMBIGUOUS`, `WINDOW_NOT_FOUND`, `INPUT_BLOCKED`, `LOOK_ONLY`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `target_window` | string | one of the two | | Title or process name; see [Common parameters](#common-parameters). Checked first. |
| `hwnd` | integer | one of the two | | Win32 window handle. |
| `return_screenshot`, `wait_after_ms`, `draw_grid` | | no | | See [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "focus_window", "target_window": "Notepad" } }
```

### `batch`

Runs 1 to 50 steps in order in one call and returns one picture at the end. Available only as a `deskuse` action.

- **Policy level:** each step is checked like a single call; the batch itself is logged as L2.
- **Steps:** each step is an object with its own `action` (any action except `batch`; aliases work) and that action's parameters. Every step is dispatched through `deskuse`, so `window_action` and `clipboard_action` apply inside steps too.
- **Steps in Chrome:** with the [Chrome extension](../guides/chrome-extension.md#several-steps-in-one-call), `chrome_navigate`, `chrome_click`, `chrome_type`, `chrome_key`, `chrome_scroll`, `chrome_form_input`, `chrome_upload` and `chrome_dialog` can be steps. A `tab_id` next to `steps` is used for every step that has none.
- **Default target:** a `target_window` or `hwnd` given next to `steps` is used for every step that has neither. If both are given, `hwnd` is used.
- **Between steps:** after a step that acts on the screen, DeskUse gives the screen a short moment to react before a step that looks at it or acts on it. A window or control that the next step names is waited for as well; see [Naming a target](#naming-a-target). No `wait` is needed for that. For something that takes longer than 2.5 seconds, such as a page that loads, add a `wait` step with `find`. A step with its own `wait_after_ms` waits exactly that long.
- **The clipboard between steps:** a `clipboard` read after steps that act, such as <kbd>Ctrl</kbd>+<kbd>C</kbd>, waits up to a second until something new is on the clipboard. If nothing comes, the step has a `note` that says so. A `clipboard` write waits until the step before it has had its effect, so that a paste gets what it was meant to get.
- **Screenshots:** steps return no screenshot unless a step asks for one, and a step's picture is not part of the answer. One picture is attached at the end (`return_screenshot` and `wait_after_ms` next to `steps` control it). It shows what the last step that shows anything has led to: the page in Chrome, the window that the step used [in the background](#working-in-the-background), or the screen. `background` in the answer says how that step was carried out. A batch of only files and commands answers with its steps and says nothing about the desktop: no picture and no `foreground_window`, unless `return_screenshot` is `true`.
- **When a step fails:** the batch stops there and returns `isError: true` with the step log and a picture of where things stand; see [Batch failures](./error-codes.md#batch-failures). Steps already done are not undone. A step with `on_fail: "continue"` does not stop the batch.
- **When the person takes control:** the batch always ends, whatever `on_fail` says. This also holds when they stopped the AI and resumed it between two steps, or turned on look only.
- **Asking the person in between:** a `request_human` step with `timeout_ms` waits for the person, and the batch goes on with the next step once they have resumed. If the time is over first, or without `timeout_ms`, the next step fails with `HUMAN_TAKEOVER`. While the step waits, other AI apps can use the desktop.
- **Notable errors:** `INVALID_PARAMS` (`steps` missing, empty, longer than 50, a step that is not an object, a nested `batch`, an unknown `on_fail`; see also [Recipes](#recipes)). All steps are checked for this before the first one runs. Also `LOOK_ONLY` (`save_as` while the AI may only look).
- **Schema note:** the advertised step schema lists a subset of parameters. It has no `pattern`, `mode`, `prompt`, `offset`, `max_chars`, `filter`, `seconds` or `level`, for example, and `tab_id`, `ref`, `value`, `url`, `history` and `accept` only while the Chrome extension tools are on. The server passes every key of a step through, but a client that validates arguments against the schema may reject the others.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `steps` | array of objects | yes, or `recipe` | | 1 to 50 steps, each with a required `action`. |
| `steps[].on_fail` | string: `stop`, `continue` | no | `stop` | What the batch does when this step fails. |
| `target_window` | string | no | | Default target for steps without `target_window` or `hwnd`. |
| `hwnd` | integer | no | | Default window handle for steps without `target_window` or `hwnd`. |
| `background` | boolean | no | `false` | Default for steps without `background`; see [Working in the background](#working-in-the-background). |
| `tab_id` | string | no | | Default tab for `chrome_*` steps without `tab_id`. |
| `reason` | string | no | | Reason for the steps that give none of their own; see [Common parameters](#common-parameters). |
| `save_as` | string, at most 60 characters | no | | Keep the steps under this name once all of them have worked. |
| `recipe` | string | no | | Run the steps kept under this name instead of `steps`. |
| `values` | object | no | | What goes into the gaps of the steps, for example `{"month": "March"}`. |
| `return_screenshot` | boolean | no | `true`; `false` for a batch of only files and commands | Attach a picture after the batch. |
| `wait_after_ms` | integer | no | | Take that picture after exactly this time (0 to 3000). Not used for a page in Chrome. |

The answer (inside the untrusted-content marker) has these fields, and those of [the answer to an action](#the-answer-to-an-action) that go with the screenshot:

| Field | Meaning |
| --- | --- |
| `ok` | `true` when every step worked. `false` when a step with `on_fail: "continue"` failed. |
| `completed_steps` | Number of steps that worked. |
| `failed_steps` | Number of steps that failed; only when there are any. `isError` stays `false` when the batch reached its end. |
| `steps` | One entry per step: `step`, `action`, `ok`, `summary`, and `output` with up to 500 characters of the step's text. A failed step has `error_code` and `error` instead, and `screen` with the list of controls when the code is `AMBIGUOUS`, or with what is in a menu when it is `ELEMENT_NOT_FOUND`. `note` says so when a `clipboard` read found nothing new. |
| `saved_as` | Name of the recipe that was kept. |
| `note` | Why the steps were not kept, when `save_as` was given and a step failed or the file could not be written. |

```json
{ "name": "deskuse", "arguments": { "action": "batch", "target_window": "Notepad", "steps": [ { "action": "hotkey", "keys": ["ctrl", "h"] }, { "action": "type", "find": "Find", "text": "2025", "clear_first": true }, { "action": "type", "find": "Replace", "role": "field", "text": "2026", "clear_first": true }, { "action": "click", "find": "Replace all" } ] } }
```

#### Recipes

A recipe is the list of steps of a batch, kept under a name. A model that has worked out how a task is done can keep the steps with `save_as` and run them again later with `recipe`, in one call.

- **Keeping:** `save_as` keeps the steps after all of them have worked in this call. If one fails, nothing is kept and the answer says so in `note`. While the AI may only look, `save_as` is refused with `LOOK_ONLY`.
- **Gaps:** `{{month}}` in any text of a step is a gap that `values` fills in, in the call that keeps the recipe and in every later one. A value is a string, a number or a boolean. If one is missing, nothing runs: `INVALID_PARAMS: 'values' lacks: month`.
- **What cannot be kept:** whatever holds only for one moment. That is `element_id`, `observation_id`, `hwnd`, `x` and `y` (except those that place a window in `window_control`), the points and numbers of a drag, `via`, `region`, `session_id` and `tab_id`. A step in a page of Chrome (`chrome_*`) cannot be kept either, and the call fails with `INVALID_PARAMS`. An `hwnd` next to `steps` is refused too, unless there is a `target_window` as well; the recipe keeps only that one. Name controls with `find` and windows with `target_window`. Text that matches a [redaction rule](./policy.md#redaction-rules) is refused as well; put a gap in its place. All this is checked before the first step runs.
- **Running:** a recipe runs like any other batch. Every step is checked by the policy again and can ask for approval. The recipe's `target_window` applies unless the call names another one.
- **Names:** letters and digits in any language, at most 60 characters. Names that differ only in capitals, spaces and signs are the same recipe. Keeping one under a name that exists replaces it.
- **Listing:** [`status`](#desktop_status) lists the recipes with the number of steps and the values they need. An unknown name fails with `INVALID_PARAMS` and the names there are.
- **Where:** one JSON file per recipe in `recipes\` in the [data folder](./config.md#data-folder-layout). The person can read, run and delete recipes in the [console](../guides/recipes.md#read-run-or-delete-one-yourself). There is no action that deletes one.

Keep the steps, with a gap for the month:

```json
{ "name": "deskuse", "arguments": { "action": "batch", "target_window": "Ledger", "save_as": "Export report", "values": { "month": "March" }, "steps": [ { "action": "click", "find": "Export" }, { "action": "type", "find": "Month", "text": "{{month}}", "clear_first": true }, { "action": "click", "find": "OK", "role": "button" } ] } }
```

Run them again for another month:

```json
{ "name": "deskuse", "arguments": { "action": "batch", "recipe": "Export report", "values": { "month": "April" } } }
```

## Naming a target

`click`, `move`, `type`, `scroll`, `drag`, `read`, `zoom`, `point`, `find` and `wait` can name a control by what it says. No screenshot is needed first.

```json
{ "name": "deskuse", "arguments": { "action": "click", "find": "Delete", "near": "Invoice 42", "target_window": "Ledger" } }
```

| Parameter | Type | Default | Meaning |
| --- | --- | --- | --- |
| `find` | string, at most 200 characters | | What the control says: its name, label or text. |
| `role` | string | any | Only this kind of control; see [Roles](#roles). |
| `near` | string | | Text next to the wanted control. Of the controls that fit equally well, the one closest to this text is taken. A control in the same row counts as closer than one above or below. If nothing in the window says this text, nothing fits. |
| `nth` | integer, 1 or more | | Which one of several, in the order in which `find` and `AMBIGUOUS` list them. |
| `exact` | boolean | `false` | The whole name or automation ID, or all of a column in the row of a list or of a cell in a table, not a part of it. |

**Order.** A call can say where it acts in three ways. If it gives more than one, the first of these is used: `element_id`, then `find`, then `x` and `y`. For an entry of a menu, `click` has a fourth way, [`menu`](#entries-of-menus), which goes with none of them. `drag` has the same parameters for each end; see [`desktop_drag`](#desktop_drag).

**Where DeskUse looks.** In the window given by `target_window` or `hwnd`, else in the window pinned with `lock_target`, else in the window in front. Menus, lists and dialogs that float above that window belong to it. Sensitive windows and the server's own windows are refused with `POLICY_DENIED`.

**How names are compared.** Without regard to capitals, extra spaces, full-width letters, an ellipsis or colon at the end, the letter for the <kbd>Alt</kbd> key (`&Save`, `Save(S)`) and a shortcut behind a tab. "save as" therefore finds the menu entry "Save As…". Dashes, apostrophes and quotes of any kind are alike: "Don't save" finds "Don’t save". When two names differ only in such things, the one that is written like the text is taken. Two names that end in different letters or numbers in brackets are two names: `Report (2)` does not find "Report (1)".

**Which one is taken.** The best fit, in this order:

1. the exact name;
2. the exact automation ID, or a column in the row of a list, or a cell of a table, that says exactly this;
3. whole words at the beginning of the name;
4. whole words elsewhere in the name;
5. a part of a word;
6. the content of a field or of another column.

If two fit equally well, a control that can be used goes before plain text, and an enabled one before a disabled one. For `type`, a field goes before any other control, so the label next to it is not taken; only a field in whose name the text is no more than a part of a word goes behind them. An entry of a list and the text inside of it count as one. A link, a button or a box in an entry or a cell goes before the entry when both say the same. The title of a page often is the name of a button in it: the page as a whole is not taken then, and what is in the page goes before a tab or a button of the browser with the same name.

**A control without a name** is found by the words in it, or by its tool tip: a button with a picture, for example. So is a row, a tab or a button whose name says something else than what can be read on it. In the background such words stand for the row or the button around them. With the mouse they are clicked where they are.

**When several are equal**, the call fails with [`AMBIGUOUS`](./error-codes.md#ambiguous) and lists them. Repeat it with `nth`, `near`, `role`, or more of the name.

**When it is not there yet.** An action often opens what the next one names. So for 2.5 seconds after the last action, or after a `wait` that saw something appear or change, DeskUse goes on looking for the window in `target_window` and for the control. An action that uses the control also waits until it is enabled, and, when something slides open in a page, until the control stays in its place. If nothing was done in the last 2.5 seconds, the answer comes at once.

**When no control fits:**

- If the call has no `role`, or the role `text`, the pixels of the window are read with Windows OCR. An action then goes to the words themselves. The pixels of a window behind others are taken from the window itself.
- `click`, `move`, `type`, `scroll` and `drag` then ask the program to scroll a control into view that it knows but does not show. Not every program can do that.
- If there is still nothing, the call fails with [`ELEMENT_NOT_FOUND`](./error-codes.md#element_not_found). `find` answers with an empty list instead.
- When the text is that of an entry in the closed menus of the window, the error and the answer of `find` say so and give the way to it, at most five of them. The next call can use it with [`menu`](#entries-of-menus). This holds for menus that Windows draws, without `near`, and with no `role` or the role `menuitem`.

A password field is found by its name, never by its content. Clicking it or typing into it is refused with `POLICY_DENIED`.

In a guest mode the controls and the text are looked up in an observation of the guest, once and without waiting.

### Roles

| `role` | Kinds of control |
| --- | --- |
| `button` | Buttons, also those with a menu |
| `link` | Links |
| `field` | Text fields, combo boxes, documents, number fields, date fields |
| `checkbox` | Check boxes, and buttons, because many programs draw a switch as a button |
| `radio` | Radio buttons |
| `combobox` | Combo boxes |
| `tab` | Tabs |
| `menuitem` | Menu entries |
| `item` | Entries of lists, tables and trees |
| `header` | Heads of columns |
| `slider` | Sliders |
| `text` | Plain text, also text read from pixels |

These names are in the schema. Some other common names work too, for example `textbox`, `option`, `row`, `switch` and `dropdown`. An unknown name fails with `INVALID_PARAMS`.

### Entries of menus

`click` takes `menu`, the way to an entry in the menus of a window, instead of `find`, `element_id` and coordinates. The menus need not be open, and no step has to open them first.

```json
{ "name": "deskuse", "arguments": { "action": "click", "menu": "File > Export as PDF", "target_window": "Ledger" } }
```

- **The way:** the names from the menu bar to the entry, with `>` between them, at most 8. A list of names is accepted too, for a name that has a `>` in it: `"menu": ["View", "Zoom > 100 %"]`. The schema shows only the text.
- **How names are compared:** as with `find`; capitals, an ellipsis, the letter for the <kbd>Alt</kbd> key and the shortcut do not matter. A name can also be written as the answers list it, `Open... (Ctrl+O)` or `Recent >`. A few words of the name are enough, but no part of a word. If two entries of a menu fit equally well, neither is taken.
- **Menus that Windows draws**, as most classic programs have them, are not opened. The program is told the same as when a person opens its menus and chooses the entry. No menu appears on the screen. Without `background` the window comes to the front, as for any click; with `background: true` it stays where it is. `method` is `menu_command`, and `hit.name` is the whole way.
- **Menus that a program draws itself**, for example with WPF, Windows Forms or Electron, and those of browsers, are opened and clicked one after the other, in front and in the background. The answer is that of the last click. Each name after the first is looked for only in the menu that the one before it has opened. A menu that is open already is used as it is; only one that is drawn inside the window is closed and opened again, to tell its entries from others there. One at the end of the way is not clicked again, which would close it: `method` is `none` then. A name that the menu bar does not have is looked for in the menus that are open, for example in that of a right click. If the way leads no further, the menus that were opened are closed again. `prefer_cursorless: false` uses this way for classic programs, too, but only in front. In a guest mode it is always this way.
- **A way that ends at a menu** chooses nothing. A menu that a program draws itself is then open, and the picture shows it. For one that Windows draws, the answer tells what is in it, without a picture:

```json
{
  "ok": true,
  "menu": "File",
  "entries": ["New (Ctrl+N)", "Open... (Ctrl+O)", "Recent >", "Save (Ctrl+S) [gray]", "Save on exit [on]"],
  "note": "Nothing was chosen: this is a menu. Add one of its entries to 'menu'."
}
```

`>` marks an entry that opens another menu, `[on]` one with a mark in front of it, and `[gray]` one that cannot be used now.

- **When it does not work:** a name that is not there fails with [`ELEMENT_NOT_FOUND`](./error-codes.md#element_not_found), and nothing is chosen. The error lists what there is, and a gray entry fails with the same code. An entry on the way that has no menu was clicked by then and may have done something; the error says so. For 2.5 seconds after the last action, DeskUse tries again before it gives up; in a menu that a program draws itself, until it has shown the same entries for 0.7 seconds. A few older programs draw the entries of a Windows menu themselves and give them no names; the call then fails with [`NOT_SUPPORTED`](./error-codes.md#not_supported) and says how to open the menu and click in it.
- **Policy, approvals and the log:** in a menu that Windows draws, the policy rates every entry on the way by the name that it has on the screen, shortcut included, and the whole way as well; the highest rating holds. There is one approval prompt, with the whole way as the name of the control, for example `File > Export as PDF`, and the log says `Chose 'File > Export as PDF' from the menu`. In any other menu, every click on the way is checked on its own, with the name of that entry, and the log has the last one. A click that only closes a menu is not asked about.

## Common parameters

These parameters mean the same thing on every tool that accepts them. Those that name a control are described above.

| Parameter | Type | Meaning |
| --- | --- | --- |
| `target_window` | string | A window title or process name, or a part of one, without regard to case. An exact match goes before a partial one. A sensitive window or one of the server's own windows is matched by its process name only. It must lead to exactly one visible window (none: `FOCUS_FAILED`; several: `AMBIGUOUS`, with up to six candidates and their `hwnd`). Before input, the server brings that window to the foreground and verifies it (two attempts), otherwise `FOCUS_FAILED`. With `background` it stays where it is. |
| `hwnd` | integer | Exact Win32 window handle, from `list_windows` or an observation. Most tools use it only when `target_window` is not given; `window_control` uses `hwnd` first. Unknown handle: `WINDOW_NOT_FOUND`. |
| `background` | boolean | Default `false`. Leave the window where it is, behind the one the person works in; see [Working in the background](#working-in-the-background). |
| `element_id` | integer | Number of an element in an observation (the numbered marks). Numbers come from `observe` only; screenshots after an action and `zoom` do not change them. They are valid for 60 seconds after the observation, then the call fails with `STALE_ELEMENT`. If the control has moved meanwhile, it is looked up again in its window; if that does not lead to exactly one control, the code is the same. Not in the observation: `ELEMENT_NOT_FOUND`. |
| `x`, `y` | number | A point in the pixels of a picture: the one named by `observation_id`, else the latest one, whether it came from `observe`, from an action or from `zoom`. With no picture at all they are screen pixels. A point that is not on any monitor: `INVALID_PARAMS`. |
| `observation_id` | string | The picture that `element_id` or the coordinates refer to. Every screenshot has one. The server keeps the 24 most recent. Unknown or expired: `STALE_OBSERVATION_ID`. |
| `prefer_cursorless` | boolean | Default `true`. For a plain left click on a control, try UI Automation first (Invoke, Toggle or Select; Expand or Collapse for a menu entry with a menu of its own) before moving the real mouse; for a text of more than 500 characters, put it into the field as a whole instead of sending keystrokes. An entry of a list, a table or a tree, a menu that Windows draws, and a box to tick in a WPF program are always clicked with the mouse. |
| `modifiers` | array of strings: `ctrl`, `shift`, `alt`, `win` | Keys held during `click`, `scroll` and `drag`. The call then uses the real mouse. |
| `return_screenshot` | boolean | Attach a screenshot after the action. Default `true` where a tool does not say otherwise, and `false` for the steps of a batch. |
| `wait_after_ms` | integer, 0 to 3000 | Take the screenshot after exactly this time instead of when the screen has come to rest. The time is waited also without a screenshot. Larger values are cut to 3000. |
| `draw_grid` | boolean | Default `false`. Draw a coordinate grid on that screenshot. |
| `reason` | string | Free text shown in the approval prompt when strict approvals are on. It does not change the policy decision. |

**Which tools bring a window to the front.** Actions that send input do, unless they work [in the background](#working-in-the-background). So do `focus_window`, `launch_app`, `window_control` with `focus`, `maximize` or `restore`, and `observe` with `target_window`. `find`, `read`, `zoom`, `point` and `wait` do not, and they do not scroll.

**Waiting for the person.** The server looks at when the person last used the mouse or keyboard:

- before `click`, `move`, `type`, `hotkey`, `scroll` and `drag`;
- before everything that brings a window to the front: `focus_window`, `launch_app`, `window_control` with `focus`, `maximize` or `restore`, or when it changes the window in front, and `observe` with a `target_window` that is not in front.

If that was less than `control_guard.human_yield_cooldown_ms` ago (1500 ms by default), it waits for the rest of the pause. If the person goes on for about 4 seconds, the call fails with `USER_CONTROL`. An `observe` does not fail: it looks at the window where it is, and the answer has `"background": true`. While the person is in control at another DeskUse server, the pause has to be longer, and the call waits for as long as that pause. Calls with `background: true` do not wait. See [human control](../concepts/human-control.md#human-yield).

**Looking only.** While `control_guard.look_only` is on, every action that changes something fails with [`LOOK_ONLY`](./error-codes.md#look_only): mouse, keyboard, windows, programs, clipboard writes, commands, files and the browser. Looking and reading still work. The person can switch it while the server runs.

## Working in the background

With `background: true` an action uses a window where it is, behind the one the person works in. The pointer does not move, no key is pressed, and the window in front stays there. A guide for people: [Let the AI work in the background](../guides/work-in-background.md).

**Which actions take it:** `observe`, `click`, `type`, `hotkey`, `scroll`, `read`, `zoom`, `wait`, `launch_app`, and `batch` for all of its steps. The call has to say which window is meant: with `target_window` or `hwnd`, a window pinned with `lock_target`, an `element_id`, or a point in a picture of one window. Otherwise it fails with `INVALID_PARAMS`. `launch_app` needs none of them, and `wait`, and `read` for a whole window, take the window in front then. `move` and `drag` refuse it. `focus_window` and `window_control` do what they always do, also as steps of a batch in the background. In a guest mode `background` has no effect.

```json
{ "name": "deskuse", "arguments": { "action": "type", "find": "Note", "text": "Paid on Friday", "target_window": "Ledger", "background": true } }
```

**The answer to an action** has `"background": true` and `window` instead of `foreground_window`. `observe` has `"background": true` and names the window in `active_window`; `read` and `zoom` answer as in front. The picture shows only that window, with its menus and dialogs, also when other windows cover it. `x` and `y` of the next call are pixels of that picture. `method` says how it was done:

| `method` | How |
| --- | --- |
| `uia_…` | The control did it itself, through UI Automation. An entry of a list is selected, and opened by a double click. In a program made with WPF a field gets the cursor (`uia_focus`). |
| `bg_postmessage` | A click, as window messages |
| `bg_text`, `bg_wm_char` | Text put into a classic field, or sent character by character |
| `bg_keys` | A shortcut or a key |
| `bg_wheel` | A turn of the wheel |
| `menu_command` | An entry of a menu that Windows draws, chosen with [`menu`](#entries-of-menus) |

`note` says when the answer has to be read with care: the window looks the same as before, so the program may take only real input; or it belongs to a browser that other windows cover completely.

**A program that pushes itself to the front:** the person's window gets the front back at once, also while they are typing. DeskUse looks after that for about 1.5 seconds after an action, and for 5 seconds after a program was started: also during the next steps of a batch, and after the call was answered. While a call waits for what the action brings, with `wait` or `wait_after_ms`, that time is not over. The program stays in front when they went there themselves in that moment: with a click outside of their own window, a double click that opens something, Alt+Tab, Alt+Esc or the Windows key. So it does when their own window was closed, hidden or minimized. What led them to the window in which they are now does not count. Where DeskUse does not see the input, any use of the mouse or the keyboard counts as going to another window. That is so with `--no-guards`, and while a window that runs as administrator is in front.

**What is refused.** What only real input does fails with [`NOT_SUPPORTED`](./error-codes.md#not_supported) before anything is done, and the message says what to do instead, mostly to call again with `background=false`:

- `move` and `drag`;
- a click with another button, and with it the context menus of a right click; a triple click, `hold_ms` and `modifiers`;
- shortcuts with the Windows key;
- opening a menu that Windows draws with a click; its entries can be chosen with [`menu`](#entries-of-menus), as the message says;
- a double click in a WPF program, and every click in one made with Tk;
- `press_enter` and shortcuts where the program takes no messages, and controls that take neither UI Automation nor messages.

A window that waits for the answer to one of its own dialogs takes nothing until the dialog is closed; the message says so. A window of a program with administrator rights fails with [`INPUT_BLOCKED`](./error-codes.md#input_blocked), unless DeskUse has them too.

**`type` without a target** works only where a classic text field, or a field of a page, has the cursor of that window. Otherwise the call fails with `NOT_SUPPORTED`; name the field. In a password field it fails with `POLICY_DENIED`.

**A browser that is covered completely**, or an app built on one, stops drawing. It still carries out clicks and text, but the picture and the texts can be old, and the wheel does nothing. A strip of the window that stays visible is enough. For Chrome, the `chrome_*` actions work without that limit.

**A Windows Forms program that is covered** loses some clicks: those on labels and pictures, and double clicks on the rows of a table. It asks Windows what lies at that place. The answer has a `note` when that can have happened.

**Another window of the same browser** in front of the person: all windows of a browser share one keyboard. While the AI types or presses keys, its window is in front, for about 0.15 seconds with a short text, and then the person's window is again. DeskUse waits for a pause in their typing before that, at most 1.5 seconds. The same holds for two windows of any other program that has them in one thread.

**What is different for the person:** their mouse and keyboard do not pause the AI, and calls do not wait for them. With strict approvals, a `hotkey` with Enter or Space is always asked about (rule `activation_key_unverified`). The emergency stop, a takeover, look only, the policy and the log are the same as in front. Under look only, the actions that only read still work, unless the window is minimized.

**When the person prefers it** (`control_guard.prefer_background` in [`config.json`](./config.md#control_guard)), a call that names a window and leaves `background` out is tried in the background first, and in front when that fails with `NOT_SUPPORTED`, for example `type` without a field. This holds for the actions listed above and for `find`. `launch_app` opens its window behind. `background: false` turns it off for one call.

## Result format

Every `tools/call` that is answered returns a JSON-RPC result, also when the tool fails:

```json
{ "content": [ { "type": "text", "text": "..." } ], "isError": false }
```

- **JSON is compact.** Text items hold JSON without line breaks or indentation. The examples on this page are laid out for reading.
- **A screenshot is an `image` item** (base64, JPEG unless `capture.image_format` is `PNG`). The `text` item about it follows.
- **Tool error:** `isError` is `true`, and the first `text` item holds `{"error":"<CODE>","message":"<CODE>: <detail>","elapsed_ms":<number>}`. For `AMBIGUOUS` between controls, and for `ELEMENT_NOT_FOUND` with a menu, a second `text` item lists the controls or entries, inside the untrusted-content marker, because their names are text from the screen. Codes: [Error codes](./error-codes.md). A failed batch has a different shape; see [Batch failures](./error-codes.md#batch-failures).
- **Internal error:** if a call runs into a bug, for example in the parser of a damaged PDF, it ends with the JSON-RPC error `-32603` and the server goes on.
- **A call that is taken back** gets no answer. A client takes a call back with `notifications/cancelled`; Claude Code does that when you press <kbd>Esc</kbd>. See [`CANCELLED`](./error-codes.md#cancelled).

### The answer to an action

`click`, `move`, `type`, `hotkey`, `scroll`, `drag`, `window_control`, `launch_app`, `focus_window` and `batch` answer with a screenshot, unless the call or its default says otherwise, and a `text` item. The next call can use the pixels of this screenshot, so no `observe` is needed in between. The screenshot has no numbered elements; the numbers of the last `observe` stay valid.

```json
{
  "ok": true,
  "method": "uia_invoke",
  "detail": "Cursorless uia_invoke on 'Save'",
  "hit": { "type": "Button", "name": "Save" },
  "foreground_window": { "hwnd": 1573420, "title": "Save As", "process_name": "notepad.exe" },
  "observation_id": "<observation_id>",
  "image_size": [1280, 720],
  "capture_rect": [0, 0, 1920, 1080],
  "screen": { "changed": true, "area": [412, 180, 868, 540], "waited_ms": 212 }
}
```

| Field | Meaning |
| --- | --- |
| `ok`, `method`, `detail` | What was done and how: `uia_…` through UI Automation, `bg_…` with a message to the control or its window, `menu_command` for an entry of a menu that was not opened, `send_input…` with the real mouse or keyboard, `guest_…` through a guest agent. |
| `hit` | The control that was hit: `type`, `name` (at most 80 characters, never for a password field), and `enabled: false` when it is disabled. In the answers of `wait` and of `scroll` with `find` also its state as in [`observe`](#desktop_observe); after a click the picture shows it, or `find` tells. Missing when nothing is known about it. |
| `note` | Something to know, for example that the control had moved and was found at its new place, or that a picture from the background can be old. |
| `shows` | After `type`: what the field says now, when that is not the text that was typed. A field can have a limit, change what it gets, or not take all of it. After a choice from a list: what the field says, when that is not the entry. `""` means that the field is empty: it has refused the text, or its page has taken it away. A number field of a page is also empty for its page when the text in it is no number, such as `1999-10`, although the picture still shows it. |
| `background`, `window` | Only for an action [in the background](#working-in-the-background): `true`, and the window that was used (`hwnd`, `title`, `process_name`), or `closed` when it is gone. |
| `foreground_window` | The window in front now. Missing for an action in the background. |
| `refocused_target_window` | The window that had to be brought to the front first. |
| `observation_id`, `image_size`, `capture_rect` | The screenshot: its ID, its size in pixels, and the part of the screen it shows (left, top, right, bottom, in screen pixels). |
| `screen.changed` | Whether anything on the screen looks different after the action. |
| `screen.area` | The part of the picture that changed: left, top, right, bottom, in pixels of the picture. Missing when nothing changed, or when the change was on another monitor than the picture. |
| `screen.note` | Says so when the change was on another monitor. |
| `screen.still_changing` | `true` when the picture was taken while something was still changing. Otherwise missing. |
| `screen.waited_ms` | How long DeskUse waited for the picture. |
| `locked_window_closed` | `true` when the window pinned with `lock_target` is gone. The lock is cleared and there is no screenshot. |

**When the screenshot is taken.** When the screen has come to rest: about 150 ms after an action that changes nothing visible, later while a menu opens or a page builds up. While the screen keeps changing, DeskUse waits at most about 0.9 seconds. While the program does not answer, or the mouse pointer shows that it is busy, it waits up to 1.5 seconds. For what takes longer, use [`wait`](#desktop_wait).

Only changes that belong to the action count: those of the program that is worked with, of windows that opened or came to the front since, and of the place where the window was. A blinking text cursor does not count. An animation that keeps playing in one place is recognized after a moment and is then left out for the next actions.

`screen` is missing when the changes were not watched: with `wait_after_ms` in the call, without a screenshot, in a guest mode, and where Windows does not report changes. In the last two cases DeskUse waits a fixed 180 ms.

**What the screenshot hides.** Sensitive windows are black where they can be seen. Password fields of the captured window (or of the foreground window) are black too. The server asks UI Automation for them and waits at most 400 ms. Without an answer in time it hides the password fields it saw in the same window during the last 60 seconds; if it saw none, the screenshot is sent without password masks.

### Text from the screen

- **Untrusted-content marker:** text that comes from the screen or the web is returned inside `<UNTRUSTED_DESKTOP_OBSERVATION>` and `</UNTRUSTED_DESKTOP_OBSERVATION>`: `status`, window lists, observations, `find`, `read`, `zoom`, `wait`, clipboard reads, the answers to actions (except `lock_target` and `unlock_target`, clipboard writes, `point`, `notify`, `switch_mode` and `request_human`), the list of controls of `AMBIGUOUS` and the entries of a menu, `browser_list_tabs`, `browser_navigate` with `new_tab`, `browser_dom_snapshot` and `browser_scrape`. Inside wrapped text, anything that reads as one of the two tags (any letter case, spacing or separator) has its `<` replaced by `&lt;`. File, document, shell and process results are not wrapped. See [privacy](../concepts/privacy.md).
- **Error messages** are not wrapped. They are scrubbed like other text, and any spelling of the marker tags in them is neutralized.
- **Redaction:** known secret formats in text results are replaced by `[REDACTED:<RULE>]`; titles of sensitive windows are replaced by `[REDACTED_SENSITIVE_WINDOW]`.

### When calls wait or are refused

- **Stopped states:** during an emergency stop or a human takeover, every tool except `desktop_status` (action `status`) returns `EMERGENCY_STOPPED` or `HUMAN_TAKEOVER`.
- **The person uses the PC:** when their input pauses the AI, the call waits up to 45 seconds for control to come back. `observe`, `list_windows`, `find`, `read`, `zoom` and `wait` are then carried out from the beginning. Any other call ends with [`CONTROL_RETURNED`](./error-codes.md#control_returned). If control does not come back, the call ends with [`USER_CONTROL`](./error-codes.md#user_control). Their input does not pause what the AI does [in the background](#working-in-the-background).
- **One at a time:** tools that work with the desktop (all `desktop_*` tools except `desktop_status`, `desktop_list_windows`, `desktop_wait`, `desktop_notify` and `desktop_request_human`; `focus_window`; `batch`) run one at a time across all clients of a server.
- **Several servers on one desktop:** every app that uses DeskUse over stdio starts a server of its own. Only one server at a time uses the mouse, the keyboard, windows or the clipboard. The others wait for up to 45 seconds; then the call fails with [`TIMEOUT`](./error-codes.md#timeout), and nothing was done. Looking does not wait: `observe` without `target_window`, `list_windows`, `find`, `read`, `zoom` and `point`. Neither do `observe`, `click`, `type`, `hotkey` and `scroll` with `background: true`; `control_guard.prefer_background` alone does not change that. A batch with a step that needs a turn keeps it to its end, except while a `request_human` step waits for the person.
- **stdio:** in stdio mode all tool calls run one after another, in the order in which they came, so a call that waits holds up every later call. Other requests, such as `ping` and `tools/list`, are answered at once. See [Limits of stdio mode](../clients/index.md#limits-of-stdio-mode).

## Desktop tools

### `desktop_status`

Returns the engine state and recent activity. It is the only tool that works while the AI is stopped.

- **`deskuse` action:** `status`
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result:** JSON with the fields below, inside the untrusted-content marker.

| Field | Meaning |
| --- | --- |
| `runtime` | `state`, `isolation_mode`, `locked_hwnd`, `public_url`, `tunnel_provider`, `tunnel`, `has_observation`, `latest_observation_ms`, `total_actions`, `user_yield_reason`, `recent_actions`. Each of the `recent_actions` has `timestamp`, `tool`, `action`, `summary`, `status`, `elapsed_ms`, `risk_level` and `detail`; they mean the same as in the [action log](./http-api.md#console-api-1). They are scrubbed of secrets. For a key that types a character, the summary does not say which. The tunnel status `message` is always in English, whatever the UI language. |
| `desktop` | `usable`, and when it is `false`, `why`: the desktop is locked or shows a UAC prompt, the window of the Remote Desktop client is minimized or closed, or a program with administrator rights is in front. In the last case Windows drops the input of DeskUse, but looking, and working in the background, still work. Not present in a guest mode. |
| `recipes` | The kept [recipes](#recipes), at most 100: `name`, `steps` (how many), and `values` (the names of its gaps). Missing when there are none. |
| `isolation` | The isolation backends. `sandbox` and `hyperv` are `available: false` unless a guest agent is configured (see [`desktop_switch_mode`](#desktop_switch_mode)). |
| `monitors` | The monitors with position, work area and scaling. |
| `tools_count`, `autonomous_mode`, `compact_tool_mode`, `uptime_sec` | Number of listed tools, whether approvals are off, whether only `deskuse` is listed, and how long the server has been running. |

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
- **When to use it:** to see what is there. To act on something whose name is known, use `find` in the action itself; every action returns a screenshot of its own.
- **Policy level:** L0. Denied (`POLICY_DENIED`) when `hwnd` or `target_window` points at a sensitive window or at the server's own windows.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **What is captured:** the window given by `hwnd`; else the window locked with `window_control` `lock_target`; else monitor `monitor_index`. With `target_window`, that window is first brought to the foreground. If the person goes on using the mouse or the keyboard, or with `background: true`, it stays where it is, and the picture shows only that window.
- **Result:** an `image` item, then a text item (inside the untrusted-content marker) with `observation_id`, `mode`, `image_size`, `capture_rect`, `active_window`, `redacted_regions`, `ocr_used`, `visual_hint`, `timing_ms`, `elements_count` and `elements`; `background: true` when the window stayed where it is, and then perhaps a `note` that the picture can be old.
- **Notable errors:** `WINDOW_NOT_FOUND`, `FOCUS_FAILED`, `AMBIGUOUS`, `POLICY_DENIED`, `LOOK_ONLY` (only when `target_window` would have to be brought to the front), `INTERNAL` (for example when the screen is locked).

Each entry of `elements` holds what is needed to choose and use the control:

| Field | Meaning |
| --- | --- |
| `id` | The number, for `element_id`. |
| `type` | The kind of control, for example `Button`, `Edit` or `OcrText` (text read from pixels). |
| `name` | What it says: its name, else the words in it, else its tool tip. A password field is called `[PASSWORD_FIELD]`. |
| `aid` | The automation ID; only when there is no name. |
| `value` | Its content, when it has any that differs from the name: the first 200 characters, with `…` when there is more. For a row of a list with columns, what stands in the other columns: `Size: 10 KB, Kind: Text`, up to 200 characters for each and 600 for all of them. Missing for a link with a longer address. Never for a password field. |
| `checked` | Of a box, a switch or a button that stays down: `true`, `false`, or `"partly"` when only some of what it stands for is ticked. Missing when the program does not tell. |
| `selected` | `true` for the radio button, the tab or the entry that is chosen. Otherwise missing. |
| `open` | `true` when its branch, section, list or menu is open; `false` for a branch or a section that is closed. |
| `enabled` | `false` for a disabled control, and for every control of a window that waits for the answer to its own dialog. Otherwise missing. |
| `bbox` | Its place in the picture: left, top, right, bottom, in pixels. |
| `src` | Where it comes from, when that is not UI Automation: `ocr`. |

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `hwnd` | integer | no | | Capture this window (its top-level window). |
| `target_window` | string | no | | Bring this window to the foreground before capturing. The capture still covers the whole monitor, not just this window. |
| `background` | boolean | no | `false` | With `target_window` or `hwnd`: a picture of that window where it is; see [Working in the background](#working-in-the-background). |
| `monitor_index` | integer | no | `0` | Monitor to capture (0-based) when no window is given or locked. |
| `include_som` | boolean | no | `true` | Draw the numbered marks. |
| `include_ocr` | boolean | no | automatic | `true` or `false` forces OCR on or off. Omitted: OCR runs when UI Automation finds fewer than `capture.ocr_min_uia_elements` (8) elements with a name or a value, not counting the title bar, the menus and the scroll bars, and `capture.enable_ocr_fallback` is on; with the fallback off, or `ocr_min_uia_elements` set to 0, it does not run. The description sent to the model states the same rule with the configured numbers. |
| `draw_grid` | boolean | no | `false` | Draw a coordinate grid on the image. Has an effect only with `include_som`. |

```json
{ "name": "deskuse", "arguments": { "action": "observe", "target_window": "Notepad", "include_ocr": false } }
```

### `desktop_find`

Lists the controls of a window that say something, the best fit first. It touches nothing, does not bring the window to the front and does not scroll. Use it to see what an ambiguous name could mean, or whether something is there at all.

- **`deskuse` action:** `find`
- **Policy level:** L0. Sensitive windows and the server's own windows are refused with `POLICY_DENIED`.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Result** (inside the untrusted-content marker): `found` (how many fit), `elements` (the first 20), `window` (`hwnd`, `title`, `process_name`), and `note` when nothing was found or a place is missing. When nothing on the screen fits but an entry in the closed menus does, `in_menus` lists the ways to it, for example `["File > Export as PDF"]`; use one with [`click` and `menu`](#entries-of-menus).
- **Each element** has `nth` (to use in the next call), `type`, `name`, `value` when it has content, `checked`, `selected`, `open` and `enabled` as in [`observe`](#desktop_observe), and `bbox` in the pixels of the last picture. A control that the last picture does not show, for example after `zoom` or on another monitor, has no `bbox`; use it with `find` and `nth`.
- **Nothing found is not an error:** `found` is 0. That answer comes 2.5 seconds after the last action at the earliest, because what that action opens may still come. `note` says what it may be: the control is scrolled out of sight ([`scroll`](#desktop_scroll) with the same `find` brings it into view), it has another role, or the page of a covered browser cannot be seen.
- **A program that does not answer** is waited for up to 2.5 seconds. Then the call fails with [`TIMEOUT`](./error-codes.md#timeout), because nothing is known about its controls.
- **Text in pixels** is found too, also in a window behind others. A browser that is covered completely does not draw, so its pixels can be old.
- **Notable errors:** `INVALID_PARAMS` (no `find`, an unknown `role`), `TIMEOUT`, `FOCUS_FAILED` (no window matches, or none is in front), `AMBIGUOUS` (for `target_window`), `WINDOW_NOT_FOUND`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `find` | string | yes | | What the control says; see [Naming a target](#naming-a-target). |
| `role`, `near`, `exact` | | no | | See [Naming a target](#naming-a-target). |
| `target_window`, `hwnd` | | no | pinned window, else the one in front | Where to look; see [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "find", "find": "Delete", "role": "button", "target_window": "Ledger" } }
```

```json
{
  "found": 2,
  "elements": [
    { "nth": 1, "type": "Button", "name": "Delete", "bbox": [860, 212, 918, 236] },
    { "nth": 2, "type": "Button", "name": "Delete", "bbox": [860, 244, 918, 268] }
  ],
  "window": { "hwnd": 1573420, "title": "Ledger", "process_name": "ledger.exe" }
}
```

### `desktop_read`

Returns the text of a window (a page, a document, the output of a terminal), of one control, or of what is selected, also what is scrolled out of sight.

- **`deskuse` action:** `read` (aliases `read_text`, `get_text`)
- **Policy level:** L0. The text is redacted. Sensitive windows and the server's own windows are refused with `POLICY_DENIED`. While a sensitive dialog of a window is open, the text of that window as a whole is refused too; one control of it can still be read with `find`.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **What is read:** with `selection`, what is selected in the control with the keyboard focus; else the control named with `element_id`, `find` or `x` and `y`; else the whole window.
- **A whole window** is read in one of two ways, and `text_of` says which. When it is there for one text, the answer is that text (`document`): the page of a browser, or a document that fills at least half of the window. Everything else, a form, a chat, a mail program with a list next to the mail, gives what all controls in view say, row by row, with the texts of long fields behind the rows (`window`). A box that is ticked is `[x] Gift`, one that is not `[ ] Gift`, and the radio button that is chosen `(x) Small`. A form stays one however large its field for notes is: two other fields that are filled in are enough, or three that are empty. An open dialog or menu comes first, under its name.
- **A browser** prepares the text of a page when somebody asks for the first time, so the first call can take up to half a second longer.
- **Long texts** come in parts. `next_offset` in the answer is the `offset` for the next part. A terminal is read from its end by default, everything else from the beginning. At most 400,000 characters of a text are taken into account.
- **Result** (inside the untrusted-content marker): one line of JSON, then the text itself.
- **Notable errors:** `NOT_SUPPORTED` (the control is a password field, its program does not answer, no text was found, or a guest mode is active), `FOCUS_FAILED` (`selection` of a window that is not in front), `STALE_ELEMENT` (another window covers the control), `ELEMENT_NOT_FOUND`, `AMBIGUOUS`, `POLICY_DENIED`.

| Field of the JSON line | Meaning |
| --- | --- |
| `window` | `hwnd`, `title`, `process_name` |
| `method` | How the text was read; see below. |
| `text_of` | For a whole window: `document` or `window`; see above. |
| `chars` | Length of the whole text. |
| `from` | Where the returned part begins. |
| `next_offset` | Where the next part begins; only when there is more. |
| `note` | Says so when nothing is selected, or when the page of a browser tells no text. |

DeskUse tries these ways in order. The first one that gives a text is used. For a whole window, `window_text` counts only with at least 40 characters. With fewer from `controls`, or from fewer than `capture.ocr_min_uia_elements` controls, the pixels are read too, and are used when they say much more:

| `method` | Where the text comes from |
| --- | --- |
| `ui_automation` | The document or control as the program describes it. |
| `window_text` | The text that the main control of the window tells Windows. Whole window only. |
| `controls` | What the controls say, row by row: all controls of the window with the texts of its fields, or the named control and what is inside of it, for example the words of a label. |
| `ocr` | The pixels of the window, read with Windows OCR: only what is scrolled into view. Characters can be wrong. |

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `selection` | boolean | no | `false` | Only what is selected. The window has to be in front. |
| `offset` | integer | no | `0`; for a terminal, `max_chars` before the end | Where to begin, in characters. A negative number counts from the end. |
| `max_chars` | integer, 100 to 40000 | no | `8000` | Most characters returned. Values outside the range are clamped. |
| `find`, `role`, `near`, `nth`, `exact`, `element_id`, `x`, `y`, `observation_id` | | no | | One control instead of the window; see [Naming a target](#naming-a-target). |
| `target_window`, `hwnd` | | no | pinned window, else the one in front | See [Common parameters](#common-parameters). |
| `background` | boolean | no | `false` | One control, also when other windows cover it; see [Working in the background](#working-in-the-background). Not with `selection`. |

The last 2,000 characters of a terminal:

```json
{ "name": "deskuse", "arguments": { "action": "read", "target_window": "WindowsTerminal", "offset": -2000 } }
```

### `desktop_zoom`

Returns a part of the screen enlarged, for what is too small to read in a screenshot.

- **`deskuse` action:** `zoom`
- **Policy level:** L0. The same places are hidden as in a screenshot. Naming a control in a sensitive window is refused with `POLICY_DENIED`.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Size:** up to three times as large as on the screen, but no edge longer than `capture.max_image_edge` (1280 pixels). A part that is larger than that is made smaller to fit.
- **Result:** an `image` item, then a text item with `observation_id`, `image_size`, `capture_rect`, `enlarged` (the factor) and `note`.
- **The next call** can use `x` and `y` in the pixels of this picture. To go back to an earlier picture, pass its `observation_id`. `element_id` still refers to the last `observe`.
- **Notable errors:** `INVALID_PARAMS` (nothing named, or `region` is not `[left, top, right, bottom]`), `STALE_ELEMENT` (another window covers the control), `ELEMENT_NOT_FOUND`, `AMBIGUOUS`, `NOT_SUPPORTED` (guest mode), `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `region` | array of 4 numbers | one of `region` or a target | | `[left, top, right, bottom]` in the pixels of the last picture, or of the one named by `observation_id`. It goes before any other target. At least 24 by 24 screen pixels are shown, and only the monitor on which its middle lies. |
| `find`, `role`, `near`, `nth`, `exact`, `element_id` | | see above | | A control, shown with some of its surroundings; see [Naming a target](#naming-a-target). |
| `x`, `y` | number | see above | | A point. A quarter of the width and height of the monitor around it is shown. |
| `observation_id` | string | no | latest | The picture that the numbers refer to. |
| `target_window`, `hwnd` | | no | pinned window, else the one in front | Where `find` looks. |
| `background` | boolean | no | `false` | Enlarge a part of that window, also when other windows cover it; see [Working in the background](#working-in-the-background). |

```json
{ "name": "deskuse", "arguments": { "action": "zoom", "region": [900, 40, 1280, 200] } }
```

### `desktop_click`

Clicks a control by what it says, by its number, or at a point in the screenshot, or chooses an entry of a menu by the way to it.

- **`deskuse` action:** `click`
- **Policy level:** L1; L3 for high-risk processes or element text (for example "Pay", "Delete", "Send"); L4 for sensitive windows, password fields and the rate limit. When both the element in the observation and the element now under the point are known, the stricter decision applies.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Checks before clicking:** the person's hands are off the mouse and keyboard; the target window is in front; the point lies on a monitor; the window under the point is the expected one; the control is still what it was; the window is not one of the server's own.
- **A covered or moved control:** when something lies over the middle of a control, another place on it is used. In a page this also holds for what the page itself puts there, an open list for example. A control that is covered completely, by a header that stays at the top or by a banner, is scrolled to where it is free, and so is one that is cut off by its list. When that does not help, as behind a dialog, the page goes back to where it was, and the call fails with `STALE_ELEMENT`. Neither is a place used where a button lies that is not meant: a row is clicked beside its "Delete". A numbered control that has moved is looked up again in its window; the answer says so in `note`. Among several with the same name it is the one that has the same things beside it.
- **Input:** a plain left click on a control tries UI Automation Invoke, Toggle or Select first when `prefer_cursorless` is true. A menu entry that has a menu of its own is opened (`method` is `uia_expand`), or closed when it is open (`uia_collapse`); one that Windows draws gets a real click. An entry of a list, a table or a tree gets a real click, which selects it as with a hand; a double click opens it. So does a check box, a radio button or a toggle button of a WPF program, because UI Automation would only set it and the program would hear of no click. Points, right, middle and double clicks, `modifiers` and `hold_ms` use the real mouse. The pointer goes back to where the person had it a moment later (`restore_cursor_after_fallback` in `policy.yaml`). Two clicks in two calls or two steps of a batch are never taken for a double click: outside of buttons, DeskUse waits for the time that Windows gives a double click, half a second by default, before it clicks the same place again. For a double click there is `clicks: 2`.
- **With `menu`** the entry is chosen as described under [Entries of menus](#entries-of-menus). Together with `find`, `element_id`, `x` or `y` the call fails with `INVALID_PARAMS`. Leave out `role`, `near`, `nth`, `button`, `clicks`, `hold_ms` and `modifiers` too: they are for clicks on a control.
- **After an approval** (strict approvals), the target is looked at again. If it is no longer what the person approved, nothing is done and the call fails with `STALE_ELEMENT`.
- **Answer:** see [The answer to an action](#the-answer-to-an-action).
- **Notable errors:** `INVALID_PARAMS`, `ELEMENT_NOT_FOUND`, `AMBIGUOUS`, `STALE_ELEMENT`, `STALE_OBSERVATION_ID`, `FOCUS_FAILED`, `WINDOW_NOT_FOUND`, `INPUT_BLOCKED`, `LOOK_ONLY`, `POLICY_DENIED`, `USER_CONTROL`, `CONTROL_RETURNED`, `TIMEOUT`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `find`, `role`, `near`, `nth`, `exact` | | one target: `element_id`, `find`, `x` and `y`, or `menu` | | The control by what it says; see [Naming a target](#naming-a-target). |
| `menu` | string, or a list of strings | see above | | The way to an entry of a menu, for example `File > Export as PDF`; see [Entries of menus](#entries-of-menus). |
| `element_id` | integer | see above | | Element number from an observation. |
| `x`, `y` | number | see above | | A point in the picture. |
| `observation_id` | string | no | latest | Picture the number or point refers to. |
| `target_window`, `hwnd` | | no | | Window to focus and verify first. |
| `background` | boolean | no | `false` | Leave the window where it is; see [Working in the background](#working-in-the-background). |
| `button` | string: `left`, `right`, `middle` | no | `left` | Mouse button. `left` is the one that presses buttons and `right` the one for context menus, also when the buttons are swapped in Windows. |
| `clicks` | integer, 1 to 3 | no | `1` | Number of clicks. |
| `hold_ms` | integer, 0 to 10000 | no | `0` | Hold the button this long. It is then pressed once, whatever `clicks` says. Larger values are cut to 10000. |
| `modifiers` | array of strings: `ctrl`, `shift`, `alt`, `win` | no | | Keys held during the click. |
| `prefer_cursorless` | boolean | no | `true` | Try UI Automation before real input. |
| `return_screenshot`, `wait_after_ms`, `reason` | | no | | See [Common parameters](#common-parameters). |

Add a second file to a selection:

```json
{ "name": "deskuse", "arguments": { "action": "click", "find": "report-2026.pdf", "role": "item", "modifiers": ["ctrl"], "target_window": "Downloads" } }
```

### `desktop_move`

Rests the mouse pointer on something without clicking, for menus and hints that open by themselves.

- **`deskuse` action:** `move` (aliases `hover`, `mouse_move`)
- **Policy level:** L1. No policy-engine evaluation (so no keyword rules and no rate limit); sensitive windows and the server's own windows are refused with `POLICY_DENIED`.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **The pointer stays there.** It does not go back to where the person had it.
- **Answer:** see [The answer to an action](#the-answer-to-an-action). The screenshot shows what has opened.
- **Notable errors:** as for `desktop_click`, and `NOT_SUPPORTED` when the guest agent of a guest mode is of version 2.1.1 or older.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `find`, `role`, `near`, `nth`, `exact`, `element_id`, `x`, `y`, `observation_id` | | one target | | See [Naming a target](#naming-a-target). |
| `target_window`, `hwnd` | | no | | Window to focus and verify first. |
| `return_screenshot`, `wait_after_ms`, `reason` | | no | | See [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "move", "find": "Sort by", "role": "menuitem", "target_window": "File Explorer" } }
```

### `desktop_type`

Types Unicode text into a field named by what it says, into an element, at a point, or into the focused control.

- **`deskuse` action:** `type` (aliases `input`, `type_text`)
- **Policy level:** L1; L3 for example for terminals and administrator windows, or `press_enter` in a messaging app; L4 for text matching a deny pattern, password fields and sensitive windows. With `x` and `y` the click that focuses the point is checked as well. Also L3 when the call would activate a control whose name or automation ID matches a risk keyword: Enter (`press_enter`, or a line break in `text`) in the control typed into, or a target that is not a text field (or, with no target, such a focused control), which the server may click to focus or which a typed space or line break would press (rule `high_risk_element_key`).
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Where the text goes:** into the control named with `element_id` or `find`; else the server first clicks at `x`, `y`; else into the focused control of the foreground window. With `find`, fields go before labels and buttons. Without `target_window` or `hwnd`, typing into a browser window whose title shows an AI chat (Gemini, AI Studio, Claude, ChatGPT) is refused with `FOCUS_FAILED`.
- **As from the keyboard:** the field is clicked, and the program gets one character after the other. So it can check them, fill in a mask or look something up, and it hears when the field is left. Longer texts go in faster: those with more than 500 characters as a whole, where the field takes that.
- **What is in the field already:** `clear_first: true` replaces it. Otherwise the text is added at the end of the field. At a point given with `x` and `y` it goes to where the click put the cursor, and without a target to where the cursor is.
- **A drop-down list** takes the text of one of its entries: the list is opened, looked through as a whole, also where it has to be scrolled, and the entry is chosen. An entry that says just the text goes before one that only contains it, and a part of a word does not count: `Male` does not choose `Female`. Nor does the end of a range: `10:00` chooses `10:00 - 11:00` and not `09:00 - 10:00`, and `10 GB` does not choose `5 GB - 10 GB`. When two differ only in their capitals, the one that is written like the text is chosen. Capitals may be left out: `ohio` chooses `Ohio`, and where the list may have more entries than those that were seen, the answer has a `note`. When the choice opens a dialog, or the field shows another entry afterwards, <kbd>Enter</kbd> is not pressed (`press_enter`), and the `note` says so. When no entry says the text, or more than one fits, nothing is chosen, and the call fails with `ELEMENT_NOT_FOUND` or `AMBIGUOUS` and names the entries. The message says so when the list could not be looked through to its end. When the program is still busy with the choice after some seconds, the call fails with `TIMEOUT`, and only the field tells what came of it.
- **A field for a date or a time** takes `2026-12-24`, `18:05`, `2026-12-24T18:05` or, where only a month is asked for, `2026-12`. DeskUse puts each part where the field has it, in the order of the country. This holds for the fields of a page, those of Windows, and those of Qt. A date that can be read in two ways, such as `03/04/2026`, is refused with `INVALID_PARAMS`, and so is one that does not exist. Afterwards the field says just this date or time, or the call fails with `NOT_SUPPORTED` and the field says what it said before: the date lies outside of its limits, for example, or nothing tells which of its numbers is the day. A part that says the right number already is left alone. When the page answers while the date is typed, with a dialog, by drawing the field anew or by going on to the next field, the call can fail with `STALE_ELEMENT` or have a `note`. A part of the date can be in the field then, and <kbd>Enter</kbd> is not pressed (`press_enter`). In a browser that is covered completely nobody can see whether the date is in the field, and the `note` says so. The calendar that some pages open when their field is clicked is closed again. One part of a field of a page, such as its month, takes its number alone.
- **A slider** takes a number between its limits, and one of Windows a whole number. Any other text fails with `INVALID_PARAMS`, names the limits, and moves nothing.
- **A cell of a table** is opened with <kbd>F2</kbd> after the click, when the click has not opened it.
- **When the text would go somewhere else,** nothing is typed: the field is read-only or disabled, or the click did not put the cursor into a field. That is also so when the cursor has stayed in the field in which it was before, because a label or a button was clicked that does nothing with it. The call fails with `NOT_SUPPORTED`.
- **Password fields** are refused with `POLICY_DENIED`, however they are reached: by name, number or point, through a label that passes the focus on to them, or because they have the keyboard focus. Before typing without a target, the server asks UI Automation which control has the keyboard focus and waits at most 400 ms. If it cannot be told whether the control takes a password, the call fails with `STALE_ELEMENT` and types nothing. If UI Automation answers that no control has the focus, the text is typed unchecked. Hotkeys and clipboard writes are not checked this way, so Ctrl+V into a focused password field is not stopped.
- **When the person interrupts a long text**, typing stops and the message says how much was typed.
- **Answer:** see [The answer to an action](#the-answer-to-an-action).
- **Notable errors:** as for `desktop_click`, `NOT_SUPPORTED`, and `INVALID_PARAMS` when `text` is missing or is no date for a field that takes one.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `text` | string | yes | | Text to type, or the entry of a drop-down list, a date or a number. A line break is sent as Enter. |
| `find`, `role`, `near`, `nth`, `exact` | | no | | The field by what it says; see [Naming a target](#naming-a-target). |
| `element_id` | integer | no | | Element to type into. |
| `x`, `y` | number | no | | Click here first, then type. |
| `observation_id` | string | no | latest | Picture the number or point refers to. |
| `target_window`, `hwnd` | | no | | Window to focus and verify first. |
| `background` | boolean | no | `false` | Leave the window where it is; see [Working in the background](#working-in-the-background). |
| `clear_first` | boolean | no | `false` | Replace what is in the field. |
| `press_enter` | boolean | no | `false` | Press Enter after typing. |
| `prefer_cursorless` | boolean | no | `true` | Put a text of more than 500 characters into the field as a whole where that is possible, instead of sending keystrokes. |
| `return_screenshot`, `wait_after_ms`, `reason` | | no | | See [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "type", "find": "File name", "text": "minutes.txt", "clear_first": true, "press_enter": true, "target_window": "Notepad" } }
```

### `desktop_hotkey`

Presses a key combination in the foreground window, once, several times, or for a while.

- **`deskuse` action:** `hotkey` (aliases `key`, `keys`, `press`)
- **Policy level:** L1; L3 for keys listed as high-risk in the policy and for send keys in messaging apps; L4 for sensitive windows. With strict approvals, on the host desktop, a chord that contains Enter or Space (in any position) is also rated by the control that has the keyboard focus: L3 when its name or automation ID matches a risk keyword (rule `high_risk_element_key`; Space in a text field is not rated), and L3 when the focused control cannot be determined, which is always so in the background (rule `activation_key_unverified`, no "allow similar").
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Key names** (case-insensitive): `ctrl`/`control`, `lctrl`, `rctrl`, `shift`, `lshift`, `rshift`, `alt`/`menu`, `lalt`, `ralt`, `win`/`super`/`meta`/`cmd`/`lwin`, `rwin`, `enter`/`return`, `tab`, `space`, `esc`/`escape`, `backspace`/`bs`, `delete`/`del`, `insert`/`ins`, `home`, `end`, `pageup`/`pgup`, `pagedown`/`pgdn`, `up`, `down`, `left`, `right`, `pause`/`break`, `printscreen`/`prtsc`, `apps`/`context`, `f1` to `f12`, single letters and digits, and the punctuation keys `` - = [ ] \ ; ' , . / ` ``. The name that is used makes no difference to the policy, and neither does the order of the modifiers.
- **Input:** real keystrokes; in the background, the messages that Windows makes of them.
- **High-risk shortcuts** (`high_risk_hotkeys` in the policy, such as `alt+f4`) are pressed once per call. With `repeat` above 1 the call fails with `INVALID_PARAMS`, and nothing is pressed.
- **Answer:** see [The answer to an action](#the-answer-to-an-action).
- **Notable errors:** `INVALID_PARAMS` (missing or empty `keys`, an unknown key, `repeat` for a high-risk shortcut), `FOCUS_FAILED`, `AMBIGUOUS`, `INPUT_BLOCKED`, `LOOK_ONLY`, `POLICY_DENIED`, `USER_CONTROL`, `CONTROL_RETURNED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `keys` | array of strings (at least 1) | yes | | Keys pressed together, for example `["ctrl", "s"]`. A single string such as `"ctrl+s"` is also accepted, and items containing `+` are split. |
| `repeat` | integer, 1 to 50 | no | `1` | Press the keys this many times. Values outside the range are clamped. |
| `hold_ms` | integer, 0 to 10000 | no | `0` | Hold the keys this long. `repeat` is then ignored. |
| `target_window`, `hwnd` | | no | | Window to focus and verify first. |
| `background` | boolean | no | `false` | Leave the window where it is; see [Working in the background](#working-in-the-background). |
| `return_screenshot`, `wait_after_ms`, `reason` | | no | | See [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "hotkey", "keys": ["tab"], "repeat": 3, "target_window": "Notepad" } }
```

### `desktop_scroll`

Scrolls by an amount, or, with `find`, until something is in view.

- **`deskuse` action:** `scroll`
- **Policy level:** L1. No policy-engine evaluation (so no keyword rules and no rate limit); sensitive windows and the server's own windows are refused with `POLICY_DENIED`.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **By an amount:** an element is scrolled with the UI Automation ScrollPattern when possible, otherwise with the mouse wheel on it; with `x`, `y` the wheel is turned at that point. With neither, it is turned under the pointer if that is over the window (the target, or the one in front), else in the middle of it.
- **With `find`:** if the control is in view already, nothing is scrolled. If the program can scroll it into view itself, it is asked to. Otherwise the list is looked through in `direction`, until the control shows, the end is reached, or 20 seconds have passed. `modifiers` are not used.
  - **The rows of a list, a tree or a table** of Windows or Windows Forms are asked what they say, for up to 10 seconds, also those that cannot be seen. The list goes right to the one that fits. When each of them was asked and none fits, the answer says so, and the wheel is not turned there.
  - **How it moves:** the program is asked to move its view. Where that does nothing, the wheel is turned, but not over tabs, sliders and fields with a list, which it would change. One turn goes less far than the view is long, so no entry goes by unseen.
  - **A list in order** (by name or by number, up or down) is not gone through: it is moved to where the entry has to be, which takes a few looks also with 10,000 entries. Without `direction` that can be further up as well.
  - **Where:** the view at `x`, `y` if given: a list in a page, or the page itself when no list is there. Else the one in the middle of the window, then the others. The wheel turns over what looks like a list, the largest one first.
  - **A browser that other windows cover completely** brings no new entries. Nothing is scrolled then, and the error says so.
- **Answer:** see [The answer to an action](#the-answer-to-an-action). With `find`, `hit` is the control that was found.
- **Notable errors:** `ELEMENT_NOT_FOUND` (with `find`: the end was reached, there is more and the same call goes on from here, or nothing there scrolls; the message says which and what to do), `NOT_SUPPORTED` (with `find`: a covered browser), `TIMEOUT` (with `find`: the program has stopped answering, and the search is not finished), `STALE_ELEMENT`, `STALE_OBSERVATION_ID`, `FOCUS_FAILED`, `INPUT_BLOCKED`, `LOOK_ONLY`, `POLICY_DENIED`, `USER_CONTROL`, `CONTROL_RETURNED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `find`, `role`, `near`, `exact` | | no | | Scroll until this is in view; see [Naming a target](#naming-a-target). |
| `direction` | string: `up`, `down`, `left`, `right` | no | `down` | Scroll direction. |
| `amount` | integer, 1 to 20 | no | `4` | Wheel notches. With `find`: at most so many at a time; without it, as many as the view allows. |
| `element_id` | integer | no | | Element to scroll. It goes before `find`. |
| `x`, `y` | number | no | | Point to scroll at. |
| `observation_id` | string | no | latest | Picture the number or point refers to. |
| `background` | boolean | no | `false` | Leave the window where it is; see [Working in the background](#working-in-the-background). |
| `modifiers` | array of strings: `ctrl`, `shift`, `alt`, `win` | no | | Keys held meanwhile, for example `ctrl` to change the zoom of a page. |
| `target_window`, `hwnd` | | no | | Window to focus and verify first. |
| `return_screenshot`, `wait_after_ms` | | no | | See [Common parameters](#common-parameters). `reason` is accepted and not used. |

```json
{ "name": "deskuse", "arguments": { "action": "scroll", "find": "Privacy settings", "target_window": "Settings" } }
```

### `desktop_drag`

Drags with the mouse from one place to another, straight or along a path.

- **`deskuse` action:** `drag`
- **Policy level:** at least L2; the windows under the start and end points are checked like clicks (L3 or L4 possible).
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Naming the ends:** each end has the parameters of [a target](#naming-a-target), with `start_` or `end_` in front. `near`, `nth`, `role` and `exact` without a prefix mean the start. `start_exact` and `end_exact` work too, but are not in the schema.
- **Input:** always the real mouse. Both points must lie on a monitor and over a live window. The start must be in the target window; an end given as a point may lie in any window. `end_find` looks in the window that is in front once the start was found.
- **When the person takes over** in the middle, the button is let go at once.
- **Answer:** see [The answer to an action](#the-answer-to-an-action). `hit` is the control at the start.
- **Notable errors:** `INVALID_PARAMS` (an end is missing), `ELEMENT_NOT_FOUND`, `AMBIGUOUS` (the message names the parameters of the end that is meant), `STALE_ELEMENT`, `STALE_OBSERVATION_ID`, `FOCUS_FAILED`, `INPUT_BLOCKED`, `LOOK_ONLY`, `POLICY_DENIED`, `USER_CONTROL`, `CONTROL_RETURNED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start_find`, `start_role`, `start_near`, `start_nth` | as `find`, `role`, `near`, `nth` | one target for the start | | The start by what it says. |
| `start_element_id` | integer | see above | | The start by its number. |
| `start_x`, `start_y` | number | see above | | The start as a point in the picture. |
| `end_find`, `end_role`, `end_near`, `end_nth` | as `find`, `role`, `near`, `nth` | one target for the end | | The end by what it says. |
| `end_element_id` | integer | see above | | The end by its number. |
| `end_x`, `end_y` | number | see above | | The end as a point in the picture. |
| `via` | array of `[x, y]`, at most 200 | no | | Points to pass on the way, in the pixels of the same picture. |
| `observation_id` | string | no | latest | Picture the numbers and points refer to. |
| `target_window`, `hwnd` | | no | | Window to focus and verify first. |
| `button` | string: `left`, `right`, `middle` | no | `left` | Mouse button held during the drag, as for a click. |
| `modifiers` | array of strings: `ctrl`, `shift`, `alt`, `win` | no | | Keys held during the drag, for example `ctrl` to copy a file. |
| `duration_ms` | integer, 60 to 3000 | no | `280` | Length of the drag in milliseconds. Values outside the range are clamped to it. |
| `return_screenshot`, `wait_after_ms`, `reason` | | no | | See [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "drag", "start_find": "report.pdf", "start_role": "item", "end_find": "Archive", "end_role": "item", "target_window": "Documents" } }
```

### `desktop_window_control`

Focuses, minimizes, maximizes, restores, closes, moves, arranges or locks a window.

- **`deskuse` action:** `window_control` (alias `window`), with the operation in `window_action`.
- **Policy level:** L1; `close` is always L3 (it asks first only with strict approvals). The server's own windows and console are refused with `POLICY_DENIED`. On the host desktop, sensitive windows (password managers, credential and sign-in prompts, sensitive titles) are refused too, for every operation including `lock_target`: `window_control '<operation>' on blocked/sensitive window '[REDACTED_SENSITIVE_WINDOW]' (<program>) is forbidden.` These checks look at the window itself, its top-level window and the window that owns it, so a child control or an owned dialog of such a window is refused as well; a handle that cannot be described returns `WINDOW_NOT_FOUND` and nothing is done. `unlock_target` takes no window and always works.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Answer:** `ok` and `detail`, and what belongs to a screenshot; see [The answer to an action](#the-answer-to-an-action).
- **Screenshot after the action:** for every operation except `lock_target` and `unlock_target`. When the window is closed or minimized by then, it shows the monitor with the window that is in front. Turn it off with `return_screenshot: false`.
- **Notable errors:** `INVALID_PARAMS` (missing operation or window, or an unknown operation; the message lists the operations), `WINDOW_NOT_FOUND` (also when Windows does not carry out the operation, for example because the window hangs), `FOCUS_FAILED`, `AMBIGUOUS`, `LOOK_ONLY`, `POLICY_DENIED`.

| Operation | Effect |
| --- | --- |
| `focus`, `minimize`, `maximize`, `restore` | As the names say. |
| `close` | Asks the window to close, like its X button. The program may ask back, for example about unsaved changes. |
| `move_resize` | Puts the window at `x`, `y` with `width` and `height`, in screen pixels. What is left out stays as it is. At least 80 by 60 pixels. |
| `left_half`, `right_half`, `top_half`, `bottom_half` | Fills that half of the monitor the window is on. |
| `top_left`, `top_right`, `bottom_left`, `bottom_right` | Fills that quarter of the monitor. |
| `center` | Puts the window in the middle of its monitor. |
| `next_monitor` | Puts the window in the middle of the next monitor. |
| `lock_target` | Pins the window: later observations and screenshots after an action show it, and calls without a target use it. |
| `unlock_target` | Clears the pin. No window is needed. |

Halves and quarters leave the taskbar free. The visible edges of the window are placed, so two windows side by side touch each other. A minimized or maximized window is restored first. A window that is larger than the monitor is made to fit by `center` and `next_monitor`. `lock_target` and `unlock_target` return at once, with `ok` and `locked_hwnd`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `action` | string | yes | | The operation. In `deskuse` this parameter is `window_action`. |
| `hwnd` | integer | one of the two, except for `unlock_target` | | Window handle. |
| `target_window` | string | see above | | Title or process name. |
| `x`, `y`, `width`, `height` | integer | no | | For `move_resize`, in screen pixels. |
| `return_screenshot`, `wait_after_ms`, `reason` | | no | | See [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "window_control", "window_action": "left_half", "target_window": "Notepad" } }
```

### `desktop_launch_app`

Starts an application or opens an `http` or `https` URL, and waits for its window.

- **`deskuse` action:** `launch_app` (aliases `launch`, `open_app`)
- **Policy level:** L1 for web URLs and allow-listed apps; L3 for loopback URLs, script interpreters and script files, allow-listed apps with risky arguments, apps not on the allow-list, and a command line that changes what an AI client starts, such as `code --add-mcp`; L4 for deny patterns, the server's own secrets or console URL, blocked processes, and starting this program as a server or guest agent or with `connect`. The allow-list: [policy reference](./policy.md). With strict approvals the prompt shows the arguments whole up to 6,000 characters, a longer list with its first 4,000 and last 1,500 characters; the Windows dialog shows at most 900 characters of it.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Waiting for the window:** the call returns as soon as the window is there, and after `timeout_ms` at the latest. If no window has opened by then, the call still succeeds and `note` says so.
- **Which window counts:** one that has opened since and belongs to the program or is in front; an existing one that came to the front; or the one that was in front already, if it belongs to the program, its title now names the opened file, or a browser opened the address in it.
- **Answer:** `ok`, `method`, `detail`, `window` (`hwnd`, `title`, `process_name`) and a screenshot; see [The answer to an action](#the-answer-to-an-action). In a guest mode the call does not wait, and neither `window` nor a `note` about it is returned.
- **In the background:** with `background: true` the window goes behind the one the person works in, and they get the focus back. It can be in front for a moment first. When it stays there is described under [Working in the background](#working-in-the-background). When the person has used the mouse or the keyboard since the start or in the five seconds before it, a window that comes to the front may be theirs. It counts only when it belongs to the program, when its title names the opened file, when its process had no window before, or, for an address, a page, a PDF or a folder, when it belongs to the program that Windows opens them with. Otherwise `note` says that a window that was open before may show it.
- **Process tracking:** scripts, interpreters, apps not on the allow-list and allow-listed apps started with risky arguments are placed in a Job Object and ended by an emergency stop, by a human takeover and when look only is turned on. Allow-listed apps and web URLs are not tracked and stay open.
- **Notable errors:** `INVALID_PARAMS`, `LOOK_ONLY`, `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`, `EMERGENCY_STOPPED`, `HUMAN_TAKEOVER`, `USER_CONTROL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `target` | string | yes | | App name, executable path, or `http(s)://` URL. |
| `args` | array of strings | no | | Command-line arguments. |
| `background` | boolean | no | `false` | Open the window behind the one the person works in. |
| `timeout_ms` | integer, 0 to 30000 | no | `5000` | How long to wait for the window. `0` does not wait. Larger values are cut to 30000. |
| `return_screenshot`, `wait_after_ms`, `reason` | | no | | See [Common parameters](#common-parameters). |

```json
{ "name": "deskuse", "arguments": { "action": "launch_app", "target": "notepad.exe" } }
```

### `desktop_clipboard`

Reads the clipboard, or puts text or files there.

- **`deskuse` action:** `clipboard`, with the operation in `clipboard_action` (when omitted: `write` if `text` or `paths` is given, else `read`).
- **Policy level:** read L0; write L1. L4 when the text matches a deny pattern or the rate limit is reached, and when a file is one that `fs_read` refuses.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Reading** returns what is there: the text; `{"files":[…]}` with the full paths of copied files; or a copied picture as an `image` item, scaled down to `capture.max_image_edge`. Text and paths are redacted and wrapped in the untrusted-content marker; a picture is not redacted. When there is none of these: `empty` true and a `note`.
- **Writing text** returns `ok` and `chars`.
- **Writing files** with `paths` returns `ok`, `files` (how many) and a `hint`. Paste them with `ctrl+v`; in a chat or a mail they become attachments. A folder is copied only if everything in it may be read. It may hold at most 5,000 files and folders, and no links to other places. This needs `enable_filesystem` and works on the host desktop only.
- **No screenshot** is returned.
- **In a batch** the clipboard is waited for; see [`batch`](#batch).
- **Notable errors:** `INVALID_PARAMS` (missing or unknown `action` when the tool is called directly, write without `text` or `paths`, a path that is not absolute or does not exist), `LOOK_ONLY` (write), `NOT_SUPPORTED` (files in a guest mode), `POLICY_DENIED`, `INTERNAL` (another program keeps the clipboard busy).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `action` | string: `read`, `write` | yes | | The operation. Missing or any other value: `INVALID_PARAMS`, nothing is read. In `deskuse` this parameter is `clipboard_action`, which may be omitted (see above). |
| `text` | string | `text` or `paths` for `write` | | Text to put on the clipboard. |
| `paths` | array of strings, 1 to 50 | see above | | Absolute paths of files or folders. If both are given, `paths` is used. |
| `reason` | string | no | | Shown in the approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "clipboard", "paths": ["C:\\Work\\summary.xlsx"] } }
```

### `desktop_wait`

Waits until something has happened: a control is there, a window is open, a file is complete, the screen has changed or is at rest. Or it waits for a fixed time.

- **`deskuse` action:** `wait` (aliases `sleep`, `wait_for`)
- **Policy level:** L0. The place of a file is checked like a file that is read (L4 for the server's own secrets).
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **When it does not happen in time**, the call fails with [`TIMEOUT`](./error-codes.md#timeout), and a batch stops there. Versions up to 2.1.1 answered `matched: false` and counted that as a success.
- **Notable errors:** `TIMEOUT`, `INVALID_PARAMS`, `POLICY_DENIED`, `FOCUS_FAILED` (`until` with a `target_window` that is not open), `AMBIGUOUS` (for `target_window`), `WINDOW_NOT_FOUND` (for `hwnd`).

A call waits for one thing. If it names several, the first in this table counts:

| Parameter | Waits until | With `gone: true` |
| --- | --- | --- |
| `find` (with `role`, `near`, `exact`) | a control or a text is there; see [Naming a target](#naming-a-target) | it is no longer there, or its window is closed or was not found |
| `wait_for_window_title` | a window with this text in its title is open | no such window is open |
| `path` | the file is there, its size stays the same and no program writes to it | the file is gone |
| `until: "change"` | something on the screen looks different | |
| `until: "rest"` | nothing on the screen has changed for `ms` | |
| none of these | `ms` have passed | |

- **`find` with `target_window`:** the window may open or close while the call waits. If no window has that name, the call goes on waiting, and the message of `TIMEOUT` says so.
- **`gone` with `find`** ends only when the whole window could be looked at. If the program does not answer, or its text cannot be read, the call goes on waiting. It then ends with `TIMEOUT`, and the message says so.
- **`gone` for something that is not there** at the first look: it may only be about to appear, so the call waits for it until 2.5 seconds after the last action. If it never was there, the answer has `"seen": false`. This holds for a control, a window and a file.
- **Window titles** are compared after secrets were removed, without regard to the case of ASCII letters. Sensitive windows and the server's own windows never match.
- **Files:** `path` is absolute. The file name may contain `*`, for example `C:\Users\me\Downloads\report*.pdf`. Then the newest file counts that fits and was changed at the earliest 60 seconds before the call; unfinished downloads (`.crdownload`, `.part` and similar) do not count. This needs `enable_filesystem`.
- **`until`** looks at the window given with `target_window` or `hwnd`, else at the pinned window, else at the monitor with the window in front. Where Windows does not report changes, `change` compares pictures, and `rest` waits for `ms` once. With `background: true` the window itself is looked at, also when other windows cover it; otherwise its place on the screen is.
- **Answer** (inside the untrusted-content marker): `waited_ms`; `matched` true, except for a fixed time; and what was found: `hit` for a control, `hwnd`, `title`, `process_name` and `is_responding` for a window, `path` and `size` for a file. With `gone` and `find`, `window` is `closed` when the window of the control has closed, and `not_found` when no window of the name in `target_window` was there at all; a `note` then says so, because the name may be wrong. The rest is as in [The answer to an action](#the-answer-to-an-action).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `find`, `role`, `near`, `exact` | | no | | See the table above. |
| `wait_for_window_title` | string | no | | See the table above. |
| `path` | string | no | | See the table above. |
| `until` | string: `change`, `rest` | no | | See the table above. |
| `gone` | boolean | no | `false` | Wait until it is no longer there. |
| `ms` | integer | no | `800`; with `until: "rest"`, `600` | The fixed time, limited to 50 to 15000. With `until: "rest"`: how long nothing may change, limited to 100 to 5000. |
| `timeout_ms` | integer | no | `8000` | Give up after this time, limited to 300 to 30000. |
| `target_window`, `hwnd` | | no | pinned window; without one, the window in front for `find`, its monitor for `until` | Where `find` and `until` look. |
| `background` | boolean | no | `false` | Look at the window itself, and return a picture of it; see [Working in the background](#working-in-the-background). |
| `return_screenshot` | boolean | no | `true`; `false` for a fixed time and for a file | Attach a screenshot when it has happened. |
| `wait_after_ms` | integer | no | | See [Common parameters](#common-parameters). |

Wait until a progress window has closed:

```json
{ "name": "deskuse", "arguments": { "action": "wait", "wait_for_window_title": "Copying", "gone": true, "timeout_ms": 30000 } }
```

Wait until a download is complete:

```json
{ "name": "deskuse", "arguments": { "action": "wait", "path": "C:\\Users\\me\\Downloads\\report*.pdf", "timeout_ms": 30000 } }
```

### `desktop_point`

Shows the person at the PC where something is. The drawn pointer of the live overlay goes there and a frame marks it, with a few words if `text` is given.

- **`deskuse` action:** `point` (alias `show`)
- **Policy level:** L0. A control or a point in a sensitive window, or in one of the server's own windows, is refused with `POLICY_DENIED`.
- **Annotations:** `readOnlyHint` true, `destructiveHint` false.
- **Nothing is touched:** no click, no movement of the real pointer, no window comes to the front. It also works with `control_guard.look_only`.
- **Needs the drawn pointer.** With `control_guard.overlay.pointer` off, or with `serve --no-guards`, the call fails with `NOT_SUPPORTED`, also when other parts of the overlay are on.
- **Result:** `ok` and `shown_sec`. No screenshot.
- **Notable errors:** `INVALID_PARAMS` (nothing named), `NOT_SUPPORTED` (the drawn pointer is off, or a guest mode), `STALE_ELEMENT` (another window covers the control), `ELEMENT_NOT_FOUND`, `AMBIGUOUS`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `find`, `role`, `near`, `nth`, `exact`, `element_id`, `x`, `y`, `observation_id` | | one target | | See [Naming a target](#naming-a-target). |
| `text` | string | no | "Look here" in the UI language | What to say about it. At most 48 characters are shown. |
| `seconds` | integer, 1 to 30 | no | `8` | How long it stays. Values outside the range are clamped. |
| `target_window`, `hwnd` | | no | pinned window, else the one in front | Where `find` looks. |

```json
{ "name": "deskuse", "arguments": { "action": "point", "find": "Export", "text": "This button writes the file", "target_window": "Ledger" } }
```

### `desktop_notify`

Shows the person at the PC one line in the status pill, for example how far a longer task is. The pill marks it as a message of the AI.

- **`deskuse` action:** `notify` (alias `say`)
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Result:** `ok`. When the pill is turned off (`control_guard.overlay.status`, `serve --no-guards`), the call still succeeds, and the answer has `shown: false` and a `note`. Say it in the chat then.
- **How long:** the line stays for 6 seconds, or until the next action on the desktop begins.
- **It does not wait for an answer.** To ask the person to do something, use [`request_human`](#desktop_request_human).
- **Notable errors:** `INVALID_PARAMS` (no text, or an unknown `level`).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `text` | string | yes | | One line. At most 90 characters are shown. |
| `level` | string: `info`, `success`, `attention` | no | `info` | How it is marked. |

```json
{ "name": "deskuse", "arguments": { "action": "notify", "text": "Filling in the form (3 of 8)" } }
```

### `desktop_switch_mode`

Changes the isolation mode for later GUI calls and clears the cached observations. Only `host` is complete; read [isolation modes](../concepts/isolation-modes.md) before using the others.

- **`deskuse` action:** `switch_mode`
- **Policy level:** L3 (rule `isolation_mode_switch`): with strict approvals the person is asked every time, with no "allow similar"; with approval prompts off it runs without asking. Asking for the mode that is already active changes nothing (L0). Each switch counts toward the action rate limit and waits for running GUI calls.
- **Guest modes:** a switch to `sandbox` or `hyperv` is refused in every approval mode unless the person configured a guest agent: `isolation.default_mode` is a guest mode, or `isolation.guest_agent_host` in `config.json` is a plain host name or address that is not a loopback address. With the default `config.json` it is refused: `Switching to '<mode>' is refused: no guest agent has been configured by the person at the PC (isolation.guest_agent_host in config.json still points at this PC itself). The mode stays '<current>'.`
- **What a guest mode cannot do:** `read`, `zoom`, `point` and files on the clipboard fail with `NOT_SUPPORTED`. So do `move`, `modifiers`, `hold_ms`, `repeat` and `via` while the guest runs DeskUse 2.1.1 or older.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Result:** a summary of the isolation backends.
- **Notable errors:** `INVALID_PARAMS` (missing or unknown `mode`), `LOOK_ONLY`, `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mode` | string: `host`, `vdesktop`, `sandbox`, `hyperv` | yes | | The new mode. |
| `reason` | string | no | | Shown in the approval prompt. |

```json
{ "name": "deskuse", "arguments": { "action": "switch_mode", "mode": "host" } }
```

### `desktop_request_human`

Hands control to the person, for example for a password, a CAPTCHA or a payment, and shows on the screen what they are asked to do.

- **`deskuse` action:** `request_human`
- **Policy level:** L0.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false. The call changes the engine state, so it is not marked read-only.
- **Effect:** switches the engine to human takeover. With strict approvals this also ends "allow similar" grants and denies approval prompts that are still waiting. Running shell sessions and tracked launched processes are ended. Every later call except `status` returns `HUMAN_TAKEOVER` until the person gives control back. A takeover never ends by itself.
- **What the person sees:** the status pill shows the prompt (at most 90 characters of it) next to its **Resume** button. The console shows up to 600 characters. They can also resume in the console or the tray menu. In stdio mode there is no console and no tray, so the pill is the only way; without it (`control_guard.overlay.status` off, or `--no-guards`) the server must be restarted.
- **Waiting:** without `timeout_ms` the call returns at once. With it, the call waits until the person gives control back or the time is over. In a [batch](#batch), the next step follows then.
- **Result:** `status`, the `prompt`, and an `instruction` for the model. `status` is `RESUMED` when control is back: the model should look at the screen again. It is `WAITING_FOR_HUMAN` otherwise: the model should tell the person what to do and wait for their reply.
- **Notable errors:** `EMERGENCY_STOPPED` when the person stops the AI meanwhile.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `prompt` | string | no | `Please complete this manual step.` | What the person should do. An empty or blank prompt also gets the default text. |
| `timeout_ms` | integer, 0 to 600000 | no | `0` | Wait this long for the person to give control back. Larger values are cut to 600000 (10 minutes). An AI client may stop waiting for a tool earlier than that. |

```json
{ "name": "deskuse", "arguments": { "action": "request_human", "prompt": "Please sign in to the bank website, then press Resume.", "timeout_ms": 50000 } }
```

## Shell and process tools

These tools are present when `system_tools.enable_shell` is `true` (the default). Commands run on the host with the rights of the Windows account that runs the server, also in the `sandbox` and `hyperv` isolation modes.

### `shell_start`

Runs a PowerShell, PowerShell 7 or cmd command. A command that is still running after `timeout_ms` keeps running in the background and is read with `shell_read`.

- **`deskuse` action:** `shell_start` (aliases `shell`, `run`, `cmd`, `powershell`)
- **Policy level:** L2; L3 for commands matching the policy's high-risk patterns, and for commands that send keyboard or mouse input or drive other windows (`input_control_shell_patterns`) or change what an AI client starts, both asked every time with strict approvals, with no "allow similar"; L4 for always-denied commands, for starting this program as a server or guest agent or with `connect`, and for a `cwd` inside the server's own data or configuration folder. With strict approvals the prompt names the shell and the folder, and shows the whole command up to 6,000 characters; a longer one is shown with its first 4,000 and last 1,500 characters and cannot be answered with "allow similar"; the Windows dialog shows at most 900 characters of it.
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Working folder:** `cwd`, or the server's current folder. If that folder is inside the server's data folder, the command runs in `%USERPROFILE%` (or the temp folder) instead, and the result contains `relocated_cwd`.
- **Result:** `session_id`, `running`, `exit_code`, `total_bytes`, `offset`, `returned_bytes`, `output` (first 16384 bytes, redacted), `truncated`. Each session keeps the last 512 KiB of output.
- **Stops:** an emergency stop or a human takeover ends the session and returns `EMERGENCY_STOPPED` or `HUMAN_TAKEOVER`. A call that the client takes back before it was answered ends its command.
- **Notable errors:** `INVALID_PARAMS`, `LOOK_ONLY`, `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`, `INTERNAL` (the shell could not be started).

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `command` | string | yes | | The command line. |
| `shell` | string: `powershell`, `pwsh`, `cmd` | no | `powershell` | Which shell runs it. |
| `cwd` | string | no | server's folder | Working folder. |
| `interactive` | boolean | no | `false` | Open stdin for `shell_input`. When `false`, stdin is empty. |
| `timeout_ms` | integer | no | `system_tools.shell_default_timeout_sec` × 1000 (30000) | How long to wait before returning while the command keeps running (limited to 200 to 120000). |
| `reason` | string | no | | Shown in the approval prompt. |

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
- **Policy level:** L2 to L4, with the rules of `shell_start`. The policy checks the current input line (text sent earlier without a line break plus the new text), so a command cannot be split across calls to avoid a rule. The approval prompt names the running command that gets the input, and shows that line by the same 6,000-character rule; the Windows dialog shows at most 900 characters of it.
- **Annotations:** `readOnlyHint` false, `destructiveHint` false.
- **Input:** written as given; include `\n` to end a line.
- **Notable errors:** `INVALID_PARAMS` (unknown or ended session, or stdin closed because the session was not interactive), `TIMEOUT` (the process does not read its stdin), `LOOK_ONLY`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `session_id` | string | yes | | From `shell_start`. |
| `input` | string | yes | | Text to write. |
| `reason` | string | no | | Shown in the approval prompt (not in the fine-grained schema; read by the server). |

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
- **Policy level:** L2; L3 for the configuration of an AI client (`client_config_write`, asked every time with strict approvals, no "allow similar"); L4 for protected system paths, the server's own policy and configuration files, and paths outside `allowed_roots` when it is set.
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Result:** `ok`, `path`, `bytes_written`, `append`.
- **Notable errors:** `INVALID_PARAMS`, `IO_ERROR`, `LOOK_ONLY`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | File to write. |
| `content` | string | yes | | Text to write. |
| `append` | boolean | no | `false` | Append instead of replacing. |
| `reason` | string | no | | Shown in the approval prompt, which there is only for the configuration of an AI client. |

```json
{ "name": "deskuse", "arguments": { "action": "fs_write", "path": "C:\\Work\\project\\todo.txt", "content": "Buy milk\n", "append": true } }
```

### `fs_edit`

Replaces an exact piece of text in a file and returns a diff.

- **`deskuse` action:** `fs_edit`
- **Policy level:** L2 to L4, as for `fs_write`. The prompt shows what is replaced and by what, and in how many places when `replace_all` changes several.
- **Annotations:** `readOnlyHint` false, `destructiveHint` true.
- **Result:** `path`, `replacements`, `diff_preview` (redacted like `fs_read` output).
- **Notable errors:** `INVALID_PARAMS` (`old_text` empty, not found, or found more than once without `replace_all`), `IO_ERROR`, `LOOK_ONLY`, `POLICY_DENIED`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string | yes | | File to edit. |
| `old_text` | string | yes | | Exact text to find. |
| `new_text` | string | yes | | Replacement text. |
| `replace_all` | boolean | no | `false` | Replace every occurrence. Without it, `old_text` must occur exactly once. |
| `reason` | string | no | | Shown in the approval prompt, which there is only for the configuration of an AI client. |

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
- **Notable errors:** `INVALID_PARAMS` (missing `rows`), `INTERNAL`, `LOOK_ONLY`, `POLICY_DENIED`.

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
- **Notable errors:** `INVALID_PARAMS` (missing `paragraphs`), `IO_ERROR`, `INTERNAL`, `LOOK_ONLY`, `POLICY_DENIED`.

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
- **Notable errors:** `INVALID_PARAMS`, `LOOK_ONLY`, `POLICY_DENIED`, `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`, `TIMEOUT` (a DevTools command took more than 10 seconds), `INTERNAL`.

| Parameter | Type | Required | Default | Meaning |
| --- | --- | --- | --- | --- |
| `url` | string | yes | | Address to open. |
| `tab_id` | string | no | | Tab from `browser_list_tabs`. |
| `new_tab` | boolean | no | `false` | Open a new tab instead. |
| `reason` | string | no | | Shown in the approval prompt. |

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
| true | false | `desktop_status`, `desktop_list_windows`, `desktop_observe`, `desktop_find`, `desktop_read`, `desktop_zoom`, `desktop_wait`, `desktop_point`, `shell_read`, `sys_list_processes`, `fs_list`, `fs_read`, `fs_search`, `doc_excel_read`, `doc_word_read`, `doc_pdf_read`, `doc_csv_query`, `browser_list_tabs`, `browser_dom_snapshot`, `browser_scrape` |
| false | false | `desktop_click`, `desktop_move`, `desktop_type`, `desktop_hotkey`, `desktop_scroll`, `desktop_drag`, `desktop_window_control`, `desktop_launch_app`, `desktop_clipboard`, `desktop_notify`, `desktop_switch_mode`, `desktop_request_human`, `shell_input`, `browser_navigate` |
| false | true | `deskuse`, `shell_start`, `shell_kill`, `fs_write`, `fs_edit`, `doc_excel_write`, `doc_word_write` |

The server removes every `additionalProperties` key from the schemas before sending them, so that clients with strict schema validators accept them.

## Related pages

- [Error codes](./error-codes.md)
- [Policy reference](./policy.md)
- [Security model](../concepts/security-model.md): what runs without asking by default
- [Command-line reference](./cli.md) and [configuration reference](./config.md)
