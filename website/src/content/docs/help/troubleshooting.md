---
title: "Troubleshooting"
description: "Fixes for common DeskUse problems: server disconnected, spawn ENOENT, screen capture fails, input blocked, AI paused, tunnel waiting for login."
sidebar:
  order: 10
---

Most problems with DeskUse come from a wrong path in the client's configuration, a locked screen, a paused or stopped AI, or a tunnel that is not ready yet; find the message or symptom below, and run `deskuse.exe doctor` first.

Each entry has the same shape: the fix first, then why it happens, then where the details are. Error codes are explained in full in the [error code reference](../reference/error-codes.md).

## Start here: run `doctor`

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

`doctor` prints one JSON report and changes nothing. The fields that answer most questions:

| Field | What it tells you |
| --- | --- |
| `version` | The version to put in a bug report. |
| `config_path`, `policy_path` | Which `config.json` and `policy.yaml` the program reads. |
| `autonomous_mode` | `true` means approval prompts are off in `config.json` (the default). A `--strict-approvals` flag on a running server is not shown here. |
| `elevated_admin` | `true` means it runs as administrator, and so does everything the AI starts. |
| `monitors`, `monitors_count` | The screens it can see, with their scaling. |
| `winrt_ocr_available` | Whether Windows OCR can be used for your user. |
| `tsnet_sidecar_exe`, `system_tailscale_running`, `cloudflared_exe` | Which tunnel the default mode `auto` will pick. |
| `chrome_cdp_reachable` | Whether a Chrome with a debugging port answers. |

