---
title: "Claude Desktop and claude.ai: computer use on Windows"
description: "Connect DeskUse to Claude Desktop through claude_desktop_config.json, or to claude.ai as a custom connector over HTTPS with OAuth."
sidebar:
  label: Claude Desktop and claude.ai
  order: 20
---

To let Claude Desktop operate your Windows PC, run `C:\Tools\deskuse\deskuse.exe connect claude-desktop` and restart the app; to use it from claude.ai, add your DeskUse HTTPS address as a custom connector.

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Claude Desktop or claude.ai end to end against DeskUse yet.
- **Config format:** High confidence, taken from the vendor's documentation. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers) (Claude Desktop) and [Add a connector that isn't in the directory](https://claude.com/docs/connectors/custom/remote-mcp) (claude.ai)
:::

| You use | Connection | Section |
| --- | --- | --- |
| Claude Desktop on the same Windows PC | Local (stdio) | [Local setup](#local-setup-claude-desktop) |
| claude.ai in a browser, or Claude Desktop with a server on another PC | Remote custom connector | [Remote setup](#remote-setup-claudeai-custom-connector) |

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (Claude Desktop)

Run this, then quit Claude Desktop completely and start it again (step 3 below):

```powershell
C:\Tools\deskuse\deskuse.exe connect claude-desktop
```

It adds the entry of step 2 to `%APPDATA%\Claude\claude_desktop_config.json` and leaves the rest of the file as it is. Step 4 shows how to check that the server is there. When the app comes from a package (MSIX, as from the Microsoft Store) and has a copy of this file of its own, the entry goes there. More about the command: [`connect`](../reference/cli.md#connect).

### By hand

1. In Claude Desktop, open **Settings** from the app menu (not the account settings inside a chat), select **Developer**, then **Edit Config**. This opens or creates `%APPDATA%\Claude\claude_desktop_config.json`.
2. Add the `deskuse` entry. If the file already has an `mcpServers` object, add the entry inside it instead of replacing the file.

   ```json title="%APPDATA%\Claude\claude_desktop_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. Save the file and quit Claude Desktop completely (closing the window may leave it running; if it has an icon in the notification area, quit it from there), then start it again. It reads the file only at startup.
4. In a chat, open the **Add files, connectors, and more** menu at the bottom left of the message box, point to **Connectors** and choose **Manage connectors**. `deskuse` should be listed with its tool.

Claude Desktop writes MCP logs to `%APPDATA%\Claude\logs`: `mcp.log` for connection problems, and `mcp-server-deskuse.log` for the server's own output. To print them in PowerShell:

```powershell
type "$env:AppData\Claude\logs\mcp*.log"
```

:::caution[Microsoft Store and MSIX installs]
Community reports from 2026 say that Claude Desktop installed as an MSIX package may read its configuration from a copy under `%LOCALAPPDATA%\Packages\Claude_<id>\LocalCache\Roaming\Claude\` instead of `%APPDATA%\Claude\`. `deskuse connect` uses that copy when it is there; we have not tried it with the app itself. If the server does not appear after a full restart, check both files.
:::

## Remote setup (claude.ai custom connector)

When you add a custom connector, Claude connects to the server from Anthropic's cloud, not from your PC. The address must therefore be reachable from the public internet over HTTPS on port 443. The Tailscale Funnel address that DeskUse can set up meets that requirement.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. On a Free, Pro, Max or Ultra plan, open the [Connectors directory](https://claude.ai/customize/connectors), select **Add**, then **Add custom connector**. On Team and Enterprise plans an Owner adds custom connectors under **Organization settings > Connectors**; members then connect with their own account.
3. Enter a name and the MCP server URL, for example `https://<name>.<tailnet>.ts.net/mcp`, then click **Continue**.
4. Under **OAuth client**, choose **Register automatically**. Claude may pre-select an option and mark it **Detected**; if that option is not **Register automatically**, change it. Leave **Request headers** empty.
5. Click **Add**, then **Connect**.

6. A browser tab opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Why **Register automatically**: DeskUse offers Dynamic Client Registration. It does not support Client ID Metadata Documents, which is what **Use Claude's published identity** relies on. With that option the sign-in is expected to fail. Derived from the server code; not run end to end.

Claude's settings do not let you change the authentication of a connector after adding it. To change it, remove the connector and add it again.

On the Free plan you can add one custom connector.

## A safe first prompt

Start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Claude should call the `deskuse` tool with an observe or list-windows action and describe the result. Claude asks you to approve tool calls; that prompt comes from Claude, not from DeskUse. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `"--full-tools"` after `"--stdio"` in the arguments (for a remote server, start it with `--full-tools`). See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode). A remote server has a console and tray with a resume control.
- What the server observes, including screenshots, goes to Claude and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).

### This is not Claude's built-in computer use

Claude Desktop has its own computer-use feature. DeskUse is a separate MCP server that works with several clients, adds shell, file and document tools in the same tool, and can be reached remotely. For what each one does, see [Built-in computer use vs an MCP server](../compare/built-in-computer-use.md). DeskUse is an independent project, not affiliated with Anthropic.

### Desktop extension (`.mcpb`)

Claude Desktop can install local servers from a `.mcpb` file under **Settings > Desktop app > Extensions**. Each DeskUse release is built with a bundle, `deskuse-v<version>-win64.mcpb`, as a release asset. It runs the server in stdio mode and is not code-signed, and installing it in Claude Desktop is untested. The configuration file above is the documented path.

## Problems

### The server does not appear in Claude Desktop

1. Quit Claude Desktop completely and start it again.
2. Check that the file is valid JSON and that every backslash in the path is doubled.
3. Check that the path is absolute and points at `deskuse.exe`.
4. Read `mcp.log` and `mcp-server-deskuse.log` in `%APPDATA%\Claude\logs`.
5. Run the command yourself to see its error output: `C:\Tools\deskuse\deskuse.exe serve --stdio` (end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>).
6. On an MSIX install, see the caution box above.

### `unknown or unregistered client_id`

Instead of the consent page, the browser shows the DeskUse page "This connection request was not accepted" with this text under "Message from the server". It means the client did not register through Dynamic Client Registration, for example because **Use Claude's published identity** was chosen. Remove the connector and add it again with **Register automatically**.

### The connector cannot reach the server

Claude connects from Anthropic's cloud, so `localhost`, `127.0.0.1` or a LAN address will not work. Open `https://<name>.<tailnet>.ts.net/health` from a phone on mobile data; if it does not answer, the tunnel is not ready. See [Remote access](../guides/remote-access.md).

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [Claude Code](./claude-code.md) · [Gemini app](./gemini-app.md) · [Remote authentication](../concepts/remote-auth.md)
