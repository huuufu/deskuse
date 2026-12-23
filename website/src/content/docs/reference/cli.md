---
title: "Command-line reference"
description: "All deskuse commands and flags with defaults: serve, connect, doctor, tools, config, autostart, benchmark, build-skill and guest-agent."
sidebar:
  label: Command line
  order: 20
---

`deskuse.exe` takes two optional global options, `--config <path>` and `--lang <tag>`, and one command; with no command it runs `serve --open-ui`.

This page documents version 2.2.0. The flags were checked against their definitions in `crates/winuse-cli/src/main.rs`.

## Synopsis

```text
deskuse.exe [--config <CONFIG>] [--lang <TAG>] [COMMAND] [OPTIONS]
```

| Command | What it does | Writes to disk |
| --- | --- | --- |
| (none) | Same as `serve --open-ui` | yes |
| [`serve`](#serve) | Starts the MCP server (HTTP with OAuth, tunnel, tray and console; or stdio) | yes |
| [`connect`](#connect) | Adds DeskUse to the AI clients on this PC, takes it out again, or lists them | the files of the clients, not when it only lists |
| [`autostart`](#autostart) | Turns starting with Windows on or off, or shows its status | registry only (`--enable`, `--disable`) |
| [`guest-agent`](#guest-agent) | Runs the guest agent used by the `sandbox` and `hyperv` isolation modes | yes |
| [`doctor`](#doctor) | Prints an environment report as JSON | no |
| [`benchmark`](#benchmark) | Runs observation and file-search timings | no |
| [`build-skill`](#build-skill) | Writes the skill ZIP for the Gemini app | the ZIP (and its folder) only |
| [`tools`](#tools) | Prints the tool list for the loaded configuration | no |
| [`config`](#config) | Changes the tunnel mode, the public base URL or the UI language in `config.json`, or prints the configuration | yes, except `--show` alone |
| [`chrome-install`, `chrome-uninstall`, `chrome-status`](#chrome-install-chrome-uninstall-chrome-status) | Sets up or removes the DeskUse Chrome extension for this Windows user, or shows whether it is connected | yes, except `chrome-status` (it only removes leftover files of hosts that ended) |
| `help` | Prints help for the program or a command | no |

The examples use the install path `C:\Tools\deskuse\deskuse.exe`:

```powershell
C:\Tools\deskuse\deskuse.exe doctor
C:\Tools\deskuse\deskuse.exe serve --stdio
```

## Global options

| Option | Value | Default | Effect |
| --- | --- | --- | --- |
| `--config` | path to a `config.json` | `%LOCALAPPDATA%\DeskUse\config.json`, or `%DESKUSE_DATA_DIR%\config.json` when that variable is set | Use this configuration file. Accepted before or after the command. |
| `--lang` | a language tag such as `en`, `ja`, `zh-CN`, or `auto` | `auto` (see [UI language](#ui-language)) | UI language for this run only; not saved. Accepted before or after the command. To save a language, use [`config --language`](#config). |
| `-h`, `--help` | | | Print help. |
| `-V`, `--version` | | | Print the version (`deskuse 2.2.0`). |

What `--config` changes besides the file location:

- If the file does not set `data_dir`, `policy_path` or `isolation.sandbox_shared_dir`, they are placed in the folder that contains the file. Commands that write the configuration save these values into it.
- A `serve` started with a `--config` other than the default gets its own single-instance lock, so it can run next to an instance that uses the default configuration. Guide: [run a second instance](../guides/dev-instance.md).
- Turning on start at sign-in from such an instance registers its `--config` path too (see [`autostart`](#autostart)).
- See [configuration reference](./config.md#where-configuration-comes-from) for the full rules.

### UI language

The UI language applies to text for people: the console page as first shown (the page has its own language switcher, kept in the browser), the sign-in, consent and error pages, the tray menu and tooltip, the status pill, the approval dialog, tunnel status messages, and the "already running" line. Everything the server sends to the model (tool descriptions, results, error messages) is always English. The UI language does not change what the policy matches: the default policy lists window titles and button labels in English, Japanese and Chinese together (see [policy languages](./policy.md#languages)).

The language is taken from the first of these that names a supported language:

1. `--lang <tag>`;
2. the environment variable `DESKUSE_LANG`;
3. `"language"` in `config.json` (default `"auto"`);
4. the Windows display languages of the current user, most preferred first;
5. English.

`auto` or an empty value skips a step. A value that names no supported language is logged as a warning (`UI language '<tag>' (from <source>) is not available in this build …`) and the next step is tried; it is never an error.

| Item | Rule |
| --- | --- |
| Supported languages | `en`, `ja` and `zh-CN` in the release build. English is always included; a build made with fewer locale features has fewer languages (`doctor` lists them in `ui_locales`). |
| Matching | Case does not matter, and `_` works like `-` (`ja_JP.UTF-8` is read as `ja-JP`). A region variant selects its language: `ja-JP` gives `ja`, `en-GB` gives `en`. `zh`, `zh-CN`, `zh-SG` and `zh-Hans-…` give `zh-CN`. |
| Traditional Chinese | `zh-TW`, `zh-HK`, `zh-MO` and `zh-Hant-…` do not select `zh-CN`; they count as unsupported and the next step is tried, which normally ends in English. |
| Missing translations | A text that a language does not translate yet is shown in English. |

## Running with no command

Starting `deskuse.exe` with no command (for example by double-clicking it) is the same as `deskuse.exe serve --open-ui`: HTTP mode, the tunnel mode from `config.json` (`auto` by default), the tray icon, and the local console opened in the default browser. All other `serve` flags are off.

## Commands

### `serve`

Starts the MCP server. Without `--stdio` it serves Streamable HTTP with OAuth on `server.host`:`server.port` (default `127.0.0.1:18765`), starts the tunnel, the tray icon and the local console. With `--stdio` it speaks MCP over stdin and stdout for a client that starts it.

| Flag | Value | Default | Effect |
| --- | --- | --- | --- |
| `--stdio` | | off | stdio mode: newline-delimited JSON-RPC on stdin and stdout, logs on stderr. No HTTP server, OAuth, tunnel, tray, console or single-instance check, so several of them can run side by side. With `--strict-approvals` it asks in the Windows dialog. The emergency-stop hotkeys, human yield and the live overlay still run unless `--no-guards` is given; the status pill has the buttons to resume and stop. The server exits when stdin closes. An action that is still running then is ended if the app that started the server has ended, else carried out. |
| `--host` | host or IP | `server.host` (`127.0.0.1`) | Bind address for this run only. A non-loopback address makes the MCP and OAuth endpoints reachable from the network; the console still accepts only loopback clients. |
| `--port` | 0 to 65535 | `server.port` (`18765`) | Bind port for this run only. |
| `--tunnel` | `auto`, `tsnet`, `tailscale`, `quick`, `named`, `none` | `tunnel.mode` (`auto`) | Tunnel mode for this run only. `none` also turns tunneling off. How each mode works: [remote access](../guides/remote-access.md), [Cloudflare tunnel](../guides/cloudflare-tunnel.md). |
| `--no-guards` | | off | Do not start the desktop guards: no emergency-stop hotkeys (Ctrl+Alt+F12, Ctrl+Alt+Pause), no human yield, no live overlay (pointer, status pill, lit screen edges). The server also stands alone: a stop or a changed setting at another DeskUse server on the desktop does not reach it, and its own do not reach the others. `control_guard.look_only` and `control_guard.prefer_background` still apply. See [human control](../concepts/human-control.md). |
| `--no-native-dialog` | | off | Do not show approval prompts as a Windows dialog; answer them in the console only. With `--stdio` there is no console, so every such action is denied when the time is over (60 seconds by default). Has an effect only with strict approvals. |
| `--no-tray` | | off | No tray icon. |
| `--no-auto-open-login` | | off | Do not open the Tailscale sign-in or Funnel-enable page in the browser automatically (sets `tunnel.auto_open_login_url` to `false` for this run). |
| `--open-ui` | | off (on when no command is given) | Open the local console in the default browser at start, signed in through a one-time link. |
| `--silent` | | off | Open no browser window at all (overrides `--open-ui`), do not open the sign-in page, and if another instance is already running, exit without a message. The autostart entry uses it. |
| `--full-tools` | | off | List all 41 tools instead of the single `deskuse` tool (sets `compact_tool_mode` to `false` for this run). See [tool reference](./tools.md#one-tool-or-41). |
| `--strict-approvals` | | off | Ask before high-risk (L3) actions for this run (sets `autonomous_mode` to `false`). Approvals are off by default. See [strict approvals](../guides/strict-approvals.md). |

Flag overrides apply to this run only and are not saved to `config.json`.

With `--full-tools` the list has 41 tools: `deskuse` plus 40 fine-grained tools.

**At start (HTTP mode):**

1. The configuration is loaded and, if needed, created: the data folder, `config.json` (with new random secrets on first run), `oauth\`, `logs\`, `exports\` and the sandbox share folder. `policy.yaml` is created from the built-in default if missing.
2. Single instance: if another HTTP-mode instance with the same configuration file is running, the server prints the "already running" line in the UI language, opens that instance's console (unless `--silent`) and exits with status 0. In English the line is `[DeskUse] Already running. Opening the console of the running copy: (http://127.0.0.1:18765/ui)`. The address is the one the running instance left in `console-address.txt` in the data folder, else the configured host and port.
3. The HTTP listener is bound before the tunnel starts. If the port is in use, the server exits with an error.
4. A summary is printed to stderr: the version and UI language tag, tool mode and count, whether approvals are on, the MCP endpoint, tunnel status, a sign-in link when needed, the pairing code, the console URL, the console key (only when `DESKUSE_PRINT_CONSOLE_KEY=1`), the autostart state, the emergency-stop keys (it names a key as working only when Windows gave it to this server or to another DeskUse server on the desktop, says "registration not confirmed yet" before that is known, says "only while the AI works" when another program has the hotkey, and says the hotkey is off with `--no-guards`) and whether human yield is on.

**At shutdown** (tray "Exit", Ctrl+C, or the HTTP server ending), the server stops the tunnel and ends all shell sessions.

**In stdio mode** `--host`, `--tunnel`, `--no-auto-open-login`, `--no-tray`, `--open-ui` and `--silent` have no effect. `--port` opens no port, but it still sets which local port the policy and the Chrome tools treat as the server's own console. `--strict-approvals` does have an effect: every L3 action asks in the Windows dialog. With `--no-native-dialog` as well there is no place to answer, so it waits and then fails with `APPROVAL_TIMEOUT`. The configuration is still loaded and created as in step 1. Limits of stdio mode: [connect your AI client](../clients/index.md).

```powershell
C:\Tools\deskuse\deskuse.exe serve --tunnel none --no-tray
```

### `connect`

Adds DeskUse to the configuration of AI clients on this PC, so that nobody has to edit their files. Without a name it changes nothing: it lists the clients that it finds, and whether they have DeskUse.

```powershell
C:\Tools\deskuse\deskuse.exe connect
C:\Tools\deskuse\deskuse.exe connect cursor codex
```

After a client was added, start it again: most clients read their configuration only at the start.

| Argument | Value | Default | Effect |
| --- | --- | --- | --- |
| `<name> …` | one or more names from the next table | | Add DeskUse to these clients, also to one that is not on the list. With an unknown name nothing is changed at all, and the error lists the names there are. |
| `--all` | | off | Add it to every client that is on the list. A client whose `deskuse` entry is something else is left alone and named. Cannot be combined with names. |
| `--remove` | | off | Together with names or `--all`: take DeskUse out again. |

| Name | Client | What is changed |
| --- | --- | --- |
| `claude-code` | [Claude Code](../clients/claude-code.md) | `~/.claude.json`, or `.claude.json` in the folder that `CLAUDE_CONFIG_DIR` names, by Claude Code itself: DeskUse runs `claude mcp add` with the scope `user`. The command `claude` has to be on `PATH` or in `~/.local/bin`. |
| `claude-desktop` | [Claude Desktop](../clients/claude-desktop.md) | `%APPDATA%\Claude\claude_desktop_config.json`, or the copy of an app from a package (MSIX) when there is one |
| `codex` | [Codex](../clients/codex.md) | `~/.codex/config.toml`, or `config.toml` in the folder that `CODEX_HOME` names |
| `cursor` | [Cursor](../clients/cursor.md) | `~/.cursor/mcp.json` |
| `vscode` | [VS Code with GitHub Copilot](../clients/vscode-copilot.md) | `~/.copilot/mcp-config.json`, or `mcp-config.json` in the folder that `COPILOT_HOME` names |
| `gemini-cli` | [Gemini CLI](../clients/gemini-cli.md) | `~/.gemini/settings.json`, or the same in the folder that `GEMINI_CLI_HOME` names |
| `antigravity` | [Antigravity](../clients/antigravity.md) | `~/.gemini/config/mcp_config.json` |
| `cline` | [Cline](../clients/cline.md) | `~/.cline/data/settings/cline_mcp_settings.json`, or the file that `CLINE_MCP_SETTINGS_PATH` names |

`~` is your user profile folder. For any other client, add the entry [by hand](../clients/index.md#the-same-block-everywhere).

- **What is written:** one entry with the name `deskuse`, the same that the page of the client shows for the setup by hand. It starts the `deskuse.exe` that ran the command, with `serve --stdio`. If the command was given `--config`, the entry has it too, with the full path.
- **What stays:** everything else in the file, down to the comments and line ends in the `config.toml` of Codex. The first time DeskUse changes a file, the file is kept next to it as `<file>.before-deskuse`. The same happens whenever an entry goes that has something of yours in it, a comment included. Where there is such a copy already, the next one is called `<file>.before-deskuse-2`, and so on; none is written over. For Claude Code there is no such copy; if it refuses the new entry, the one from before is put back.
- **An entry that is there already:**

  | The list says | It is | `connect` with its name | `connect --all` |
  | --- | --- | --- | --- |
  | `has DeskUse` | This program with `serve --stdio`, whatever other options it has, such as `--strict-approvals` | Nothing changes | The same |
  | `has DeskUse, but not with this configuration file` | The same, and the command was given a `--config` that the entry does not have | That file is put into the entry | The same |
  | `its entry is out of date: …` | A `deskuse.exe` in another place, or an entry without `serve --stdio` | It gets the new place, or the words that are missing. Its other options, `env` and timeouts stay | The same |
  | `its entry 'deskuse' is something else: …` | A remote address, another program, or a script | It is replaced as a whole | It is left alone, also with `--remove` |

- **After `deskuse.exe` was moved,** run the command again with the program in its new place.
- **A program in a temporary folder:** when you start `deskuse.exe` out of an open zip, Windows runs a copy in a folder that it clears later. `connect` refuses to add that one. Unpack the zip into a folder that stays first.
- **A file that it leaves alone:** a JSON file with comments in it, a file with an error, and a `config.toml` that lists its servers in a form that DeskUse does not change (`mcp_servers = { … }`). The message says why, and to add the entry by hand.
- **The AI cannot use it.** A shell command or a launch that runs `deskuse connect` is refused ([built-in rules](./policy.md#built-in-rules)).
- **In Claude Code** only the scope `user` is looked at and changed. A `deskuse` entry of a single project stays as it is.

The console does the same under **Connect** > **Agent on this PC**, with a button for each client.

Take DeskUse out of every client that is found:

```powershell
C:\Tools\deskuse\deskuse.exe connect --remove --all
```

### `autostart`

Registers or removes a per-user entry that starts the server when you sign in to Windows. No administrator rights are needed.

| Flag | Value | Default | Effect |
| --- | --- | --- | --- |
| `--enable` | | off | Write the value `DeskUseRS` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` for the executable that is running, and clear a "disabled" mark set in Task Manager (`...\Explorer\StartupApproved\Run`). Cannot be combined with `--disable`. |
| `--disable` | | off | Delete that value. Cannot be combined with `--enable`. |
| `--status` | | (default action) | Print the status. Also what happens with no flag. |

The registered command is `"%SystemRoot%\System32\wscript.exe" //B "<exe folder>\start-deskuse-autostart.vbs"` when that script is next to the executable, otherwise `"<exe path>" serve --silent`.

When the process that turns autostart on was started with a `--config` file other than the default (the `autostart --enable` command itself, or the console and tray of a `serve` instance), the command carries that file as an absolute path: `… start-deskuse-autostart.vbs" --config "<path>"`, or `"<exe path>" --config "<path>" serve --silent`. A `start-deskuse-autostart.vbs` from an older bundle does not pass arguments on; then the program is registered directly, which shows a console window at sign-in. No other option is carried over (`--lang`, `--strict-approvals`, `--tunnel`, `--port`, `--full-tools`): set those in `config.json`. There is one registry value per Windows user, so the instance that turned autostart on last is the one that starts.

Every form prints the status as JSON:

| Field | Meaning |
| --- | --- |
| `enabled` | The Run value exists, is not disabled in Task Manager, and its target file exists. |
| `approved` | Not disabled in Task Manager. |
| `target_exists` | The file the command points to exists. |
| `matches_this_exe` | The command points to the executable that printed the status. |
| `command` | The registered command line, or `null`. |
| `registry_key` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` |
| `value_name` | `DeskUseRS` |

```powershell
C:\Tools\deskuse\deskuse.exe autostart --enable
```

Guide: [start with Windows](../guides/autostart-and-tray.md).

### `guest-agent`

Runs the guest agent: a small HTTP server that performs GUI actions on the machine it runs on, for the `sandbox` and `hyperv` isolation modes. You install and start it inside the VM or Windows Sandbox yourself. Read [isolation modes](../concepts/isolation-modes.md) first.

| Flag | Value | Default | Effect |
| --- | --- | --- | --- |
| `--host` | host or IP | `127.0.0.1` | Bind address. |
| `--port` | 0 to 65535 | `18945` | Bind port. |
| `--token` | string | `isolation.guest_agent_token` from `config.json` | Bearer token required on every `/api/*` call. An empty or blank token stops the command before it listens, with an error that starts `refusing to start the guest agent without a token`. |

The guest agent uses plain HTTP, the built-in default policy, no approval flow and no guards. Its routes: [HTTP reference](./http-api.md#guest-agent-api). It loads and, if needed, creates the configuration like `serve`, which fills an empty `isolation.guest_agent_token` with a new random value, so without `--token` it always has a token.

```powershell
C:\Tools\deskuse\deskuse.exe guest-agent --host 0.0.0.0 --port 18945 --token <token>
```

### `doctor`

Prints a JSON report about the PC and changes nothing. It reads the configuration without creating it, runs `tailscale status --json` if `tailscale.exe` is found, and makes one HTTP request to the Chrome DevTools URL. No flags.

| Field | Meaning |
| --- | --- |
| `version` | Program version. |
| `ui_lang` | UI language chosen for this run (see [UI language](#ui-language)), for example `en`. |
| `ui_lang_source` | Where it came from: `cli_flag`, `env`, `config`, `system` (Windows display language) or `fallback` (English because nothing else matched). |
| `ui_locales` | Languages compiled into this executable, English first: `["en", "ja", "zh-CN"]` in the release build. |
| `ui_locale_untranslated_keys` | Per language, the number of interface texts it does not translate (shown in English instead). |
| `system_ui_languages` | The Windows display languages of the current user, most preferred first, for example `["ja-JP", "en-US"]`. |
| `autonomous_mode` | `true` when approvals are off (the default). |
| `compact_tool_mode` | `true` when only `deskuse` is listed (the default). |
| `autostart` | The `autostart` status object (see above). |
| `config_path` | Configuration file in use. |
| `policy_path` | Policy file in use. |
| `elevated_admin` | The process runs elevated (as administrator). |
| `msix_de_elevation_active` | Same value as `elevated_admin`. |
| `monitors_count` | Number of monitors. |
| `monitors` | Per monitor: `index`, `name`, `is_primary`, `rect`, `work_rect`, `dpi_x`, `dpi_y`, `scale_factor`. |
| `visible_windows_count` | Number of visible top-level windows. |
| `winrt_ocr_available` | Windows OCR can be used for the current user. |
| `tsnet_sidecar_exe` | Path of `deskuse-tsfunnel.exe` if found, else `null`. |
| `tsnet_state_dir` | Folder where the bundled Tailscale node keeps its state. |
| `tailscale_exe` | Path of an installed `tailscale.exe`, else `null`. |
| `system_tailscale_running` | The installed Tailscale client reports that it is running. |
| `tailscale_permanent_mcp_url` | `https://<machine DNS name>/mcp` from the installed Tailscale client, else `null`. |
| `cloudflared_exe` | Path of `cloudflared.exe` if found, else `null`. |
| `chrome_cdp_reachable` | A Chrome DevTools endpoint answered at `chrome_cdp_url`. |
| `chrome_cdp_url` | `system_tools.chrome_cdp_url` (default `http://127.0.0.1:9222`). |

The `--help` text mentions UI Automation, but the report has no UI Automation field.

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

### `benchmark`

Times screen observations and one file search. It reads the configuration without creating it and uses the built-in default policy, not your `policy.yaml`. No reference numbers are published.

| Flag | Value | Default | Effect |
| --- | --- | --- | --- |
| `--runs` | integer | `3` | Number of observations of monitor 0 (at least 1). |
| `--ocr` | | off | Force OCR on in each run. Without it OCR is forced off (the automatic OCR fallback is not used). |

Output lines:

| Line | Measures |
| --- | --- |
| `Run #N: WxH \| elements=… \| screenshot=…ms \| uia=…ms \| ocr=…ms \| som+resize=…ms \| jpeg=…ms \| TOTAL=…ms (… KB)` | One observation: image size, element count, capture, UI Automation walk, OCR, masking, scaling, text redaction and drawing the marks, image encoding, the whole call, and the encoded size. |
| `Run #N: capture unavailable in current desktop session (…)` | The capture failed, for example on a locked screen. |
| `FS Search benchmark: scanned … files -> … matches in …ms (wall …ms)` | One case-sensitive search for `WinUse` in `*.rs` files under the current folder, stopped at 100 matches. Depends entirely on where you run it. |
| `Average desktop_observe total: …ms (…)` | Mean of the successful runs; printed only if at least one run succeeded. |

```powershell
C:\Tools\deskuse\deskuse.exe benchmark --runs 5
```

### `build-skill`

Writes `deskuse-computer-use.zip`, which contains one file, `SKILL.md`, at the top level of the archive, for upload to the Gemini app. It reads the configuration without creating it and prints the path of the ZIP. Guide: [the Gemini skill](../guides/gemini-skill.md).

| Flag | Value | Default | Effect |
| --- | --- | --- | --- |
| `--output-dir` | folder | `<data folder>\exports` | Where to write the ZIP. |

```powershell
C:\Tools\deskuse\deskuse.exe build-skill --output-dir C:\Tools\deskuse
```

### `tools`

Prints `Total tools: N` and one line per tool (`name - description`) for the loaded configuration: 1 tool by default, 41 when `config.json` has `"compact_tool_mode": false`. It has no `--full-tools` flag. It reads the configuration without creating it. No flags.

```powershell
C:\Tools\deskuse\deskuse.exe tools
```

### `config`

Saves the tunnel mode, the public base URL or the UI language to `config.json`, or prints the configuration. Other keys are changed in the console's **Settings** view or by editing `config.json` (see [configuration reference](./config.md)).

| Flag | Value | Default | Effect |
| --- | --- | --- | --- |
| `--tunnel-mode` | `auto`, `tsnet`, `tailscale`, `quick`, `named`, `none` | | Save `tunnel.mode`, and set `tunnel.enabled` to `false` for `none`, `true` otherwise. |
| `--public-base-url` | URL | | Save `server.public_base_url`. |
| `--language` | `auto` or a language tag | | Save `language`. A tag is saved as the supported language it selects (`ja-JP` is saved as `ja`); `auto` or an empty value saves `auto`. A tag that selects no supported language stops the command with `unsupported language '<tag>'; available: auto, en, ja, zh-CN` and saves nothing. Takes effect at the next start. |
| `--show` | | (default action) | Print the configuration as JSON. Also what happens with no flag, and after a save when `--show` is given too. |

`--language` saves the setting; the global `--lang` only applies to one run and is not saved. The rules for tags are under [UI language](#ui-language).

When something was saved, the command prints `Saved updated config to <path>`. The printed configuration replaces six secrets with `***REDACTED***` (an empty value stays empty): `auth.oauth_signing_secret`, `auth.static_client_secret`, `auth.local_bearer_token`, `tunnel.tsnet_auth_key`, `tunnel.named_tunnel_token`, `isolation.guest_agent_token`. `auth.static_client_id` is printed as is.

With `--tunnel-mode`, `--public-base-url` or `--language` the configuration is loaded and created like `serve`; `--show` alone only reads it.

```powershell
C:\Tools\deskuse\deskuse.exe config --tunnel-mode none
C:\Tools\deskuse\deskuse.exe config --language ja
```

### `chrome-install`, `chrome-uninstall`, `chrome-status`

Set up the DeskUse extension for Chrome, Edge and Chromium of the current Windows user. No flags. Guide: [Chrome extension](../guides/chrome-extension.md).

| Command | What it does |
| --- | --- |
| `chrome-install` | Writes the extension to `%LOCALAPPDATA%\DeskUse\chrome-extension` and the native messaging manifest to `%LOCALAPPDATA%\DeskUse\chrome-host`, registers the host under `HKCU\Software\…\NativeMessagingHosts\com.deskuse.chrome_bridge` for the three browsers, and sets `system_tools.enable_chrome_extension` to `true`. A connected extension is asked to reload itself with the new files. |
| `chrome-uninstall` | Sets `system_tools.enable_chrome_extension` to `false`, then removes the registration and the extension folder. A host of a browser that is still running keeps working until the extension is removed in `chrome://extensions` or the browser closes. |
| `chrome-status` | Prints the discovery folder, the running hosts and what the extension answers: its version, whether it is stopped and the tabs it is debugging. |

The manifest allows two extension IDs: the one of the extension loaded unpacked from `chrome-extension` and, from 2.1.1 on, the one of its Chrome Web Store copy. It names the `deskuse.exe` that ran `chrome-install`, and the bridge serves only DeskUse servers started from that same file, and those whose file was renamed in the same folder while they ran: after moving or updating the program, run `chrome-install` again. DeskUse servers that are running keep their tool list until they are restarted.

These three commands, and the form in which Chrome starts the program as the host (`deskuse.exe chrome-extension://<id>/`), cannot be run through the shell or launch tools: the policy denies them with `own_chrome_bridge_command_blocked`.

```powershell
C:\Tools\deskuse\deskuse.exe chrome-install
C:\Tools\deskuse\deskuse.exe chrome-status
```

## Which commands write to disk

| Command | Writes |
| --- | --- |
| no command, `serve`, `guest-agent`, `config --tunnel-mode`, `config --public-base-url`, `config --language` | Creates the data folder with `oauth\`, `logs\`, `exports\` and the sandbox share folder; writes `config.json` when it is new or a value was filled in. `serve` (HTTP and stdio) also creates `policy.yaml` if missing; in HTTP mode it writes `console-address.txt` at start and `oauth\store.json` when clients register and tokens are issued, and the tunnel writes `tsnet_state\` or `cf_quick_home\`. |
| `connect` with names or `--all` | The file of each of these clients, creating its folder if needed, and a copy from before next to it, `<file>.before-deskuse`. For Claude Code, what its own command writes. |
| `autostart --enable`, `autostart --disable` | The HKCU Run value only. |
| `build-skill` | The ZIP, creating the output folder if needed; an existing ZIP is replaced. |
| `chrome-install`, `chrome-uninstall` | `chrome-extension\` and `chrome-host\` in `%LOCALAPPDATA%\DeskUse`, the native messaging host values under HKCU, and `system_tools.enable_chrome_extension` in `config.json` (the configuration is loaded and created like `serve`). |
| `chrome-status` | Nothing, except removing discovery files of hosts that no longer run from `%LOCALAPPDATA%\DeskUse\chrome-bridge`. |
| `connect` without a name, `doctor`, `benchmark`, `tools`, `config --show`, `autostart --status` | Nothing. |

Folder layout: [data folder](./config.md#data-folder-layout).

## Exit status

A command that succeeds exits with 0, including `serve` when another instance is already running. Invalid arguments (an unknown flag, or two flags that exclude each other) print a lowercase `error: <message>` and a usage line to stderr and exit with 2 (the behavior of clap, the argument parser). A command that starts and then fails prints `Error: <message>` to stderr and exits with 1 (the standard behavior of the Rust runtime for an error returned from `main`). `connect` does so too when it did not work for one of several clients; the others are changed all the same. Other exit codes are not defined by the program.

## Environment variables

`DESKUSE_DATA_DIR` moves the default data folder, `DESKUSE_LANG` sets the UI language (below `--lang`, above `config.json`), `DESKUSE_PRINT_CONSOLE_KEY=1` prints the console key at start, and `RUST_LOG` overrides `log_level`. Full list: [environment variables](./config.md#environment-variables).

## Related pages

- [Configuration reference](./config.md)
- [Tool reference](./tools.md)
- [Connect your AI client](../clients/index.md)
- [Quick start](../start/quickstart.md)
