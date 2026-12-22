---
title: "Security model: what the AI can do without asking"
description: "The defaults of DeskUse in plain tables: what runs without asking, what needs approval in strict mode, what is always denied, and the limits."
sidebar:
  label: Security model
  order: 40
---

By default DeskUse lets the AI do everything on your PC without asking you, because approval prompts are off (`autonomous_mode: true`) until you start the server with `--strict-approvals`; only a short list of actions is always denied.

This page is the computer-use safety model of this MCP server on Windows: the defaults, the levels, and where each protection stops. By default your AI client sees one tool, `deskuse`; names such as `fs_write` or `shell_start` on this page are its actions (with `--full-tools` the server lists 41 tools: `deskuse` plus 40 separate tools). The policy treats both the same way.

## Is it safe to let an AI control my PC?

It depends on what is on the PC and what you allow. In short:

- The server performs real actions on your real PC (screen, mouse, keyboard, shell, files) with the rights of the Windows account that started it.
- Approval prompts are off by default. High-risk actions such as clicking "Pay", typing into a terminal or running `Remove-Item` run without asking unless you turn on [strict approvals](../guides/strict-approvals.md).
- A local policy always denies a fixed set of destructive and self-tampering actions, blacks out password managers in every screenshot and blacks out password fields with the limits listed below. It matches text patterns, program names and window titles. It is not a sandbox.

## What runs without asking

This table is the default configuration of version 2.2.0: a new `config.json` and the shipped `policy.yaml`. Each row says what happens by default and with `--strict-approvals`.

