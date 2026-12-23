---
title: "Known limitations"
description: "What DeskUse does not do yet or does only under conditions: isolation, several AI apps on one desktop, unsigned binaries, OCR languages and more."
sidebar:
  order: 40
---

DeskUse 2.2.0 has real gaps: approval prompts are off by default, the isolation modes are limited, the binaries are not code-signed, and no AI client has been tested end to end; this page lists what is not implemented, what works only under conditions, what behaves differently from its description, the security limits, and what is untested.

This list describes version 2.2.0. Each item links to the page with the details. If you hit a gap that is not listed here, please [report it](./support.md).

## Not implemented

**Isolation modes.** Only `host` is complete. `vdesktop` is the host driver under another label: it acts on your normal desktop and creates no separate desktop. `sandbox` and `hyperv` send GUI actions to a guest agent that you must install, start and make reachable yourself; nothing creates or configures a VM or Windows Sandbox, and only GUI actions go there. `read`, `zoom`, `point` and files on the clipboard do not work in them, the [live overlay](../concepts/human-control.md#the-live-overlay) does not show what happens there, and a guest agent of DeskUse 2.1.1 or older refuses `move`, `modifiers`, `hold_ms`, `repeat` and `via` until it is updated. Shell, file, document and browser actions always run on the PC where the server runs. With approval prompts off, the model can also switch the isolation mode itself with `switch_mode`; a switch to `sandbox` or `hyperv` is refused unless you configured a guest agent. See [isolation modes](../concepts/isolation-modes.md) and [run it in a VM](../guides/run-in-a-vm.md).

**Per-client permissions.** OAuth scopes are advertised and stored but never checked, so any valid access token can call every action. See [remote authentication](../concepts/remote-auth.md#what-is-not-guaranteed).

**A list or revoke screen for paired clients.** To cut off every remote client, stop the server, delete `oauth\store.json` in the data folder and start it again. See [revoke access](../concepts/remote-auth.md#revoke-access).

**Log files.** The server's log goes to standard error, and the action log keeps the last 300 entries in memory only. The one file written is `logs\mcp-http.log` in the data folder (HTTP mode): one line for each request to the MCP and OAuth endpoints, with the JSON-RPC method and the tool action but no arguments or results, so it does not tell what the AI did in detail.

**A screenshot in the approval dialog.** The Windows dialog says what is going to happen, in which window and why DeskUse asks, with the model's own reason text, but it has no picture of the target. The console marks the place on the last picture the AI took, which may be older than what is on the screen now. For typing, the question gives the number of characters, the field and whether Enter is pressed at the end, not the text; a line break inside the text also presses Enter and is not shown. See [strict approvals](../guides/strict-approvals.md#limits).

**MCP resources, prompts and a server-initiated event stream.** The server offers tools only; `GET /mcp` answers `405`. See [HTTP endpoints](../reference/http-api.md).

**Some settings.** Several keys in `config.json` and `policy.yaml` are read but have no effect, for example `server.allowed_origins`. See [keys that are read but not used](../reference/config.md#keys-that-are-read-but-not-used).

**More interface languages.** The console, tray and approval dialog are in English, Simplified Chinese or Japanese; any other Windows display language, including Traditional Chinese, gets English. Messages to the model are always in English.

**Installer and package managers.** There is no installer and no winget, Scoop, Chocolatey, crates.io or MCP Registry listing; the release files for some of these are prepared but not submitted. See [install](../start/install.md#package-managers).

## Works only under conditions

**An unlocked desktop.** Screen capture and input fail on a locked screen, in a remote session whose window is closed or minimized, and in a session without a desktop. See [troubleshooting](./troubleshooting.md#windows-gave-no-picture-of-the-screen-).

**Programs that run as administrator.** While such a window is in front, Windows drops all mouse and keyboard input from programs without administrator rights. The action fails with `INPUT_BLOCKED`; looking, and working in the background in another window, still work. When nobody has used the PC for ten seconds, an action that names another window (`target_window`) takes the front for that. The windows of such a program itself cannot be used, unless DeskUse runs as administrator too. See [`INPUT_BLOCKED`](./troubleshooting.md#input_blocked-).

**Work in the background.** With `background: true` the AI uses a window behind yours, but not everything can be done that way. Moving the pointer, dragging, right clicks and the context menus they open, long clicks, clicks and the wheel with keys held, a double click in programs made with WPF, and every click in programs made with Tk need the window in front; the call is refused with `NOT_SUPPORTED`. The menus that Windows draws for classic programs cannot be opened there, but their entries can be chosen with `menu`. A browser, or an app built on one, stops drawing while other windows cover it completely: it still carries out clicks and text, but the picture and the texts can be old, and the wheel does nothing. A strip of the window that stays visible is enough. When you use one window of a browser and the AI types in another one of it, that window is in front for a moment. A page that was never visible while DeskUse looked at it tells nothing of its buttons and fields until then. A program that pushes itself to the front stays there when you go to another window yourself in that moment. See [what it cannot do](../guides/work-in-background.md#what-it-cannot-do).

**UI Automation.** An observation reads only the foreground window, or the target window, with what floats above it: up to 120 elements within 2.5 seconds. `find` looks at up to 3,000 controls of one window. Programs that only paint pixels, such as games and some custom-drawn apps, have no controls. Their text needs OCR, which gives positions of text. See [how it sees the screen](../concepts/observation.md#3-the-ui-automation-tree).

**Menus.** With `menu` an entry is chosen in one call. In programs that draw their menus themselves, the menus are opened and clicked one after the other for that, and `find` sees only what is open. See [entries of menus](../reference/tools.md#entries-of-menus).

**Finding a control by name.** `find` needs a name. A button that shows only an icon and tells UI Automation neither a name nor a tool tip cannot be named; the model has to use a number or a position. Names are compared as they are written on the screen, so the model has to use the language of the program. When several controls fit equally well, nothing is clicked and the model has to say which one. See [naming a control](../concepts/observation.md#naming-a-control-instead).

**Dates and times.** `type` fills in a field for a date only when it is certain which of its numbers is the day. Years with two digits, times with dots between the numbers, weeks (`<input type="week">`) and fields that do not tell what they show are refused, and the field says what it said before. The model can then click a part of the field and use the arrow keys. See [`desktop_type`](../reference/tools.md#desktop_type).

**Text that only pixels show.** `read` asks a program for its text in several ways. When only the pixels are left, it returns what is visible, not what is scrolled out of sight, and it can misread characters. See [reading text](../concepts/observation.md#reading-text-and-enlarging-details).

**Waiting for the screen to come to rest.** A video or an animation in the program that is worked with never comes to rest. The server recognizes that and goes on after at most 0.9 seconds, so the picture may show a state in between; the answer then says `still_changing`. A program that shows its result later, without looking busy, can be missed too: the model should [wait](../concepts/observation.md#the-screenshot-after-each-action) for what it expects.

**Waiting until something is gone.** A text counts as gone only when the whole window could be looked at. If the program does not answer, or its text cannot be read, the wait ends with `TIMEOUT`. Something that was never there counts as gone, too: 2.5 seconds after the last action the wait ends, and the answer has `"seen": false`.

**Recipes.** A recipe repeats steps; it does not understand them. It finds its controls by name, so a changed label or another language of the program breaks it. Steps with numbers, coordinates or window handles, and steps in a page of Chrome, cannot be kept. See [recipes](../guides/recipes.md#limits).

**OCR languages.** Windows OCR recognizes only the languages installed for your Windows user. Scanned PDFs are not read: PDF reading is text extraction only. See [offline OCR](../concepts/observation.md#4-offline-ocr).

**Your signed-in Chrome.** The Chrome actions through the debugging port (`browser_*`) need a Chrome you start yourself with a remote-debugging port, and since Chrome 136 the port works only with a separate `--user-data-dir` profile, not your everyday one. So with them "use my logged-in Chrome" means a second profile that you sign in to for the AI. Clicking and form filling go through the normal screen actions, not the debugging port. See [Chrome through the debugging port](../guides/chrome-cdp.md). The Chrome extension (`chrome_*`, new in 2.1.0, off by default) works in your everyday Chrome instead, in tabs of a "DeskUse" tab group, and has limits of its own: see [Chrome extension](../guides/chrome-extension.md#limits).

**The emergency-stop hotkey.** Windows gives <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> to one program. One DeskUse has it and passes the stop on to all others on the desktop. While a program of another kind has it, the keys stop the AI only while the AI is at work, to the end of a command that is running, and for a minute after its last action; the console and the startup banner say so, and DeskUse asks Windows for the key again every 5 seconds. The buttons in the console and the tray always work. You can also touch the mouse while the AI clicks or types, and then press **Stop** in the status pill. A server started with `--no-guards` has no hotkey and is not stopped by the hotkey, the tray or the console of another one. Neither is one of version 2.1.1 or earlier that still runs, for example because an AI client has not been restarted since the update. See [emergency stop](../concepts/human-control.md#emergency-stop).

**Several AI apps on one desktop.** Every app that uses DeskUse over stdio starts a server of its own, and they share one mouse and one keyboard. Only one of them at a time uses the mouse, the keyboard, windows or the clipboard. The others wait, at most 45 seconds; then their call fails with `TIMEOUT`, and nothing was done. A long batch, or an approval question that nobody answers, can take that long. Most calls with `background: true` need no turn. A stop reaches every DeskUse, but **Resume**, and turning look only off, reach only those that run from the same `deskuse.exe` file: with two copies in two folders, do it in both. A server that did not take the **Resume** shows its own pill for that. **Pause** in the console and **Pause AI** in the tray pause only the clients of that server: the AI of another app can go on, and it can see the screen. Use the emergency stop when none of them may look. See [limits of stdio mode](../clients/index.md#limits-of-stdio-mode).

**The pause by your input.** Using the mouse or keyboard interrupts the AI only while it is clicking, typing, pressing keys, scrolling, dragging or moving the pointer. Looking, shell, file and browser actions are not interrupted, and neither is what the AI does in the background. By default the AI goes on by itself after 10 seconds without input from you; set `control_guard.resume_after_idle_sec` to `0` to end a pause only with **Resume**. Input that remote-control software or an input aid sends does not count unless you turn on `control_guard.count_remote_input`, and then every program that sends input interrupts the AI. See [human yield](../concepts/human-control.md#human-yield).

**The live overlay.** It shows actions on the desktop, not shell, file, document or `browser_*` actions, so a task can be running while nothing is drawn. While the AI works, the status pill has no **Stop** button; it names the hotkey. **Stop** in a pill stops only the server the pill belongs to. A message from the AI in the pill is written by the model. See [the live overlay](../concepts/human-control.md#the-live-overlay).

**Look only.** With **Look, but do not touch** (`control_guard.look_only`) the AI changes nothing, but it still sees the screen and reads files, documents and web pages, and what it reads goes to the AI client. An app from the allow-list and a web page that the AI opened before stay open. A server that was started with `--no-guards`, or one of version 2.1.1 or earlier that still runs, does not hear when look only is turned on in another one. See [look only](../concepts/human-control.md#look-only).

**Taking a call back.** The client has to send `notifications/cancelled`. What was already clicked, typed or written is not undone. See [taking a call back](../concepts/human-control.md#taking-a-call-back).

**stdio mode.** There is no console and no tray. With `--strict-approvals` a Windows dialog asks; together with `--no-native-dialog` there is no place to answer, and every high-risk action fails after 60 seconds. You resume in the status pill: with `--no-guards` or with the pill turned off, the client has to restart the server after a pause or a takeover. See [limits of stdio mode](../clients/index.md#limits-of-stdio-mode).

**The approval dialog of Windows.** It can only allow once or deny; the 10-minute permission is granted in the console only, so there is none over stdio. See [how you answer](../guides/strict-approvals.md#how-you-answer).

**`deskuse connect`.** It knows eight AI clients. It does not change a JSON file with comments in it. When you name a client whose `deskuse` entry is a remote address or another program, that entry is replaced. See [`connect`](../reference/cli.md#connect).

**Tunnels.** The built-in public address needs a Tailscale account, a one-time sign-in and Funnel enabled for your tailnet, or `cloudflared` for a Cloudflare tunnel. Tailscale Funnel is a beta feature with bandwidth limits, and a Cloudflare quick tunnel gets a new address at every start. See [remote access](../guides/remote-access.md#limits).

**Start at sign-in.** Autostart registers the `--config` file of the copy that turned it on, and no other flag: `--strict-approvals`, `--tunnel`, `--port` and `--full-tools` are not carried over, so set those options in `config.json`. There is one entry per Windows user, shared by every copy. See [start with Windows](../guides/autostart-and-tray.md#start-with-windows).

**`allowed_roots`.** It limits where the file and document tools may write. It does not limit reads, folder listings or shell commands. See [limit where the file tools may write](../guides/customize-policy.md#limit-where-the-file-tools-may-write).

**Documents.** The writers create new, simple `.xlsx` and `.docx` files; they do not edit existing documents, and they replace an existing file of the same name without asking. Word reading returns paragraph text. The readers refuse files above fixed sizes (64 MiB for Word and spreadsheets, 256 MiB for PDF, 5,000,000 cells per sheet). The 5,000,000-cell limit applies to `.xlsx`, `.xlsm` and `.xlsb` only: `.xls` and `.ods` are parsed fully when opened, bounded only by the 64 MiB file limit. A parser bug that panics costs the answer to that call; a stack that overflows, or memory that runs out, ends the server process. See [Excel, Word, PDF and CSV](../guides/office-documents.md#limits).

**Shell output and web pages.** Each shell session keeps the last 512 KiB of output. `browser_scrape` is a plain HTTP request with no JavaScript and a 15-second timeout, and reads at most 8 MiB of a page. See [tool reference](../reference/tools.md).

## Behaves differently from its description

These are places where the text the model receives, or a label, promises more than the code does.

**The `doctor` help text.** It lists UI Automation among the things it checks; the report has no UI Automation field. See [`doctor`](../reference/cli.md#doctor).

## Security limits

The full defaults are in the [security model](../concepts/security-model.md). The limits most people miss:

**Approvals are off by default.** High-risk (L3) actions run without asking until you start the server with `--strict-approvals` or set `"autonomous_mode": false`. See [strict approvals](../guides/strict-approvals.md).

**A pause ends by itself.** After your input has paused the AI, control goes back to it once you have been idle for 10 seconds, and a high-risk action can follow without a question. Take over with **Pause AI**, or press **Stop**, when the AI should wait for you. See [staying in control](../concepts/human-control.md).

**File and document writes never ask.** `fs_write`, `fs_edit`, `doc_excel_write` and `doc_word_write` are either allowed (L2) or denied (L4) by the policy. They show no prompt, even with `--strict-approvals`, and neither does a shell command that matches no high-risk pattern, such as running a script, `Copy-Item`, `Invoke-WebRequest` or `git push`. The exception is the configuration that tells an AI client which programs to start: with strict approvals each change of it is asked about. See [what still runs without asking](../guides/strict-approvals.md#what-still-runs-without-asking).

**The screenshot after each action can miss a password field.** Full observations black out password fields. The screenshot attached after a click, typing or other input action masks them too, from one UI Automation query that it waits for at most about 0.4 seconds. A window that answers more slowly is masked with the fields found in its previous answer, so a login form that appears right after an action can still show unmasked in that one screenshot. A field that scrolled is masked where it is now, and while one password query is stuck on a hung window, other windows without remembered fields are returned with their password fields unmasked. See [the screenshot after each action](../concepts/observation.md#the-screenshot-after-each-action).

**Terminals never count as cover.** A sensitive window that lies under another window is not blacked out, because nothing of it shows. Terminals can be set to let shine through what is behind them, so a password manager behind a terminal leaves a black area over that terminal; so does one behind a transparent window or a window without a title bar. Move or close the password manager if the AI has to work there. See [sensitive windows](../concepts/observation.md#2-sensitive-windows).

**No personal-data detection in pixels.** Only password-manager and other sensitive windows and password fields are masked. Anything else visible on screen goes to the AI client as an image. Text is scrubbed only for a few secret formats. See [what leaves your PC](../concepts/privacy.md).

**Deny rules match text.** The always-denied list checks command text, program names and window titles. A command the patterns do not know, a script the AI writes and then runs, and anything a started program does are not stopped. Inside `cmd /c …` or `powershell -Command …` the pattern rules and the delete rules still apply, but the rules for shadow copies, backups, `bcdedit /set` and Defender settings read only the first command of each segment, so `cmd /c vssadmin delete shadows /all` runs as an ordinary L2 command. Some pipeline or alias forms of a delete command, and `Remove-Item -Recurse` on a system folder without `-Force`, passed to `powershell -Command` as one quoted string (`powershell -Command "Remove-Item -Recurse C:\Users"`), are rated high risk (L3) instead of denied. See [always denied is a pattern filter](../concepts/security-model.md#always-denied-is-a-pattern-filter-not-a-sandbox).

**Password fields and shortcuts.** Clicking a password field is denied, and so is typing into one that the call targets or that has the keyboard focus. Keyboard shortcuts and a paste into a focused password field are not checked. Chromium pages with a coarse accessibility tree can hide a password field from the probes. See [what protects sensitive things](../concepts/security-model.md#what-protects-sensitive-things).

**Untrusted-content marker.** Screen and web text, including the Chrome tab list, is wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>` tags. That is a hint to the model, not enforcement; error messages are scrubbed but not wrapped (the list of controls that comes with `AMBIGUOUS` is), file, document and shell results are not marked as untrusted content, and only the optional Gemini skill explains the tag to the model. See [content marked as untrusted](../concepts/privacy.md#content-marked-as-untrusted).

**Secrets in plain text.** `config.json` and `oauth\store.json` hold all secrets and tokens unencrypted. Any program running as your Windows user can read them, call `/mcp` on loopback with the local bearer token, and use the console's maintenance functions. See [threat model](../concepts/threat-model.md).

**Public endpoint details.** Client registration is open to anyone who reaches the URL (rate-limited), `/health` answers without a token and shows the version, state and public URL, and the MCP and OAuth endpoints accept cross-origin requests from any origin. See [remote access](../guides/remote-access.md#what-gets-exposed).

**The guest agent.** It speaks plain HTTP, applies only the built-in default policy and has no guards. It refuses to start without a token, but anyone who can reach its port with that token can click, type and launch programs in the guest. See [the guest agent](../concepts/isolation-modes.md#the-guest-agent).

**Title-based protections.** The server recognizes its own console, sign-in page, consent and error pages, approval dialog and, in HTTP mode, the terminal that shows the startup output by the title prefix `DeskUse · `, and password managers by program name, so a vault in a browser tab is not recognized. A window whose title no longer contains the prefix `DeskUse · ` (a browser's "name window", an extension that renames tabs or rewrites the separator, a translator that ignores the page's request not to be translated) is not recognized as protected. Any other window whose title contains the prefix, a document named that way for example, is treated as protected. See [what protects sensitive things](../concepts/security-model.md#what-protects-sensitive-things).

**Strict approvals and a model that works against you.** With shell tools enabled, strict approvals are still not a containment boundary: the input-control and own-server rules match command text, so a renamed copy of the program, a script file, or a call assembled at run time is not recognized; a program the model starts can still answer an approval prompt or operate a protected window. Turning the shell tools off (`"enable_shell": false` under `system_tools` in `config.json`) narrows this but does not close it: the file, launch and GUI tools can still create and start a program without a prompt. "Allow similar" still covers the same command with other arguments (for example the same delete command on another path). See [strict approvals](../guides/strict-approvals.md#limits).

**Risk keywords.** Enter or Space is rated by the control that has the keyboard focus, but Enter in a text field can submit a default button whose label is not looked at; access keys and controls UI Automation does not describe are not rated. The keywords exist in English, Japanese and Chinese only, and the only national ID numbers redacted are the Japanese My Number and the Chinese resident ID. On a Windows in another language, buttons labeled in that language do not trigger the risk-keyword rule, even with `--strict-approvals`. See [what the table does not say](../concepts/security-model.md#what-the-table-does-not-say).

**The tray icon and the console key.** The tray ignores a double-click, **Open console**, **Resume AI control** and turning off **Look, but do not touch** while the server sends input and for 1.5 seconds after, but a window message posted directly to the tray window by another process can still open a signed-in console; the console's approve and resume buttons in the browser are protected by the title check and refused in the same 1.5 seconds, but a program the AI has started can still press them later; the console key is in the browser's `sessionStorage` while the tab is open. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

**Around the masks.** Live thumbnails (Task View, Alt+Tab, taskbar previews) can show protected windows unmasked in screenshots; the URL of a sensitive tab is still listed; a terminal that ignores application titles is not protected. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

**Loopback addresses.** `browser_navigate` looks a host name up and rates a name that resolves to a loopback address like a loopback address, but Chrome resolves the name again itself, so a name that changes its answer in between gets through; a name that does not resolve in time is rated by its text; `launch_app <url>` still rates by spelling. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

**Other gaps.** `fs_list` makes no policy check and can list any folder, including the names and sizes of the server's protected files; hard links or custom network shares to those files are not recognized; masking of secrets in ordinary files is a display filter, not access control; `sys_list_processes` runs even when the shell group is off; tunnel keys are passed to child processes on the command line; and Tailscale variables such as `TS_AUTHKEY` set for the server reach the sidecar. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

## Not tested yet

**AI clients end to end.** Every client setup is derived from the vendor's documentation and the server's code; no client has a recorded end-to-end test. See [what "untested" means](../clients/index.md#what-untested-means).

**The Gemini app flow.** The record is short. In December 2026 a refresh about 16 minutes after a rotation was refused, most likely because the app sent the previous refresh token again; the server answers that with the new pair now, and in the six days after the change all nine refreshes were accepted. Another question is open: a third-party report, not confirmed, says that the Gemini app drops image blocks from tool results, so the model would see the element list but not the screenshot. Google also limits custom apps to users who are 18 or over, in the US, on a personal Google Account, with History on and Gemini in English. See [known limits and open questions](../clients/gemini-app.md#known-limits-and-open-questions).

**The skill ZIP.** The ZIP has `SKILL.md` at its root, as Google's help page asks, but whether the Gemini app accepts it has not been tested. See [the ZIP layout](../guides/gemini-skill.md#the-zip-layout-untested).

**Windows versions.** The minimum Windows version is unknown: the program does not check it, and Windows 10 has not been tested. See [install](../start/install.md#requirements).

**Smart App Control.** How Smart App Control treats the unsigned binaries has not been tested on a clean Windows 11 install. See [Smart App Control](./smartscreen.md#smart-app-control).

**Several monitors with different scaling.** Mixed-DPI setups have not been tested. See [DPI and multiple monitors](../concepts/observation.md#dpi-and-multiple-monitors).

**Performance.** Single steps were measured on one PC; the figures are in the [changelog](https://github.com/huuufu/deskuse/blob/main/CHANGELOG.md). There are none for other PCs, for Remote Desktop sessions or for whole tasks, whose time depends mostly on the model. The `benchmark` command prints timings for your own PC. See [`benchmark`](../reference/cli.md#benchmark).

**Other untested paths.** The Chrome actions with Chrome 136 or later and a separate profile; the `sandbox` and `hyperv` modes against a real VM; whether an installed Tailscale client's Funnel or a Cloudflare tunnel adds the forwarding headers that keep the console unreachable through the tunnel; and running behind your own reverse proxy. See [Chrome through the debugging port](../guides/chrome-cdp.md), [isolation modes](../concepts/isolation-modes.md), [what gets exposed](../guides/remote-access.md#what-gets-exposed) and [your own reverse proxy](../guides/cloudflare-tunnel.md#your-own-reverse-proxy).

## Release and packaging

**Unsigned binaries.** `deskuse.exe` and `deskuse-tsfunnel.exe` are not code-signed, so SmartScreen warns and Smart App Control may block them. Verify downloads with `SHA256SUMS` and the build attestation. See ["Windows protected your PC"](./smartscreen.md).

**A short release history.** The first release, 2.0.0, was published on 2026-12-07, 2.1.0 on 2026-12-14, 2.1.1 on 2026-12-15 and 2.2.0 on 2026-12-23, so there is hardly any update history yet. There is one release zip for every interface language, `DeskUse-v<version>-win64-universal.zip`; download it from the latest release and check it against `SHA256SUMS`. See [verify the download](../start/install.md#verify-the-download).

Related: [Troubleshooting](./troubleshooting.md) · [FAQ](./faq.md) · [Security model](../concepts/security-model.md) · [Help overview](./index.md)
