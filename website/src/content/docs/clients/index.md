---
title: "Connect your AI client"
description: "Setup for Claude Code, Claude Desktop, Cursor, VS Code, Codex, Gemini CLI, Antigravity, Cline and the Gemini app, with the test status of each."
sidebar:
  label: Overview
  order: 0
---

To connect an AI client, add DeskUse to the client's MCP configuration: a client on the same PC starts the server itself over stdio, and a client that runs in the vendor's cloud reaches it over HTTPS with OAuth.

MCP (Model Context Protocol) is the protocol AI clients use to call tools. Both connection types serve the same tools: by default one tool, `deskuse`; with `--full-tools`, 35 tools (`deskuse` plus 34 fine-grained ones).

## Local or remote?

| Where your AI client runs | Use | What you need |
| --- | --- | --- |
| On the same Windows PC (Claude Code, Claude Desktop, Cursor, VS Code, Codex, Gemini CLI, Antigravity, Cline) | **Local (stdio).** The client starts `deskuse.exe serve --stdio` | The full path to `deskuse.exe`. No account, no tunnel, no open port |
| In the vendor's cloud (the Gemini app, claude.ai) | **Remote (Streamable HTTP + OAuth).** The client calls your MCP URL | DeskUse running in HTTP mode with a public HTTPS address, and the 6-digit pairing code shown on your PC. See [Remote access](../guides/remote-access.md) |

If a client offers both, start with local. It has fewer moving parts.

## Clients

Every row is **derived-untested**: the configuration format comes from the vendor's documentation and the server behavior from the source code, but nobody has run the client end to end against DeskUse yet. See [What "untested" means](#what-untested-means).

| Client | Local | Remote | Where the configuration lives | Format confidence | Last checked |
| --- | --- | --- | --- | --- | --- |
| [Claude Code](./claude-code.md) | Yes | Yes | `claude mcp add`, or `.mcp.json` in a project | High | 2026-12-03 |
| [Claude Desktop and claude.ai](./claude-desktop.md) | Yes (Claude Desktop) | Yes (custom connector) | `%APPDATA%\Claude\claude_desktop_config.json`; connectors in Claude's settings | High | 2026-12-03 |
| [Gemini app](./gemini-app.md) | No | Yes (custom app) | Gemini web app settings | See its page | See its page |
| [Cursor (Grok Build)](./cursor.md) | Yes | Yes | `~/.cursor/mcp.json` or `.cursor/mcp.json` | Medium | 2026-12-03 |
| [VS Code with GitHub Copilot](./vscode-copilot.md) | Yes | Yes (sign-in unverified) | `~/.copilot/mcp-config.json`; legacy `.vscode/mcp.json` | High | 2026-12-03 |
| [Codex CLI and ChatGPT desktop](./codex.md) | Yes | Yes | `~/.codex/config.toml` or `codex mcp add` | High (Codex CLI), Medium (ChatGPT desktop) | 2026-12-03 |
| [Gemini CLI](./gemini-cli.md) | Yes | Yes | `~/.gemini/settings.json` | High | 2026-12-03 |
| [Antigravity](./antigravity.md) | Yes | Yes | `~/.gemini/config/mcp_config.json` | Medium-high | 2026-12-03 |
| [Cline](./cline.md) | Yes | Yes (sign-in unverified) | `cline_mcp_settings.json` | Medium-high | 2026-12-03 |
| [Devin Desktop (formerly Windsurf)](./devin-desktop.md) | Documented by the vendor, no snippet yet | Documented by the vendor, no snippet yet | `~/.config/devin/mcp_config.json` per the vendor; the Windows path is unverified | Low | 2026-12-03 |
| [Any other MCP client](./other-clients.md) | Generic command | Generic endpoint | Your client's MCP settings | n/a | n/a |

`~` means your user profile folder, normally `C:\Users\<you>`.

## The same block everywhere

Most local clients accept this block, under the key their page names (`mcpServers` in most clients):

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

Rules for Windows:

