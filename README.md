<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Let Gemini, Claude, ChatGPT or any MCP client operate your Windows PC — web, phone or local.</b><br>
  Google's official Gemini computer use is Mac-only. DeskUse brings Windows computer use to the Gemini app (web &amp; phone), claude.ai, ChatGPT, Claude Code, Cursor and Codex in one native Rust <code>.exe</code> — zero Python or Node.js.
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
  <img src="assets/readme/demo.gif" width="830" alt="Real Windows 11 recording of DeskUse: OAuth 2.1 PKCE pairing, UIA Set-of-Mark observation, typing and cursorless saving in a native Notes app, native Windows approval dialog blocking high-risk Delete File, and emergency stop.">
  <br><sub><b>Real Windows 11 recording (not a mockup):</b> OAuth 2.1 PKCE pairing &rarr; UIA + Set-of-Mark <code>observe</code> &rarr; <code>type</code> &amp; cursorless UIA <code>click</code> &rarr; high-risk <code>Delete File</code> blocked by native Windows approval dialog &rarr; emergency stop.</sub>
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

DeskUse is an open-source **Windows Computer Use MCP server** built first to let hosted web and mobile AI apps (**Gemini app**, **claude.ai**, **ChatGPT**) remotely control your Windows PC, while also giving local coding agents (**Claude Code**, **Cursor**, **Codex**, **VS Code**) zero-dependency desktop control over stdio.

- **Fills the Windows gap (Dec 2026):** Google's official Gemini Computer Use is Mac-only; built-in Claude/ChatGPT desktop computer use takes over the foreground cursor; Claude Code CLI has no built-in GUI computer use; Windows-MCP requires Python 3.14+ and `uv`.
- **Single native Rust `.exe`:** no Python or Node.js runtime to install; includes `deskuse-tsfunnel.exe` for one-step `*.ts.net` HTTPS remote access with OAuth 2.1 (including a 60s refresh-token replay grace window) and a 6-digit pairing code.
- **UIA-first & text-fallback resilient:** tries Windows UI Automation (`ValuePattern` / `InvokePattern`) before moving your mouse, draws Set-of-Mark element numbers, and adds offline Windows OCR — so even remote clients that strip image blocks can still work from structured UI text.
- **Multilingual UI:** Console, tray, native dialogs and [docs][docs] ship in English, Simplified Chinese and Japanese, the Chrome extension in the eight languages of this README; what the model reads is English only.

## Quick start

