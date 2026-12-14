---
title: "How DeskUse works"
description: "The path of a tool call: transport, safety checks, observation with UI Automation, Set-of-Mark and OCR, input with fallbacks, and the result."
sidebar:
  order: 20
---

DeskUse is a Windows MCP server (MCP is the protocol AI clients use to call tools): your AI client sends a tool call over stdio or HTTPS, the server runs it through a fixed sequence of safety checks, observes the screen or acts with UI Automation, real input, a shell, files or Chrome, and sends the result back; the model in your AI client decides what to do next.

The server does not plan or decide anything. It observes and acts when asked, and it refuses what its checks and policy do not allow. This page follows one call through the code so that you can find each part and judge what it protects.

:::caution[Approvals are off by default]
By default the server runs high-risk actions without asking you (`autonomous_mode` is `true`). Only actions in the "always denied" list are refused. Start with `--strict-approvals` to be asked first. See the [security model](./security-model.md).
:::

## The loop

1. **Observe.** The AI calls `observe`. The server returns a screenshot with numbered marks and a list of elements ([how it sees the screen](./observation.md)).
2. **Decide.** The model in your AI client picks an action, for example "click element 7". This happens outside DeskUse.
3. **Act.** The AI calls `click`, `type`, `hotkey` and so on, or a shell, file, document or browser action. The server checks, acts and attaches a new screenshot.
4. **Check.** The model looks at the new screenshot and continues, or observes again.

By default the AI client sees one tool, `deskuse`, and passes the action name (`action: "observe"`). With `--full-tools` the server lists 35 tools: `deskuse` plus 34 separate tools. Both modes run the same code. See the [tool reference](../reference/tools.md).

## Architecture

![Diagram of one tool call: the AI client connects over stdio, or over HTTPS with OAuth through an optional tunnel, to the MCP server on your PC; the call passes the checks (stop state, your recent input, window focus, element still valid) and the policy (always denied, asks, runs); allowed calls go to the desktop (see: screenshot, UI Automation, OCR, numbered marks; act: UI Automation, then a window message, then mouse and keyboard) or to shell, files, documents and Chrome; the result and a screenshot go back to the client. A row for you holds the emergency stop Ctrl+Alt+F12, the Console and tray for pairing, approving and resuming, and the pause caused by your mouse or keyboard.](../../../assets/docs/concepts/how-it-works.png)

*Illustration, not a screenshot. Simplified: your own mouse or keyboard input pauses the AI only while it sends input (between actions it makes the next input action fail with `USER_CONTROL` for 1.5 seconds), and "asks" becomes a prompt only with `--strict-approvals`, as the dashed line says.*

### Transports

Both transports use the same JSON-RPC dispatcher and the same tool registry, built once at start from `config.json`. The client type does not change which tools are listed.

| | stdio | Streamable HTTP |
| --- | --- | --- |
| Started by | The AI client, with `deskuse.exe serve --stdio` | You (double-click, launcher, autostart or `serve`) |
| Wire format | One JSON-RPC message per line on stdin and stdout; logs on stderr | `POST /mcp` on `127.0.0.1:18765` by default; JSON responses; `GET /mcp` returns 405 (no server-initiated stream) |
| Authentication | None (the client started the process) | Bearer token: an OAuth access token, or the local bearer token on a direct loopback connection |
| Public address | None | Optional tunnel: the bundled `deskuse-tsfunnel.exe` sidecar (Tailscale Funnel), an installed Tailscale client, or `cloudflared` |
| Console, tray, pairing code | No | Yes |
| Approval prompts with `--strict-approvals` | Cannot be answered: high-risk actions fail after 60 seconds | Native dialog and console card |
| Emergency-stop hotkey and human yield | Yes, unless `--no-guards` | Yes, unless `--no-guards` |
| Code | `crates/winuse-mcp/src/stdio.rs` | `crates/winuse-mcp/src/http_server.rs`, `tunnel.rs`; OAuth in `crates/winuse-security/src/oauth.rs` |

MCP protocol versions `2024-11-05`, `2025-03-26` and `2025-06-18` are accepted. The server offers tools only: the resource and prompt lists are empty. Remote access, OAuth and the pairing code are explained in [remote authentication](./remote-auth.md) and [remote access](../guides/remote-access.md). The HTTP routes are listed in the [HTTP reference](../reference/http-api.md).

## The checks before an action

A GUI write action such as `click` passes these checks in this order. The first one that fails stops the call with an error code; nothing is clicked or typed.