All fields: [command-line reference](../reference/cli.md#doctor).

## Install and start

### "Windows protected your PC"

**Fix:** verify the download against `SHA256SUMS`, then choose **More info** and **Run anyway**, or unblock the files. **Why:** the binaries are not code-signed, so SmartScreen does not know them. **More:** ["Windows protected your PC": running an unsigned binary](./smartscreen.md).

### Antivirus flags `deskuse.exe` or `deskuse-tsfunnel.exe`

**Fix:** verify the file against `SHA256SUMS` and the build attestation, and if it is genuine, report a false positive to the antivirus vendor; do not turn the antivirus off. **Why:** the program captures the screen, sends input to other programs, runs shell commands and can open a tunnel, which some malware also does. **More:** [antivirus warnings](./smartscreen.md#antivirus-warnings).

### The server exits at start because port 18765 is in use

**Fix:** stop the program that holds the port, or start DeskUse on another port with `serve --port <number>` (or `server.port` in `config.json`). **Why:** the HTTP server binds `127.0.0.1:18765` by default before it starts the tunnel, and a port that is taken stops the start with an `Error:` line. stdio mode opens no port and is not affected. **More:** [command-line reference](../reference/cli.md#serve).

### `failed parsing config JSON at …` or `failed decoding config JSON at …`

**Fix:** open the `config.json` named in the message, correct the JSON (a missing comma or quote, or single backslashes in a path), and start again. **Why:** every command reads `config.json` first; invalid JSON stops it with the first message, and a value of the wrong type (for example `"true"` in quotes where `true` is expected) with the second. You can delete a key to get its default back. **More:** [where configuration comes from](../reference/config.md#where-configuration-comes-from).

### A second start only opens the console and exits

**Fix:** this is expected; use the copy that is already running, from its tray icon. **Why:** only one HTTP-mode server runs per configuration file. A second start prints `[DeskUse] Already running. Opening the console of the running copy:` followed by the console address, opens that address in your browser and exits with status 0 (with `--silent` it exits without printing or opening anything). A copy started with its own `--config` file runs separately. **More:** [one instance at a time](../guides/autostart-and-tray.md#one-instance-at-a-time).

### The local console shows a lock screen

**Fix:** open the console from the tray icon (double-click it, or choose **Open console** in its menu). **Why:** the console key exists only in the server's memory and changes at every start; the tray opens a one-time link that signs the browser tab in, and a tab left over from an earlier start, or an address typed by hand, has no key. Without a tray, start the server with `DESKUSE_PRINT_CONSOLE_KEY=1` and type the key that the startup banner prints. **More:** [signing in to the console](../guides/autostart-and-tray.md#signing-in-to-the-console).

## Connecting an AI client

### The client shows the server as disconnected or failed

**Fix:** run the exact command from your client's configuration in a terminal, for example `C:\Tools\deskuse\deskuse.exe serve --stdio`, and read what it prints; then correct the configuration. **Why:** a local client starts the server itself, so a wrong path, a missing argument or a broken JSON file stops it before any tool call. If the client is one that DeskUse knows, `deskuse.exe connect` shows what it starts, and `deskuse.exe connect <name>` writes the right entry again ([`connect`](../reference/cli.md#connect)). Otherwise check that:

1. `command` is the absolute path to `deskuse.exe` itself, not to its folder;
2. backslashes in JSON are doubled (`C:\\Tools\\deskuse\\deskuse.exe`);
3. the arguments include `serve` and `--stdio`; without them the program starts the HTTP server and tray instead of talking to your client;
4. the program is not wrapped in `cmd /c`.

If the command starts, it prints log lines and waits; end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>. **More:** [the same block everywhere](../clients/index.md#the-same-block-everywhere), and the "Problems" section of [your client's page](../clients/index.md).

### `spawn … ENOENT`

**Fix:** point `command` at the full path of `deskuse.exe`, for example `C:\Tools\deskuse\deskuse.exe`. **Why:** `ENOENT` means "no such file or directory": the client could not find the program it was told to start. DeskUse needs no Python, `uv` or Node.js, so `spawn uv ENOENT` or `spawn uvx ENOENT` comes from a configuration entry for a different, Python-based server, not from this one. **More:** [Claude Code: `spawn … ENOENT`](../clients/claude-code.md#spawn--enoent).

### Tool calls time out in the client

**Fix:** check whether the AI is stopped or paused (see [Stopped, paused or refused](#stopped-paused-or-refused)), whether an approval question is open on the PC, and whether another app is using the desktop; then raise the client's own timeout if long shell commands need it. **Why:** with `--strict-approvals`, a high-risk action waits up to 60 seconds for your answer; an action with the mouse, the keyboard or a window waits up to 45 seconds while another app that uses DeskUse works with the desktop; a shell command waits up to its `timeout_ms` (30 seconds by default) before it returns; a `wait` can take up to 30 seconds, and a call that you interrupted with the mouse waits up to 45 seconds for control to return; in stdio mode every later tool call waits until such a call ends ([stdio limits](../clients/index.md#limits-of-stdio-mode)); and each client has its own limits. **More:** [Cursor MCP timeout](../clients/cursor.md#cursor-mcp-timeout-or-failed-tool-call), [Codex](../clients/codex.md#tool-calls-time-out), [Claude Code limits](../clients/claude-code.md#claude-code-limits-that-matter-here).

### The client lists only one tool, `deskuse`

**Fix:** nothing to fix; start the server with `--full-tools` if you want 41 tools: `deskuse` plus 40 fine-grained ones. **Why:** by default the server exposes one tool, `deskuse`, whose `action` parameter selects the operation. Every client and transport sees the same list. **More:** [one tool or 41](../reference/tools.md#one-tool-or-41).

### The Gemini app cannot add or use the server

**Fix:** check eligibility, the HTTPS address, the pairing code and the authorization in that order. **Why:** Google currently limits custom MCP apps to users who are 18 or over, in the US, on a personal Google Account, with History on and Gemini in English, and the app connects from Google's servers, so it needs a public `https://…/mcp` address. **More:** [The Gemini app cannot connect](./gemini-app-connection.md).

### `401` with `invalid_token`, or a remote client asks you to sign in again

**Fix:** let the client sign in again and type the current pairing code from the local console. **Why:** `/mcp` answers `401` when the access token is missing, expired (after 12 hours), revoked or unknown, for example after `oauth\store.json` was deleted or another data folder was used. An old refresh token is accepted again only until the pair issued for it has been refreshed or revoked (60 seconds for a client without a client secret); after that the server answers `invalid_grant` (`refresh_token already rotated, or its grace window is over`). **More:** [OAuth errors](../reference/error-codes.md#oauth-errors), [remote authentication](../concepts/remote-auth.md#token-lifetimes-and-storage).

## Screen and input

### `Windows gave no picture of the screen (…)`

**Fix:** unlock the PC, run the server in your signed-in desktop session, and if you are connected with Remote Desktop, restore the window of the Remote Desktop client. **Why:** screen capture needs an unlocked, interactive desktop that Windows draws. It fails on a locked screen, while the window of the Remote Desktop client is minimized or closed, and in a session without a desktop, such as a service. The error arrives with the code `INTERNAL`. The `status` action says under `desktop` whether the desktop can be used, and if not why. Version 2.1.1 and older said `BitBlt/GetDIBits captured 0 scanlines` instead. **More:** [how it sees the screen](../concepts/observation.md#1-capture).

### `INPUT_BLOCKED: …`

**Fix:** bring another window to the front, unlock the desktop, or answer the UAC prompt; then let the AI try again. **Why:** Windows did not let the mouse or keyboard input through. There are three cases:

- `The window in front belongs to '…', which runs with administrator rights, …`: Windows drops the input of programs without administrator rights while such a window is in front, wherever it is aimed. Looking still works, and so does working [in the background](../guides/work-in-background.md) in another window. When nobody has used the PC for ten seconds, an action that names another window brings that one to the front by itself. The window can also be one that you do not see: some programs keep a hidden one. Click on any other window then. Starting DeskUse as administrator would lift this, but then everything the AI starts runs as administrator too.
- `Windows did not take the mouse or keyboard input. …`: the desktop is locked or disconnected, shows a UAC prompt, or another program blocks input.
- `'…' runs with administrator rights, and Windows lets no program without them use its windows. …`: the AI wanted to use the window of such a program in the background. Do this step yourself.

**More:** [`INPUT_BLOCKED`](../reference/error-codes.md#input_blocked).

### Few or no elements are found, or text is not recognized

**Fix:** bring the app you want to the front or name it, observe again, and if the app shows few controls, ask the AI to observe with `include_ocr: true`; for text in another language, install that language for your Windows user. **Why:**

- An observation reads only the foreground window, or the target window, up to 120 elements and within 2.5 seconds. Windows behind it and the taskbar are not read. In a large window, `find` with the name of the control looks further.
- Games, canvas-based and some custom-drawn apps expose few controls. OCR then adds text lines, which are positions of text, not controls.
- When the AI leaves `include_ocr` out, OCR runs on its own only if UI Automation found fewer than 8 elements with a name or a value, not counting the title bar, the menus and the scroll bars. `include_ocr: false` turns it off.
- OCR recognizes only the languages installed for your Windows user. `doctor` reports `winrt_ocr_available`.

**More:** [the UI Automation tree](../concepts/observation.md#3-the-ui-automation-tree), [offline OCR](../concepts/observation.md#4-offline-ocr).

### `observe` with `target_window` returns the whole screen

**Fix:** ask the AI to observe with the window's `hwnd` (from `list_windows`), or to pin the window with `window_control` `lock_target`. **Why:** this is the documented behavior, not a fault: `target_window` only brings the window to the front; the capture is still the monitor. With `background: true` it is the window alone. **More:** [capture](../concepts/observation.md#1-capture), [`desktop_observe`](../reference/tools.md#desktop_observe).

### `ELEMENT_NOT_FOUND`, `STALE_ELEMENT` or `STALE_OBSERVATION_ID`

**Fix:** the model should observe again, or name the control with `find`; you need to do nothing. **Why:** nothing in the window has the name that `find` asked for (`ELEMENT_NOT_FOUND: Nothing in window '…' (…) says '…'.`), the name is that of an entry in a closed menu (the message says so, and the model should use `menu`), or an element number is no longer good. Numbers belong to one observation. The server refuses an `element_id` that is not in the observation (`ELEMENT_NOT_FOUND: SoM element_id=<n> not found in latest observation.`), from an observation more than 60 seconds old, of a control that is gone or completely covered (`STALE_ELEMENT`, usually ending in `call observe again.`), or from an observation it no longer keeps (it keeps the last 24). A `type` call without a target ends with `STALE_ELEMENT` (`Could not check which control has the keyboard focus before typing (…); refusing to type into an unverified control.`) when UI Automation cannot say which control has the keyboard focus: it did not answer in time, returned an error, or could not read whether the control is a password field. The model should target the field with an element number or a position; if it keeps happening in one app, click into the field yourself once. **More:** [`STALE_ELEMENT`](../reference/error-codes.md#stale_element), [`ELEMENT_NOT_FOUND`](../reference/error-codes.md#element_not_found), [`STALE_OBSERVATION_ID`](../reference/error-codes.md#stale_observation_id).

### `FOCUS_FAILED`

**Fix:** restore the target window or click it once, close dialogs that keep the focus, and ask the AI to retry with an exact `target_window` or `hwnd`. **Why:** the server sends no input unless it can confirm that the right window is in front. Typical messages:

- `No visible window matched target_window='<text>'. Call list_windows to inspect available windows.`
- `Failed to bring target window '…' (…, hwnd=…) to foreground; refusing to send blind input.`
- `Refusing keyboard input into AI host browser '…' (…) without explicit target_window or hwnd.` The browser window in front shows an AI chat (its title contains Gemini, Google AI Studio, Claude or ChatGPT), so the server will not type into it unless the AI names a target. Ask for the target in your prompt, for example "in Notepad, type …".

**More:** [`FOCUS_FAILED`](../reference/error-codes.md#focus_failed).

### `AMBIGUOUS: Multiple windows matched target_window=…`

**Fix:** the model should retry with the `hwnd` of the right candidate from the message, or a longer part of the title. **Why:** `target_window` matched more than one visible window; the message lists up to six candidates. **More:** [`AMBIGUOUS`](../reference/error-codes.md#ambiguous).

### `AMBIGUOUS: … controls fit '…' in window '…'`

**Fix:** the model should say which one it means, with `nth`, with `near` (a text next to it), with `role`, or with more of the name. **Why:** several controls fit the name in `find` equally well, for example a "Delete" button in every row. Nothing was clicked. The controls are listed with their numbers in the second part of the answer. **More:** [naming a control](../concepts/observation.md#naming-a-control-instead), [`AMBIGUOUS`](../reference/error-codes.md#ambiguous).

### `TIMEOUT: Waited … s: …`

**Fix:** the model should look at the screen to see what is there instead, and wait longer (`timeout_ms`, at most 30 seconds) only if the program is still working. **Why:** a `wait` ended without what it waited for. In version 2.1.1 and older such a call counted as a success with `matched: false`; now it is an error, so that a batch stops there. If the message goes on with `The program did not answer, or its text could not be read.`, DeskUse could not tell whether it has happened. If it says that other windows cover the browser completely, leave a strip of it visible. A video never comes to rest, so `until: "rest"` cannot end there.

`TIMEOUT: Another AI app has been using this desktop for 45 s, so nothing was done. …` is another case: several apps use DeskUse, and only one at a time gets the mouse and the keyboard. Wait until the other app is done, or stop its task. If the other app waits for your approval, answer that question. **More:** [`TIMEOUT`](../reference/error-codes.md#timeout).

### `NOT_SUPPORTED: … cannot be done in the background, so nothing was done. …`

**Fix:** nothing; the model should call again with `background: false`, which brings the window to the front. If you want to keep the front, do this step yourself. **Why:** the AI works in a window behind yours, and only real input does what it wanted: a drag or a right click, for example. For a menu that Windows draws, the message is `This menu opens only in the window in front, …`; the model should name the entry with `menu`, which works in the background. **More:** [what it cannot do](../guides/work-in-background.md#what-it-cannot-do), [`NOT_SUPPORTED`](../reference/error-codes.md#not_supported).

### The picture of a browser is old

**Fix:** move your windows so that a strip of the browser is visible, or let the AI bring it to the front. **Why:** a browser, or an app built on one, stops drawing while other windows cover it completely. In the background the AI then gets the last picture; the answer has a `note` that says so. For Chrome, the [Chrome extension](../guides/chrome-extension.md) works without this limit. **More:** [limits](../guides/work-in-background.md#limits).

### The AI cannot click a program, although it sees it

**Fix:** ask the AI to name the text on the button, or to use the position in the screenshot. **Why:** some programs paint everything themselves and tell UI Automation nothing. Their text is found by OCR, and clicked where it is written; symbols without text can only be clicked by position. **More:** [offline OCR](../concepts/observation.md#4-offline-ocr), [known limitations](./known-limitations.md#works-only-under-conditions).

### A black area covers a part of the screenshot

**Fix:** close or minimize the password manager, or move it away from the window the AI works with. **Why:** sensitive windows are blacked out where they can be seen. One that lies behind a terminal, a transparent window or a window that has just opened is blacked out too, because it could shine through. **More:** [sensitive windows](../concepts/observation.md#2-sensitive-windows).

## Stopped, paused or refused

### `USER_CONTROL: Physical mouse or keyboard input detected …`

**Fix:** press **Resume** in the status pill at the top of the screen, in the local console or in the tray menu, or take your hands off the mouse and the keyboard for 10 seconds. **Why:** you used the mouse or keyboard while the AI was clicking or typing, so it let go. Control returns by itself after 10 seconds without input, but not when you interrupted twice within a short time, when `control_guard.resume_after_idle_sec` is `0`, or when the status pill is turned off. If the message names `the person is typing or moving the mouse`, or says that you are doing something for another AI app, you were using the PC when the action arrived; nothing is paused, and the AI can simply try again. **More:** [human yield](../concepts/human-control.md#human-yield), [`USER_CONTROL`](../reference/error-codes.md#user_control).

### `CONTROL_RETURNED: The person used the PC …`

**Fix:** nothing; the model should look at the screen again and go on. **Why:** you interrupted an action and then stopped, so control is back with the AI. The action was not carried out, or not to its end. **More:** [`CONTROL_RETURNED`](../reference/error-codes.md#control_returned).

### `LOOK_ONLY: The person lets the AI look, but not change anything …`

**Fix:** if the AI should act, turn off **Look, but do not touch** in the tray menu or in the **Settings** view of the console. Without a tray icon, set `control_guard.look_only` to `false` in `config.json` and restart the server. **Why:** with this setting the AI sees the screen and reads files, documents and web pages, but everything that changes something is refused: mouse, keyboard, windows, programs, commands, files, the clipboard and the browser. It is turned on for every DeskUse on the desktop. Turning it off reaches only servers that run from the same `deskuse.exe` file; if one app still gets this error, restart that app. **More:** [look only](../concepts/human-control.md#look-only), [`LOOK_ONLY`](../reference/error-codes.md#look_only).

### The AI does not notice that I use the mouse

**Fix:** if you use the PC through remote-control software or an input aid, turn on **Remote input counts as mine** in the **Settings** view of the console; it counts at once. Without a console, set `control_guard.count_remote_input` to `true` in `config.json` and restart the server. **Why:** input that another program sends does not count as yours by default. Your input also has no effect while the AI only looks, runs a shell command or works in the background (the pill then begins with "In the background"); <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> stops that too. With `--no-guards` nothing notices you. **More:** [remote-control software](../concepts/human-control.md#remote-control-software-and-input-aids).

### I do not see the pointer, the lit edges or the pill

**Fix:** check **What you see on the desktop** in the **Settings** view of the console, or the `control_guard.overlay` keys and `enable_amber_border` in `config.json`, and that the server was not started with `--no-guards`. **Why:** the overlay is drawn only while the AI works with the desktop, and for 12 seconds after. It does not show shell, file or `browser_*` actions, and in a guest mode it does not show what happens in the guest. While the AI works in the background, only the pill is shown. In a screen recording or a shared screen it is missing on purpose, unless `control_guard.overlay.show_in_recordings` is on. **More:** [the live overlay](../concepts/human-control.md#the-live-overlay).

### `EMERGENCY_STOPPED: Global kill switch is active. Reset emergency stop before resuming.`

**Fix:** when you want the AI to continue, press **Resume** in the status pill or in the local console, or **Resume AI control** in the tray menu. One of them is enough for every app that was stopped with it. The pill disappears after 30 seconds; it comes back when the AI tries to do something. If the pill is turned off and there is no tray icon, start `deskuse.exe serve --tunnel none` and choose **Resume AI control** in its tray menu; restarting your client is not enough as long as another stopped DeskUse runs. **Why:** someone pressed <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>, **Stop** in the console or **Emergency stop** in the tray, which stop every DeskUse on the desktop, or **Stop** in the status pill, which stops only this one. A server that starts during such a stop is stopped, too. Every tool except `desktop_status` (the `status` action) is refused, and the AI's shell sessions were ended. There is no hotkey to resume. **More:** [emergency stop](../concepts/human-control.md#emergency-stop).

### `HUMAN_TAKEOVER: User manually took over desktop control.`

**Fix:** finish the manual step, then press **Resume** in the status pill or in the local console, or **Resume AI control** in the tray menu. **Why:** you chose **Pause** in the console or **Pause AI** in the tray, or the AI handed control to you with `request_human` (for a password, CAPTCHA or payment). **More:** [human takeover](../concepts/human-control.md#human-takeover).

### <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> does nothing

**Fix:** use **Stop** in the console or **Emergency stop** in the tray, or move the mouse while the AI clicks or types and press **Stop** in the pill that appears; then find out which program owns the hotkey and close it or give it another one. DeskUse asks Windows for the hotkey again every 5 seconds, so it needs no restart. **Why:** Windows gives a hotkey to one program. Several copies of DeskUse share it: one has it and passes the stop on. If a program of another kind has it, or a DeskUse of version 2.1.1 or older, the keys stop the AI only while the AI is at work, to the end of a command that is running, and for a minute after its last action (and not at all with `control_guard.enable_human_yield: false`). The console then says "Another program uses Ctrl+Alt+F12. Here the keys stop the AI only while it is at work.", and the `Emergency Stop` line of the startup banner says so, too. The hotkeys are off with `control_guard.enable_global_hotkey: false`, and a server that was started with `--no-guards` is stopped by no hotkey. **More:** [emergency stop limits](../concepts/human-control.md#emergency-stop), [stdio limits](../clients/index.md#limits-of-stdio-mode).

### `APPROVAL_TIMEOUT: User approval timed out after 60s (fail-closed).`

**Fix:** answer the Windows dialog or the console card within 60 seconds; if a client that starts DeskUse over stdio never shows a dialog, remove `--no-native-dialog` from its arguments. **Why:** with strict approvals, a high-risk action waits for a person and is denied after `default_approval_timeout_sec` (60 seconds). A server that was started over stdio has no console, so with `--no-native-dialog` every such action ends this way. **More:** [strict approvals](../guides/strict-approvals.md#how-you-answer), [`APPROVAL_TIMEOUT`](../reference/error-codes.md#approval_timeout).

### Strict approvals are on, but nothing asks

**Fix:** check how the server was started and what the action was. **Why:**

- The `.vbs` and `.bat` launchers and autostart do not pass `--strict-approvals`; set `"autonomous_mode": false` in `config.json` instead and restart.
- `doctor` shows the value in `config.json`, not a flag given to a running server.
- Only high-risk (L3) actions ask. File writes, the Excel and Word writers and shell commands that match no risk pattern never ask, except when they change what an AI client starts.
- An **Allow similar for 10 min** answer in the console lets matching actions run without a prompt until it expires, or until an emergency stop, a pause or **Ask again** in the console's **Approvals** view ends it.

**More:** [what still runs without asking](../guides/strict-approvals.md#what-still-runs-without-asking).

### `POLICY_DENIED: …`

**Fix:** read the reason after the colon; if the action was legitimate and the rule is not built in, change `policy.yaml` or `config.json`. **Why:** the action hit an always-denied rule or a fixed guard and was not executed. Three messages you can fix in configuration:

- `Exceeded action rate limit (300 actions/min).`: more than `max_actions_per_minute` policy-checked actions in one minute. Wait, or change the limit in `policy.yaml`.
- `tool group '<group>' is disabled in config.json`: set the matching `system_tools.enable_*` key to `true` and restart.
- `Switching to '<mode>' is refused: no guest agent has been configured by the person at the PC (…)`: `switch_mode` to `sandbox` or `hyperv` needs a guest agent that you set up. Set `isolation.guest_agent_host` to the address of the VM that runs it (or `isolation.default_mode` to the guest mode) and restart; see [run it in a VM](../guides/run-in-a-vm.md#option-3-gui-actions-only-through-the-guest-agent).

**More:** [`POLICY_DENIED`](../reference/error-codes.md#policy_denied), [customize the policy](../guides/customize-policy.md).

### Changes to `policy.yaml` or `config.json` have no effect

**Fix:** restart the server after editing `config.json`, or change the setting in the console, which says whether it needs a restart; for `policy.yaml`, check that the file is valid YAML and that you edited the file shown as `policy_path` by `doctor`. **Why:** the server does not watch `config.json`; it reads the file at start. `policy.yaml` is reloaded when its modification time changes, but a file that fails to parse is ignored without an error and the previous policy stays active; only a restart reports it, with `failed parsing policy YAML at …`. An invalid regular expression is skipped with a warning in the log. Shipped entries of some lists are added back at every load, so deleting them has no effect. **More:** [how changes are picked up](../guides/customize-policy.md#how-changes-are-picked-up), [what you cannot remove](../guides/customize-policy.md#what-you-cannot-remove).

## Tunnel and remote access

The phase names in the headings below are the values in the startup banner's `Tunnel Status` line and in the status API. The console shows the same states in words: the **Connect** view reads "Setup step 1 of 3", "2 of 3" or "3 of 3" for the three phases, and **Public address** in the **Settings** and **Diagnostics** views reads, for example, "Tailscale Funnel, bundled sidecar · waiting for sign-in".

### The tunnel waits for a Tailscale sign-in (`needs_login`)

**Fix:** choose **Sign in to Tailscale** under "Set up a public address" in the console, or open the `Action Link` line of the startup banner, and sign in to Tailscale. **Why:** the bundled sidecar is a new Tailscale node and needs a one-time sign-in to your Tailscale account. With `--silent` or `--no-auto-open-login` the browser is not opened for you. An installed Tailscale client that is not running also reports that it needs a login. **More:** [set it up with the bundled sidecar](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar).

### The tunnel waits for Funnel (`needs_funnel_enable`)

**Fix:** choose **Open the Tailscale page** in the console (or the link the terminal prints after `[DeskUse] Enable Funnel for your tailnet (needed once):`) and approve Funnel for your tailnet; you need to be an Owner, Admin or Network admin of the tailnet to change its policy. **Why:** Tailscale requires MagicDNS, HTTPS certificates and the `funnel` attribute before a node can publish an address. The server checks again every few seconds until Funnel works. **More:** [remote access, step 4](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar).

### The tunnel stays at `issuing_cert`

**Fix:** wait, keep the server running, and check the address from another device once it reports ready; Tailscale notes that new public DNS records can take up to 10 minutes. **Why:** the sidecar requests the HTTPS certificate before it reports the address as ready, and retries with growing waits if the request fails. If it keeps failing, the console shows the error passed on from the sidecar; include it in a report. **More:** [remote access](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar).

### Starting the server turned on Funnel of my installed Tailscale client

**Fix:** start with `--tunnel none` if you do not want a public address, or `--tunnel tsnet` to use the bundled sidecar instead; make the choice permanent with `deskuse.exe config --tunnel-mode <mode>`. **Why:** in the default mode `auto`, a running Tailscale client takes priority over the sidecar, and the server runs `tailscale funnel --bg http://127.0.0.1:18765` on it, replacing any Funnel on port 443. On a normal exit it turns that Funnel off again. **More:** [how `auto` chooses a tunnel](../guides/remote-access.md#how-auto-chooses-a-tunnel), [turn it off](../guides/remote-access.md#turn-it-off).

### The public URL changed after a restart

**Fix:** use a stable address (Tailscale or a Cloudflare named tunnel) and add the server to the remote client again with the new URL. **Why:** a Cloudflare quick tunnel (`--tunnel quick`, or the last fallback of `auto`) gets a new `*.trycloudflare.com` address at every start. **More:** [Cloudflare quick tunnel](../guides/cloudflare-tunnel.md#quick-tunnel).

## Chrome, files and documents

### `Chrome CDP unreachable at … (launch Chrome with --remote-debugging-port=9222)`

**Fix:** start Chrome yourself with `--remote-debugging-port=9222` and a separate `--user-data-dir`, then check that `doctor` shows `chrome_cdp_reachable: true`. **Why:** the three Chrome actions need a Chrome with a debugging port at `system_tools.chrome_cdp_url`, and the server never starts Chrome that way. Since Chrome 136 the port is ignored for your default profile folder. **More:** [start Chrome with a debugging port](../guides/chrome-cdp.md#start-chrome-with-a-debugging-port).

### `no open Chrome page tabs found`

**Fix:** open a normal tab in the Chrome that runs with the debugging port. **Why:** the Chrome actions work on page tabs, and tabs that show the server's own console or consent page are hidden from them. **More:** [Chrome troubleshooting](../guides/chrome-cdp.md#troubleshooting).

### `INVALID_PARAMS: '…' is … bytes; this reader accepts files of at most … bytes`

**Fix:** split or export the file into a smaller one (for example save one sheet as CSV), or open it in its own application and let the AI use the screen actions. **Why:** the document readers refuse a Word or spreadsheet file over 64 MiB and a PDF over 256 MiB before they parse it; other messages name the limit that was hit, such as the number of zip entries, the unpacked size, or `sheet '<name>' spans <n> cells …` for a sheet whose used area exceeds 5,000,000 cells. **More:** [Excel, Word, PDF and CSV limits](../guides/office-documents.md#limits).

## Still stuck?

Collect the `doctor` output, the version (`deskuse.exe --version`), your client and the exact message, remove tokens, pairing codes and your public URL, and follow [get help and report problems](./support.md). Check [known limitations](./known-limitations.md) first: some behavior is a documented gap, not a fault.

Related: [FAQ](./faq.md) · [Error codes](../reference/error-codes.md) · [Quick start](../start/quickstart.md) · [Help overview](./index.md)
