---
title: "Cursor MCP setup for Windows desktop control"
description: "Add DeskUse to Cursor's mcp.json so the agent can see and operate Windows apps. Local stdio and remote HTTPS configuration."
sidebar:
  label: Cursor (Grok Build)
  order: 30
---

To let Cursor operate Windows apps, run `C:\Tools\deskuse\deskuse.exe connect cursor` and start Cursor again.

:::caution[Cursor is now documented as "Grok Build"]
Cursor's MCP documentation now redirects to `docs.grok.com` and calls the product "Grok Build". The configuration files still use the `.cursor` folder and the `mcp.json` name. Product names, menus and paths may change again; check the vendor page below if something does not match.
:::

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Cursor (Grok Build) end to end against DeskUse yet.
- **Config format:** Medium confidence, taken from the vendor's documentation; the product is being renamed. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [Grok Build: MCP](https://docs.grok.com/build/agents-window/mcp)
:::

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (stdio)

Run this, then start Cursor again:

```powershell
C:\Tools\deskuse\deskuse.exe connect cursor
```

It adds the entry shown below to `~/.cursor/mcp.json`, for every project, and leaves the rest of the file as it is. Then open **Customize** in the sidebar and make sure that the toggle of `deskuse` is on. More about the command: [`connect`](../reference/cli.md#connect).

### By hand

1. Open or create the configuration file:
   - for every project: `~/.cursor/mcp.json`, that is `%USERPROFILE%\.cursor\mcp.json`;
   - for one project only: `.cursor\mcp.json` in the project folder.
2. Add the `deskuse` entry. If the file already has an `mcpServers` object, add the entry inside it.

   ```json title="%USERPROFILE%\\.cursor\mcp.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "stdio",
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

   The vendor's field table lists `"type": "stdio"` as required, so keep it. `command` must be on your `PATH` or a full path.

3. Open **Customize** in the sidebar, find `deskuse` and make sure its toggle is on. Disabled servers do not load.

Cloud agents do not read `~/.cursor/mcp.json`; this setup is for the editor and the terminal app on your PC.

There is no one-click install link for DeskUse. Such a link would have to carry the absolute path to the program, which is different on every PC; `connect` writes the right one.

## Remote setup (HTTPS + OAuth)

You only need this if Cursor should reach DeskUse on another PC. On the same PC, use stdio.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. Add a remote entry:

   ```json title="%USERPROFILE%\\.cursor\mcp.json"
   {
     "mcpServers": {
       "deskuse": {
         "url": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. When Cursor starts the sign-in, a browser opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Cursor registers itself with Dynamic Client Registration as a public client and uses PKCE. Its desktop callback is `http://localhost:8787/callback`; the server accepts `http://` callbacks on loopback addresses. Derived from the vendor's page and the server code; not run end to end.

## A safe first prompt

Start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Cursor asks for approval before it uses an MCP tool, by default. The agent should call the `deskuse` tool with an observe or list-windows action. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `"--full-tools"` after `"--stdio"` in the arguments. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Cursor and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).
- Cursor attaches images from tool results to the chat; whether the model looks at them depends on the model you picked.

## Problems

### Where to read the logs

Open the Output panel with <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>U</kbd> and choose **MCP Logs** from the drop-down. It shows the server starting, each tool call and errors.

### Cursor MCP timeout or "failed" tool call

The vendor documents no timeout value or setting for MCP calls. Check, in order:

1. **The server did not start.** Read **MCP Logs**. Run the command yourself to see its output: `C:\Tools\deskuse\deskuse.exe serve --stdio` (end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>). A wrong path or single backslashes in `mcp.json` are the usual cause.
2. **The action waited.** A long shell command or a long `wait` can run for a while. Ask the agent to use shorter steps.
3. **The AI was stopped.** After an emergency stop, every action is refused until you press **Resume** in the pill at the top of the screen. After you used the mouse or keyboard during an action, control also returns by itself when you have been idle for 10 seconds. See [Limits of stdio mode](./index.md#limits-of-stdio-mode).

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [VS Code with GitHub Copilot](./vscode-copilot.md) · [Claude Code](./claude-code.md) · [Quick start](../start/quickstart.md)
