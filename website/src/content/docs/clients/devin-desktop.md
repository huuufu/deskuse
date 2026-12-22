---
title: "Devin Desktop (formerly Windsurf) and DeskUse"
description: "Status of DeskUse with Devin Desktop, formerly Windsurf: where MCP servers are configured and what is not yet confirmed."
sidebar:
  label: Devin Desktop (Windsurf)
  order: 100
---

Devin Desktop, formerly Windsurf, supports local stdio MCP servers, so it should be able to start DeskUse, but its desktop documentation does not show the configuration format, so this page gives no ready-made snippet yet.

:::caution[Windsurf is now Devin Desktop]
Windsurf's MCP documentation now redirects to Devin Desktop's. Product names, menus and paths may change again. Check the vendor page below before you configure anything.
:::

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Nobody has run Devin Desktop end to end against DeskUse yet.
- **Config format:** Low confidence. The vendor's desktop page names the files but shows no example.
- **Last checked:** 2026-12-03
- **Vendor documentation:** [Devin Desktop: MCP](https://docs.devin.ai/desktop/cascade/mcp)
:::

## What the vendor documents

From Devin Desktop's MCP page, checked 2026-12-03:

- Its local agent supports the stdio, Streamable HTTP and SSE transports, "and OAuth for each".
- MCP servers are added and managed on the **Customize** page of the Agents window, under **MCPs**. A selector at the top sets the scope. The **This computer** view lists the servers that are loaded; the **Available** view lists servers from registries.
- Configuration files, by scope:

  | Scope | File |
  | --- | --- |
  | Project, shared through version control | `.devin/mcp_config.json` |
  | Project, personal (ignored by git) | `.devin/mcp_config.local.json` |
  | User | `~/.config/devin/mcp_config.json` |

- The agent asks for approval before every MCP tool call by default.
- When stored OAuth credentials expire, the server shows "Needs authentication"; **Authenticate** runs the browser sign-in again.

## What is not confirmed

- **The file format.** The desktop page links its sentence "MCP servers are configured in config files on your local machine" to the [Devin CLI configuration page](https://docs.devin.ai/cli/extensibility/mcp/configuration). That page documents an `mcpServers` object with `command` and `args` for local servers, and `url` with `transport` for remote ones. Whether Devin Desktop reads exactly that format is not stated.
- **The Windows path.** The desktop page gives `~/.config/devin/mcp_config.json`. The CLI page gives `%APPDATA%\devin\mcp_config.json` for Windows. We do not know which one Devin Desktop uses on Windows.
- **Sign-in to DeskUse.** DeskUse offers Dynamic Client Registration and a 6-digit pairing code on its consent page. Whether Devin Desktop's OAuth flow works with it is untested.

Until someone confirms these, `deskuse connect` does not know Devin Desktop. Add the server through **Customize > MCPs** if the interface lets you enter a command. What DeskUse needs is the same for every client:

| Setting | Value |
| --- | --- |
| Command | `C:\Tools\deskuse\deskuse.exe` (absolute path) |
| Arguments | `serve`, `--stdio` |
| Remote URL (if you use remote access) | `https://<name>.<tailnet>.ts.net/mcp`, Streamable HTTP |

See [The same block everywhere](./index.md#the-same-block-everywhere) for the Windows rules, and [Any other MCP client](./other-clients.md) for the details of each connection type.

## What to know

- Your client sees one tool, `deskuse`. To list 41 tools instead (`deskuse` plus 40 fine-grained ones), add `--full-tools` after `--stdio` in the arguments. See [Tool reference](../reference/tools.md).
- Approval prompts are off by default: high-risk actions, such as clicking a "Delete" button, closing a window or running `Remove-Item`, run without asking. `--strict-approvals` turns them on: a Windows dialog on your PC then asks you before each one, and without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds. See [Strict approvals](../guides/strict-approvals.md). A pattern-based list of destructive actions is always denied; it is not a sandbox. See [Security model](../concepts/security-model.md).
- To stop the AI at once, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. This stops the AI in every app that uses DeskUse on this desktop. To let it go on, press **Resume** in the pill at the top of the screen. Read [Limits of stdio mode](./index.md#limits-of-stdio-mode).
- What the server observes, including screenshots, goes to Devin Desktop and its model provider. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as it is. See [What leaves your PC](../concepts/privacy.md).

## Help us confirm it

If you use Devin Desktop on Windows, a short report makes this page useful: which file or screen you used, the exact JSON that worked, and the Devin Desktop version. [Report your result](./index.md#report-your-result).

Related: [All clients](./index.md) · [Cursor](./cursor.md) · [Any other MCP client](./other-clients.md)
