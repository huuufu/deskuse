---
title: "DeskUse vs agent-desktop, cua and clawdcursor"
description: "Cross-platform computer-use tools next to a Windows-only MCP server: approach, platforms, transports and safety design."
sidebar:
  label: vs cross-platform tools
  order: 40
---

agent-desktop, Cua Driver and clawdcursor give AI agents computer use on Windows, macOS and Linux, while DeskUse runs on Windows only; if you need more than one operating system, choose one of them.

:::note[Status of this comparison]
**Last checked: 2026-12-03.** Facts about each project come from its own README, linked below, and its GitHub releases page, read on that date. DeskUse facts come from its source code. "Not found" means we read the README and did not see it; it does not mean the feature is missing. "Unverified" means we could not tell.
:::

## The projects in their own words

**[agent-desktop](https://github.com/vercel-labs/agent-desktop)** (Vercel Labs, Apache-2.0). "Computer use for AI agents: see and operate desktop apps on macOS, Windows, and Linux through the OS accessibility tree." It returns the accessibility tree as JSON with a reference for each element, and the agent acts on those references. It ships as a CLI and a C library, and `agent-desktop mcp` serves its commands as MCP tools over stdio. On Windows it uses UI Automation and needs Windows 10 1809 or later.

**[Cua Driver](https://github.com/trycua/cua)** (Cua AI, Inc., MIT). Part of the cua repository, whose README now leads with Cua Spaces, a separate desktop app under a source-available licence. Cua Driver is described as a "Background computer-use driver for any agents. Speaks MCP over stdio". It offers a CLI, MCP and SDKs, installs on Windows with a PowerShell script, and says it can work without moving your pointer or taking focus "when the app and platform support it". This page compares Cua Driver only.

**[clawdcursor](https://github.com/AmrDab/clawdcursor)** (MIT). A "free, open-source (MIT) MCP server" that gives any MCP client six tools to use a real Windows, macOS or Linux computer. It reads the accessibility tree first, then OCR, and uses screenshots last, and after every action it reports whether the change was confirmed.

## Side by side

| | agent-desktop | Cua Driver | clawdcursor | DeskUse |
|---|---|---|---|---|
| Platforms | macOS 13+, Windows 10 1809+, Ubuntu 24.04+ | macOS, Windows, Linux | Windows 10/11, macOS 12+, Linux (X11 and Wayland) | Windows only |
| Install | `npm install -g agent-desktop` (includes native binaries) or native archives from releases; Homebrew on macOS and Linux | `irm https://cua.ai/driver/install.ps1 \| iex` on Windows | Claude Code plugin, `.mcpb` for Claude Desktop, or `npm i -g clawdcursor` (Node.js 20+) | One `.exe` from a GitHub release; the tunnel uses a second bundled `.exe` |
| MCP transport | stdio | stdio | stdio; HTTP on `127.0.0.1` with a bearer token | stdio; Streamable HTTP with OAuth for remote clients |
| How it reads the screen | Accessibility tree with element references; "without screenshots or pixel matching"; a `screenshot` command exists | Window state with tree and screenshot; `--text-only` mode for models that refuse images | Accessibility tree, then OCR, screenshots last; browser pages through its own Playwright-controlled browser | UI Automation list of the foreground or target window, screenshot with numbered marks |
| OCR | Not found | Optional perception extension (separately licensed, includes an AGPL-3.0 component) | `Windows.Media.Ocr` on Windows, Apple Vision, Tesseract | `Windows.Media.Ocr`, installed languages only |
| Acting without moving your pointer | Yes by default ("headless"); `--headed` allows physical input | When the app and platform support it | By name through the accessibility tree; by window message on Windows | UI Automation patterns first for element clicks and typing; real input otherwise, except [in the background](../guides/work-in-background.md) |
| Shell and files | Not found in its command list | Unverified for Cua Driver | Not in its tool list | Shell sessions, file tools, Excel / Word / PDF / CSV reading |
| Your signed-in browser | Unverified | Attaching to an existing logged-in Chromium profile needs an explicit `--grant existing-profile` | Its own browser profile through Playwright; your own browser is read through the accessibility tree | Tabs, navigation and page text over CDP, only in a Chrome you started with a debugging port |
| Asking before acting | Not found | Permission modes: `standard` (no prompts, the default), `bounded` (only tools in a reviewed manifest), `unrestricted` | No policy engine; one-time consent; optional confirm mode (`CLAWD_CONFIRM=1`) that waits before send, delete, pay or close | Approval prompts **off by default**; `--strict-approvals` turns them on for a list of high-risk actions |
| Rules that always deny | Not found | Unverified | A short list of keys that lock the machine or end the session; never types into AI-assistant windows; password values never read | A pattern-based list of destructive commands and protected paths; sensitive windows masked; password fields masked in observations and, when UI Automation answers in time, after actions; not a sandbox |
| Stop and yield | Not found | Unverified | Stop button and Pause on an on-screen pill; waits until you are idle for 1 second, then continues by itself | Emergency-stop hotkey; an on-screen pill with Resume and Stop while you are in control; console and tray (HTTP mode); lets go on your input and continues by itself after 10 seconds idle |
| Remote access for hosted AI apps | Not found | Not found for Cua Driver (the cua SDK's `cua host setup` makes a computer you own reachable through the cua.ai relay; the README does not describe it for hosted AI apps) | Not documented for hosted apps; its HTTP server binds to `127.0.0.1`, and the README suggests an SSH tunnel to reach it from another machine | Yes, through a bundled Tailscale Funnel sidecar or `cloudflared`; untested with hosted clients so far |
| GitHub releases | 52, latest v1.4.0 on 2026-12-01 | Released from the cua repository with its other packages | 57, latest v2.3.0 on 2026-11-20 | New project, first release on 2026-12-07 |

Sources: [agent-desktop README](https://github.com/vercel-labs/agent-desktop), [cua README](https://github.com/trycua/cua) and [Cua Driver README](https://github.com/trycua/cua/tree/main/libs/cua-driver), [clawdcursor README](https://github.com/AmrDab/clawdcursor), each project's releases page; all read 2026-12-03.

## Where they are stronger

- **Platforms.** All three run on macOS and Linux as well as Windows. DeskUse runs on Windows only; its screen reading, input and policy are built on Windows APIs.
- **Backing and pace.** agent-desktop is a Vercel Labs product, and cua comes from a company with a documentation site and benchmarks. agent-desktop and clawdcursor each have more than 50 GitHub releases. DeskUse is a new project; its first release was on 2026-12-07.
- **Working beside you.** agent-desktop acts through the accessibility tree without moving the pointer by default. clawdcursor waits while you use the computer and resumes by itself. By default, DeskUse brings the window it works with to the front and shares your mouse and keyboard when it falls back to real input; after you interrupt it, it waits 10 seconds. It [works in the background](../guides/work-in-background.md) when a call or a setting asks for it.
- **Writing about safety limits.** clawdcursor's README separates what it enforces from what it does not, and explains why it removed its policy gate in 2.0: "a click by coordinates went around it." The same class of limit applies to DeskUse's deny rules, which match text patterns and are not a sandbox.
- **Distribution.** npm, Homebrew, a Claude Code plugin and `.mcpb` extensions make these easier to install and update. clawdcursor is also listed in the MCP Registry.

## Where DeskUse differs

- **A remote endpoint with OAuth.** None of the three READMEs documents a way for hosted AI apps such as the Gemini app to connect to it over HTTPS. DeskUse has an OAuth 2.1 server with a pairing code and a bundled tunnel. OAuth scopes are not enforced, tokens are stored unencrypted, the tunnel needs a Tailscale account, and no hosted client has been tested end to end.
- **A policy file.** Which actions count as high risk, which apps may be launched and which paths are protected is written in a YAML file you can edit. Approval prompts are off by default, so the file mostly decides what is always denied.
- **Numbered marks on the screenshot.** The model can point at an element by number, and the server checks it is still the same element before acting.
- **Shell, files and documents in the same server.** Reading Excel, Word, PDF and CSV, and creating new `.xlsx` and `.docx` files. It does not edit existing documents.
- **No runtime to install.** A native Windows program, but not code-signed.

## Archived projects people still search for

These projects are archived on GitHub (read-only, no further updates) as of 2026-12-03. They are listed so you know their status, not as alternatives.

| Project | What it was | Status |
|---|---|---|
| [UI-TARS-desktop](https://github.com/bytedance/UI-TARS-desktop) | ByteDance's multimodal agent stack (Agent TARS and UI-TARS-desktop) | Archived on GitHub |
| [bytebot](https://github.com/bytebot-ai/bytebot) | A self-hosted desktop agent working in a containerized Linux desktop | Archived on GitHub |
| [MCPControl](https://github.com/claude-did-this/MCPControl) | An MCP server for Windows automation | Archived; its README says it was archived in November 2026 and is no longer maintained |

## Choose one of the cross-platform tools if

- you need macOS or Linux, now or later;
- you want acting by accessibility name with little or no use of the real pointer (agent-desktop, clawdcursor);
- you want a tool with an established release history and a team or company behind it;
- your AI client runs on the same computer, so stdio is all you need.

## Choose DeskUse if

- you only need Windows;
- a hosted AI app has to reach your PC over HTTPS with OAuth;
- you want numbered marks, a policy file you can edit, and document tools in one Windows program;
- you can accept a new project whose client setups are not yet tested end to end.

## Related pages

- [All comparisons](./index.md)
- [DeskUse vs Windows-MCP](./windows-mcp.md)
- [DeskUse vs Desktop Commander](./desktop-commander.md)
- [What is computer use on Windows?](../concepts/computer-use.md)
