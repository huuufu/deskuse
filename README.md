<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Let Gemini, Claude, ChatGPT or any MCP client operate your Windows PC, and see on your screen what it does.</b><br>
  Google's official Gemini computer use is Mac-only. DeskUse brings Windows computer use to the Gemini app (web &amp; phone), claude.ai, ChatGPT, Claude Code, Cursor and Codex. One native Rust <code>.exe</code>, no Python or Node.js.
</p>

<p align="center">
  <b>Status:</b> core stdio and HTTP/OAuth flows verified end-to-end on Windows 11 (2026-12-07); third-party client snippets follow vendor docs. Binaries are not code-signed yet.<br>
  An independent open-source project, not affiliated with Google.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <b>English</b> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <img src="assets/readme/demo.webp" width="830" alt="Animation. A pointer with an amber light flies to a search field and types, exports the two invoices that are found, lets go when the person moves the mouse, goes on after Resume, and points at one of the invoices.">
  <br><sub><b>What you see while the AI works.</b> It finds the field, types, exports the result, lets go the moment you touch the mouse, and goes on when you press Resume, or ten seconds after your last input. Drawn by the overlay code of DeskUse; the application is a sample.</sub>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#connect-your-ai-client">Clients</a> ·
  <a href="#safety">Safety</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#how-it-compares">Compare</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="https://huuufu.github.io/deskuse/">Docs</a>
</p>

## What is it?

DeskUse is an open-source **Windows Computer Use MCP server**: for hosted AI apps (**Gemini app**, **claude.ai**, **ChatGPT**) over HTTPS, and for local coding agents (**Claude Code**, **Cursor**, **Codex**, **VS Code**) over stdio.

- **It names a control instead of searching a screenshot for it.** The AI says `click` with `find: "Save"`. When several controls fit equally well, it gets a list, not a guess.
- **The picture comes when the screen is at rest.** An action returns a screenshot once the screen has stopped changing, with what was hit and what changed.
- **You see what the AI does.** It has its own pointer, with a soft light and the words "Controlling the pointer". A frame marks its target, and a status pill says what is happening.
- **You take over by touching the mouse.** Your input pauses the AI while it clicks or types in the window in front, and the pill then has Resume and Stop.
- **Fills the Windows gap (Dec 2026):** built-in Claude/ChatGPT desktop computer use takes over the foreground cursor; Claude Code CLI has no GUI computer use; Windows-MCP requires Python 3.14+ and `uv`.
- **Single native Rust `.exe`:** no Python or Node.js. The bundled `deskuse-tsfunnel.exe` adds a `*.ts.net` HTTPS address with OAuth 2.1 and a 6-digit pairing code.
- **Multilingual UI:** English, Simplified Chinese and Japanese, the Chrome extension in eight languages. What the model reads is English only.

## Quick start

