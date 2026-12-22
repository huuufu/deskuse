---
title: "Antigravity: connect a Windows computer-use MCP server"
description: "Configure DeskUse in Antigravity CLI or IDE with mcp_config.json, using a local command or a serverUrl over HTTPS."
sidebar:
  label: Antigravity
  order: 80
---

To connect Antigravity to a Windows computer-use MCP server, run `C:\Tools\deskuse\deskuse.exe connect antigravity` and reload its MCP servers.

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Antigravity end to end against DeskUse yet.
- **Config format:** Medium-high confidence, taken from the vendor's documentation. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [Antigravity: MCP](https://antigravity.google/docs/mcp?tab=cli)
:::

Antigravity CLI replaced Gemini CLI for unpaid tier and Google One users on 2026-06-18, according to Gemini CLI's documentation. The two use different files and keys; for Gemini CLI see [Gemini CLI](./gemini-cli.md). DeskUse is an independent project and is not affiliated with Google.

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (stdio)

Run this, then reload the MCP servers (step 3 below):

```powershell
C:\Tools\deskuse\deskuse.exe connect antigravity
```

It adds the entry of step 2 to `~/.gemini/config/mcp_config.json`, which the CLI and the IDE read for all projects, and leaves the rest of the file as it is. The Antigravity App may use another file: step 1 says how to find it. More about the command: [`connect`](../reference/cli.md#connect).

### By hand

1. Find the configuration file:

   | Where | File |
   | --- | --- |
   | Antigravity CLI and IDE, all projects | `~/.gemini/config/mcp_config.json`, that is `%USERPROFILE%\.gemini\config\mcp_config.json` |
   | CLI and IDE, one workspace | `.agents\mcp_config.json` in the workspace folder |
   | Antigravity App | Use **Copy Config File Path** in the header of the **MCP Servers** section |

   In the IDE you can also open the **…** menu at the top of the agent side panel, choose **MCP Servers**, then **Manage MCP Servers** and **View raw config**.

2. Add the entry. If the file already has an `mcpServers` object, add `deskuse` inside it.

   ```json title="%USERPROFILE%\\.gemini\config\mcp_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. Reload:
   - **CLI:** type `/mcp` and press <kbd>Enter</kbd>. The overlay shows server status, lets you reload the configuration and shows connection logs.
   - **App:** open **Customizations**, then **Installed**, then **MCP Servers**, and use **More actions** (⋮) > **Restart** on the server.

Antigravity waits up to 300 seconds for a server to connect and list its tools, and 180 seconds for each tool call. A positive `timeoutSeconds` on the entry replaces both limits.

## Remote setup (HTTPS + OAuth)

You only need this if Antigravity should reach DeskUse on another PC. On the same PC, use stdio.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. Add the server with `serverUrl`. Antigravity does not support `httpUrl` (the Gemini CLI key) and requires Streamable HTTP, which DeskUse uses.

   ```json title="%USERPROFILE%\\.gemini\config\mcp_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "serverUrl": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. When Antigravity starts the sign-in, a browser opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Antigravity chooses its client credentials in this order: a client you configured by hand, then a Client ID Metadata Document if the server supports it, then Dynamic Client Registration. DeskUse offers only Dynamic Client Registration, so Antigravity is expected to fall through to it. On the App, CLI and IDE its redirect URI is `https://antigravity.google/oauth-callback`: a page on Antigravity's own website, not an address on your PC, where the browser goes after you answer the consent page. The server accepts any registered `https://` redirect URI. Derived from the vendor's page and the server code; not run end to end.

## A safe first prompt

Start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

By default Antigravity runs an MCP tool in Ask mode, asking before each call, unless your permission policy has a rule for that tool or its server. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `"--full-tools"` after `"--stdio"` in the arguments. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Antigravity and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).

## Problems

### The server does not connect

1. Open `/mcp` (CLI) or the MCP Servers section (App) and read the connection log.
2. Check that every backslash in the path is doubled and the path is absolute.
3. Run the command yourself to see its error output: `C:\Tools\deskuse\deskuse.exe serve --stdio` (end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>).

### A remote entry with `httpUrl` does nothing

Antigravity does not support `httpUrl`. Rename the key to `serverUrl`.

### `unknown or unregistered client_id`

Instead of the consent page, the browser shows the DeskUse page "This connection request was not accepted" with this text under "Message from the server". It means the client did not register through Dynamic Client Registration first. Report it with the steps that led there: see [Report your result](./index.md#report-your-result).

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [Gemini CLI](./gemini-cli.md) · [Gemini app](./gemini-app.md) · [Quick start](../start/quickstart.md)
