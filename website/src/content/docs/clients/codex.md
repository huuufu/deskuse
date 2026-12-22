---
title: "Codex CLI and ChatGPT desktop: MCP computer use on Windows"
description: "Add DeskUse to Codex CLI with codex mcp add or config.toml. The ChatGPT desktop app and the Codex IDE extension share the same MCP setup."
sidebar:
  label: Codex and ChatGPT desktop
  order: 50
---

To give Codex MCP computer use on Windows, run `C:\Tools\deskuse\deskuse.exe connect codex` and start Codex again.

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Codex CLI or the ChatGPT desktop app end to end against DeskUse yet.
- **Config format:** High confidence for Codex CLI, Medium for the ChatGPT desktop app, taken from the vendor's documentation. The `.exe` path in the examples is ours; no vendor page shows it.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [Model Context Protocol (Codex)](https://learn.chatgpt.com/docs/extend/mcp?surface=cli)
:::

The vendor says the ChatGPT desktop app, Codex CLI and the Codex IDE extension share one MCP configuration on the same machine, so a server you add in one shows up in the others. ChatGPT on the web does not read this configuration.

## Before you start

1. Unzip the release into a normal folder, for example `C:\Tools\deskuse`. Do not unzip it into the data folder `%LOCALAPPDATA%\DeskUse`. See [Install](../start/install.md).
2. Open a terminal and run the built-in check:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints a JSON report and changes nothing. `winrt_ocr_available` should be `true` and `monitors` should list your screens. The program is not code-signed, so Windows may warn you the first time it runs: see [Windows protected your PC](../help/smartscreen.md).

## Local setup (stdio)

Run this, then start Codex again:

```powershell
C:\Tools\deskuse\deskuse.exe connect codex
```

It adds the table shown [below](#by-editing-configtoml) to `config.toml` and leaves the rest of the file as it is. Then type `/mcp` in Codex to see the active servers. The ChatGPT desktop app and the IDE extension read the same file. More about the command: [`connect`](../reference/cli.md#connect).

The next three sections are ways to set it up by hand. You need only one of them.

### With `codex mcp add`

1. In a terminal, run:

   ```powershell
   codex mcp add deskuse -- C:\Tools\deskuse\deskuse.exe serve --stdio
   ```

   Everything after `--` is the command Codex runs.

2. Run `codex mcp list` to see the server. To check exactly what was saved, open `config.toml` (next section): the `command` must be the full path and `args` must be `["serve", "--stdio"]`. If they are wrong, correct them in the file as shown in the next section.
3. Start Codex and type `/mcp` to see the active servers.

### By editing `config.toml`

Codex reads MCP servers from `~/.codex/config.toml` (the `.codex` folder in your user profile). A project can have its own `.codex/config.toml`, which Codex loads only for trusted projects. In the IDE extension, MCP servers are managed from its gear menu.

```toml title="~/.codex/config.toml"
[mcp_servers.deskuse]
command = 'C:\Tools\deskuse\deskuse.exe'
args = ["serve", "--stdio"]
tool_timeout_sec = 120
```

- The path is in single quotes. In TOML, single quotes take backslashes literally; in double quotes you would have to double each one.
- `tool_timeout_sec` defaults to 60 seconds. A `batch` of many steps, a long shell command or a call that waits while you use the PC can take longer, so 120 gives some room. `startup_timeout_sec` defaults to 10 seconds.
- To expose 41 tools (`deskuse` plus 40 fine-grained ones) instead of one, use `args = ["serve", "--stdio", "--full-tools"]`.

The vendor's page does not give a Windows-specific path for `config.toml`. `codex mcp add` writes to the right file for you.

### ChatGPT desktop app

1. Open **Settings** and select **MCP servers**.
2. Select **Add server**.
3. Enter the name `deskuse`, choose **STDIO**, and enter the command `C:\Tools\deskuse\deskuse.exe serve --stdio`. The vendor page does not show whether the arguments go in a separate field; if there is one, put `serve --stdio` there.
4. Save, then select **Restart**.

Type `/mcp` in the composer to see connected servers. The vendor page does not say which plans include this or whether every step is the same on Windows.

## Remote setup (HTTPS + OAuth)

Use this to reach DeskUse on another PC. On the same PC, use stdio.

1. On the Windows PC, start DeskUse in HTTP mode with a public HTTPS address and copy its MCP URL. See [Remote access](../guides/remote-access.md).
2. Add the URL and sign in:

   ```powershell
   codex mcp add deskuse --url https://<name>.<tailnet>.ts.net/mcp
   codex mcp login deskuse
   ```

   Replace the URL with your own MCP URL.

   In the ChatGPT desktop app, choose **Streamable HTTP** instead of **STDIO**, enter the URL, save, restart, and select **Authenticate** when asked.

3. A browser opens the DeskUse consent page. Type the 6-digit pairing code from the Windows PC: the console shows it under **Connect an AI client**, and the tray menu item **Copy pairing code** copies it. The code is valid for 10 minutes and works once.

Codex picks a registration method automatically (`auto`): Client ID Metadata Documents when the server supports them, otherwise Dynamic Client Registration. DeskUse offers only Dynamic Client Registration, so `auto` is expected to use it. To force it, run `codex mcp login deskuse --oauth-client-registration dcr`. Derived from the vendor's page and the server code; not run end to end.

Codex's default callback is `http://127.0.0.1/callback`, sometimes with a server-specific suffix. The server accepts loopback callbacks but compares them exactly, port included, with the address the client registered. If sign-in fails with a redirect error, see [Problems](#problems).

On a terminal without a browser, use `codex mcp login deskuse --no-browser` and paste the full redirect URL back into the terminal when asked.

## A safe first prompt

Start with a request that only looks:

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Codex should call the `deskuse` tool with an observe or list-windows action. Then try one small action you can check, for example: "Open Notepad and type one line of text."

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `"--full-tools"` after `"--stdio"` in the arguments. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Codex and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).

