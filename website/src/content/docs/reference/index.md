---
title: "Reference"
description: Reference for DeskUse, covering the deskuse tool and the 41-tool list, the command line, config.json, the policy file, HTTP endpoints and error codes.
sidebar:
  label: Overview
  order: 0
---

The reference lists every tool, command-line flag, configuration key and policy setting, with exact names, defaults and limits.

| Page | What it covers |
| --- | --- |
| [Tools](./tools.md) | The unified `deskuse` tool and its actions, and the 41 tools listed by `--full-tools` |
| [Command line](./cli.md) | `deskuse [--config <path>] [--lang <tag>] [command]` and every flag |
| [Configuration](./config.md) | Every key of `config.json` and the data folder layout |
| [Policy](./policy.md) | `policy.yaml`, the policy levels and the rules that always deny |
| [HTTP API](./http-api.md) | The MCP endpoint, OAuth endpoints and the local console API |
| [Error codes](./error-codes.md) | Every error code a tool call can return |

## At a glance

| Topic | Key facts |
| --- | --- |
| Tools | One tool, `deskuse`, by default. `--full-tools` lists 41: `deskuse` plus 20 desktop, 5 shell and process, 5 file, 6 document and 4 browser tools. |
| Commands | `serve`, `connect`, `autostart`, `guest-agent`, `doctor`, `benchmark`, `build-skill`, `tools`, `config`, and `chrome-install`, `chrome-uninstall` and `chrome-status` for the Chrome extension. No command means `serve --open-ui`. |
| Configuration | `%LOCALAPPDATA%\DeskUse\config.json`, created on first start. `serve` flags override it for one run. |
| Policy | `policy.yaml` in the same folder. Edits are picked up without a restart. One default for every language; an existing file is not updated by a new version. |
| UI language | English, Japanese or Simplified Chinese, from `--lang`, `DESKUSE_LANG`, `language` in `config.json`, or the Windows display language. What the server sends to the model is always English. |
| Network | Listens on `127.0.0.1:18765` by default. The MCP endpoint is `/mcp`. |

## Check your installation

```powershell
deskuse.exe --version
deskuse.exe doctor
deskuse.exe tools
```

`doctor` prints a JSON report (UI language, monitors, OCR availability, tunnel helpers, Chrome reachability) and changes nothing. `tools` prints the tool list for the current configuration.
