---
title: "Cline MCP setup for Windows desktop control"
description: "Add DeskUse to Cline through cline_mcp_settings.json. Use type streamableHttp for the remote endpoint."
sidebar:
  label: Cline
  order: 90
---

To let Cline control your Windows desktop, run `C:\Tools\deskuse\deskuse.exe connect cline` and start Cline again.

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Cline end to end against DeskUse yet.
- **Config format:** Medium-high confidence, taken from the vendor's documentation. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [Configuring MCP servers](https://docs.cline.bot/mcp/configuring-mcp-servers)
:::

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (stdio)

Run this, then start Cline again:

```powershell
C:\Tools\deskuse\deskuse.exe connect cline
```

It adds the entry shown below to `~/.cline/data/settings/cline_mcp_settings.json`, or to the file that `CLINE_MCP_SETTINGS_PATH` names, and leaves the rest of the file as it is. If the server does not appear in the editor extension, set it up by hand. More about the command: [`connect`](../reference/cli.md#connect).

### By hand

1. Open `cline_mcp_settings.json`:
   - **In the editor extension:** in the Cline panel, select the MCP servers icon in the top toolbar, open the **Configure** tab and click **Configure MCP Servers**.
   - **Cline CLI:** the file is `~/.cline/data/settings/cline_mcp_settings.json`, unless the `CLINE_MCP_SETTINGS_PATH` environment variable names another path.
2. Add the entry inside `mcpServers`:

   ```json title="cline_mcp_settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"],
         "disabled": false,
         "autoApprove": []
       }
     }
   }
   ```

3. Save the file. The server appears in Cline's MCP servers list.

**Leave `autoApprove` empty at first.** Every name you add there runs without Cline asking you. DeskUse's own approvals are off by default, so with the single `deskuse` tool in `autoApprove` nothing would ask you before a click, a shell command or a file change.

## Remote setup (HTTPS + OAuth)

You only need this if Cline should reach DeskUse on another PC. On the same PC, use stdio.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. Add a remote entry with `"type": "streamableHttp"`:

   ```json title="cline_mcp_settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "streamableHttp",
         "url": "https://<name>.<tailnet>.ts.net/mcp",
         "disabled": false,
         "autoApprove": []
       }
     }
   }
   ```

   Do not leave out `type`. Without it Cline uses the legacy SSE transport, which DeskUse does not offer (it answers `405 Method Not Allowed` to the request that opens an SSE stream). In the editor's **Remote Servers** tab, choose **Streamable HTTP** as the transport type.

3. Sign in. Cline documents OAuth only for the CLI: run `cline mcp` and use **Authorize OAuth** for the server. A browser opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Unverified: how the editor extension signs in to an OAuth server is not described on the vendor's page, and the remote path has not been tried with DeskUse.

## A safe first prompt

Start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

With `autoApprove` empty, Cline asks before each tool call. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `"--full-tools"` after `"--stdio"` in the arguments. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Cline and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).

## Problems

### The server does not start or does not respond

1. Check that every backslash in the path is doubled and the path is absolute.
2. Use **Restart** for unresponsive servers in Cline's MCP settings.
3. Run the command yourself to see its error output: `C:\Tools\deskuse\deskuse.exe serve --stdio` (end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>).

### Tool calls time out

Cline lets you set request timeouts in its MCP settings; the vendor page does not give the field name or default. A long shell command can exceed a short timeout.

### The remote server never connects

Check that the entry has `"type": "streamableHttp"`. Without it Cline tries SSE.

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [VS Code with GitHub Copilot](./vscode-copilot.md) · [Cursor](./cursor.md) · [Quick start](../start/quickstart.md)