| # | Check | Error if it fails | Where in the code |
| --- | --- | --- | --- |
| 0 | Only one GUI action runs at a time (a process-wide lock). | (waits) | `gui_lock` in `ToolRegistry`, `crates/winuse-mcp/src/tools.rs` |
| 1 | The engine is not stopped, taken over or yielded. | `EMERGENCY_STOPPED`, `HUMAN_TAKEOVER`, `USER_CONTROL` | `RuntimeState::ensure_can_act`, `crates/winuse-common/src/state.rs`; called at the top of `dispatch_single` |
| 2 | You have not used the mouse or keyboard in the last 1.5 seconds (click, type, hotkey, scroll and drag only). | `USER_CONTROL` | `check_human_yield_cooldown`, `tools.rs` |
| 3 | The `observation_id` and `element_id` exist and are recent. | `STALE_OBSERVATION_ID`, `ELEMENT_NOT_FOUND` | `resolve_observation_for_element`, `tools.rs` |
| 4 | The `target_window` matches exactly one window, which is brought to the front and verified. Keyboard input into the browser tab of an AI chat is refused when no target is given. | `AMBIGUOUS`, `FOCUS_FAILED`, `WINDOW_NOT_FOUND` | `ensure_target_window_foreground`, `tools.rs`; `is_ai_host_browser_window`, `crates/winuse-win32/src/dpi.rs` |
| 5 | The target point is on a real monitor, no other window covers it, and the live element there still matches the numbered element. If a numbered element's position now lies in one of the server's own windows or a sensitive window, the call is refused before the live element is compared. | `INVALID_PARAMS`, `STALE_ELEMENT`, `POLICY_DENIED` | `validate_host_screen_point`, `verify_point_matches_target_window`, `validate_element_freshness`, `tools.rs` |
| 6 | The target is not one of the server's own windows (console, sign-in page, consent and error pages, approval dialog, the server's terminal in HTTP mode and any other window whose title contains `DeskUse · `; tray). | `POLICY_DENIED` | `ensure_not_self_or_control_window`, `tools.rs` |
| 7 | The policy decides: allow, ask (high risk) or deny. With strict approvals, a hotkey with Enter or Space first asks UI Automation which control has the keyboard focus, and is rated by it. | `POLICY_DENIED` | `PolicyEngine::evaluate_*`, `crates/winuse-security/src/policy.rs` |
| 8 | "Ask" runs without asking by default. With strict approvals it waits up to 60 seconds for you, then re-checks step 1. | `APPROVAL_DENIED`, `APPROVAL_TIMEOUT` | `enforce_policy`, `tools.rs`; `ApprovalBroker`, `crates/winuse-security/src/approval.rs` |

Shell, file, document and browser actions skip the window checks. They pass step 1 and check that their tool group is enabled in `config.json`. Most then go to the policy (steps 7 and 8). The exceptions: `fs_list`, `shell_read`, `shell_kill`, `sys_list_processes`, `browser_list_tabs` and `browser_dom_snapshot` make no policy call (`browser_dom_snapshot` refuses a tab with a sensitive title), and `browser_scrape` only applies fixed URL checks (`http` or `https` only, never a loopback address or a host name that resolves to one). `browser_navigate` is rated by the policy like opening the same URL with `launch_app`: only `http` or `https`, never the server's own console, API or OAuth pages, and a loopback address, or a host name that resolves to a loopback address, is high risk. Policy levels L0 to L4 and what each action is rated are in the [security model](./security-model.md) and the [policy reference](../reference/policy.md).

While the action runs, a "control session" is open: the amber border shows on the primary monitor, and physical mouse or keyboard input from you switches the engine to "yielded" until you resume ([staying in control](./human-control.md)). The guards that watch for this and the <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> emergency-stop hotkey run on their own thread (`DesktopGuardHandle`, `crates/winuse-win32/src/guards.rs`).

## How actions are carried out

GUI actions go through the isolation manager (`crates/winuse-isolation/src/lib.rs`). In the default `host` mode the host driver calls the Win32 layer directly. The server tries ways that do not move your mouse first.

| Action | Order of strategies |
| --- | --- |
| Click on a numbered element (single left click, `prefer_cursorless` on, the default) | 1. UI Automation `Invoke`, `Toggle` or `SelectionItem` (no cursor movement). 2. For a Win32 button with its own window handle: a background click message. 3. A real `SendInput` click. If step 1 had already started and then timed out, no fallback is tried, to avoid a double click. |
| Click by coordinates; right, middle or double click | Real `SendInput` click. |
| Type into a numbered element | 1. UI Automation `SetValue` (only without `press_enter`). 2. For a Win32 edit field with its own window handle and no `clear_first`: background character messages. 3. Focus the window, click the element, optionally select all and delete, then type with `SendInput` (and Enter). |
| Type without an element | If `x` and `y` are given, a real click at that point first; without them, the control that has the keyboard focus is checked first and typing into a password field is refused. Then `SendInput` into the focused window. |
| Hotkey | `SendInput` key chord. |
| Scroll | UI Automation scroll on the element if possible, otherwise the mouse wheel. |
| Drag | Real mouse movement between the two points; stops if you stop or take over during the drag. |
| Launch an app or URL, window control, clipboard | Win32 calls in `crates/winuse-win32/src/input.rs` and `dpi.rs`. |

