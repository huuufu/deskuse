---
title: "Quick start: connect an AI client to your Windows PC"
description: Download DeskUse, run the doctor check, and add one block to Claude Code, Cursor or Codex. Local stdio setup with no tunnel and no account.
sidebar:
  label: Quick start
  order: 20
---

To let a local AI client such as Claude Code, Cursor or Codex control your Windows PC, unzip DeskUse into a folder, check the PC with `deskuse.exe doctor`, and add one entry that runs `deskuse.exe serve --stdio` to the client's MCP configuration.

This page sets up the local (stdio) connection: the client starts the server itself, and no account, tunnel or open port is involved. For the Gemini app and other hosted apps, see [Remote access](../guides/remote-access.md).

## Before you start

- A Windows PC. DeskUse is developed on Windows 11; Windows 10 has not been tested.
- An MCP client that runs on this PC, for example Claude Code, Cursor or Codex.
- About the download: the program is not code-signed, so Windows may show "Windows protected your PC" the first time you run it. See [running an unsigned binary](../help/smartscreen.md).
- Use a PC you can afford to experiment on. By default the AI can run high-risk actions without asking you (see [What just happened](#what-just-happened)).

## 1. Download and unzip

1. Open the [Releases page](https://github.com/huuufu/deskuse/releases) and download the Windows zip (`DeskUse-v<version>-win64-universal.zip`) and `SHA256SUMS` from the latest release. If the Releases page is empty, the first release is not out yet: [build from source](../guides/build-from-source.md) instead.
2. Verify the zip against `SHA256SUMS`. The steps are in [Install: verify the download](./install.md#verify-the-download).
3. Unzip it into a normal folder, for example `C:\Tools\deskuse`. Keep all files together.

Do not unzip it into `%LOCALAPPDATA%\DeskUse`. That is the server's data folder: it holds its secrets, and the server blocks the AI from working there.

The rest of this page uses `C:\Tools\deskuse\deskuse.exe`. Change the path if you chose another folder.

## 2. Check your PC

Open PowerShell and run:

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

`doctor` prints one JSON report and changes nothing. A shortened example:

```json
{
  "autonomous_mode": true,
  "compact_tool_mode": true,
  "elevated_admin": false,
  "monitors": [
    { "index": 0, "is_primary": true, "rect": { "bottom": 1080, "left": 0, "right": 1920, "top": 0 }, "scale_factor": 1.0 }
  ],
  "monitors_count": 1,
  "version": "2.2.0",
  "visible_windows_count": 12,
  "winrt_ocr_available": true
}
```

Look at these fields:

| Field | What to check |
|---|---|
| `monitors` / `monitors_count` | Your screens were found. Each entry of `monitors` shows its position and size (`rect`) and its scale factor. |
| `winrt_ocr_available` | `true` means Windows OCR can be used for text that UI Automation does not expose. It reads only languages installed for your Windows user. |
| `elevated_admin` | `true` means you ran it as administrator. Anything the AI runs would then have administrator rights too; a normal, non-elevated session is safer. |
| `autonomous_mode` | `true` is the default: approval prompts are off. |

The report also covers Tailscale, `cloudflared` and Chrome. Those only matter for remote access and the Chrome tools, so ignore them for now. The [command-line reference](../reference/cli.md) lists every field.

## 3. Connect a client over stdio

Pick your client below. Each snippet starts the server with `serve --stdio`. These snippets follow each vendor's documented format; they have not been tested end to end yet. The linked client pages have the details, other clients and known problems.

### Claude Code

Run this in Command Prompt (`cmd`):

```cmd
claude mcp add --transport stdio --scope user deskuse -- "C:\Tools\deskuse\deskuse.exe" serve --stdio
```

The `--` ends Claude Code's own options, so `--stdio` is passed to the server. Check what was saved with `claude mcp get deskuse`: the command must be the full path to `deskuse.exe` and the arguments `serve --stdio`. If they are wrong, remove the entry with `claude mcp remove deskuse` and use the [project file](../clients/claude-code.md#project-file-instead-of-a-command) instead. Details: [Claude Code](../clients/claude-code.md).

### Cursor

Add this entry to `~/.cursor/mcp.json` (all projects) or `.cursor/mcp.json` (one project):

```json title="~/.cursor/mcp.json"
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

Backslashes in JSON must be doubled. Details: [Cursor](../clients/cursor.md).

### Codex

Add this to `~/.codex/config.toml`:

```toml title="~/.codex/config.toml"
[mcp_servers.deskuse]
command = 'C:\Tools\deskuse\deskuse.exe'
args = ["serve", "--stdio"]
tool_timeout_sec = 120
```

Single quotes keep the Windows path literal in TOML. Details: [Codex](../clients/codex.md).

### Other clients

The same command and arguments work in any MCP client that can start a local program. See [Connect your AI client](../clients/index.md) for VS Code, Gemini CLI, Antigravity, Cline and others.

## 4. Try a safe first task

1. Restart or reload your client so it starts the server.
2. Ask:

   ```text wrap
   List my open windows and describe the screen. Do not click anything.
   ```

   The model observes the screen and answers. Nothing is clicked or typed.
3. Then try a small action:

   ```text wrap
   Open Notepad and type "Hello from my AI client".
   ```

   While it works, a pill at the top of the screen says what is happening. If you touch the mouse or keyboard in the middle, the AI lets go and goes on when you have been idle for 10 seconds.

[Your first tasks](./first-task.md) walks through using controls by name and number, typing, running commands and stopping the AI.

## What just happened

- **Your client saw one tool, `deskuse`.** All actions go through it. Start the server with `--full-tools` to list 41 tools instead: `deskuse` plus 40 fine-grained ones.
- **A screenshot was sent to your AI client.** Each observation, and the result of each click, typing or other screen action, includes an image of the screen, which goes to your client and its model provider. Password-manager windows are blacked out in every image; password fields are blacked out in observations and, in most cases, in the screenshot after an action (a login form that appears right after an action can still show in that one image). Everything else visible is sent as it is. See [What leaves your PC](../concepts/privacy.md).
- **Approvals are off by default.** Actions the policy rates as high risk, such as clicking a "Delete" button or running `Remove-Item`, run without asking. `--strict-approvals` turns prompts on, but in stdio mode they cannot be answered (see below). The [security model](../concepts/security-model.md) has the full defaults.
- **<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> stops it.** The emergency stop refuses every tool call except a status check, and ends the shell sessions the AI started. To let the AI go on, press **Resume** in the pill at the top of the screen.

:::caution[Limits of stdio mode]
In stdio mode there is no console and no tray icon. That means:

- **The pill is the only place to resume.** After an emergency stop, press **Resume** in the pill at the top of the screen. If you turned the pill off or start the server with `--no-guards`, restart your client instead, so that it starts the server again.
- **No approval prompts.** With `--strict-approvals`, every high-risk action waits 60 seconds and then fails with `APPROVAL_TIMEOUT`.
- **The hotkey may belong to another copy.** If DeskUse is already running in the tray, that copy owns <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>, and pressing it stops the tray copy, not the one your client started. Exit the tray copy first if you want the hotkey for your client.

The full list is in [Connect your AI client](../clients/index.md).
:::

## Next

- [Remote access](../guides/remote-access.md): reach this PC from the Gemini app or another hosted app.
- [Strict approvals](../guides/strict-approvals.md): confirm high-risk actions in a dialog (HTTP mode).
- [Security model](../concepts/security-model.md): what the AI can do without asking.
- [Install](./install.md): what is in the zip, where files go, other ways to start the server.