1. **Use the absolute path** to `deskuse.exe`. A bare `deskuse.exe` works only if its folder is on your `PATH`.
2. **Escape backslashes in JSON.** Write `C:\\Tools\\deskuse\\deskuse.exe`, not `C:\Tools\...`. A single backslash makes the file invalid or changes the path.
3. **Do not wrap the program in `cmd /c`.** That is only needed for `.cmd` and `.bat` launchers such as `npx`. `deskuse.exe` is a native program.
4. **Merge, do not replace.** If the configuration file already exists, add the `deskuse` entry inside its existing `mcpServers` object.
5. **Keep `serve --stdio` in the arguments.** Without them the program starts the HTTP server and the tray instead of talking to your client, and its default tunnel mode, `auto`, can publish the server to the internet.

Optional arguments, placed after `"--stdio"`:

| Argument | Effect |
| --- | --- |
| `--full-tools` | List 35 tools (`deskuse` plus 34 fine-grained ones) instead of `deskuse` alone |
| `--strict-approvals` | Ask before high-risk actions. In stdio mode nothing can show the question, so read [Limits of stdio mode](#limits-of-stdio-mode) first |

To use a separate configuration file, put `"--config", "C:\\path\\to\\config.json"` before `"serve"`. See [Command-line reference](../reference/cli.md).

## Limits of stdio mode

In stdio mode your client starts `deskuse.exe serve --stdio` and exchanges messages with it over standard input and output. The server then runs without any window of its own. That has consequences:

- **No console, no tray icon.** There is also no pairing code, tunnel or OAuth; stdio does not need them.
- **No resume.** After an emergency stop (<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>), or after you use the mouse or keyboard while the AI is clicking or typing, the server refuses every action except a status check. Resume and stop controls exist only in the console and tray, so you continue by restarting the MCP server from your client, or by restarting the client. (Mouse or keyboard use between two AI actions only blocks GUI actions for 1.5 seconds; that ends by itself.)
- **No approval prompts.** Approvals are off by default, so high-risk actions run without asking. If you add `--strict-approvals`, nothing can show you the question: every high-risk action fails with `APPROVAL_TIMEOUT` after 60 seconds.
- **One request at a time.** The server reads the next request only after it has answered the current one. While a call waits, for example a `shell_start` that waits up to its `timeout_ms` (30 seconds by default) or a high-risk action waiting 60 seconds for an approval that cannot come, every later request waits too, including `ping` and a status call. In HTTP mode requests are handled side by side, and only GUI actions wait for each other.
- **Hotkeys go to the first instance.** The emergency-stop hotkeys belong to whichever DeskUse process registered them first. If the HTTP server or another stdio instance is already running, the new process cannot register them, and the hotkey stops the other instance instead. The failure only shows as a line in the server's log.
- **Shared settings.** Without `--config`, the stdio process reads the same `config.json` and `policy.yaml` as the HTTP server (in `%LOCALAPPDATA%\DeskUse`) and creates them on its first run.
- **Logs go to standard error.** Where you can read them depends on the client; each client page says where.

For the default behavior in both modes, see the [Security model](../concepts/security-model.md). For stopping and resuming in detail, see [Staying in control](../concepts/human-control.md).

## What "untested" means

Each client page carries one of two labels:

| Label | Meaning |
| --- | --- |
| **tested** | Someone ran this client against a named DeskUse version and recorded the client version, Windows build and date in a "Tested with" box on the page |
| **derived-untested** | The configuration format comes from the vendor's documentation, rated High, Medium or Low confidence; the server behavior comes from the source code. Not run end to end |

Today every client page is **derived-untested**. The `.exe` paths in the examples are built from each vendor's documented format; no vendor page shows a native Windows `.exe` example. Client products and their configuration files change often, so each page also gives the date it was last checked and a link to the vendor's own page.

## Report your result

If you set up a client, tell us whether it worked, including when it did. Open a [client compatibility report](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml) with the client name and version, the DeskUse version (`deskuse.exe --version`), stdio or remote, and what happened. Remove pairing codes, tokens and your public URL before posting. A report with those details is how a page moves from untested to tested.

Next: [Quick start](../start/quickstart.md) · [Security model](../concepts/security-model.md) · [Gemini app](./gemini-app.md)
