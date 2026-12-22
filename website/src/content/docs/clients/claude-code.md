---
title: "Let Claude Code control your Windows desktop"
description: "Add DeskUse to Claude Code with one command so Claude can see and operate Windows apps: screen, mouse, keyboard, shell and files."
sidebar:
  label: Claude Code
  order: 10
---

To let Claude Code control your Windows desktop, run `C:\Tools\deskuse\deskuse.exe connect claude-code` once; Claude Code then starts DeskUse, an MCP server for Windows computer use, whenever it needs it.

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Claude Code end to end against DeskUse yet.
- **Config format:** High confidence, taken from the vendor's documentation. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [Connect Claude Code to tools via MCP](https://code.claude.com/docs/en/mcp)
:::

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (stdio)

Run this, then start Claude Code again:

```powershell
C:\Tools\deskuse\deskuse.exe connect claude-code
```

It runs Claude Code's own command, the one in step 1 below, for all your projects. Then type `/mcp` in Claude Code: `deskuse` should be listed as connected. What the command changes, and how to undo it: [`connect`](../reference/cli.md#connect).

### By hand

1. In Command Prompt (`cmd`), run:

   ```cmd
   claude mcp add --transport stdio --scope user deskuse -- "C:\Tools\deskuse\deskuse.exe" serve --stdio
   ```

   Everything before `--` is an option for Claude Code. Everything after `--` is the command Claude Code runs, passed on untouched. Without `--`, Claude Code would try to read `--stdio` as one of its own options.

   `--scope user` makes the server available in every project and stores it in `~/.claude.json`. Leave it out (scope `local`) to add it only for the current project, or use `--scope project` to write it to the project's `.mcp.json` for everyone who uses the project.

2. Check what was saved:

   ```cmd
   claude mcp get deskuse
   ```

   The command must be the full path to `deskuse.exe` and the arguments must be `serve --stdio`. If they are wrong, remove the entry with `claude mcp remove deskuse` and use the [project file](#project-file-instead-of-a-command) instead, which does not depend on how your shell passes `--`.

3. Start Claude Code (`claude`) and type `/mcp`. `deskuse` should be listed as connected.

### Project file instead of a command

To share the setup with a project, put this in `.mcp.json` at the project root:

```json title=".mcp.json"
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

The path is specific to your PC, so everyone who uses the file needs the program in the same folder. Claude Code asks you to approve servers from a project file before it starts them.

## Remote setup (HTTPS + OAuth)

You only need this if Claude Code should reach DeskUse on another PC. On the same PC, use stdio.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. Add the URL:

   ```powershell
   claude mcp add --transport http deskuse https://<name>.<tailnet>.ts.net/mcp
   ```

   Replace the URL with your own MCP URL.

3. Sign in: type `/mcp` in a Claude Code session and choose the server, or run `claude mcp login deskuse` from the shell.

4. A browser opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Claude Code registers itself with the server automatically (Dynamic Client Registration) and uses a callback of the form `http://localhost:<port>/callback`. The server accepts `http://` callbacks on loopback addresses, so no extra setup is needed. Derived from the server code; not run end to end.

## A safe first prompt

Start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Claude should call the `deskuse` tool with an observe or list-windows action and describe the result. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `--full-tools` after `--stdio`. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Claude Code and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).

### Claude Code limits that matter here

- **Output size.** Claude Code caps MCP tool output at 25,000 tokens by default (`MAX_MCP_OUTPUT_TOKENS`), and results that contain images stay subject to that cap. Every observation and, by default, every click, typing or key action returns a screenshot, so keep `capture.max_image_edge` at its default. See [Configuration reference](../reference/config.md).
- **Startup timeout.** `MCP_TIMEOUT` sets how long Claude Code waits for a server to start, in milliseconds (`MCP_TIMEOUT=10000` is 10 seconds).
- **Tool timeout.** `MCP_TOOL_TIMEOUT` sets the limit for all tool calls (about 28 hours when unset). A `"timeout"` value in milliseconds on the server's `.mcp.json` entry overrides it for that server.
- **Remote responses** over 16 MiB fail.
- `claude mcp add-from-claude-desktop` works only on macOS and WSL, so it cannot copy a native Windows Claude Desktop setup.

## Problems

### `Failed to connect`

`claude mcp list` shows this status, followed by the reason. Run the same command yourself in a terminal to see the server's own error output:

```powershell
C:\Tools\deskuse\deskuse.exe serve --stdio
```

If the program starts, it prints log lines and then waits for input; press <kbd>Ctrl</kbd>+<kbd>C</kbd> to end it. If it does not start, the message tells you why.

### `spawn … ENOENT`

This usually means the program was not found at the path Claude Code tried (`ENOENT` means "no such file or directory"; Claude Code's documentation shows `spawn claude ENOENT` for a wrong executable path in a related setup). Check the path with `claude mcp get deskuse`. It must be absolute and must point at `deskuse.exe` itself, not at the folder. If you have moved the program, run `connect claude-code` again with the `deskuse.exe` in the new folder.

### Claude stops with `USER_CONTROL` or `EMERGENCY_STOPPED`

You touched the mouse or keyboard while Claude was clicking or typing, or pressed the emergency-stop hotkey. Press **Resume** in the pill at the top of the screen. After your own input, control also returns by itself once you have been idle for 10 seconds; the call waits for that and then ends with `CONTROL_RETURNED`, and Claude looks at the screen again. If you turned the pill off, or started the server with `--no-guards`, restart the server: type `/mcp` and reconnect `deskuse`, or restart Claude Code. A restart does not end an emergency stop that other running copies of DeskUse share. See [Limits of stdio mode](./index.md#limits-of-stdio-mode).

### Stop a single action

<kbd>Esc</kbd> takes the running call back. DeskUse ends the action within moments and lets go of every key and button; what was already clicked or typed stays. See [Taking a call back](../concepts/human-control.md#taking-a-call-back).

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [Claude Desktop and claude.ai](./claude-desktop.md) · [Codex](./codex.md) · [Quick start](../start/quickstart.md)
