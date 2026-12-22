---
title: "VS Code and GitHub Copilot: add a Windows computer-use MCP server"
description: "Configure DeskUse for GitHub Copilot in VS Code with mcp-config.json or .vscode/mcp.json, over stdio or HTTPS."
sidebar:
  label: VS Code with GitHub Copilot
  order: 40
---

To give GitHub Copilot in VS Code a Windows computer-use MCP server, run `C:\Tools\deskuse\deskuse.exe connect vscode` and start VS Code again.

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run VS Code with GitHub Copilot end to end against DeskUse yet.
- **Config format:** High confidence, taken from the vendor's documentation. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03 (the vendor's reference page is dated 2026-12-02)
- **Vendor documentation:** [MCP configuration reference](https://code.visualstudio.com/docs/agents/reference/mcp-configuration) and [Add and manage MCP servers](https://code.visualstudio.com/docs/copilot/customization/mcp-servers)
:::

VS Code now has two places for MCP servers. The **Copilot harness** reads `~/.copilot/mcp-config.json` with an `mcpServers` key; this is the one to use. The older **Local harness** reads `.vscode/mcp.json` and the profile `mcp.json` with a `servers` key; Microsoft has deprecated it and plans to remove it in February 2027.

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (stdio)

Run this, then start VS Code again:

```powershell
C:\Tools\deskuse\deskuse.exe connect vscode
```

It adds the entry shown under [By editing the file](#by-editing-the-file) to `~/.copilot/mcp-config.json`, the file of the Copilot harness, and leaves the rest of the file as it is. More about the command: [`connect`](../reference/cli.md#connect).

The next sections are ways to set it up by hand. You need only one of them.

### With the guided setup

1. Open the Command Palette (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>) and run **MCP: Add Server**.
2. Choose **Command (stdio)** and enter the command: `C:\Tools\deskuse\deskuse.exe serve --stdio`.
3. Enter the server ID `deskuse`.
4. Choose the **Global** scope and the **Copilot Global** destination.

You can also start from **Chat: Open Customizations**, select the Copilot harness, open **MCP Servers** and use **Add Server** (the plus control in the **User** group).

### By editing the file

Open or create `~/.copilot/mcp-config.json`, that is `%USERPROFILE%\.copilot\mcp-config.json` (or `mcp-config.json` in the folder named by `COPILOT_HOME`, if you set that variable). Add the entry inside `mcpServers`:

```json title="%USERPROFILE%\\.copilot\mcp-config.json"
{
  "mcpServers": {
    "deskuse": {
      "type": "stdio",
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"],
      "tools": ["*"]
    }
  }
}
```

`"tools": ["*"]` exposes every tool the server lists. By default that is the single `deskuse` tool.

### Workspace file (experimental)

A `.mcp.json` file at the workspace root takes the same `mcpServers` shape. VS Code marks it experimental and offers it in guided setup only when the setting `chat.mcp.workspaceRootConfig.enabled` is on.

### Legacy `.vscode/mcp.json`

If you still use the Local harness, the file uses a `servers` key:

```json title=".vscode/mcp.json"
{
  "servers": {
    "deskuse": {
      "type": "stdio",
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

The Copilot harness does not read this file directly; VS Code can forward eligible entries from it. `code --add-mcp` also writes this legacy format. Prefer `mcp-config.json` for new setups.

## Remote setup (HTTPS + OAuth)

You only need this if VS Code should reach DeskUse on another PC. On the same PC, use stdio.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. Add an HTTP entry. In guided setup choose **HTTP (HTTP or Server-Sent Events)** and enter the URL. In the file:

   ```json title="%USERPROFILE%\\.copilot\mcp-config.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "http",
         "url": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. When VS Code shows an **Authenticate** action, run it. A browser opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Unverified: VS Code's reference page does not say whether it uses Dynamic Client Registration, which is what DeskUse offers. If sign-in fails, the stdio setup above is the supported path today. The `oauthClientId` field is for servers with a pre-registered client and is not needed here.

## A safe first prompt

In Copilot Chat, start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

VS Code may ask you to trust the server before it starts and to approve tool calls; those prompts come from VS Code, not from DeskUse. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `"--full-tools"` after `"--stdio"` in the arguments. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Copilot and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).

## Problems

### The server does not start

1. Run **MCP: List Servers** and open the controls for `deskuse`. A disabled server does not start.
2. Check that every backslash in the path is doubled and the path is absolute.
3. Run the command yourself to see its error output: `C:\Tools\deskuse\deskuse.exe serve --stdio` (end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>).

### The server is in `.vscode/mcp.json` but Copilot does not use it

`.vscode/mcp.json` belongs to the deprecated Local harness. Move the entry to `~/.copilot/mcp-config.json`, under an `mcpServers` key instead of `servers`, and add `"tools": ["*"]` as in the example above.

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [Cursor](./cursor.md) · [Cline](./cline.md) · [Quick start](../start/quickstart.md)