| What the AI does | Default | With `--strict-approvals` |
| --- | --- | --- |
| Take screenshots, find controls, read the text of a window, enlarge a part of the screen, wait, list windows, read the clipboard | Runs | Runs |
| Read, list and search files; read Excel, Word, PDF and CSV files | Runs | Runs |
| Click, type, scroll, press keys, move the pointer and arrange windows (except closing them) in ordinary windows | Runs | Runs |
| Run a batch or a recipe | Each step is rated on its own | Each step is rated on its own and asks if it has to |
| Open an allow-listed app (Notepad, Paint, Calculator, Explorer, Chrome, Edge, Firefox, VS Code, Word, Excel, PowerPoint) without risky arguments, or open an `http`/`https` address | Runs | Runs |
| Create, overwrite or edit files outside the protected folders (`fs_write`, `fs_edit`, new `.xlsx` and `.docx` files), except the configuration of an AI client | Runs | **Runs: never asks** |
| Run a shell command that matches no high-risk pattern: running a script, `Copy-Item`, `Invoke-WebRequest`, `git push` and anything else not listed below | Runs | **Runs: never asks** |
| Drag (except into or out of a terminal or admin tool), write text or files to the clipboard, end a shell session, load an `http`/`https` page that is not a loopback address in the Chrome you started with a debugging port | Runs | Runs |
| Click or type in a terminal or admin tool: Command Prompt, PowerShell, Windows Terminal, Registry Editor, MMC, Task Manager | **Runs without asking** | Asks you |
| Click a control whose name or automation ID matches a risk keyword: Pay, Checkout, Transfer, Delete, Uninstall, Send, Publish, Approve, Submit, Buy, Install and others, in English, Japanese and Chinese; or press Enter or Space, in whatever key combination, while such a control has the keyboard focus (with strict approvals always for a window in the background, where the focus is not known for certain) | **Runs without asking** | Asks you |
| Press Enter or a send shortcut (Ctrl+Enter, Alt+S) in a chat or mail app, recognized by program name, or type with `press_enter` there (a line break inside the typed text is not rated by this rule) | **Runs without asking** | Asks you |
| Press Alt+F4, Shift+Delete, Win+R, Win+X, Ctrl+Alt+Delete or Ctrl+Shift+Escape, whatever names the keys have in the call (once per call; `repeat` is refused) | **Runs without asking** | Asks you |
| Close any window | **Runs without asking** | Asks you |
| Start an app that is not allow-listed; a script interpreter with a command (cmd, PowerShell, Python, node and others); a script, installer or shortcut file; a loopback address such as `http://127.0.0.1:3000`, or load one in the debugging Chrome; an allow-listed app with executable, script or loopback arguments, or Explorer with any argument | **Runs without asking** | Asks you |
| Run a shell command matching a high-risk pattern: delete, move or overwrite (`rm`, `del`, `Remove-Item`, `Move-Item`, `Set-Content`, `Out-File` and others, the .NET file API, `robocopy /MIR`, the delete calls of Python and Node, `git clean`), registry or service changes, `Stop-Process`, `taskkill`, `netsh`, `icacls`, `takeown`, `winget`/`choco uninstall`, `git push --force`, `git reset --hard`, `curl … \| sh`, `Invoke-Expression` | **Runs without asking** | Asks you |
| Change the configuration that tells an AI client which programs to start (`.claude.json`, `mcp.json`, the `config.toml` of Codex and others): with the file tools, or with a command such as `claude mcp add` | **Runs without asking** | Asks you every time, with no "allow similar" |
| Run a shell command that sends keyboard or mouse input or drives other windows (`SendKeys`, `SendInput`, `user32`, `WScript.Shell`, UI Automation, GUI automation libraries, `wscript`, `cscript`, `mshta`); change the isolation mode with `switch_mode` | **Runs without asking** | Asks you every time, with no "allow similar" |
| Act on a sensitive window: password managers, Windows credential, UAC and sign-in prompts, windows with sensitive titles, the server's own windows | Denied, and blacked out in screenshots | Denied |
| Click a password field, or type into one: the field the call targets by element or position, or, when the call gives no target, the control that has the keyboard focus | Denied | Denied |
| Type, paste, run or launch text that matches a destructive pattern: format a drive, `diskpart`, disk cmdlets, `cipher /w`, delete HKLM or HKCR registry keys, change boot settings, delete shadow copies or backups, add a user or an administrator, shut down or restart, turn off Defender real-time monitoring; recursively delete a drive root itself (`C:\`, `D:\` and so on; a folder on that drive is not covered by this), or `C:\Windows`, `C:\Program Files`, `C:\Users`, `C:\Boot`, `C:\Recovery` or your profile (`~`, `$HOME`, `%USERPROFILE%`) or a path inside one of these, as long as the path is written in one of these forms (a relative path that points there does not match); `Remove-Item` with `-Recurse` and `-Force`, or `rd /s`, on any path whose text contains `C:\`, `Users` or `Windows` | Denied | Denied |
| Open an interactive shell or interpreter with no command (`cmd`, `powershell`, `python`, `node`, `bash`, `wsl`) | Denied | Denied |
| Write with the file tools under `C:\Windows`, `C:\Program Files`, `C:\Program Files (x86)`, `C:\ProgramData\Microsoft\Windows`, `C:\Boot` or `C:\Recovery`, or outside `allowed_roots` when you set it | Denied | Denied |
| Change the server's own `policy.yaml`, `config.json`, OAuth store or Tailscale state, or read the secret ones (file tools check the resolved path; shell and launch check the command text); open the local console or its API; start this program as a server or guest agent, or with `connect`, from the shell or launch tools; switch to `sandbox` or `hyperv` mode when you have not configured a guest agent | Denied | Denied |
| More than 300 policy-checked actions within one minute | Denied | Denied |

"Asks you" means a prompt in a native dialog or in the local console. You have 60 seconds to answer; then the action is denied. A server that an app started in stdio mode has no console and asks in the dialog (see [stdio limits](../clients/index.md#limits-of-stdio-mode)). With look only turned on, every row that changes something is refused, whatever this table says ([look only](./human-control.md#look-only)).

### What the table does not say

- **Denials are scoped to the tool that is checked.** The folder rule for `C:\Windows` and the others, and `allowed_roots`, apply only to the file and document tools. A shell command such as `Copy-Item tool.dll C:\Windows\System32\` matches no pattern; the policy rates it L2, and only Windows file permissions decide whether it works.
- **The same command can be denied or allowed depending on how it is written.** Argument order does not matter: `Remove-Item C:\projects\old -Recurse -Force` is denied like `Remove-Item -Recurse -Force C:\projects\old`. But `Remove-Item -Recurse C:\projects\old` (no `-Force`), `Remove-Item D:\work\out -Force -Recurse` and `Remove-Item .\build -Recurse -Force` match no deny rule. They are rated L3, so by default they run without asking. Paths are read as written, not resolved: with the shell's working folder set to your profile, `Remove-Item -Recurse -Force Documents` matches no deny rule either. A command wrapped in another one is only partly inspected: `cmd /c vssadmin delete shadows /all` and `powershell -Command Set-MpPreference -DisableRealtimeMonitoring $true` pass as ordinary commands, because the shadow-copy, backup, boot-configuration and Defender rules read only the first command of each part of the line. And `powershell -Command "Remove-Item -Recurse C:\Users"`, one quoted string without `-Force`, is rated L3 instead of denied.
- **Strict approvals do not catch everything risky.** Overwriting a file with `fs_write`, writing a script and running it, or downloading a program and starting it from the shell all fall outside the L3 lists and never ask. The one kind of file that is asked about is the configuration of an AI client.
- **Keywords are a short list.** "OK", "Confirm", "Yes" and "Next" do not match. "Submit", "Buy", "Remove", "Install", "Post", "Donate" and "Discard" match on their own only at the start of a short name ("Submit", "Install now"); in the middle of a sentence only fixed phrases such as "buy now" or "submit payment" match. The keyword lists come from `policy.yaml`, and a file created by an earlier version keeps its own lists, without these English words and with only the languages of the build that wrote it. The keywords exist in English, Japanese and Chinese only: buttons labeled in another language never match. The check reads the control's UI Automation name and automation ID, so apps that expose no names (canvas apps, games, some custom-drawn UIs) are never flagged. With strict approvals, Enter or Space is rated by the control that has the keyboard focus, but only that control: Enter in a text field can submit a default button whose label is not looked at, and access keys and controls that UI Automation does not describe are not rated.
- **Strict approvals are not a boundary against the model.** With the shell tools enabled, strict approvals are still not a containment boundary. Shell commands that send input and commands that start this program as a server are recognized by their text, so a renamed copy of the program, a script file or a call assembled at run time is not recognized, and a program the model starts can still answer an approval prompt or operate a protected window. Strict approvals guard against mistakes and against a model that follows your instructions. Turning the shell tools off (`"enable_shell": false` under `system_tools` in `config.json`) removes one channel, but the file, launch and GUI tools can still create and start a program without a prompt, so for a model that works against you, run the server in a VM ([run it in a VM](../guides/run-in-a-vm.md)).
- **"Allow similar" covers the same command with other arguments.** The Console shows a shell command whole up to 6,000 characters, and a longer one with its beginning and end and no "allow similar"; the Windows dialog shows at most 900 characters (the first 600 and the last 250 of a longer one). "Allow similar for 10 minutes" given on a shell command covers later commands that contain the same high-risk commands, with any arguments: the same delete command on another path runs without asking.
- **Programs are matched by executable name.** A password manager, chat app or mail client running in a browser tab is `chrome.exe` or `msedge.exe` to the policy. The program-name rules do not apply to it; only a sensitive-title pattern that happens to match the window title can.
- **Password fields are found only through UI Automation.** Clicking or typing is checked against the field the call targets, or, for a `type` call with no element or position, against the control that has the keyboard focus; if that control cannot be checked (no answer in time, an error from UI Automation, or a password flag that cannot be read), the typing is refused, but if UI Automation answers that no control has the focus, the text is typed unchecked. A `type` call aimed at a point or a control is refused when the control there cannot be read, and when the click that puts the focus there ends in a password field (the label "Password" passes the focus on to its field). Chromium pages with a coarse accessibility tree can hide a password field from the probes. Hotkeys are not checked: pasting from the clipboard with <kbd>Ctrl</kbd>+<kbd>V</kbd> into a focused password field is an ordinary L1 action. In `sandbox` and `hyperv` mode the focused control is not checked.
- **"Sensitive window" covers input, observation and window management, on the host desktop.** Clicks, typing, hotkeys, scrolling, drags, moving the pointer there, the `focus_window` action, every `window_control` action except `unlock_target`, direct observation, and `find` and `read` in them are denied; `zoom` blacks them out. In `sandbox` and `hyperv` mode the host has no window information, and these window checks are skipped ([isolation modes](./isolation-modes.md#checks-that-are-skipped-in-guest-modes)).

The exact rules, lists and matching behavior are in the [policy reference](../reference/policy.md).

## Policy levels L0 to L4

The server's own policy engine rates every call when it arrives. The model does not choose the level, and the `reason` text it sends does not change the decision.

| Level | Meaning | Examples | Default | With `--strict-approvals` |
| --- | --- | --- | --- | --- |
| L0 read-only | Reads | screenshots, list windows, read files | runs | runs |
| L1 low risk | Ordinary GUI actions | normal clicks and typing, launching an allow-listed app | runs | runs |
| L2 medium risk | Changes that are not on a risk list | shell commands, file writes outside protected folders | runs | runs |
| L3 high risk | Actions on a risk list | typing into a terminal, pressing Enter in a chat app, clicking a "Pay" or "Delete" button, `Remove-Item`, `taskkill`, launching a script interpreter or an app that is not allow-listed | **runs without asking** | waits for a person to approve; denied after 60 seconds |
| L4 always denied | Actions on a deny list | `format C:`, `diskpart`, deleting shadow copies, writing to `C:\Windows` or `C:\Program Files` with the file tools, touching the server's own secrets | denied | denied |

A denied call returns `POLICY_DENIED`. In strict mode a refused approval returns `APPROVAL_DENIED` and an unanswered one `APPROVAL_TIMEOUT` (see [error codes](../reference/error-codes.md)).

## Always denied is a pattern filter, not a sandbox

The L4 rules come from two places:

- **Lists in `policy.yaml`:** `blocked_processes`, `sensitive_window_title_patterns`, `deny_text_patterns` and `protected_path_prefixes`. The shipped entries of `blocked_processes`, `deny_text_patterns` and `protected_path_prefixes`, and of the L3 lists `high_risk_shell_patterns` and `input_control_shell_patterns`, are added back every time the file is loaded, so deleting them from the file has no effect. The sensitive title patterns are not added back. You can add entries to every list.
- **Rules compiled into the program:** password fields, the server's own windows, disk and volume commands, `diskpart`, `cipher /w:`, registry hive deletes, boot-configuration changes, shadow-copy and backup deletes, user and administrator creation, shutdown and restart, turning off Defender monitoring, catastrophic recursive deletes, bare interactive shells, starting this program as a server or guest agent or with `connect`, and any reference to the server's own files or local console. These cannot be edited.

Before matching, the engine also checks the command with PowerShell backticks and cmd carets removed, and decodes PowerShell `-EncodedCommand` payloads; the two L3 shell lists are matched against these forms too. Malformed or nested encoded commands are denied. The rules for recursive deletes, `format`, `net user`, `net localgroup`, `reg delete`, `cipher` and `rm` match their switches and targets in any argument order.

These are still checks on text. They do not stop:

- a command the patterns do not know, or a known command written in a form they do not expect (an alias, a pipeline, a relative path, or a tampering command wrapped in `cmd /c` or `powershell -Command`);
- a script the AI writes to a file (L2) and then runs (L2);
- anything a program started by the AI does after it starts.

Everything that is not denied runs with the full rights of the account running the server, and with administrator rights if you started it elevated. Shell sessions and risky launches are placed in Windows Job Objects only so they can be killed together on an emergency stop. Job Objects here set no CPU, memory, network or file limits. Code in `crates/winuse-security/src/policy.rs`; the job handling is in `crates/winuse-sys/src/shell.rs`.

## What protects sensitive things

- **Sensitive windows.** Windows of 1Password, Bitwarden, KeePass, KeePassXC, Enpass, LastPass and Dashlane, the Windows credential, UAC and sign-in prompts, windows whose title matches a sensitive pattern (password manager, recovery phrase, seed phrase, private key and similar), and the server's own windows are blacked out in screenshots where they can be seen, before the image is sent and before OCR runs. What lies under an ordinary window for certain needs no black box ([the exact rule](./observation.md#2-sensitive-windows)). Their UI elements are dropped and their titles are replaced with `[REDACTED_SENSITIVE_WINDOW]` in window lists and error messages; `target_window` finds them by program name only, and `wait` never matches them. Windows are looked up before and after each capture, and a window that moved in between is masked at both places.
- **Password fields.** Password fields found through UI Automation are blacked out and reported as `[PASSWORD_FIELD]` with no value. Only fields in the window being read (the target or foreground window) are found. The screenshot attached after each action masks them only when UI Automation answers in time or the fields were seen in that window shortly before ([details](./observation.md#the-screenshot-after-each-action)).
- **Text redaction.** Text sent to the model (UI element names, text that `find` and `read` return, file and document contents, shell output, clipboard, web pages, Chrome tab titles and addresses) is scrubbed for private keys, common API key formats, payment card numbers and two national ID formats (Japanese My Number and Chinese resident ID), and for the server's own secrets and tokens.
- **The server's own files and console.** The file tools cannot write the policy or configuration, and cannot read `config.json` (or the `config.json.tmp` copy written while it is saved), the OAuth store or the Tailscale state; `fs_search` skips these files before opening them. `fs_list` still shows their names and sizes. Launch and browser tools refuse the console URL, and shell commands that name it are denied (a text check). The console, sign-in, consent, error and approval windows, and in HTTP mode the terminal the server prints its startup output to, are recognized by their titles and treated as sensitive. The tray icon ignores a double-click, "Open console" and "Resume AI control", and the status pill ignores **Resume**, while the server sends input and for 1.5 seconds after it, unless physical input followed.

None of these depends on the interface language. The shipped `policy.yaml` has both national ID rules and the sensitive titles in English, Japanese and Chinese. The server's own windows are recognized by the title prefix `DeskUse · ` that every one of their titles starts with, whatever follows it, and by the titles of copies from before the rename to DeskUse (`Gemini WinUse · `, `Gemini WinUse RS ` with the space after it, `Gemini WinUse RS OAuth` and `Gemini WinUse OAuth`); any other window whose title contains one of these is treated the same way. The pages ask the browser not to translate them. A window whose title no longer contains the prefix (a browser's "name window", an extension that renames tabs or rewrites the separator, a translator that ignores the page's request not to be translated) loses this protection.

Nothing scans screenshot pixels for personal data. Whatever is visible in an ordinary window goes to your AI client as an image. Details: [what leaves your PC](./privacy.md).

## What keeps you in control

- **Emergency stop:** <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>, or the button in the console, the tray or the status pill. Every tool except `desktop_status` is refused until you resume. All DeskUse servers on the desktop stop, also those that other apps started; only the button in the pill stops a single one. If another program owns the hotkeys, they work only while the AI is at work, and for a minute after.
- **Pause by your input:** physical mouse or keyboard input during an AI input action ends the action and pauses the AI. Control returns after 10 seconds without input, or when you press **Resume**; interrupt a second time and only **Resume** ends the pause. Right after your input, the AI's next input action waits for you, and so does everything that would bring a window to the front. What the AI does [in the background](../guides/work-in-background.md) is not paused by your input.
- **Takeover:** pause the AI from the console or tray while you work; the AI can also hand over with `request_human`. It never ends by itself. It holds one server, not the AI of other apps.
- **Look only:** **Look, but do not touch** in the console or tray (`control_guard.look_only`) lets the AI look and read, but change nothing: no input, commands, files or browser actions. Turning it on ends commands that are running and open approval questions.
- **Live overlay:** a second pointer, lit screen edges and a status pill show what the AI does and who is in control.
- **Taking a call back:** a client can end a running action; keys and buttons are let go.

How each one works and where it fails: [staying in control](./human-control.md).

## Remote access in one paragraph

In stdio mode the server opens no network port. In HTTP mode it listens on `127.0.0.1:18765`, and with the default tunnel mode `auto` it can publish that port on the internet through Tailscale Funnel or a Cloudflare tunnel (the Tailscale paths need your sign-in and Funnel enabled first). Through a tunnel, `/mcp` requires an OAuth access token, a client gets one only after you type the 6-digit pairing code shown on your PC, the OAuth endpoints and `/health` are public, and the local console answers only direct requests from this PC: through the bundled Tailscale sidecar it answers `403`, and whether it also refuses requests through an installed Tailscale client's Funnel or a Cloudflare tunnel depends on the headers those services add and has not been tested ([details](../guides/remote-access.md#what-gets-exposed)). OAuth scopes are not enforced, so any valid token can call every tool, and tokens are stored unencrypted in the data folder. Start with `--tunnel none` when your client runs on the same PC. Details: [remote authentication](./remote-auth.md) and [remote access](../guides/remote-access.md).

## Limits you should know

- In the default mode every L3 action runs without asking.
- In stdio mode only the Windows dialog can ask. With `--no-native-dialog` such a server has no place to answer, and every L3 action is denied after 60 seconds.
- The prompt shows the reason text written by the model, which may be wrong. The dialog shows no picture of the target; the console marks the place on the last picture the AI took. For typing the prompt shows the number of characters, the field if it is known, and whether Enter follows, not the text itself; a line break inside the text also presses Enter and is not shown.
- An "allow similar for 10 minutes" grant ends at an emergency stop, at a takeover and when look only is turned on, and does not come back when you resume; a human yield does not end it. An approval prompt that is still open at an emergency stop or a takeover is denied at once and stays denied after you resume; its dialog closes.
- Your mouse and keyboard do not pause what the AI does in the background. The status pill says what it does there, and the emergency stop, a takeover and look only work as always.
- A pause that your input caused ends by itself after 10 seconds without input. Set `control_guard.resume_after_idle_sec` to `0` if the AI should go on only when you say so.
- Input from remote-control software and input aids does not pause the AI unless you turn on `control_guard.count_remote_input`.
- Look only keeps nothing private: screenshots and texts still go to the AI client, and `browser_scrape` still fetches web addresses.
- A takeover and a pause caused by your input hold one server only. The AI of another app can go on and see the screen; only the emergency stop and look only reach all of them.
- An emergency stop does not reach a server started with `--no-guards`, one of version 2.1.1 or earlier, or one in another Windows session.
- [Recipes](../guides/recipes.md) are plain files in the data folder. The AI can read and change them with its file tools. Every step is checked again when a recipe runs, also when you run it from the console.
- `read` returns text that is not visible on the screen, such as the rest of a document or the earlier output of a terminal.
- Files on the clipboard can be pasted into any program, and nothing asks before the AI puts them there.
- Screenshots are not scanned for personal data; only sensitive windows and password fields are masked, and password fields in the screenshot after an action only when UI Automation answers in time or the server saw them in that window shortly before.
- Risk keywords, sensitive titles and the national ID rules cover English, Japanese and Chinese only, and an existing `policy.yaml` from an earlier version keeps its older lists. On a Windows in another language, buttons labeled in that language do not trigger the risk-keyword rule, even with `--strict-approvals`. Chat and mail apps are recognized by a fixed list of program names.
- Window protections are based on program names and window titles. A window whose title no longer contains the prefix `DeskUse · ` (a browser's "name window", an extension that renames tabs or rewrites the separator, a translator that ignores the page's request not to be translated) is not recognized as protected.
- Double-clicking the tray icon opens a console that is already signed in. The tray ignores a double-click, "Open console" and "Resume AI control" while the server sends input and for 1.5 seconds after it, unless physical input followed. It knows only the input of its own server, but no AI can click the tray menu or a window of any DeskUse server on the desktop. A window message posted directly to the tray window by another process can still open a signed-in console. The console's approve and resume buttons in the browser are protected by the title check, and the server refuses them for the same 1.5 seconds; a program the AI has started can still press them after that. The console keeps its session key in the browser's `sessionStorage` while the tab is open, which the browser may store in its profile folder.
- Masking and title redaction do not cover every path. Live thumbnails (Task View, Alt+Tab, taskbar previews) can show protected windows unmasked in screenshots; the URL of a tab with a sensitive title is still listed by the Chrome tools; a terminal that ignores the titles programs set keeps its own title, so the terminal with the server's startup output (including the pairing code) is then not protected. In the screenshot after an action, a password field that scrolled is masked where it is now, and while one password query is stuck on a hung window, other windows without remembered fields are returned with their password fields unmasked.
- `browser_navigate` looks a host name up and rates a name that resolves to a loopback address like a loopback address, but Chrome resolves the name again itself, so a name that changes its answer in between gets through; a name that does not resolve within 1.5 seconds is rated by its text, `example.com`, `example.net` and `example.org` are not looked up, and `launch_app` with an address still rates it by its text. `browser_scrape` refuses names that resolve to a loopback address when it connects.
- Shell rules match text; child processes run with your rights and are not sandboxed.
- `allowed_roots` restricts file-tool writes only. `fs_list` has no policy check and can list any folder, including the names and sizes of the server's protected files. The protected files are recognized by path: a hard link or a custom network share that exposes them under another path is not. Masking secrets in ordinary files is a display filter, not access control. `sys_list_processes` works even when `enable_shell` is off.
- Secrets and tokens are stored in plain text in `config.json` and `oauth\store.json`. Any program running as your user can read them, call `/mcp` on loopback with full tool access using the local bearer token, read the action log and the last 24 screenshots, and use the console's maintenance API (emergency stop, pairing-code rotation, autostart, tunnel restart).
- `/health` is public through a tunnel and shows the version, state and public URL. The MCP and OAuth endpoints answer cross-origin requests from any origin.
- Screen text is wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>` tags, and look-alike tags inside it are neutralized. The tag is a hint to the model, not enforcement. Error messages are scrubbed but not wrapped (the list of controls that comes with `AMBIGUOUS` is), and file, document and shell results are not marked as untrusted content.
- Keyboard input is refused when the foreground window is a browser window whose title contains "gemini", "google ai studio", "claude" or "chatgpt" and no target was given. Any tab with such a title triggers this.
- While another program owns <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>, the hotkey works only while the AI is at work and for a minute after. The overlay shows what the AI does; it is not a check, and shell and file actions do not appear in it.
- The `vdesktop`, `sandbox` and `hyperv` isolation modes do not isolate shell, file, document or browser tools (see [isolation modes](./isolation-modes.md)). The guest agent uses plain HTTP and the built-in policy only. `switch_mode` is an L3 action: with approvals off it runs without asking, and a switch to `sandbox` or `hyperv` is refused unless you configured a guest agent. In `sandbox` and `hyperv` mode the host-side window checks (sensitive windows, the server's own windows, focus and position checks) are skipped for GUI actions.
- Tailscale environment variables such as `TS_AUTHKEY` set for the server are inherited by the tunnel sidecar.
- Release binaries are not code-signed (see [the SmartScreen warning](../help/smartscreen.md)).

The full list of gaps, including untested areas, is in [known limitations](../help/known-limitations.md). For who could misuse the server and how, read the [threat model](./threat-model.md).

## Recommended setup

1. Run the server from a standard (non-administrator) Windows account, only while you use it. For a real boundary, use a VM or a separate account: [run it in a VM](../guides/run-in-a-vm.md).
2. Start with `--strict-approvals` until you know how your model and client behave. To let a model only watch, turn on **Look, but do not touch**.
3. Use `--tunnel none` unless a hosted client such as the Gemini app needs a public address.
4. Close password managers, banking sites and private documents before the AI observes the screen.
5. Keep the data folder (`%LOCALAPPDATA%\DeskUse`, or the folder of your `--config` file) private. Do not sync it or attach it to issues.
6. Keep <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> in mind, and check that it works on your PC before you rely on it.

To report a vulnerability, use the private form described in [SECURITY.md](https://github.com/huuufu/deskuse/blob/main/SECURITY.md). More on how the server works: [Concepts overview](./index.md).
