---
title: "Gemini CLI MCP setup for Windows desktop control"
description: "Add DeskUse to Gemini CLI through settings.json, over stdio or httpUrl. Notes on the move to Antigravity CLI."
sidebar:
  label: Gemini CLI
  order: 70
---

To let Gemini CLI control your Windows desktop, run `C:\Tools\deskuse\deskuse.exe connect gemini-cli` and start Gemini CLI again.

:::caution[Gemini CLI and Antigravity CLI]
Gemini CLI's own documentation says: "Unpaid tier and Google One users: Gemini CLI was replaced by Antigravity CLI on June 18th, 2026." If that applies to you, use the [Antigravity](./antigravity.md) page instead. Antigravity uses a different file and different keys.
:::

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Gemini CLI end to end against DeskUse yet.
- **Config format:** High confidence for the `settings.json` form, taken from the vendor's documentation (page last updated 2026-10-06). Low confidence for a `gemini mcp add` one-liner with stdio, which this page does not use. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [MCP servers with Gemini CLI](https://geminicli.com/docs/tools/mcp-server/)
:::

DeskUse is an independent project and is not affiliated with Google.

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (stdio)

Run this, then start Gemini CLI again:

```powershell
C:\Tools\deskuse\deskuse.exe connect gemini-cli
```

It adds the entry shown below to `~/.gemini/settings.json`, for every project, and leaves the rest of the file as it is. Then type `/mcp` in Gemini CLI: it shows the server and its status. A `settings.json` with comments in it is not changed; add the entry by hand then. More about the command: [`connect`](../reference/cli.md#connect).

### By hand

1. Open or create `~/.gemini/settings.json`, that is `%USERPROFILE%\.gemini\settings.json`, for every project. For one project only, use `.gemini\settings.json` in the project folder.
2. Add the entry. If the file already has settings or an `mcpServers` object, add `deskuse` inside it; do not replace the file.

   ```json title="%USERPROFILE%\\.gemini\settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. Start Gemini CLI in your project folder and type `/mcp`. It shows each server's status and tools. `gemini mcp list` shows the same from the shell.

**Why not `gemini mcp add`?** Its documented form is `gemini mcp add [options] <name> <commandOrUrl> [args...]`, and the page does not document a `--` separator. Gemini CLI might read `--stdio` as one of its own options. Use the JSON above until someone confirms the one-liner.

### "Disconnected" in an untrusted folder

Gemini CLI tests and connects stdio servers only when the current folder is trusted. In an untrusted folder `deskuse` shows as Disconnected. Run `gemini trust` in that folder, or start Gemini CLI from a folder you have trusted.

## Remote setup (HTTPS + OAuth)

You only need this if Gemini CLI should reach DeskUse on another PC. On the same PC, use stdio.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. Add the server with `httpUrl`. Gemini CLI uses `httpUrl` for Streamable HTTP; `url` would select the older SSE transport, which DeskUse does not offer.

   ```json title="%USERPROFILE%\\.gemini\settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "httpUrl": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

   Or from the shell: `gemini mcp add -s user -t http deskuse https://<name>.<tailnet>.ts.net/mcp`. In both forms, replace the URL with your own MCP URL.

3. Start Gemini CLI. When the server answers with 401, Gemini CLI discovers the sign-in settings and registers itself (Dynamic Client Registration). You can also run `/mcp auth deskuse`.

4. A browser opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Gemini CLI's callback is `http://localhost:<random-port>/oauth/callback`; the server accepts `http://` callbacks on loopback addresses. Tokens are stored in `~/.gemini/mcp-oauth-tokens.json`. Derived from the vendor's page and the server code; not run end to end.

## A safe first prompt

Start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Gemini CLI asks you to confirm tool calls unless you set `"trust": true` on the server. Leave `trust` off while you learn the tool: with DeskUse's approvals off by default, Gemini CLI's confirmation is the only one you get. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `"--full-tools"` after `"--stdio"` in the arguments. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Gemini CLI and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).
- Gemini CLI's request timeout defaults to 10 minutes (`"timeout": 600000`, in milliseconds).

## Problems

### `deskuse` shows as Disconnected

1. If you are in an untrusted folder, run `gemini trust` (see above).
2. Check that every backslash in the path is doubled and the path is absolute.
3. Run the command yourself to see its error output: `C:\Tools\deskuse\deskuse.exe serve --stdio` (end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>).

### The remote server does not connect

Check that the entry uses `httpUrl`, not `url`: `url` selects the older SSE transport, which DeskUse does not offer. Then run `/mcp auth deskuse` to sign in.

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [Antigravity](./antigravity.md) · [Gemini app](./gemini-app.md) · [Quick start](../start/quickstart.md)
