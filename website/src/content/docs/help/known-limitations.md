---
title: "Known limitations"
description: "What DeskUse does not do yet or does only under conditions: isolation, approvals in stdio mode, unsigned binaries, OCR languages and more."
sidebar:
  order: 40
---

DeskUse 2.1.1 has real gaps: approval prompts are off by default, the isolation modes are limited, the binaries are not code-signed, and no AI client has been tested end to end; this page lists what is not implemented, what works only under conditions, what behaves differently from its description, the security limits, and what is untested.

This list describes version 2.1.1 (published on 2026-12-15). Each item links to the page with the details. If you hit a gap that is not listed here, please [report it](./support.md).

## Not implemented

**Isolation modes.** Only `host` is complete. `vdesktop` is the host driver under another label: it acts on your normal desktop and creates no separate desktop. `sandbox` and `hyperv` send GUI actions to a guest agent that you must install, start and make reachable yourself; nothing creates or configures a VM or Windows Sandbox, and only GUI actions go there. Shell, file, document and browser actions always run on the PC where the server runs. With approval prompts off, the model can also switch the isolation mode itself with `switch_mode`; a switch to `sandbox` or `hyperv` is refused unless you configured a guest agent. See [isolation modes](../concepts/isolation-modes.md) and [run it in a VM](../guides/run-in-a-vm.md).

