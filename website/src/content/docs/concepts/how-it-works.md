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

1. **Observe.** The AI calls `observe`. The server returns a screenshot with numbered marks and a list of elements ([how it sees the screen](./observation.md)). When the model knows what a control says, it skips this step.
2. **Decide.** The model in your AI client picks an action, for example "click element 7" or "click Save". This happens outside DeskUse.
3. **Act.** The AI calls `click`, `type`, `hotkey` and so on, or a shell, file, document or browser action. The server checks, acts, waits until the screen has come to rest and attaches a new screenshot.
4. **Check.** The model looks at the new screenshot and continues, or observes again.

Several actions can go in one call (`batch`, up to 50 steps). The screen gets a moment to react between two steps, and what a step names is waited for if it is not there yet. Steps that will be needed again can be kept as a [recipe](../guides/recipes.md).

By default the AI client sees one tool, `deskuse`, and passes the action name (`action: "observe"`). With `--full-tools` the server lists 41 tools: `deskuse` plus 40 separate tools. Both modes run the same code. See the [tool reference](../reference/tools.md).

## Architecture

![Diagram of one tool call: the AI client connects over stdio, or over HTTPS with OAuth through an optional tunnel, to the MCP server on your PC; the call passes the checks (stop state, your recent input, window focus, element still valid) and the policy (always denied, asks, runs); allowed calls go to the desktop (see: screenshot, UI Automation, OCR, numbered marks; act: UI Automation, then a window message, then mouse and keyboard) or to shell, files, documents and Chrome; the result and a screenshot go back to the client. A row for you holds the emergency stop Ctrl+Alt+F12, the Console and tray for pairing, approving and resuming, and the pause caused by your mouse or keyboard.](../../../assets/docs/concepts/how-it-works.png)

*Illustration, not a screenshot. Simplified: your own mouse or keyboard input pauses the AI only while it sends input (right after your input, the next input action waits until you have paused for 1.5 seconds; neither holds for work in the background), and "asks" becomes a prompt only with `--strict-approvals`, as the dashed line says.*

### Transports

Both transports use the same JSON-RPC dispatcher and the same tool registry, built once at start from `config.json`. The client type does not change which tools are listed.

| | stdio | Streamable HTTP |
| --- | --- | --- |
| Started by | The AI client, with `deskuse.exe serve --stdio` | You (double-click, launcher, autostart or `serve`) |
| Wire format | One JSON-RPC message or batch per line on stdin and stdout; logs on stderr | `POST /mcp` on `127.0.0.1:18765` by default; JSON responses; `GET /mcp` returns 405 (no server-initiated stream) |
| Authentication | None (the client started the process) | Bearer token: an OAuth access token, or the local bearer token on a direct loopback connection |
| Public address | None | Optional tunnel: the bundled `deskuse-tsfunnel.exe` sidecar (Tailscale Funnel), an installed Tailscale client, or `cloudflared` |
| Console, tray, pairing code | No | Yes |
| Approval prompts with `--strict-approvals` | Windows dialog | Windows dialog and console card |
| Several calls at once | Tool calls run one after another; other requests are answered meanwhile | Calls run side by side; actions on the desktop wait for each other |
| Several servers at once | Yes, one for each app that starts one | One for each `config.json` |
| Emergency-stop hotkey, pause by your input, live overlay | Yes, unless `--no-guards` | Yes, unless `--no-guards` |
| Code | `crates/winuse-mcp/src/stdio.rs` | `crates/winuse-mcp/src/http_server.rs`, `tunnel.rs`; OAuth in `crates/winuse-security/src/oauth.rs` |

MCP protocol versions `2024-11-05`, `2025-03-26` and `2025-06-18` are accepted. The server offers tools only: the resource and prompt lists are empty. Remote access, OAuth and the pairing code are explained in [remote authentication](./remote-auth.md) and [remote access](../guides/remote-access.md). The HTTP routes are listed in the [HTTP reference](../reference/http-api.md).

## The checks before an action

A GUI write action such as `click` passes these checks in this order. The first one that fails stops the call with an error code; nothing is clicked or typed.

