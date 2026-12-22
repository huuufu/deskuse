---
title: "Gemini app to local PC bridges compared"
description: gemini-local-bridge, WebAI2PC and similar projects connect the Gemini app to a PC for files and commands. DeskUse adds desktop GUI control.
sidebar:
  label: Gemini app bridges
  order: 50
---

gemini-local-bridge, WebAI2PC and gemination connect the Gemini app to a local PC so it can work with files and run commands; DeskUse does that too and adds control of the Windows desktop itself (screen, mouse and keyboard), but it is Windows only and stores its secrets less carefully than some of them.

:::note[Status of this comparison]
**Last checked: 2026-12-03.** Facts about each project come from its own README and GitHub releases page, linked below, read on that date. All three are young projects created in November 2026 and change quickly. DeskUse facts come from its source code. "Not found" means we read the README and did not see it; it does not mean the feature is missing.
:::

## What this group of projects does

The Gemini app can call your own MCP server as a **custom app**, by its HTTPS address. A small group of open-source projects uses that to give Gemini access to a PC: a local server, a tunnel that gives it a public HTTPS address, and an OAuth sign-in so only you can connect. They differ in what the server lets Gemini do.

- **[gemini-local-bridge](https://github.com/Abinanthan-CG/gemini-local-bridge)**: "A local-first, security-hardened Rust + Tauri v2 desktop & system-tray MCP server that connects the Google Gemini App directly to your Windows PC over Tailscale Funnel". 16 tools for a workspace folder, downloads, image previews, allow-listed commands and Google Drive sync.
- **[WebAI2PC](https://github.com/cosmosomo/WebAI2PC)**: a "self-hosted remote MCP gateway connecting Gemini and ChatGPT to your local Windows, macOS, or Linux PC", with 16 workspace tools including shell, Python and Office edits, and several tunnel options.
- **[gemination](https://github.com/remorser58/gemination)**: a Korean-language project that connects Gemini on the web to a local PC on macOS, Windows or Linux for files, search, Git, shell commands and background processes, with a choice of tunnel in its own UI.
- **DeskUse**: a Windows computer-use MCP server. Besides files, shell and documents, it sees the screen and operates applications.

## Side by side

| | gemini-local-bridge | WebAI2PC | gemination | DeskUse |
|---|---|---|---|---|
| Platforms | Windows 10/11 x64 | Windows 10/11, macOS, Linux | macOS, Windows, Linux | Windows only |
| Install | Build from source (Rust, Visual Studio Build Tools, WebView2); no GitHub releases | Release zip; the Windows zip bundles Python 3.12; 1 release (v1.2.2) | From source with Bun 1.4+; 1 release (v0.2.0) | One `.exe` from a GitHub release, not code-signed |
| Screen, mouse and keyboard | Not in its tool list | Not found | Not found | Yes: UI Automation, numbered marks, OCR, click, type, shortcuts |
| Files | Inside a workspace folder; access outside it needs your approval | Inside the folders you authorize | Inside a workspace root | Anywhere your account can reach; `allowed_roots` can limit writes; some system and own paths always denied |
| Commands | Allow-listed programs only (`git`, `node`, `python` and a few more), no shell, in Job Objects | Shell and Python without a window | Shell commands and background processes | PowerShell and cmd sessions in Job Objects; a list of destructive commands always denied |
| Office documents | Not in its tool list | Edits `.docx` and `.xlsx` in place; reads PDF and PPTX | Not found | Reads Excel, Word, PDF, CSV; creates new `.xlsx` and `.docx` |
| Tunnel | Tailscale Funnel, installed and turned on by you | OpenSSH to `srv.us`, Cloudflare (quick tunnel, Workers, named tunnel), or your own server | Tailscale Funnel, Cloudflare Quick Tunnel or your own HTTPS URL, chosen in its UI | Bundled Tailscale Funnel sidecar (a Tailscale account is needed), an already running Tailscale client, or `cloudflared` |
| Sign-in | OAuth 2.1, PKCE, dynamic registration; registration and authorization lock after pairing and reopen for 5 minutes on request | OAuth 2.1, PKCE, RFC 8707 audience isolation; its README says registration accepts redirect URIs only from Google Gemini and ChatGPT domains | OAuth 2.1, PKCE, dynamic registration, RFC 8707 | OAuth 2.1, PKCE, dynamic registration open to anyone who can reach the URL (rate-limited); OAuth scopes not enforced |
| Proof that it is you | 6-digit PIN, stored only as an Argon2id hash; 15-minute lockout after 5 failures | A consent code on the PC (its README describes 4-digit and 6-digit TOTP variants) | A one-time owner approval code, stored as a hash | 6-digit pairing code shown on the PC, valid 10 minutes, single use, rate-limited with growing lockouts |
| Secrets on disk | Encrypted with Windows DPAPI | Tokens stored as SHA-256 digests | Not checked | Tokens and secrets in plain text in the data folder |
| Approvals | Approvals tab and a PIN-protected mobile page for access outside the workspace | Per-folder L1 to L4 levels, per-session folder locks, undo snapshots and a trash folder | Read-only preset; JSONL audit log | Approval prompts for high-risk actions **off by default** (`--strict-approvals`) |
| Other clients | Not documented | ChatGPT on the web (read-only tools on Plus and Pro), local stdio clients | Local stdio clients | Local stdio clients; ChatGPT desktop and claude.ai over HTTPS (untested) |
| Source | [README](https://github.com/Abinanthan-CG/gemini-local-bridge) | [README](https://github.com/cosmosomo/WebAI2PC), [releases](https://github.com/cosmosomo/WebAI2PC/releases) | [README](https://github.com/remorser58/gemination), [releases](https://github.com/remorser58/gemination/releases) | source code |

## Where they are stronger

- **Secrets and registration.** gemini-local-bridge encrypts its secrets with DPAPI, stores the PIN only as a hash, and locks client registration once Gemini has paired. WebAI2PC stores tokens only as digests. DeskUse stores tokens in plain text and keeps registration open, within limits: 20 registrations a minute in total, and a table of 256 clients in which a new registration can push out only clients that never finished pairing.
- **Confinement.** All three scope file access to a workspace folder. gemini-local-bridge asks before the AI goes outside it and runs only allow-listed programs, with no shell. DeskUse acts with your account's full rights by default.
- **Tunnel choices.** WebAI2PC and gemination offer tunnels that need no account (OpenSSH to `srv.us`, Cloudflare Quick Tunnel) next to fixed addresses. DeskUse's default needs a Tailscale account; its Cloudflare quick option needs `cloudflared` installed and changes the address on every start.
- **Office edits.** WebAI2PC edits existing Word and Excel files in place. DeskUse only creates new files.
- **Platforms.** WebAI2PC and gemination run on macOS and Linux too.
- **ChatGPT.** WebAI2PC documents ChatGPT on the web, including which plans get read-only tools.
- **Testing against a live endpoint.** gemini-local-bridge ships a 31-check verification script that runs against your public Funnel address, including OAuth and pairing. DeskUse has automated tests in its repository, but no recorded end-to-end run with the Gemini app.

## Where DeskUse differs

- **It controls the desktop.** Screenshots with numbered marks, the UI Automation tree, offline OCR, and mouse and keyboard input, so Gemini can operate Windows applications, not only files and commands. No other project in this group lists that in its README.
- **A tunnel in the box.** The Tailscale Funnel sidecar ships with the release, so you do not install the Tailscale client. You still need a Tailscale account, a one-time sign-in and Funnel enabled.
- **Rules that always deny, and an emergency stop.** Destructive commands and protected paths are refused in every mode, and <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> makes the server refuse every action except a status check (if another program has taken that hotkey, only while the AI is at work). The rules are text patterns, not a sandbox.

## Open questions that affect every bridge

- **Who can use the Gemini app's custom apps.** Google limits the feature by country, age, account type and language. It applies to every project on this page. The [Gemini app page](../clients/gemini-app.md) has the current conditions.
- **Images.** gemini-local-bridge's README says the Gemini app "currently strips binary MCP image blocks (passing only text metadata to the model)", and works around it with small JPEGs sent as base64 text. We have not verified this. If it is true, Gemini sees DeskUse's element list and OCR text but not its screenshots.
- **Refresh tokens.** gemini-local-bridge does not rotate refresh tokens: its README lists "non-rotating refresh tokens" among the things its verification script checks. DeskUse issues a new refresh token on every refresh. Whether that affects the Gemini app's custom-app connection has not been tested; see [remote authentication](../concepts/remote-auth.md).

## Which to choose

Choose one of the file-and-command bridges if:

- Gemini only needs to work with files, code and commands;
- you want the AI confined to a workspace folder by default;
- you want encrypted secrets (gemini-local-bridge) or tunnels without an account (WebAI2PC, gemination);
- you are on macOS or Linux (WebAI2PC, gemination).

Choose DeskUse if:

- Gemini has to operate Windows applications through their screens;
- you also want to use the same server from local coding agents over stdio;
- you accept that it is Windows only, stores tokens in plain text, and runs high-risk actions without asking unless you start it with `--strict-approvals`.

## Related pages

- [All comparisons](./index.md)
- [Use the Gemini app to control your Windows PC](../clients/gemini-app.md)
- [Remote access with Tailscale Funnel](../guides/remote-access.md)
- [Built-in computer use vs an MCP server](./built-in-computer-use.md)