The result names the method used (for example `send_input` or a UI Automation pattern). Real input shares your mouse and keyboard with the AI while it runs.

Shell sessions (PowerShell, `pwsh` or `cmd`), file tools and document readers and writers are in `crates/winuse-sys`. The Chrome DevTools client and the web scraper are in `crates/winuse-browser`. These always run on the host, in every isolation mode ([isolation modes](./isolation-modes.md)). Shell sessions and tracked launches are placed in Windows Job Objects so that an emergency stop, a takeover or shutdown can end them; this is for ending processes, not a sandbox.

## What goes back to the client

Every tool result is a normal MCP result: a `content` list and `isError`.

- **Success:** text (JSON) and, for `observe` and GUI actions, an image. Screen text, window lists, clipboard reads, Chrome tab lists and browser page text are wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>`. File, document and shell output is not wrapped.
- **After a GUI action:** a new screenshot, its `observation_id`, `image_size`, `capture_rect` and the foreground window, taken after `wait_after_ms` (default 180 ms). This screenshot masks sensitive windows, and password fields only when UI Automation answers in time or the fields were seen shortly before ([details](./observation.md#the-screenshot-after-each-action)).
- **Failure:** one text item with `{"error": "<CODE>", "message": "...", "elapsed_ms": ...}` and `isError: true`. The codes are in the [error code reference](../reference/error-codes.md).
- **Redaction:** element names and values, window titles, clipboard reads, file, document and CSV contents, search results, shell output, browser page text and scraped text are scrubbed for the policy's secret formats and for the server's own secrets (tokens, keys) before they are returned. Chrome tab titles and addresses are scrubbed too, and Chrome's DevTools WebSocket address is not returned in tab lists, although the AI can open Chrome's debugging address in a tab and read it. See [privacy](./privacy.md).

## DPI and multiple monitors

The server works in physical pixels (per-monitor DPI awareness v2). The model sends coordinates in screenshot pixels, and the server maps them back through the observation. Mixed-DPI setups with several monitors are untested. Details: [how it sees the screen](./observation.md#dpi-and-multiple-monitors).

## State kept in memory

`RuntimeState` (`crates/winuse-common/src/state.rs`) is shared by all parts of the process. It holds:

- the engine state (ready, busy, human takeover, user yielded, emergency stopped);
- the last 24 observations (an `element_id` is valid for 60 seconds);
- the last 300 actions (the action log shown in the console);
- the 6-digit pairing code and the console key;
- the tunnel status.

None of this is written to disk, and it is lost when the server stops. The server's log goes to stderr. On disk there are only the data folder's `config.json`, `policy.yaml`, the OAuth store, the tunnel state and, in HTTP mode, `logs\mcp-http.log`, one line for each request to the MCP and OAuth endpoints without arguments or results ([configuration reference](../reference/config.md)).

## The crates

The workspace has eight Rust crates and one Go program.

| Crate | What it contains | Depends on |
| --- | --- | --- |
| `winuse-common` | Configuration (`AppConfig`), runtime state, data models, error codes, UI text, skill bundle builder | none of the others |
| `winuse-security` | Policy engine, approval broker, OAuth 2.1 server and pairing code, text redaction, untrusted-content marker | `winuse-common` |
| `winuse-win32` | Capture, UI Automation, OCR, numbered marks, input, DPI and monitors, guards (hotkeys, hooks, amber border, approval dialog), tray, autostart, single-instance lock | `winuse-common`, `winuse-security` |
| `winuse-sys` | Shell sessions, file tools, Excel/Word/PDF/CSV | `winuse-common` |
| `winuse-browser` | Chrome DevTools client, HTML scraper | `winuse-common` |
| `winuse-isolation` | `IsolationDriver` trait, host driver, guest-agent driver | `winuse-common`, `winuse-security`, `winuse-win32` |
| `winuse-mcp` | Tool definitions and dispatch (`tools.rs`), JSON-RPC (`protocol.rs`), stdio, HTTP server and console, tunnels, guest-agent server | all of the above |
| `winuse-cli` | The `deskuse` binary: command line, start-up wiring (`src/main.rs`) | all of the above |
| `sidecars/tsfunnel` (Go) | `deskuse-tsfunnel.exe`: an embedded Tailscale node that serves the local HTTP server through Funnel | separate program |

Start reading at `crates/winuse-cli/src/main.rs` (how the parts are started) and `crates/winuse-mcp/src/tools.rs` (every tool and every check). Building and testing are covered in [build from source](../guides/build-from-source.md).

## Related pages

- [Concepts](./index.md)
- [How it sees the screen](./observation.md)
- [What is computer use on Windows?](./computer-use.md)
- [Security model](./security-model.md)