| # | Check | Error if it fails | Where in the code |
| --- | --- | --- | --- |
| 0 | Only one action on the desktop runs at a time. One that uses the mouse, the keyboard, windows or the clipboard also waits for the DeskUse servers of other apps, up to 45 seconds ([one at a time](./human-control.md#in-stdio-mode-and-with-several-ai-apps)); in the background only opening a program, window control and the clipboard do. | `TIMEOUT` | `ToolRegistry::desktop`, `crates/winuse-mcp/src/tools.rs`; `take_turn`, `crates/winuse-win32/src/neighbours.rs` |
| 1 | The AI may change something, not only look. | `LOOK_ONLY` | `only_reads`, `tools.rs`; `RuntimeState::ensure_may_touch`, `crates/winuse-common/src/state.rs` |
| 2 | The engine is not stopped or taken over. A pause that ends by itself is waited for, up to 45 seconds. | `EMERGENCY_STOPPED`, `HUMAN_TAKEOVER`, `USER_CONTROL`, `CONTROL_RETURNED` | `RuntimeState::ensure_can_act`, `state.rs`; `ToolRegistry::call`, `tools.rs` |
| 3 | You have not used the mouse or keyboard for 1.5 seconds. The rest of that time is waited for, up to about 4 seconds. This holds for `click`, `move`, `type`, `hotkey`, `scroll` and `drag`, and for whatever brings a window to the front, but not in the background. | `USER_CONTROL` | `wait_for_the_person`, `tools/desktop.rs` |
| 4 | The `observation_id` and `element_id` exist and are recent. | `STALE_OBSERVATION_ID`, `ELEMENT_NOT_FOUND` | `aim`, `tools/aim.rs` |
| 5 | The `target_window` matches exactly one window (one that the last action is still opening is waited for), which is brought to the front and verified, or left where it is with `background`. Keyboard input into the browser tab of an AI chat is refused when no target is given. | `AMBIGUOUS`, `FOCUS_FAILED`, `WINDOW_NOT_FOUND` | `ensure_target_window_foreground`, `tools/desktop.rs`; `is_ai_host_browser_window`, `crates/winuse-win32/src/dpi.rs` |
| 6 | A control that is named with `find` is there, and exactly one fits best. One that the last action may still bring, or that is still grey, is waited for until 2.5 seconds after that action. | `ELEMENT_NOT_FOUND`, `AMBIGUOUS` | `find_one`, `tools/find.rs` |
| 7 | The target point is on a real monitor, no other window covers it, and the live element there still matches the numbered element. A control that has moved is looked up again, and one that is partly covered is hit where it shows. If the position now lies in one of the server's own windows or a sensitive window, the call is refused before the live element is compared. | `INVALID_PARAMS`, `STALE_ELEMENT`, `POLICY_DENIED` | `aim_at_control`, `tools/aim.rs`; `validate_element_freshness`, `tools/desktop.rs` |
| 8 | The target is not one of the server's own windows (console, sign-in page, consent and error pages, approval dialog, the server's terminal in HTTP mode and any other window whose title contains `DeskUse · `; tray). | `POLICY_DENIED` | `ensure_not_self_or_control_window`, `tools/desktop.rs` |
| 9 | The policy decides: allow, ask (high risk) or deny. With strict approvals, a hotkey with Enter or Space first asks UI Automation which control has the keyboard focus, and is rated by it. | `POLICY_DENIED` | `PolicyEngine::evaluate_*`, `crates/winuse-security/src/policy.rs` |
| 10 | "Ask" runs without asking by default. With strict approvals it waits up to 60 seconds for you, then repeats checks 2 and 4 to 8: nothing is done when the target is no longer what you approved. | `APPROVAL_DENIED`, `APPROVAL_TIMEOUT`, `STALE_ELEMENT` | `enforce_policy`, `tools.rs`; `aim_again`, `tools/aim.rs`; `ApprovalBroker`, `crates/winuse-security/src/approval.rs` |
| 11 | Windows lets real mouse and keyboard input through. It does not while a program that runs as administrator is in front, or on a locked desktop. In the background only the program of the target window counts. | `INPUT_BLOCKED` | `crates/winuse-win32/src/rights.rs`, `input.rs` |

Shell, file, document and browser actions skip the window checks. They pass steps 1 and 2 and check that their tool group is enabled in `config.json`. Most then go to the policy (steps 9 and 10). The exceptions: `fs_list`, `shell_read`, `shell_kill`, `sys_list_processes`, `browser_list_tabs` and `browser_dom_snapshot` make no policy call (`browser_dom_snapshot` refuses a tab with a sensitive title), and `browser_scrape` only applies fixed URL checks (`http` or `https` only, never a loopback address or a host name that resolves to one). `browser_navigate` is rated by the policy like opening the same URL with `launch_app`: only `http` or `https`, never the server's own console, API or OAuth pages, and a loopback address, or a host name that resolves to a loopback address, is high risk. Policy levels L0 to L4 and what each action is rated are in the [security model](./security-model.md) and the [policy reference](../reference/policy.md).

While an action with real input runs, a "control session" is open: physical mouse or keyboard input from you ends the action and switches the engine to "yielded" until control returns ([staying in control](./human-control.md)). The guards that watch for this and the <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> emergency-stop hotkey run on their own thread (`DesktopGuardHandle`, `crates/winuse-win32/src/guards.rs`). The same thread receives what the other servers on the desktop pass on: a stop, a resume, look only, changed settings (`neighbours.rs`). The [live overlay](./human-control.md#the-live-overlay) has another one. It gets short notes about what is happening (`LiveCue`, `crates/winuse-common/src/live.rs`) and only draws; no action waits for it.

A client can [take a call back](./human-control.md#taking-a-call-back) while it runs or waits. The action then ends where it is and lets go of every key and button.

## How actions are carried out

GUI actions go through the isolation manager (`crates/winuse-isolation/src/lib.rs`). In the default `host` mode the host driver calls the Win32 layer directly. The server tries ways that do not move your mouse first.

| Action | Order of strategies |
| --- | --- |
| Click on a numbered or named control (single left click without `modifiers` or `hold_ms`, `prefer_cursorless` on, the default) | 1. UI Automation `Invoke`, `Toggle` or `SelectionItem`; a menu entry that has a menu of its own is opened, or closed if it is open (no cursor movement). An entry of a list, a table or a tree is left to step 3, which selects it as a hand would, and so are a menu that Windows draws and a box to tick in a WPF program. 2. For a Win32 button with its own window handle: a background click message. 3. A real `SendInput` click. If step 1 had already started and then timed out, no fallback is tried, to avoid a double click. |
| Choose an entry of a menu (`menu`) | For a menu that Windows draws: the program gets the window messages of a menu that is opened and of the entry that is chosen, and nothing is drawn. For all others, or with `prefer_cursorless` off: a click on each entry of the way, one after the other. |
| Click by coordinates or on text that OCR has found; right, middle or double click; click with keys or the button held | Real `SendInput` click. |
| Type into a numbered or named control | 1. UI Automation `SetValue` (only without `press_enter`, and only when the field is empty or `clear_first` replaces its text). 2. For an empty Win32 edit field with its own window handle and no `clear_first`: background character messages. 3. Focus the window, click the control, check that the keyboard focus is not in a password field, select all and delete with `clear_first` or go to the end without it, then type with `SendInput` (and Enter). |
| Type without a control | If `x` and `y` are given, a real click at that point first; without them, the control that has the keyboard focus is checked first and typing into a password field is refused. Then `SendInput` into the focused window. |
| Hotkey | `SendInput` key chord, repeated or held if the call says so. |
| Move | Moves the real pointer and leaves it there, for menus and hints that open by themselves. |
| Scroll | UI Automation scroll on the element if possible, otherwise the mouse wheel: at the given point, else under the pointer if that is over the window, else in the middle of the window. |
| Drag | Real mouse movement between the two ends, through the points in `via`; lets go of the button if you use the mouse or keyboard, stop or take over during the drag. |
| Launch an app or URL, window control, clipboard | Win32 calls in `crates/winuse-win32/src/input.rs` and `dpi.rs`. |

The result names the method used (for example `send_input` or a UI Automation pattern). Real input shares your mouse and keyboard with the AI while it runs. After a click, a scroll or typing, the pointer goes back to where you had it (`restore_cursor_after_fallback` in the policy).

**In the background.** With `background: true`, a window is used where it is, behind yours. The target is looked up inside of its window and not at a point of the screen. Where a program takes the window messages that Windows makes of a click, a key or the wheel, it gets those: classic controls, pages of browsers, Qt and most of Windows Forms. A page is asked first whether something else in it lies over the control. WPF and apps from the Store take none, so UI Automation asks the control to act. A program that pushes itself to the front meanwhile is put back, unless you went to another window yourself. The picture comes from the window itself. What only real input can do is refused with `NOT_SUPPORTED` before anything is done, and nothing falls back to the mouse, unless you prefer the background in the settings and the call left it open. The policy and the approvals are the same code as for a window in front. The code is in `crates/winuse-mcp/src/tools/behind` and `crates/winuse-win32/src/behind.rs`; the [guide](../guides/work-in-background.md) says what it can and cannot do.

Shell sessions (PowerShell, `pwsh` or `cmd`), file tools and document readers and writers are in `crates/winuse-sys`. The Chrome DevTools client and the web scraper are in `crates/winuse-browser`. These always run on the host, in every isolation mode ([isolation modes](./isolation-modes.md)). Shell sessions and tracked launches are placed in Windows Job Objects so that an emergency stop, a takeover or shutdown can end them; this is for ending processes, not a sandbox.

## What goes back to the client

Every tool result is a normal MCP result: a `content` list and `isError`.

- **Success:** text (JSON) and, for `observe` and GUI actions, an image. Screen text, window lists, what `find` and `read` return, clipboard text, Chrome tab lists and browser page text are wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>`. File, document and shell output is not wrapped.
- **After a GUI action:** a new screenshot, taken when the screen has come to rest ([how that is decided](./observation.md#the-screenshot-after-each-action)), its `observation_id`, `image_size`, `capture_rect` and the foreground window (in the background: the window that was used); `hit` names what was used, and `screen` says whether and where something changed. This screenshot masks sensitive windows, and password fields only when UI Automation answers in time or the fields were seen shortly before ([details](./observation.md#the-screenshot-after-each-action)).
- **Failure:** one text item with `{"error": "<CODE>", "message": "...", "elapsed_ms": ...}` and `isError: true`. When several controls fit a name, or when a menu does not have the entry, a second text item lists what there is, marked as untrusted content. The codes are in the [error code reference](../reference/error-codes.md).
- **Redaction:** element names and values, window titles, clipboard reads, file, document and CSV contents, search results, shell output, browser page text and scraped text are scrubbed for the policy's secret formats and for the server's own secrets (tokens, keys) before they are returned. Chrome tab titles and addresses are scrubbed too, and Chrome's DevTools WebSocket address is not returned in tab lists, although the AI can open Chrome's debugging address in a tab and read it. See [privacy](./privacy.md).

## DPI and multiple monitors

The server works in physical pixels (per-monitor DPI awareness v2). The model sends coordinates in screenshot pixels, and the server maps them back through the observation. Mixed-DPI setups with several monitors are untested. Details: [how it sees the screen](./observation.md#dpi-and-multiple-monitors).

## State kept in memory

`RuntimeState` (`crates/winuse-common/src/state.rs`) is shared by all parts of the process. It holds:

- the engine state (ready, busy, human takeover, user yielded, emergency stopped), whether a stop was meant for all servers, and whether the AI may only look;
- the last 24 observations (an `element_id` is valid for 60 seconds);
- the last 300 actions (the action log shown in the console);
- the 6-digit pairing code and the console key;
- the tunnel status.

None of this is written to disk, and it is lost when the server stops. The server's log goes to stderr. On disk there are only the data folder's `config.json`, `policy.yaml`, the OAuth store, the tunnel state, the [recipes](../guides/recipes.md) that were kept and, in HTTP mode, `logs\mcp-http.log`, one line for each request to the MCP and OAuth endpoints without arguments or results, and `console-address.txt`, the address of the console for a second start ([configuration reference](../reference/config.md)).

## The crates

The workspace has eight Rust crates and one Go program.

| Crate | What it contains | Depends on |
| --- | --- | --- |
| `winuse-common` | Configuration (`AppConfig`), runtime state, data models, error codes, UI text, skill bundle builder | none of the others |
| `winuse-security` | Policy engine, approval broker, OAuth 2.1 server and pairing code, text redaction, untrusted-content marker | `winuse-common` |
| `winuse-win32` | Capture, UI Automation, OCR, numbered marks, input, work in the background, DPI and monitors, guards (hotkeys, hooks, approval dialog), what several servers on one desktop tell each other, the live overlay, tray, autostart, single-instance lock | `winuse-common`, `winuse-security` |
| `winuse-sys` | Shell sessions, file tools, Excel/Word/PDF/CSV | `winuse-common` |
| `winuse-browser` | Chrome DevTools client, HTML scraper | `winuse-common` |
| `winuse-isolation` | `IsolationDriver` trait, host driver, guest-agent driver | `winuse-common`, `winuse-security`, `winuse-win32` |
| `winuse-mcp` | Tool definitions and dispatch (`tools.rs` and `tools/`), JSON-RPC (`protocol.rs`), stdio, HTTP server and console, tunnels, guest-agent server | all of the above |
| `winuse-cli` | The `deskuse` binary: command line, start-up wiring (`src/main.rs`) | all of the above |
| `sidecars/tsfunnel` (Go) | `deskuse-tsfunnel.exe`: an embedded Tailscale node that serves the local HTTP server through Funnel | separate program |

Start reading at `crates/winuse-cli/src/main.rs` (how the parts are started) and `crates/winuse-mcp/src/tools.rs` with the files in `tools/` (every tool and every check). Building and testing are covered in [build from source](../guides/build-from-source.md).

## Related pages

- [Concepts](./index.md)
- [How it sees the screen](./observation.md)
- [What is computer use on Windows?](./computer-use.md)
- [Security model](./security-model.md)