> [!IMPORTANT]
> Approval prompts are **off by default**: the AI acts on your real PC without asking, with the rights of your Windows account. Read [Safety](#safety) first, and use a PC or VM you can afford to experiment on.

For an AI client on the same PC, such as Claude Code, Cursor or Codex: no tunnel, no account. Developed on Windows 11; Windows 10 is untested.

**1. Download and unzip.** Get the Windows zip from the [Releases page][releases], [verify its checksum][docs-verify] and unzip it to a folder such as `C:\Tools\deskuse`, or [build from source](#build-from-source).

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> Windows SmartScreen therefore warns on first run: [what to expect][docs-smartscreen].

**2. Add it to your client.** In PowerShell, `connect` lists the AI clients it finds on this PC; with a name, it adds DeskUse to that client. Start the client again afterwards.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

It adds one entry to the client's own configuration and leaves the rest as it is: [how it works][docs-connect]. For a client it does not know, [add the entry by hand](#connect-your-ai-client).

**3. Try a safe first task.** `List my open windows and describe the screen. Do not click anything.` Then something small: `Open Notepad and type "Hello from my AI client".`

If something does not work, `.\deskuse.exe doctor` reports on your PC and changes nothing. More: [troubleshooting][docs-troubleshooting].

**Ctrl+Alt+F12** stops everything; Resume in the status pill lets the AI go on. Started this way (stdio), the server opens no network port and has no Console and no tray icon. [Limits of stdio mode][docs-stdio-limits] · [full walk-through][docs-quickstart]

**From a hosted app instead** (the Gemini app, claude.ai, ChatGPT desktop): the server runs on its own, the bundled helper gives your PC a public `*.ts.net` address (Tailscale account needed), and a 6-digit pairing code, shown only on your PC, approves each new client. Read [remote access][docs-remote] first and, for the Gemini app, [who can use this today][docs-gemini-who].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="Screenshot of the consent page, titled: Let this client control this PC? On the left: who is asking, what you allow, and a warning that approval prompts are off unless this PC runs in strict approval mode. On the right: the pairing code field and the buttons Allow connection and Deny.">
  </picture>
  <br><sub>The consent page a remote client opens in your browser. Real page, staged data: the client name and its address are placeholders.</sub>
</p>

## Connect your AI client

The server itself (stdio, HTTP with OAuth and pairing, `observe`, `type`, `click`, `--strict-approvals`, emergency stop) was **verified end-to-end on Windows 11 Build 26200 (2026-12-07)**. The client entries, written by `connect` or added by hand, are **derived from vendor documentation** (checked 2026-12-07) and wait for run reports. [Report yours][docs-report].

| Client and its guide | Local (stdio) | Remote (HTTPS + OAuth) |
|---|---|---|
| [Claude Code][docs-claude-code] | Yes | Yes |
| [Claude Desktop and claude.ai][docs-claude-desktop] | Yes (Claude Desktop) | Yes (custom connector) |
| [Cursor][docs-cursor] | Yes | Yes |
| [VS Code with GitHub Copilot][docs-vscode] | Yes | Yes (sign-in unverified) |
| [Codex CLI and ChatGPT desktop][docs-codex] | Yes | Yes |
| [Gemini CLI][docs-gemini-cli] | Yes | Yes |
| [Antigravity][docs-antigravity] | Yes | Yes |
| [Cline][docs-cline] | Yes | Yes (sign-in unverified) |
| [Gemini app][docs-gemini-app] | No | Yes, for [eligible accounts][docs-gemini-who] only |
| [Devin Desktop (formerly Windsurf)][docs-devin] | No snippet yet | No snippet yet |
| [Any other MCP client][docs-other] | Generic command | Generic endpoint |

`deskuse.exe connect` sets up the local connection for the clients from Claude Code to Cline in this table. When DeskUse runs on its own, its Console does the same with a button, under **Connect**. After you move the program, connect again.

For any other local client, or by hand: most take this block in their MCP configuration file; [exceptions and Windows path rules][docs-clients].

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

## What it can do

| Area | What the AI can ask for | Good to know |
|---|---|---|
| **See** | A screenshot with numbered elements (`observe`), a control by what it says (`find`), the text of a window (`read`), a small part enlarged (`zoom`), the window list | A screenshot numbers up to 120 elements of the window in front or the target window; `find` looks beyond them. Windows OCR helps where an app exposes few controls, offline, in your installed languages. Needs an unlocked desktop. |
| **Act** | Click, type, scroll, drag or rest the pointer on a control named by what it says, by number or by position; choose an entry of a menu in one call (`menu: "File > Export as PDF"`); pick an entry of a drop-down list, fill in a date or set a slider with `type`; hotkeys, windows, clipboard (text and files), launch apps | `role`, `near` ("Delete" near "Invoice 42") and `nth` tell similar controls apart. UI Automation is tried first, so many actions do not move your pointer. Menu entries can be chosen in the background too, also in classic programs. |
| **Work in the background** | Use a window behind yours (`background: true`) while you work in another one and keep the mouse, the keyboard and the focus | Name the window and say "in the background" in your prompt, or make it the default in the settings. Your input does not pause the AI there; the stop hotkey still works. Drags and right clicks need the window in front, and a browser that other windows cover completely stops drawing. [Guide][docs-background]. |
| **Wait and repeat** | Wait for a control, a window, a finished download or a screen at rest; run up to 50 steps in one `batch`; keep them as a recipe | What does not happen in time ends with `TIMEOUT`. A recipe takes no element numbers, screenshot coordinates or steps in a Chrome page, and no text that looks like a secret. In the **Recipes** view of the Console you can read, run and delete recipes yourself, without an AI. |
| **Show and ask you** | Point at something (`point`), show a line in the status pill (`notify`), hand over for a password or a CAPTCHA (`request_human`) | `point` clicks nothing. After `request_human` the AI goes on only when you give control back. |
| **Shell** | PowerShell, `pwsh` and `cmd` sessions | With the rights of your Windows account. |
| **Files** | List, read, write, edit, search | The file tools refuse writes under `C:\Windows`, `C:\Program Files` and four other system folders; shell commands are not covered by that rule. |
| **Documents** | Read Excel, Word, PDF text and CSV; write `.xlsx` and `.docx` | No Office needed. Writing replaces an existing file of the same name without asking; no editing in place, no scanned PDFs. |
| **Browser** | List tabs, open an address, read page text in Chrome | Only a Chrome you start with a debugging port, which Chrome 136 and later open only for a separate profile: not your everyday Chrome (for that, see the next row). Untested. [Guide][docs-chrome]. |
| **Your Chrome** | Open, read, click, type, fill in forms and take screenshots in your everyday, signed-in Chrome, in the background | Needs the DeskUse extension (2.1.0 or later): off until you run `deskuse.exe chrome-install` and load the extension in Chrome (Developer mode, Load unpacked). Works only in tabs of the "DeskUse" tab group; banking, payment and crypto-exchange sites and password fields are refused; running JavaScript stays off unless you turn it on. Tested on one PC with Chrome 158. [Guide][docs-chrome-ext]. |

By default the client sees one tool, `deskuse`, so allowing it once allows every action, shell commands included. With `--full-tools` the server lists 41 tools: `deskuse` plus 40 fine-grained ones ([reference][docs-tools]). A `batch` of steps ends, by default, with a picture of what the last step led to; one with only files and commands returns no picture.

## Safety

These are the defaults ([full table][docs-defaults]).

| What the AI does | By default | With `--strict-approvals` |
|---|---|---|
| Look at the screen, read files, click and type in ordinary windows | Runs | Runs |
| Create, overwrite or edit files with the file tools; run a shell command that matches no high-risk pattern (run a script, `Copy-Item`, `Invoke-WebRequest`, `git push`) | Runs | **Runs: never asks** |
| Click "Pay", "Delete" or "Send", type into a terminal, close a window, run `Remove-Item` or `taskkill`, start an app that is not on the allow-list | **Runs without asking** | Asks you first. Denied after 60 seconds without an answer. |
| Act on a password-manager window or a Windows sign-in prompt; click a password field, or type into one that the call targets or that has the keyboard focus; run text that matches a destructive pattern (format a drive, `diskpart`, delete shadow copies); write under `C:\Windows` with the file tools; read the server's own secrets | Denied | Denied |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.webp">
    <img src="assets/readme/console-approval-light.webp" width="830" alt="Screenshot of the console. The AI asks for approval to run a PowerShell command in a folder. The card shows the command, the program, the reason given by the model, why DeskUse asks, a countdown until the request is denied, and the buttons Allow once, Deny and Allow similar for 10 min.">
  </picture>
  <br><sub>A high-risk command waiting in the console, which happens only with <code>--strict-approvals</code>. Real page, staged data: the command, the folder and the reason are placeholders.</sub>
</p>

**Know these limits before you install**

- **Approval prompts are off by default.** With `--strict-approvals` a Windows dialog asks before high-risk actions, and so does the Console when the server runs on its own.
- **Strict approvals do not cover file writes or ordinary shell commands.** Writing a script and then running it never asks about its contents. The exception are the files that tell an AI client which programs to start.
- **"Denied" is a pattern filter, not a sandbox.** Paths are read as written: `Remove-Item C:\projects\build -Recurse -Force` is denied, the same command with `.\build` is not. The system-folder rule covers the file tools only, and some rules do not look inside `cmd /c …` or `powershell -Command …`.
- **Password fields:** hotkeys and pasting into a focused one are not checked.
- **The tunnel default is `auto`.** Started on its own instead of over stdio, even by a double-click, the program can put an OAuth-protected endpoint for your PC on the internet; `--tunnel none` keeps it local.
- **Remote-control software:** the input it sends does not pause the AI, unless you turn on `control_guard.count_remote_input`.
- **Three languages only.** Risk keywords and sensitive window titles exist in English, Japanese and Simplified Chinese; national IDs are redacted in two formats (Japanese My Number, mainland Chinese resident ID). On a Windows in another language, most buttons match no risk keyword, so strict approvals do not ask before they are clicked.
- **Anything visible on your screen is sent to the AI client as an image.** Password-manager windows are blacked out; nothing scans the image for personal data.
- **The Chrome extension acts as you.** Once you install it, every connected AI client, remote ones included, can use the sites your Chrome profile is signed in to, in the DeskUse tabs. By default a click on "Pay" or "Send" there runs without asking, as on the desktop. [What it refuses][docs-chrome-ext].
- **Prompt injection.** Text on screen, on web pages and in files can try to instruct the model. The server marks screen and web text, but not file contents or shell output, as untrusted content for the client: a mitigation, not a guarantee.

**What you see:** while the AI works on the desktop, DeskUse draws its pointer, a frame around its target, light along the screen edges, and the status pill; when it works in the background, only the pill. Only the buttons of the pill take clicks. The AI's screenshots do not contain the overlay. Shell, file, document and browser actions are not shown.

**Take over:** use your mouse or keyboard while the AI is clicking, typing, scrolling or dragging, and it pauses. After ten seconds without your input, counted down in the pill, control returns to it (`control_guard.resume_after_idle_sec` in `config.json`; 0 turns this off). If you interrupt it again within the next 30 seconds, it waits until you press Resume. What it does in the background is not paused: stop it instead.

**Stop it:** press **Ctrl+Alt+F12**, or use Stop in the Console or Emergency stop in the tray. The AI halts in every app that uses DeskUse on this desktop, until you press Resume in the Console, the tray or the pill, which comes back when the AI tries to go on. While another program owns the hotkey, it works only while the AI is at work and for a minute after.

**Look only:** turn on "Look, but do not touch" in the tray menu or the Console (`control_guard.look_only` in `config.json`), and the AI sees the screen and reads files, documents and web pages, but changes nothing: no input, windows, programs, commands or files, and nothing in the browser.

Read before you rely on it: [security model][docs-security] · [known limitations][docs-limits] · [SECURITY.md](SECURITY.md) · [threat model][docs-threat] · [staying in control][docs-control] · [what leaves your PC][docs-privacy] · [strict approvals][docs-strict]

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="Diagram. An AI client reaches DeskUse over stdio or HTTPS with OAuth. A tool call passes safety checks and the policy, then goes to the desktop or to shell, files, documents and browser. The result returns to the client. The Console, tray and stop hotkey stay with the person.">
  </picture>
</p>

1. **Your AI client calls `deskuse`,** over stdio or over HTTPS with an OAuth token.
2. **The server checks first:** emergency stop, your recent input, the target window, the element, the policy.
3. **To find a control,** it asks UI Automation for the words, then looks for them in the pixels with Windows OCR. **To see,** it captures the screen, blacks out sensitive windows, reads the controls, adds OCR text if needed and numbers each element.
4. **To click,** it tries a UI Automation action, then a message to the control, then the real mouse. **To type,** it clicks the field and sends one character after the other, as from a keyboard. In the background it uses neither your mouse nor your keyboard.
5. **It reports back** when the screen is at rest: the result, what was hit, what changed, and a fresh screenshot. More: [how it works][docs-how].

On the PC it was measured on, observing a small window takes 50 to 55 ms (460 to 485 in 2.1.1), and a page in Chrome about 100 ms (285 to 320 in 2.1.1). Once the screen is at rest, the picture after an action takes 28 to 45 ms (93 to 102 in 2.1.1).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.webp">
    <img src="assets/readme/console-light.webp" width="830" alt="Screenshot of the console while an AI works. A picture of the desktop shows the pointer of the AI, its amber light and a frame around the menu entry that it clicks. Next to it is a timeline of the last actions with the time each one took. A pill at the top says what happens now and has the buttons Pause and Stop.">
  </picture>
  <br><sub>The console at <code>http://127.0.0.1:18765/ui</code>, shown when the server runs on its own, not over stdio. Real page, staged data: the application, the log entries and the durations are placeholders, not measurements.</sub>
</p>

## How it compares

Last checked 2026-12-03: our column from the source code, the other from the project's own README. "Not found" means we did not see the feature there, not that it is missing. [Every row, more projects and the sources][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| Runtime to install | None: a native `.exe`; the built-in tunnel uses a second bundled `.exe` | Python 3.14+ and `uv` |
| Public HTTPS address built in | Yes, through a bundled Tailscale Funnel sidecar; a Tailscale account is needed | Not found |
| Asking before risky actions | **Off by default**; `--strict-approvals` turns on prompts for a list of high-risk actions | A consent countdown before each period of AI control; an unanswered countdown starts control |
| Telemetry | None of its own found in the source (2026-12-03); the bundled Tailscale helper uploads Tailscale's client logs | Anonymous usage data, on by default, opt-out |
| Track record | New project, first release on 2026-12-07 | 21 releases since 2025-06; listed in Claude's connector directory |

Where the others are stronger: Windows-MCP is the established Windows server with a much larger user base; if you want the proven choice and have Python, start there. [Desktop Commander][c-dc] edits existing Excel and Word files. [clawdcursor][c-clawdcursor] and [agent-desktop][c-agent-desktop] also run on macOS and Linux. All four install through a package manager, a registry or a directory. The computer use [built into Claude Desktop and the ChatGPT desktop app][docs-builtin] is first-party and needs no setup.

## FAQ

**Can Gemini control my Windows PC?**
Yes, through remote mode: your PC gets a `*.ts.net/mcp` address, protected by OAuth 2.1 and a pairing code, and you add it under **Settings → Connectors → + Custom** in Gemini web (then usable on web and mobile). Google's help page lists US / 18+ / personal account / History on / English; as of Dec 2026 some personal accounts outside the US also see the custom connector UI, so check your own Gemini Settings menu. The way through the Gemini app itself has not been tested end to end yet.

**Can I watch what the AI does, and use my PC meanwhile?**
Yes. Its pointer and the status pill show what it does on the desktop. Ask it to work [in the background][docs-background], and it uses a window behind yours while the mouse and the keyboard stay with you. Otherwise you share them: your input pauses it while it acts, and between two actions the next one waits until you have been still for 1.5 seconds, or fails after about four. [Staying in control][docs-control].

**Does the AI need a screenshot before every click?**
No. It can name the control and gets a fresh screenshot back. An icon without a name still needs one first.

**Does it send telemetry? What leaves my PC?**
No telemetry, crash reporting or update check of its own (source audit, 2026-12-03). The bundled Tailscale helper, which any start without `--stdio` or `--tunnel none` can launch, uploads Tailscale's own client logs. Everything the AI observes goes to the AI client you connected. [What leaves your PC][docs-privacy].

More: [FAQ][docs-faq] · [troubleshooting][docs-troubleshooting]

## Build from source

Windows 11, Rust 1.89 or later (stable, MSVC target) and the Microsoft C++ Build Tools; Go only for the Tailscale helper.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

The result is `target\release\deskuse.exe`; go on in that folder with step 2 of the [quick start](#quick-start). `scripts\build-release.ps1` packs a zip like the release one, but without the license files, which only the release workflow adds. Details: [build from source][docs-build] and [CONTRIBUTING.md](CONTRIBUTING.md).

## Known gaps

The full list is in [known limitations][docs-limits] and [SECURITY.md](SECURITY.md#known-limitations). The gaps that matter most:

- **Not there yet:** an installer, a listing in winget, Scoop or the MCP Registry ([files prepared](packaging/README.md), nothing submitted), a listing of the extension in the Chrome Web Store, a known minimum Windows version, and performance figures from more than one PC.
- **Remote access:** OAuth scopes are not enforced, so a paired client can use every action; tokens are stored unencrypted; no screen lists or revokes paired clients.
- **Isolation:** only the `host` mode is complete, and shell and file actions always run on the host. For a real boundary, [run it in a VM][docs-vm] or a separate Windows account.

Changes: [CHANGELOG.md](CHANGELOG.md).

## Contributing, security and support

- **Contribute:** [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Client compatibility reports and UI translations help most.
- **Report a vulnerability:** privately, as described in [SECURITY.md](SECURITY.md), not in a public issue.
- **Get help:** [SUPPORT.md](SUPPORT.md), the [docs][docs] and [Discussions][discussions].

## Community

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> This project recognizes and supports the [LINUX DO](https://linux.do) community.

## License and notices

Released under the [MIT License](LICENSE). Third-party components are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md); the bundled helper embeds Tailscale's `tsnet` library. The numbered marks follow the Set-of-Mark prompting technique.

**DeskUse is an independent open-source project. It is not affiliated with, endorsed by or sponsored by Google.** Gemini is a trademark of Google LLC. Windows is a trademark of Microsoft. All other product names are trademarks of their respective owners and are used here only to describe compatibility.

[releases]: https://github.com/huuufu/deskuse/releases
[discussions]: https://github.com/huuufu/deskuse/discussions
[docs]: https://huuufu.github.io/deskuse/
[docs-quickstart]: https://huuufu.github.io/deskuse/start/quickstart/
[docs-verify]: https://huuufu.github.io/deskuse/start/install/#verify-the-download
[docs-smartscreen]: https://huuufu.github.io/deskuse/help/smartscreen/
[docs-remote]: https://huuufu.github.io/deskuse/guides/remote-access/
[docs-strict]: https://huuufu.github.io/deskuse/guides/strict-approvals/
[docs-background]: https://huuufu.github.io/deskuse/guides/work-in-background/
[docs-chrome]: https://huuufu.github.io/deskuse/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/clients/
[docs-connect]: https://huuufu.github.io/deskuse/clients/#with-one-command
[docs-stdio-limits]: https://huuufu.github.io/deskuse/clients/#limits-of-stdio-mode
[docs-report]: https://huuufu.github.io/deskuse/clients/#report-your-result
[docs-claude-code]: https://huuufu.github.io/deskuse/clients/claude-code/
[docs-claude-desktop]: https://huuufu.github.io/deskuse/clients/claude-desktop/
[docs-cursor]: https://huuufu.github.io/deskuse/clients/cursor/
[docs-vscode]: https://huuufu.github.io/deskuse/clients/vscode-copilot/
[docs-codex]: https://huuufu.github.io/deskuse/clients/codex/
[docs-gemini-cli]: https://huuufu.github.io/deskuse/clients/gemini-cli/
[docs-antigravity]: https://huuufu.github.io/deskuse/clients/antigravity/
[docs-cline]: https://huuufu.github.io/deskuse/clients/cline/
[docs-devin]: https://huuufu.github.io/deskuse/clients/devin-desktop/
[docs-other]: https://huuufu.github.io/deskuse/clients/other-clients/
[docs-gemini-app]: https://huuufu.github.io/deskuse/clients/gemini-app/
[docs-gemini-who]: https://huuufu.github.io/deskuse/clients/gemini-app/#who-can-use-this-today
[docs-tools]: https://huuufu.github.io/deskuse/reference/tools/
[docs-defaults]: https://huuufu.github.io/deskuse/concepts/security-model/#what-runs-without-asking
[docs-security]: https://huuufu.github.io/deskuse/concepts/security-model/
[docs-threat]: https://huuufu.github.io/deskuse/concepts/threat-model/
[docs-control]: https://huuufu.github.io/deskuse/concepts/human-control/
[docs-privacy]: https://huuufu.github.io/deskuse/concepts/privacy/
[docs-how]: https://huuufu.github.io/deskuse/concepts/how-it-works/
[docs-compare]: https://huuufu.github.io/deskuse/compare/
[docs-builtin]: https://huuufu.github.io/deskuse/compare/built-in-computer-use/
[docs-faq]: https://huuufu.github.io/deskuse/help/faq/
[docs-troubleshooting]: https://huuufu.github.io/deskuse/help/troubleshooting/
[docs-limits]: https://huuufu.github.io/deskuse/help/known-limitations/
[c-windows-mcp]: https://github.com/CursorTouch/Windows-MCP
[c-clawdcursor]: https://github.com/AmrDab/clawdcursor
[c-dc]: https://github.com/wonderwhy-er/DesktopCommanderMCP
[c-agent-desktop]: https://github.com/vercel-labs/agent-desktop