> [!IMPORTANT]
> Approval prompts are **off by default**: the AI acts on your real PC without asking, with the rights of your Windows account. Read [Safety](#safety) first, and use a PC or VM you can afford to experiment on.

For Claude Code on the same PC: no tunnel, no account. Developed on Windows 11; Windows 10 is untested.

**1. Download and unzip.** Get the Windows zip from the [Releases page][releases], [verify its checksum][docs-verify] and unzip it to a folder such as `C:\Tools\deskuse`. If the Releases page is empty, the first release is not out yet: [build from source](#build-from-source) instead.

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> The binaries are not code-signed yet, so Windows SmartScreen warns on first run: [what to expect][docs-smartscreen].

**2. Check your PC.** `doctor` prints a JSON report and changes nothing; `winrt_ocr_available` should be `true`.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe doctor
```

**3. Add it to Claude Code.** In Command Prompt (`cmd`), paste all four lines as they are, with your own folder in the path if you used another one:

```cmd
claude mcp add --transport stdio ^
 --scope user deskuse -- ^
 "C:\Tools\deskuse\deskuse.exe" ^
 serve --stdio
```

Command Prompt, because `^` continues a line only there and `--` is passed on unchanged; everything after `--` is what Claude Code runs.

**4. Check it.** `claude mcp get deskuse` must show the arguments `serve --stdio`, and `/mcp` in Claude Code should list `deskuse` as connected (expected from Claude Code's documentation; nobody has recorded this run yet).

**5. Try a safe first task.** Ask `List my open windows and describe the screen. Do not click anything.` Then something small: `Open Notepad and type "Hello from my AI client".`

**Ctrl+Alt+F12** stops everything. Started this way (stdio), the server opens no network port, starts no tunnel and has no Console: no approval prompts, and after a stop you restart it from your client. [Limits of stdio mode][docs-stdio-limits] · [full walk-through][docs-quickstart]

**From a hosted app instead** (the Gemini app, claude.ai, ChatGPT desktop): the server runs on its own, the bundled helper gives your PC a public `*.ts.net` address (Tailscale account needed), and a 6-digit pairing code shown only on your PC approves each new client. Read [remote access][docs-remote] first and, for the Gemini app, [who can use this today][docs-gemini-who].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="Screenshot of the consent page, titled: Let this client control this PC? On the left: who is asking, with the client's name marked as not verified and the address it returns to; what you allow (see the screen, use the mouse and keyboard, run shell commands and change files); and a warning that approval prompts are off unless this PC runs in strict approval mode. On the right: the pairing code field, a warning to continue only if you started this connection yourself, and the buttons Allow connection and Deny.">
  </picture>
  <br><sub>The consent page a remote client opens in your browser. Real page, staged data: the client name and its address are placeholders.</sub>
</p>

## Connect your AI client

Core server protocols (`doctor`, stdio MCP, HTTP + OAuth 2.1 PKCE + 6-digit pairing, UIA/Set-of-Mark `observe`, `type`, cursorless `click`, `--strict-approvals` native dialog and emergency stop) were **verified end-to-end on Windows 11 Build 26200 (2026-12-07)**. Per-client setup snippets below are **derived from vendor documentation** (checked 2026-12-07) and await community run reports. [Report yours][docs-report].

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

Most local clients take this block in their MCP configuration file; [exceptions and Windows path rules][docs-clients].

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
| **See** | A screenshot with numbered elements; the window list | UI Automation reads the window in front or the target window, up to 120 elements. Where an app exposes few, Windows OCR adds text lines, offline, in your installed languages. Needs an unlocked desktop. |
| **Act** | Click, type, hotkeys, scroll, drag, windows, clipboard, launch apps | Tries UI Automation first, so many actions do not move your pointer. |
| **Shell** | PowerShell, `pwsh` and `cmd` sessions | With the rights of your Windows account. |
| **Files** | List, read, write, edit, search | The file tools refuse writes under `C:\Windows`, `C:\Program Files` and four other system folders; shell commands are not covered by that rule. |
| **Documents** | Read Excel, Word, PDF text and CSV; write `.xlsx` and `.docx` | No Office needed. Writing replaces an existing file of the same name without asking; no editing in place, no scanned PDFs. |
| **Browser** | List tabs, open an address, read page text in Chrome | Only a Chrome you start with a debugging port, which Chrome 136 and later open only for a separate profile: not your everyday Chrome (for that, see the next row). Untested. [Guide][docs-chrome]. |
| **Your Chrome** | Open, read, click, type, fill in forms and take screenshots in your everyday, signed-in Chrome, in the background | Needs the DeskUse extension (2.1.0 or later): off until you run `deskuse.exe chrome-install` and load the extension in Chrome (Developer mode, Load unpacked). Works only in tabs of the "DeskUse" tab group; banking, payment and crypto-exchange sites and password fields are refused; running JavaScript stays off unless you turn it on. Tested on one PC with Chrome 158. [Guide][docs-chrome-ext]. |

By default the client sees one tool, `deskuse`, so allowing it once allows every action, shell commands included. With `--full-tools` the server lists 35 tools: `deskuse` plus 34 fine-grained ones ([reference][docs-tools]). A `batch` of steps ends, by default, with a screenshot and the title of the window in front, even when no step touches the screen.

## Safety

A tool that moves your mouse should say exactly what it will do on its own. These are the defaults ([full table][docs-defaults]).

| What the AI does | By default | With `--strict-approvals` |
|---|---|---|
| Look at the screen, read files, click and type in ordinary windows | Runs | Runs |
| Create, overwrite or edit files with the file tools; run a shell command that matches no high-risk pattern (run a script, `Copy-Item`, `Invoke-WebRequest`, `git push`) | Runs | **Runs: never asks** |
| Click "Pay", "Delete" or "Send", type into a terminal, close a window, run `Remove-Item` or `taskkill`, start an app that is not on the allow-list | **Runs without asking** | Asks you first. Denied after 60 seconds without an answer. |
| Act on a password-manager window or a Windows sign-in prompt; click a password field, or type into one that the call targets or that has the keyboard focus; run text that matches a destructive pattern (format a drive, `diskpart`, delete shadow copies); write under `C:\Windows` with the file tools; read the server's own secrets | Denied | Denied |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.png">
    <img src="assets/readme/console-approval-light.png" width="830" alt="Screenshot of the Console while an action waits for approval. Control status: AI in control, with the buttons Pause AI and Emergency stop. Below it, a card titled Waiting for your approval: the action (close a window), the tool, program, rule and window, the reason given by the model, a countdown until the action is denied, and the buttons Allow once, Allow similar for 10 min and Deny. Three status cards follow: Reachable from, AI client, and Approval prompts: On.">
  </picture>
  <br><sub>A high-risk action waiting in the Console, which happens only with <code>--strict-approvals</code>. Real page, staged data: the request, the client and the window are placeholders.</sub>
</p>

**Know these limits before you install**

- **Approval prompts are off by default.** Turning them on needs `--strict-approvals` and the server running on its own: over stdio nothing can show the question, so high-risk actions are refused after 60 seconds.
- **Strict approvals never cover file writes or ordinary shell commands.** Writing a script and then running it never asks about its contents.
- **"Denied" is a pattern filter, not a sandbox.** Paths are read as written: `Remove-Item C:\projects\build -Recurse -Force` is denied, the same command with `.\build` is not. The system-folder rule covers the file tools only, and some rules do not look inside `cmd /c …` or `powershell -Command …`.
- **Password fields:** hotkeys and pasting into a focused one are not checked.
- **The tunnel default is `auto`.** Started on its own instead of over stdio, even by a double-click, the program can put an OAuth-protected endpoint for your PC on the internet; `--tunnel none` keeps it local.
- **Three languages only.** Risk keywords and sensitive window titles exist in English, Japanese and Simplified Chinese, and the national-ID redaction covers two formats (Japanese My Number, mainland Chinese resident ID). On a Windows in another language, most buttons labeled in that language match no risk keyword, so strict approvals do not ask before they are clicked.
- **Anything visible on your screen is sent to the AI client as an image.** Password-manager windows are blacked out; nothing scans the image for personal data.
- **The Chrome extension acts as you.** Once you install it, every connected AI client, remote ones included, can use the sites your Chrome profile is signed in to, in the DeskUse tabs. By default a click on "Pay" or "Send" there runs without asking, as on the desktop. [What it refuses][docs-chrome-ext].
- **Prompt injection.** Text on screen, on web pages and in files can try to instruct the model. The server marks screen and web text, but not file contents or shell output, as untrusted content for the client: a mitigation, not a guarantee.

**Stop it:** press **Ctrl+Alt+F12**, or use Emergency stop in the Console or the tray. Everything halts until you resume there (over stdio, restart the server from your client). If another program owns the hotkey, only the buttons work. **Take over:** use your mouse or keyboard while the AI is sending input and it pauses until you resume.

Read before you rely on it: [security model][docs-security] · [known limitations][docs-limits] · [SECURITY.md](SECURITY.md) · [threat model][docs-threat] · [staying in control][docs-control] · [what leaves your PC][docs-privacy] · [strict approvals][docs-strict]

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="Diagram. An AI client connects over stdio or over HTTPS with OAuth to DeskUse. Inside, a tool call passes safety checks and the policy, then goes either to the desktop (observe and act) or to shell, files, documents and browser. Results return to the client. The Console, tray and stop hotkey stay with the person.">
  </picture>
</p>

1. **Your AI client calls `deskuse`,** over stdio or over HTTPS with an OAuth token.
2. **The server checks first:** emergency stop, your recent input, the target window, the element, the policy.
3. **To see,** it captures the screen, blacks out sensitive windows, reads the UI Automation tree, adds OCR text if needed and numbers each element.
4. **To act,** it tries a UI Automation action, then a message to the control, then real mouse and keyboard input.
5. **It reports back** the result with a fresh screenshot. More: [how it works][docs-how].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.png">
    <img src="assets/readme/console-light.png" width="830" alt="Screenshot of the Console. Control status: Ready, with the buttons Pause AI and Emergency stop and the hotkey Ctrl+Alt+F12. Three status cards: Reachable from: The internet; AI client: Active; Approval prompts: Off, with the note that high-risk actions run without asking. Below: Connect an AI client, with a placeholder MCP address, a pairing code and the tabs Remote app, Gemini app and Agent on this PC; Latest observation, showing a staged example image; and Activity, a list of tool calls with their results.">
  </picture>
  <br><sub>The Console at <code>http://127.0.0.1:18765/ui</code>, shown when the server runs on its own, not over stdio. Real page, staged data: the address, the pairing code, the observation image and every log entry and duration are placeholders, not measurements.</sub>
</p>

## How it compares

Last checked 2026-12-03: our column from the source code, the other from the project's own README. "Not found" means we did not see the feature there, not that it is missing. [Every row, more projects and the sources][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| Runtime to install | None: a native `.exe`; the built-in tunnel uses a second bundled `.exe` | Python 3.14+ and `uv` |
| Public HTTPS address built in | Yes, through a bundled Tailscale Funnel sidecar; a Tailscale account is needed | Not found |
| Asking before risky actions | **Off by default**; `--strict-approvals` turns on prompts for a list of high-risk actions (HTTP mode only) | A consent countdown before each period of AI control; an unanswered countdown starts control |
| Telemetry | None of its own found in the source (2026-12-03); the bundled Tailscale helper, whenever it runs, uploads Tailscale's client logs | Anonymous usage data, on by default, opt-out |
| Track record | New project, no release history | 21 releases since 2025-06; listed in Claude's connector directory |

Where the others are stronger: Windows-MCP is the established Windows server with a much larger user base, so if you want the proven choice and have Python, start there. [Desktop Commander][c-dc] edits existing Excel and Word files. [clawdcursor][c-clawdcursor] and [agent-desktop][c-agent-desktop] also run on macOS and Linux. These four projects all install through a package manager, a registry or a directory; DeskUse is downloaded by hand as an unsigned binary. The computer use [built into Claude Desktop and the ChatGPT desktop app][docs-builtin] is first-party and needs no setup.

## FAQ

**Can Gemini control my Windows PC?**
Yes — that is the primary use case for remote mode. Google's official "computer use" in the Gemini app is Mac-only. With DeskUse, you expose an OAuth 2.1 + 6-digit pairing-protected `*.ts.net/mcp` endpoint and add it under **Settings → Connectors → + Custom** in Gemini web (then usable on web and mobile). Google's help page still lists US / 18+ / personal account / History on / English, though as of Dec 2026 some personal accounts outside the US have also started to see the custom connector UI — check your own Gemini Settings menu. DeskUse also includes a 60s refresh-token replay grace window for smoother OAuth compatibility.

**Does it send telemetry? What leaves my PC?**
DeskUse has no telemetry, crash reporting or update check of its own (source audit, 2026-12-03). The bundled Tailscale helper, which any start without `--stdio` or `--tunnel none` can launch, connects to Tailscale and uploads Tailscale's own client logs. Everything the AI observes goes to the AI client you connected. [What leaves your PC][docs-privacy].

**Is this a Google product?**
No. DeskUse is an independent open-source project and is not affiliated with Google.

More: [FAQ][docs-faq] · [troubleshooting][docs-troubleshooting]

## Build from source

Windows 11, Rust 1.89 or later (stable, MSVC target) and the Microsoft C++ Build Tools; Go only for the Tailscale helper.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

The result is `target\release\deskuse.exe`; in the [quick start](#quick-start), use the full path of that `target\release` folder wherever it shows `C:\Tools\deskuse`. `scripts\build-release.ps1` packs a zip like the release one, but without the license files, which only the release workflow adds. Details: [build from source][docs-build] and [CONTRIBUTING.md](CONTRIBUTING.md).

## Known gaps

The full list is in [known limitations][docs-limits] and [SECURITY.md](SECURITY.md#known-limitations). The gaps that matter most:

- **Not there yet:** an installer, a listing in winget, Scoop or the MCP Registry ([files prepared](packaging/README.md), nothing submitted), a listing of the extension in the Chrome Web Store, a known minimum Windows version, and any performance measurement.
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
[docs-chrome]: https://huuufu.github.io/deskuse/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/clients/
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
