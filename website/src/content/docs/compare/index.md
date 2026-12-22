---
title: "Computer-use tools for Windows compared"
description: A dated feature table of DeskUse next to Windows-MCP, clawdcursor, Desktop Commander, agent-desktop and the computer use built into AI apps.
sidebar:
  label: Overview
  order: 0
---

For computer use on Windows, Windows-MCP is the established open-source MCP server, clawdcursor, agent-desktop and Cua Driver also cover macOS and Linux, and Claude Desktop and the ChatGPT desktop app have it built in; DeskUse is a new Windows-only alternative for people who want one native program for several AI clients, including hosted apps that connect over HTTPS.

## How to read this page

- **Last checked: 2026-12-03.** Every fact about another project comes from its own README or vendor page as read on that date, linked in the sources below the table. Projects change quickly; the linked page is the authority.
- **DeskUse's column** comes from its source code, including its limits.
- **"Not found"** means we read the project's README and did not see the feature. It does not mean the feature is missing.
- **"Unverified"** means we could not tell.
- Corrections from maintainers are welcome as an issue. We update the table and the date.

## Open-source computer-use MCP servers for Windows

| | DeskUse | [Windows-MCP](https://github.com/CursorTouch/Windows-MCP) | [clawdcursor](https://github.com/AmrDab/clawdcursor) | [Desktop Commander](https://github.com/wonderwhy-er/DesktopCommanderMCP) | [agent-desktop](https://github.com/vercel-labs/agent-desktop) |
|---|---|---|---|---|---|
| Platforms | Windows only | Windows 10 and 11 | Windows, macOS, Linux | Windows, macOS, Linux | macOS, Windows, Linux |
| Runtime to install | None: a native `.exe`; the built-in tunnel uses a second bundled `.exe` | Python 3.14+ and `uv` | Node.js 20+, or a `.mcpb` extension for Claude Desktop | Node.js, or Docker | An npm package with native binaries, or native archives from releases |
| Mouse and keyboard | Yes | Yes | Yes | Not found | Yes |
| Reads the UI Automation (accessibility) tree | Yes, foreground or target window, up to 120 elements; also acts by element name | Yes | Yes | Not found | Yes |
| Numbered marks on the screenshot | Yes | Unverified | Not found (acts by element name) | Not found | Not found (element references in JSON) |
| Offline OCR | Yes, Windows OCR, installed languages only | Not found | Yes | Not found | Not found |
| Shell | Yes | `PowerShell` tool | Not in its tool list | Yes | Not in its command list |
| Files | Read, write, edit, list, search | `FileSystem` tool | Not in its tool list | Yes | Not in its command list |
| Excel / Word / PDF without Office | Reads all three; creates new `.xlsx` and `.docx`; no editing of existing files | Not found | Not found | Reads, writes and edits Excel and Word; reads, creates and modifies PDF | Not found |
| Signed-in browser | Tabs, navigation, page text over CDP, in a Chrome you started with a debugging port | DOM mode through UI Automation | Its own Chrome or Edge profile through Playwright; your own browser through the accessibility tree | Not found | Unverified |
| Remote transport | Streamable HTTP | stdio, SSE, Streamable HTTP | HTTP on `127.0.0.1` with a bearer token | Through its hosted Remote MCP service | stdio |
| OAuth for remote clients | OAuth 2.1, client registration, PKCE, pairing code; scopes not enforced | OAuth 2.0 + PKCE; registration disabled, clients set up in advance | Not found | Through the hosted service | Not found |
| Public HTTPS address built in | Yes, through a bundled Tailscale Funnel sidecar; a Tailscale account is needed | Not found | Not found | A hosted relay | Not found |
| Asking before risky actions | **Off by default**; `--strict-approvals` turns on prompts for a list of high-risk actions (HTTP mode only) | A consent countdown before each period of AI control; an unanswered countdown starts control | No policy engine; one-time consent; opt-in confirm mode before send, delete, pay or close | Not found | Not found |
| Rules that always deny | A pattern-based list of destructive commands and protected paths; not a sandbox | Tool allow and exclude lists | A few keys that lock the machine or end the session; no typing into AI-assistant windows | A command blocklist and allowed directories; its README says both can be bypassed | Not found |
| Stop control | Emergency-stop hotkey; buttons on an on-screen pill while you are in control; Console and tray buttons in HTTP mode | Takeover hotkey or mouse movement | Stop button and pause on an on-screen pill; `clawdcursor stop` | Not found | Not found |
| When you use the mouse or keyboard | Ends the AI's input action; the AI goes on after 10 seconds idle (configurable), or when you press **Resume** | Returns the desktop to you; the AI may take it again after 10 seconds idle | On Windows and macOS, waits until you are idle for 1 second, then continues | Not applicable (no GUI control found) | Not found; acts without physical input by default |
| Sensitive data | Masks password-manager windows; masks password fields in observations and, when UI Automation answers in time, in the screenshot after an action; scrubs known secret formats in text; pixels not scanned | Not found | Never returns password field values | Not found | Its README warns that outputs can contain private desktop content |
| Telemetry | None of its own found in the source (2026-12-03); the bundled Tailscale helper, whenever it runs, uploads Tailscale's client logs | Anonymous usage data, on by default, opt-out | Anonymous error reports, on by default, opt-out | Pseudonymous, opt-out | Not found |
| Code-signed Windows binary | **No** | Not applicable (Python package) | Not applicable (npm package) | Not applicable (npm package) | Unverified |
| In the MCP Registry | No | Yes | Yes | Yes | Not found by search |
| Track record | New project, no release history | 21 releases since 2025-06; listed in Claude's connector directory | 57 releases since 2026-04 | 46 releases since 2025-03 | 52 releases; a Vercel Labs product |

Sources, all read 2026-12-03: each project's README and releases page at the linked repository; the [MCP Registry](https://registry.modelcontextprotocol.io/) search API; the [Windows-MCP connector page](https://claude.com/connectors/windows-mcp). DeskUse: its source code, version 2.2.0.

## Computer use built into AI apps

| | Claude Desktop | ChatGPT desktop app (Codex) | Gemini app |
|---|---|---|---|
| Windows | Yes | Yes, in the foreground only | No; Mac only |
| Who can use it | Pro, Max and Ultra; Team and Enterprise in beta | ChatGPT Work and Codex, in supported regions | US, 18+, personal accounts, Google AI Plus, Pro or Ultra |
| Permission model | Asks per application; app blocklist | Asks per app; "Always allow" option | You choose which apps |
| Source | [Anthropic help](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer) | [OpenAI docs](https://learn.chatgpt.com/docs/computer-use) | [Gemini release notes](https://gemini.google/release-notes/) |

These work only inside their own app. [Built-in computer use vs an MCP server](./built-in-computer-use.md) compares them in detail.

## Where the others are stronger

- **Windows-MCP** is the established, widely used Windows server: a much larger user base, a listing in Claude's connector directory, packages on PyPI and in the MCP Registry, a README in 10 languages, a consent dialog, SSE transport, and many edge cases handled and documented.
- **clawdcursor, Desktop Commander, agent-desktop and Cua Driver** run on macOS and Linux as well. DeskUse runs on Windows only.
- **Desktop Commander** edits existing Excel and Word files and modifies PDFs, offers a hosted remote option and a Docker container, and has been in use since 2024. DeskUse only creates new, simple documents.
- **clawdcursor** waits while you use the computer and continues on its own, has an opt-in confirm mode, and says plainly why it removed its policy gate: "a click by coordinates went around it." DeskUse's deny rules are text patterns with the same class of limit.
- **agent-desktop** acts through the accessibility tree without moving the pointer by default, and comes from Vercel Labs with a steady release history.
- **Built-in computer use** in Claude Desktop and the ChatGPT desktop app is first-party, needs no setup, asks per application, and is supported by the vendor.
- **Distribution.** Every project in the table can be installed through a package manager, a registry or a directory. DeskUse is a manual download of an unsigned binary.

## Which tool for which need

- **You want the established, widely used Windows MCP server:** [Windows-MCP](./windows-mcp.md).
- **You need macOS or Linux:** [agent-desktop, Cua Driver or clawdcursor](./cross-platform-tools.md).
- **You only need a terminal, files and Office documents:** [Desktop Commander](./desktop-commander.md).
- **You use only Claude Desktop or the ChatGPT desktop app:** try its [built-in computer use](./built-in-computer-use.md) first.
- **You want the Gemini app to reach your PC for files and commands only:** see [Gemini app bridges](./gemini-app-bridges.md).
- **You want one native Windows program for several AI clients, with numbered marks, OCR, document tools and an HTTPS endpoint for hosted apps:** DeskUse. Read the [security model](../concepts/security-model.md) first: approval prompts are off by default, the binary is unsigned, and while the full local OAuth 2.1 + `/mcp` + desktop flow was verified on Windows 11 on 2026-12-07, hosted third-party clients have not been tested end to end yet.

## Detailed comparisons

- [DeskUse vs Windows-MCP](./windows-mcp.md)
- [Built-in computer use (Claude, Codex, Gemini) vs an MCP server](./built-in-computer-use.md)
- [DeskUse vs Desktop Commander](./desktop-commander.md)
- [DeskUse vs agent-desktop, cua and clawdcursor](./cross-platform-tools.md)
- [Gemini app to local PC bridges compared](./gemini-app-bridges.md)
- [What is computer use on Windows?](../concepts/computer-use.md)
