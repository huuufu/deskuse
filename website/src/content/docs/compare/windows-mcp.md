---
title: "DeskUse vs Windows-MCP"
description: "How DeskUse differs from Windows-MCP: runtime, screen reading, remote access, safety model and maturity, including where Windows-MCP is ahead."
sidebar:
  label: vs Windows-MCP
  order: 10
---

Windows-MCP and DeskUse are both open-source MCP servers that let AI clients operate a Windows PC; Windows-MCP is the established, widely used Python server, and DeskUse is a new native Windows program that adds numbered marks, offline OCR and a built-in route to a public HTTPS address.

:::note[Status of this comparison]
**Last checked: 2026-12-03.** Windows-MCP facts come from its [README](https://github.com/CursorTouch/Windows-MCP), its [releases](https://github.com/CursorTouch/Windows-MCP/releases), its [Claude connector listing](https://claude.com/connectors/windows-mcp) and the [MCP Registry](https://registry.modelcontextprotocol.io/v0.1/servers?search=windows-mcp), read on that date. DeskUse facts come from the source code of version 2.2.0. "Not found" means we read the README and did not see it; it does not mean the feature is missing. Corrections are welcome as an issue.
:::

## Summary

- **Windows-MCP** has a large user base, a listing in Claude's connector directory, a package on PyPI and in the MCP Registry, and a README that documents many real-world edge cases. It needs Python 3.14 and `uv`.
- **DeskUse** is a native program with no runtime to install, draws numbered marks on its screenshots, falls back to Windows OCR, and can give your PC a public HTTPS address with OAuth sign-in for hosted AI apps. It is new, has no user base yet, and none of its client setups has been tested end to end.
- Both run on Windows only and act with your account's rights. Neither is a sandbox.

## Side by side

| | Windows-MCP | DeskUse | Source for Windows-MCP |
|---|---|---|---|
| License | MIT | MIT | README |
| Platforms | Windows 10 and 11 | Windows only; developed on Windows 11, Windows 10 untested | README |
| What you install | Python 3.14+ and `uv`; run with `uvx windows-mcp serve`. The README warns that the first start can take a minute or two while dependencies install. | One `.exe` from a GitHub release; the built-in tunnel uses a second bundled `.exe` | README "Installation" |
| Transports | stdio, SSE, Streamable HTTP | stdio, Streamable HTTP (no SSE stream) | README "Transport Options" |
| Remote sign-in | Bearer key, IP allow-list, TLS with your own certificate, OAuth 2.0 + PKCE with a client you set up in advance; dynamic registration disabled; redirect URIs must be loopback | OAuth 2.1 with dynamic client registration, PKCE and a 6-digit pairing code shown on the PC; OAuth scopes are not enforced and tokens are stored unencrypted | README "Security & Access Control" |
| Public HTTPS address | Not found (you bring your own network path) | Built in through a bundled Tailscale Funnel sidecar (needs a Tailscale account), or Cloudflare `cloudflared` | README |
| Reading the screen | UI Automation tree with element ids (`Snapshot`), optional screenshot (`use_vision`), a `Screenshot` tool, a DOM mode for browsers | UI Automation list of the foreground or target window (up to 120 elements) plus a screenshot; controls can also be named directly; text of a window (`read`) | README "MCP Tools" |
| Numbered marks on the screenshot | Unverified | Yes | README |
| OCR | Not found | Windows OCR when UI Automation finds few elements; installed languages only | README |
| Mouse and keyboard | Yes | Yes; tries UI Automation patterns first for element clicks and typing; can [work in a window behind yours](../guides/work-in-background.md) without mouse and keyboard, with limits | README |
| Shell and files | `PowerShell` and `FileSystem` tools | PowerShell and cmd sessions; file read, write, edit, list, search | README |
| Office documents | Not found | Reads Excel, Word, PDF and CSV; creates new `.xlsx` and `.docx` files (does not edit existing ones) | README |
| Browser | DOM mode through UI Automation for Chrome, Edge and Firefox; `Scrape` tool | Tabs, navigation and page text over the Chrome DevTools Protocol, only in a Chrome you started with a debugging port; plain HTTP scraping | README |
| Other tools | Registry, Notification, Process, Clipboard, multi-select and multi-edit | Clipboard, process list, window control | README |
| Number of tools | 21 tools listed; choose with `--tools` or `--exclude-tools` | 1 unified tool (`deskuse`) by default, 41 with `--full-tools`; groups can be switched off in config | README "Tool Selection" |
| Asking before acting | A consent dialog with a countdown before each new period of AI control: **Allow now** or **Deny**; an unanswered countdown starts control, and `0` turns the prompt off. Gate policies (`relaxed`, `balanced`, `strict`) decide which tools need desktop ownership. | Approval prompts for high-risk actions, **off by default**; on with `--strict-approvals`, denied after 60 seconds without an answer | README "Desktop control" |
| Rules that always deny | Tool allow and exclude lists; SSRF checks in `Scrape` | A pattern-based list of destructive commands and protected paths that cannot be removed by editing the policy file; not a sandbox | README |
| Taking control back | Moving the mouse or `Ctrl+Alt+Shift+Backspace` returns the desktop to you; the AI may take it again after 10 seconds without input (configurable) | Physical input during an AI input action ends the action; the AI goes on after 10 seconds without input (configurable) or when you press **Resume** on an on-screen pill, in the console or in the tray. After a second interruption within 30 seconds it waits for **Resume** | README "Desktop control" |
| Stop | Takeover hotkey or mouse movement; the README notes that a PowerShell command or app launch already running may continue after takeover | Emergency-stop hotkey <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>, plus buttons on the pill, and in the console and tray in HTTP mode; while another program owns the hotkey, it works only while the AI is at work | README |
| Sensitive data | Not found | Masks password-manager windows in screenshots; masks password fields in observations and, when UI Automation answers in time, in the screenshot after an action; refuses clicking a password field, typing into one the call targets, and typing with no target while one has the keyboard focus; scrubs known secret formats in text; other pixels are not scanned | README |
| Telemetry | Anonymous usage telemetry on by default; turn off with `ANONYMIZED_TELEMETRY=false`. The README says no personal information, tool arguments or outputs are collected. | No telemetry, crash reporting or update check of its own found in the source (audited 2026-12-03). The bundled Tailscale helper, whenever it runs, uploads Tailscale's own client logs to Tailscale; a start without `--stdio` or `--tunnel none` can launch it. | README "Telemetry" |
| Clients documented | Claude Desktop (including the Microsoft Store build), Claude Code (including WSL), Codex, Gemini CLI, Perplexity Desktop, Qwen Code, Autohand Code | Claude Code, Claude Desktop and claude.ai, Cursor, VS Code, Codex and ChatGPT desktop, Gemini CLI, Antigravity, Cline, the Gemini app; all derived from vendor docs, none tested end to end | README "Installation" |
| Where to get it | PyPI, the MCP Registry, Claude's connector directory | GitHub releases only | README; registry; connector page |
| Code signing | Not applicable (a Python package run by `uv`) | The `.exe` is not code-signed; SmartScreen warns | |
| Track record | Repository created 2025-05; first GitHub release 2025-06; 21 releases in all, latest v0.9.1 on 2026-12-02 | New project; first GitHub release 2.0.0 on 2026-12-07 | GitHub |

## Where Windows-MCP is stronger

- **Users and track record.** It is the established, widely used Windows MCP server. It has a Discord community, outside contributors and GitHub releases since 2025-06 (the repository itself was created in 2025-05). Its client instructions reflect real use, including workarounds such as startup timeouts for Codex and Claude Code. DeskUse documents more clients, but every one of its setups is derived from vendor documentation and untested, and it has no user base yet.
- **Distribution.** You can install it with `uvx windows-mcp`, find it in the MCP Registry and add it from Claude's connector directory. DeskUse is a manual download.
- **Edge cases handled and written down.** The README covers the Microsoft Store build of Claude Desktop, Claude Code under WSL, localized Start Menu names, UI Automation timeouts and per-process exclusions for apps that hang, Firefox through IAccessible2, display and DPI inventory, and the limits of dragging on XAML shell surfaces. A new project has not met most of these yet.
- **Translations.** The README exists in 10 languages, and its tool descriptions and on-screen prompts can follow the Windows display language. DeskUse's console, consent page and tray are in English, Simplified Chinese or Japanese (set with `--lang` or in `config.json`, otherwise taken from the Windows display language), and its documentation site is in the same three languages; its README exists in eight.
- **Consent before control.** A dialog appears before each new period of AI control. DeskUse shows no prompt at all by default.
- **HTTP defaults.** Its README says it sends no CORS headers by default and validates the Host header. DeskUse's OAuth token and registration endpoints send `Access-Control-Allow-Origin: *`.
- **Plain words about its limits.** The README says its takeover is "best-effort, not a security boundary", and that its gate policies concern "desktop interference, not permissions or data safety".

## Where DeskUse differs

Each point comes with its limit.

- **No runtime to install.** One native program; no Python, `uv` or Node.js. The built-in tunnel uses a second bundled program, and the binaries are not code-signed.
- **Numbered marks and OCR.** The screenshot carries a number on each element, and the server checks that element is still there before it clicks. OCR covers apps with little UI Automation data, but only in the languages installed for your Windows user.
- **Ready for hosted AI apps.** Streamable HTTP, an OAuth 2.1 server with client registration and a pairing code, and a bundled path to a public `*.ts.net` address. This is what the Gemini app's custom apps need. It needs a Tailscale account, the Gemini app limits who can add custom apps (see [the Gemini app page](../clients/gemini-app.md)), and no end-to-end test with any client has been recorded yet.
- **You see what it does.** A second pointer, lit screen edges and a pill show what the AI does on the desktop. Shell and file actions do not appear there.
- **Rules that always deny.** Formatting disks, writing under `C:\Windows` with the file tools and similar commands are refused in every mode. These are text-pattern checks, not a sandbox, and approval prompts for other high-risk actions are off by default. The [security model](../concepts/security-model.md) lists the defaults.
- **Documents without Office.** Reads Excel, Word, PDF and CSV; creates new `.xlsx` and `.docx` files. It does not edit existing documents.
- **One tool by default.** Clients see one `deskuse` tool, which keeps the tool list short. Clients that want one tool per action can use `--full-tools`.

## Choose Windows-MCP if

- you want an established, widely used project with a long track record and community support;
- you want to install from PyPI, the MCP Registry or Claude's connector directory;
- you use Claude Desktop from the Microsoft Store, Claude Code under WSL, Perplexity Desktop or Qwen Code, which its README documents;
- you want a consent prompt before the AI takes the desktop;
- you need SSE transport, an IP allow-list, Registry access or Windows toast notifications;
- Python and `uv` are already part of your setup.

## Choose DeskUse if

- you do not want to install Python or another runtime, and can accept an unsigned executable;
- you want numbered marks on screenshots and OCR for apps with little UI Automation data;
- you want a hosted AI app, such as the Gemini app (if your account is eligible) or claude.ai, to reach your PC over HTTPS with OAuth and a pairing code, without building the tunnel yourself;
- you want to read Excel, Word and PDF files, or create new `.xlsx` and `.docx` files, through the same server;
- you are willing to try a new project and report what works.

Whichever you choose, test it first on a PC or account you can afford to experiment with.

## Related pages

- [All comparisons](./index.md)
- [Built-in computer use vs an MCP server](./built-in-computer-use.md)
- [Cross-platform tools](./cross-platform-tools.md)
- [What is computer use on Windows?](../concepts/computer-use.md)