**Per-client permissions.** OAuth scopes are advertised and stored but never checked, so any valid access token can call every action. See [remote authentication](../concepts/remote-auth.md#what-is-not-guaranteed).

**A list or revoke screen for paired clients.** To cut off every remote client, stop the server, delete `oauth\store.json` in the data folder and start it again. See [revoke access](../concepts/remote-auth.md#revoke-access).

**Log files.** The server's log goes to standard error, and the action log keeps the last 300 entries in memory only. The one file written is `logs\mcp-http.log` in the data folder (HTTP mode): one line for each request to the MCP and OAuth endpoints, with the JSON-RPC method and the tool action but no arguments or results, so it does not tell what the AI did in detail.

**A screenshot in approval prompts.** The prompt shows a summary, the rule and the model's own reason text, with no picture of the target. For typing, the summary gives only the number of characters and the `press_enter` flag, not the text; a line break inside the text also presses Enter and is not shown. The console card counts down to the automatic denial; the native dialog does not. See [strict approvals](../guides/strict-approvals.md#limits).

**MCP resources, prompts and a server-initiated event stream.** The server offers tools only; `GET /mcp` answers `405`. See [HTTP endpoints](../reference/http-api.md).

**Some settings.** Several keys in `config.json` and `policy.yaml` are read but have no effect, for example `server.allowed_origins`. See [keys that are read but not used](../reference/config.md#keys-that-are-read-but-not-used).

**More interface languages.** The console, tray and approval dialog are in English, Simplified Chinese or Japanese; any other Windows display language, including Traditional Chinese, gets English. Messages to the model are always in English.

**Installer, package managers and a custom icon.** There is no installer and no winget, Scoop, Chocolatey, crates.io or MCP Registry listing; the release files for some of these are prepared but not submitted. The tray shows the standard Windows application icon. See [install](../start/install.md#package-managers).

## Works only under conditions

**An unlocked desktop.** Screen capture fails on a locked screen, in a disconnected remote session and in a session without a desktop. See [troubleshooting](./troubleshooting.md#bitbltgetdibits-captured-0-scanlines-screen-locked-or-non-interactive-session).

**UI Automation.** Only the foreground window, or the target window, is read: up to 120 elements, 14 levels deep, within 2.5 seconds. Apps that expose little through UI Automation give OCR text lines, which are positions of text, not controls. See [how it sees the screen](../concepts/observation.md#3-the-ui-automation-tree).

**OCR languages.** Windows OCR recognizes only the languages installed for your Windows user. Scanned PDFs are not read: PDF reading is text extraction only. See [offline OCR](../concepts/observation.md#4-offline-ocr).

**Your signed-in Chrome.** The Chrome actions through the debugging port (`browser_*`) need a Chrome you start yourself with a remote-debugging port, and since Chrome 136 the port works only with a separate `--user-data-dir` profile, not your everyday one. So with them "use my logged-in Chrome" means a second profile that you sign in to for the AI. Clicking and form filling go through the normal screen actions, not the debugging port. See [Chrome through the debugging port](../guides/chrome-cdp.md). The Chrome extension (`chrome_*`, new in 2.1.0, off by default) works in your everyday Chrome instead, in tabs of a "DeskUse" tab group, and has limits of its own: see [Chrome extension](../guides/chrome-extension.md#limits).

**The emergency-stop hotkey.** <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> works only if Windows lets the server register it. If another program or another copy of DeskUse owns it, registration fails. In HTTP mode the console says so and the console and tray buttons are the only stop; a stdio copy only logs it. There are no hotkeys with `--no-guards`. See [emergency stop](../concepts/human-control.md#emergency-stop).

**Human yield.** Using the mouse or keyboard pauses the AI only while it is clicking, typing, pressing keys, scrolling or dragging. Between actions it blocks input actions for 1.5 seconds. Observing, shell, file and browser actions are not interrupted, and after a yield the AI stays paused until a person presses resume. See [human yield](../concepts/human-control.md#human-yield).

**The amber border.** It is drawn on the primary monitor only, and only while an input action runs. See [amber border](../concepts/human-control.md#amber-border).

**stdio mode.** There is no console and no tray, so approval prompts cannot be answered (with `--strict-approvals` every high-risk action fails after 60 seconds) and there is no resume: after a stop or a yield, the client has to restart the server. See [limits of stdio mode](../clients/index.md#limits-of-stdio-mode).

**The native approval dialog.** It appears only in HTTP mode with strict approvals, and it can only allow once or deny; the 10-minute permission is granted in the console only. See [how you answer](../guides/strict-approvals.md#how-you-answer).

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

**File and document writes never ask.** `fs_write`, `fs_edit`, `doc_excel_write` and `doc_word_write` are either allowed (L2) or denied (L4) by the policy. They never show a prompt, even with `--strict-approvals`, and neither does a shell command that matches no high-risk pattern, such as running a script, `Copy-Item`, `Invoke-WebRequest` or `git push`. See [what still runs without asking](../guides/strict-approvals.md#what-still-runs-without-asking).

**The screenshot after each action can miss a password field.** Full observations black out password fields. The screenshot attached after a click, typing or other input action masks them too, from one UI Automation query that it waits for at most about 0.4 seconds. A window that answers more slowly is masked with the fields found in its previous answer, so a login form that appears right after an action can still show unmasked in that one screenshot. A field that scrolled is masked where it is now, and while one password query is stuck on a hung window, other windows without remembered fields are returned with their password fields unmasked. See [the screenshot after each action](../concepts/observation.md#the-screenshot-after-each-action).

**No personal-data detection in pixels.** Only password-manager and other sensitive windows and password fields are masked. Anything else visible on screen goes to the AI client as an image. Text is scrubbed only for a few secret formats. See [what leaves your PC](../concepts/privacy.md).

**Deny rules match text.** The always-denied list checks command text, program names and window titles. A command the patterns do not know, a script the AI writes and then runs, and anything a started program does are not stopped. Inside `cmd /c …` or `powershell -Command …` the pattern rules and the delete rules still apply, but the rules for shadow copies, backups, `bcdedit /set` and Defender settings read only the first command of each segment, so `cmd /c vssadmin delete shadows /all` runs as an ordinary L2 command. Some pipeline or alias forms of a delete command, and `Remove-Item -Recurse` on a system folder without `-Force`, passed to `powershell -Command` as one quoted string (`powershell -Command "Remove-Item -Recurse C:\Users"`), are rated high risk (L3) instead of denied. See [always denied is a pattern filter](../concepts/security-model.md#always-denied-is-a-pattern-filter-not-a-sandbox).

**Password fields and shortcuts.** Clicking a password field is denied, and so is typing into one that the call targets or that has the keyboard focus. Keyboard shortcuts and a paste into a focused password field are not checked. The probe at a point (x, y) still treats an error as "no control there", and Chromium pages with a coarse accessibility tree can hide a password field from the probes. See [what protects sensitive things](../concepts/security-model.md#what-protects-sensitive-things).

**Untrusted-content marker.** Screen and web text, including the Chrome tab list, is wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>` tags. That is a hint to the model, not enforcement; error messages are scrubbed but not wrapped, file, document and shell results are not marked as untrusted content, and only the optional Gemini skill explains the tag to the model. See [content marked as untrusted](../concepts/privacy.md#content-marked-as-untrusted).

**Secrets in plain text.** `config.json` and `oauth\store.json` hold all secrets and tokens unencrypted. Any program running as your Windows user can read them, call `/mcp` on loopback with the local bearer token, and use the console's maintenance functions. See [threat model](../concepts/threat-model.md).

**Public endpoint details.** Client registration is open to anyone who reaches the URL (rate-limited), `/health` answers without a token and shows the version, state and public URL, and the MCP and OAuth endpoints accept cross-origin requests from any origin. See [remote access](../guides/remote-access.md#what-gets-exposed).

**The guest agent.** It speaks plain HTTP, applies only the built-in default policy and has no guards. It refuses to start without a token, but anyone who can reach its port with that token can click, type and launch programs in the guest. See [the guest agent](../concepts/isolation-modes.md#the-guest-agent).

**Title-based protections.** The server recognizes its own console, sign-in page, consent and error pages, approval dialog and, in HTTP mode, the terminal that shows the startup output by the title prefix `DeskUse · `, and password managers by program name, so a vault in a browser tab is not recognized. A window whose title no longer contains the prefix `DeskUse · ` (a browser's "name window", an extension that renames tabs or rewrites the separator, a translator that ignores the page's request not to be translated) is not recognized as protected. Any other window whose title contains the prefix, a document named that way for example, is treated as protected. See [what protects sensitive things](../concepts/security-model.md#what-protects-sensitive-things).

**Strict approvals and a model that works against you.** With shell tools enabled, strict approvals are still not a containment boundary: the input-control and own-server rules match command text, so a renamed copy of the program, a script file, or a call assembled at run time is not recognized; a program the model starts can still answer an approval prompt or operate a protected window. Turning the shell tools off (`"enable_shell": false` under `system_tools` in `config.json`) narrows this but does not close it: the file, launch and GUI tools can still create and start a program without a prompt. "Allow similar" still covers the same command with other arguments (for example the same delete command on another path). See [strict approvals](../guides/strict-approvals.md#limits).

**Risk keywords.** Enter or Space is rated by the control that has the keyboard focus, but Enter in a text field can submit a default button whose label is not looked at; access keys and controls UI Automation does not describe are not rated. The keywords exist in English, Japanese and Chinese only, and the only national ID numbers redacted are the Japanese My Number and the Chinese resident ID. On a Windows in another language, buttons labeled in that language do not trigger the risk-keyword rule, even with `--strict-approvals`. See [what the table does not say](../concepts/security-model.md#what-the-table-does-not-say).

**The tray icon and the console key.** The tray ignores a double-click, **Open console** and **Resume AI control** while the server sends input and for 1.5 seconds after, but a window message posted directly to the tray window by another process can still open a signed-in console; the console's approve buttons in the browser are protected by the title check only; the console key is in the browser's `sessionStorage` while the tab is open. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

**Around the masks.** Live thumbnails (Task View, Alt+Tab, taskbar previews) can show protected windows unmasked in screenshots; the URL of a sensitive tab is still listed; a terminal that ignores application titles is not protected. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

**Loopback addresses.** `browser_navigate` looks a host name up and rates a name that resolves to a loopback address like a loopback address, but Chrome resolves the name again itself, so a name that changes its answer in between gets through; a name that does not resolve in time is rated by its text; `launch_app <url>` still rates by spelling. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

**Other gaps.** `fs_list` makes no policy check and can list any folder, including the names and sizes of the server's protected files; hard links or custom network shares to those files are not recognized; masking of secrets in ordinary files is a display filter, not access control; `sys_list_processes` runs even when the shell group is off; tunnel keys are passed to child processes on the command line; and Tailscale variables such as `TS_AUTHKEY` set for the server reach the sidecar. See [limits you should know](../concepts/security-model.md#limits-you-should-know).

## Not tested yet

**AI clients end to end.** Every client setup is derived from the vendor's documentation and the server's code; no client has a recorded end-to-end test. See [what "untested" means](../clients/index.md#what-untested-means).

**The Gemini app flow.** Two questions are open: whether the Gemini app copes with the server rotating its refresh token at every refresh, and a third-party report, not confirmed, that the Gemini app drops image blocks from tool results, so the model would see the element list but not the screenshot. Google also limits custom apps to users who are 18 or over, in the US, on a personal Google Account, with History on and Gemini in English. See [known limits and open questions](../clients/gemini-app.md#known-limits-and-open-questions).

**The skill ZIP.** The ZIP has `SKILL.md` at its root, as Google's help page asks, but whether the Gemini app accepts it has not been tested. See [the ZIP layout](../guides/gemini-skill.md#the-zip-layout-untested).

**Windows versions.** The minimum Windows version is unknown: the program does not check it, and Windows 10 has not been tested. See [install](../start/install.md#requirements).

**Smart App Control.** How Smart App Control treats the unsigned binaries has not been tested on a clean Windows 11 install. See [Smart App Control](./smartscreen.md#smart-app-control).

**Several monitors with different scaling.** Mixed-DPI setups have not been tested. See [DPI and multiple monitors](../concepts/observation.md#dpi-and-multiple-monitors).

**Performance.** No measured figures exist for observations or actions, so this documentation gives none. The `benchmark` command prints timings for your own PC. See [`benchmark`](../reference/cli.md#benchmark).

**Other untested paths.** The Chrome actions with Chrome 136 or later and a separate profile; the `sandbox` and `hyperv` modes against a real VM; whether an installed Tailscale client's Funnel or a Cloudflare tunnel adds the forwarding headers that keep the console unreachable through the tunnel; and running behind your own reverse proxy. See [Chrome through the debugging port](../guides/chrome-cdp.md), [isolation modes](../concepts/isolation-modes.md), [what gets exposed](../guides/remote-access.md#what-gets-exposed) and [your own reverse proxy](../guides/cloudflare-tunnel.md#your-own-reverse-proxy).

## Release and packaging

**Unsigned binaries.** `deskuse.exe` and `deskuse-tsfunnel.exe` are not code-signed, so SmartScreen warns and Smart App Control may block them. Verify downloads with `SHA256SUMS` and the build attestation. See ["Windows protected your PC"](./smartscreen.md).

**Three releases so far.** 2.0.0 was published on 2026-12-07, 2.1.0 on 2026-12-14 and 2.1.1 on 2026-12-15, so there is hardly any update history yet. There is one release zip for every interface language, `DeskUse-v<version>-win64-universal.zip`; download it from the latest release and check it against `SHA256SUMS`. See [verify the download](../start/install.md#verify-the-download).

Related: [Troubleshooting](./troubleshooting.md) · [FAQ](./faq.md) · [Security model](../concepts/security-model.md) · [Help overview](./index.md)