### This is not Codex's built-in computer use

The Codex app has its own computer-use feature. DeskUse is a separate MCP server that works with several clients, adds shell, file and document tools in the same tool, and can be reached remotely. See [Built-in computer use vs an MCP server](../compare/built-in-computer-use.md). DeskUse is an independent project, not affiliated with OpenAI.

## Problems

### `codex mcp list` shows the server, but its tools never appear

1. Check the path in `config.toml`: absolute, in single quotes, pointing at `deskuse.exe`.
2. Run the command yourself to see its error output: `C:\Tools\deskuse\deskuse.exe serve --stdio` (end it with <kbd>Ctrl</kbd>+<kbd>C</kbd>).
3. If the server starts slowly on your PC, raise `startup_timeout_sec`.

### Tool calls time out

Raise `tool_timeout_sec` for `deskuse`. If every call fails after you touched the mouse or pressed the emergency stop, the server is paused: press **Resume** in the pill at the top of the screen. See [Limits of stdio mode](./index.md#limits-of-stdio-mode).

### `redirect_uri does not exactly match any registered URI for this client`

Instead of the consent page, the browser shows the DeskUse page "This connection request was not accepted" with this text under "Message from the server". It appears when the callback address Codex sends differs from the one it registered, for example only in the port. Set a fixed port with `mcp_oauth_callback_port` in `config.toml` (a documented Codex setting; its effect on this server is untested), then run `codex mcp login deskuse` again.

### `unknown or unregistered client_id`

Instead of the consent page, the browser shows the DeskUse page "This connection request was not accepted" with this text under "Message from the server". Codex tried to sign in without registering. Run `codex mcp login deskuse --oauth-client-registration dcr`.

## Report your result

Tried it? [Report your result](./index.md#report-your-result), whether it worked or not.

Related: [All clients](./index.md) · [Claude Code](./claude-code.md) · [Gemini CLI](./gemini-cli.md) · [Quick start](../start/quickstart.md)
