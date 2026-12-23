---
title: "Configuration reference (config.json)"
description: Every key of config.json with type, default and effect, the data folder layout, environment variables, and which keys are read but unused.
sidebar:
  label: Configuration
  order: 30
---

DeskUse reads its settings at start from `config.json` in the data folder (`%LOCALAPPDATA%\DeskUse` by default); `serve` flags override some keys for one run, and the console can change some of them while the server runs.

This page documents version 2.2.0 and was checked against its source code, `crates/winuse-common/src/config.rs`. The policy file `policy.yaml` has its own page: [policy reference](./policy.md).

## Where configuration comes from

1. **`config.json`.** Default path `%LOCALAPPDATA%\DeskUse\config.json`. If the environment variable `DESKUSE_DATA_DIR` is set and not empty, the default data folder is that folder instead. The global option `--config <path>` uses any other file.
2. **`serve` flags** override keys in memory for that run; they are not saved. See [`serve`](./cli.md#serve).
3. **The UI language** is the one setting with more sources: `--lang`, then `DESKUSE_LANG`, then `language` below. See [UI language](./cli.md#ui-language).
4. **`policy.yaml`**, a separate file at `policy_path`. See [policy reference](./policy.md).

There are no other sources: no registry settings and no `.env` file.

Rules for `config.json`:

- **Created on first start.** `serve`, `guest-agent` and the writing forms of `config` create the file with defaults and newly generated random secrets if it does not exist, and fill in an empty secret or path.
- **Missing keys take their defaults.** You can write only the keys you want to change. Keys the program does not know are ignored.
- **Read at start.** What you change in the file by hand takes effect at the next start; the file is not watched (unlike `policy.yaml`).
- **The console changes some keys.** Its **Settings** view writes 25 of them to the file: the overlay, how you take over, the pictures, the tool groups, approvals and the language. Some of them hold at once, the rest at the next start; see the table below. A setting given on the command line is shown as such and cannot be changed there, and secrets are not among them. Only the changed values are replaced: the rest of the file stays as it is, also keys the program does not know. If the file is gone or not valid JSON, the console says so and writes nothing. Only turning `look_only` on or off still works then; it holds until the server ends.
- **Saved atomically** through `config.json.tmp`, then renamed.
- **Invalid JSON** stops every command with `failed parsing config JSON at <path>`; a value of the wrong type gives `failed decoding config JSON at <path>`.
- **No `autonomous_mode` key** (a file from an older version): it is treated as `true` and a warning is logged.
- **With `--config`:** `data_dir`, `policy_path` and `isolation.sandbox_shared_dir` that are not set in the file are placed in the folder that contains the file. Commands that write the configuration save those values into it.
- **Without `--config`:** a `data_dir` set in the file moves the data folder (policy, OAuth store, tunnel state), but the configuration file itself is still read from the default path.

Which settings of the console hold at once, and for which servers:

| Setting | Holds | For which servers |
| --- | --- | --- |
| `control_guard.look_only`, turned on | at once | Every DeskUse server on this Windows desktop, also those that an app started over stdio, whichever `config.json` they use. The tray menu does the same. A server that starts later goes by its own `config.json`. |
| `control_guard.look_only`, turned off | at once | This server, and the others on the desktop that run from the same `deskuse.exe` file and use the same `config.json`. One of the same file with another `config.json` goes back to what its own `config.json` says. |
| `control_guard.prefer_background`, `count_remote_input`, `resume_after_idle_sec`, `enable_amber_border`, and everything in `control_guard.overlay` | at once | This server, and the others on the desktop that run from the same `deskuse.exe` file and use the same `config.json`. |
| All others | at the next start of a server | Every server that starts with this `config.json`. |

A server that runs with `--no-guards` is not connected to the others: it does not hear what is changed there, and a change in its own console stays with it and the file. In that console `look_only` and `prefer_background` can be changed, but not the rest of `control_guard`.

A minimal file that changes two settings:

```json
{
  "autonomous_mode": false,
  "system_tools": { "enable_browser": false }
}
```

## Keys

Types: `string`, `bool`, integer types (`u8`, `u16`, `u32`, `u64`, `usize`, unsigned), `f64` (number), `string[]` (array of strings). **Secret** marks a value that grants access; keep it private.

### Top level

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `data_dir` | string | `%LOCALAPPDATA%\DeskUse` (see above) | Folder for all state. Layout: [data folder](#data-folder-layout). |
| `policy_path` | string | `<data_dir>\policy.yaml` | Policy file. |
| `autonomous_mode` | bool | `true` | `true`: high-risk (L3) actions run without asking, so approvals are off. `false`: they need your approval, as with `--strict-approvals`. What this means in practice: [security model](../concepts/security-model.md), [strict approvals](../guides/strict-approvals.md). |
| `compact_tool_mode` | bool | `true` | `true`: `tools/list` shows only `deskuse`. `false`: 41 tools, as with `--full-tools`. See [tool reference](./tools.md#one-tool-or-41). |
| `auto_open_pip` | bool | `true` | Not used in this version. |
| `start_minimized` | bool | `false` | Not used in this version. |
| `log_level` | string | `"INFO"` | Log filter (case-insensitive, for example `debug`, `warn`), used when `RUST_LOG` is not set. The log goes to stderr only. It is not the HTTP request log `logs\mcp-http.log` (see [data folder layout](#data-folder-layout)), which this key does not affect. |
| `language` | string | `"auto"` | UI language: `"auto"` follows the Windows display language; otherwise a tag such as `"en"`, `"ja"` or `"zh-CN"`. `--lang` and `DESKUSE_LANG` take precedence. A value that selects no supported language is skipped with a warning in the log. Set with `config --language`. Rules: [UI language](./cli.md#ui-language). A file from an older version without this key reads as `"auto"`. |

### `server`

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `host` | string | `"127.0.0.1"` | Bind address. `serve --host` overrides it. |
| `port` | u16 | `18765` | Bind port. Also used to recognize the local console address, which the AI is not allowed to open. `serve --port` overrides it. |
| `public_base_url` | string | `""` | Public origin to advertise (for example `https://<name>.example.com`) when no tunnel provides one, for example behind your own reverse proxy with `tunnel.mode` `none`. Set with `config --public-base-url`. |
| `allowed_origins` | string[] | `["https://gemini.google.com", "https://aistudio.google.com", "http://127.0.0.1", "http://localhost"]` | Not used in this version. The MCP and OAuth endpoints answer any origin (`Access-Control-Allow-Origin: *`). |

### `auth`

How remote clients use these values: [remote authentication](../concepts/remote-auth.md).

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `require_auth` | bool | `true` | `false` removes authentication from `/mcp` entirely, for every client that can reach the port or the tunnel. |
| `oauth_signing_secret` | string | 48 random letters and digits | **Secret.** Not used to sign anything in this version (tokens are random strings looked up in the store); only removed from tool output. |
| `static_client_id` | string | `winuse-` + 16 hex digits | A pre-registered OAuth client, with redirect URIs `https://gemini.google.com` and `http://127.0.0.1` and client authentication `client_secret_post`. |
| `static_client_secret` | string | 32 random letters and digits | **Secret.** Secret of that client. |
| `local_bearer_token` | string | `wu_` + 36 random letters and digits | **Secret.** Bearer token accepted on `/mcp` only for direct loopback connections without proxy headers (refused through the bundled Tailscale sidecar; untested through other tunnels), and on the read and maintenance console APIs. See [HTTP reference](./http-api.md#authentication). |
| `access_token_ttl_sec` | u64 | `43200` (12 hours) | Lifetime of OAuth access tokens. |
| `refresh_token_ttl_sec` | u64 | `2592000` (30 days) | Lifetime of OAuth refresh tokens. |
| `require_pairing_code` | bool | `true` | Require the 6-digit pairing code on the consent page. |

### `tunnel`

How the modes work: [remote access](../guides/remote-access.md), [Cloudflare tunnel](../guides/cloudflare-tunnel.md).

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `enabled` | bool | `true` | Master switch for the tunnel. |
| `mode` | string | `"auto"` | `auto`, `tsnet` (also accepted: `tsnet_embedded`, `embedded`), `tailscale` (`tailscale_funnel`, `funnel`), `quick` (`cloudflare_quick`), `named` (`cloudflare_named`), `none`. Set with `config --tunnel-mode`; `serve --tunnel` overrides it. |
| `cloudflared_path` | string | `""` | Path of `cloudflared.exe`. Empty: `C:\Program Files (x86)\cloudflared\`, then `C:\Program Files\cloudflared\`, then `PATH`. |
| `tailscale_path` | string | `""` | Path of `tailscale.exe`. Empty: `C:\Program Files\Tailscale\`, then `C:\Program Files (x86)\Tailscale\`, then `PATH`. |
| `tsnet_path` | string | `""` | Path of the bundled sidecar `deskuse-tsfunnel.exe`. Empty: next to `deskuse.exe`, then `<data_dir>\bin\`, then `PATH`. |
| `tsnet_hostname` | string | `"deskuse"` | Name of the bundled Tailscale node; the first part of the `https://<name>.<tailnet>.ts.net` address. |
| `tsnet_auth_key` | string | `""` | **Secret.** Optional Tailscale auth key for signing in without a browser. It is passed to the sidecar on its command line, where other local programs can read it. |
| `auto_open_login_url` | bool | `true` | Open the Tailscale sign-in or Funnel-enable page in the browser automatically. `serve --no-auto-open-login` and `--silent` turn it off for one run. |
| `named_tunnel_token` | string | `""` | **Secret.** Cloudflare named-tunnel token. A non-empty value makes `auto` choose the named tunnel. Passed to `cloudflared` on its command line. |
| `public_hostname` | string | `""` | Host name of the Cloudflare named tunnel, used only to show and advertise the address (`https://<public_hostname>`); it is not checked against Cloudflare. |
| `auto_restart` | bool | `true` | Restart a tunnel process that exits unexpectedly, after 3, 6, 12, 24, then 30 seconds. |

### `capture`

How these are used: [observation](../concepts/observation.md).

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `max_image_edge` | u32 | `1280` | Longest edge, in pixels, of screenshots sent to the client, also of the enlarged pictures of `zoom` and of a picture read from the clipboard. |
| `image_format` | string | `"JPEG"` | `"PNG"` (any case) sends PNG; any other value sends JPEG. |
| `jpeg_quality` | u8 | `78` | JPEG quality, limited to 40 to 98. |
| `som_max_elements` | usize | `120` | Maximum numbered elements per observation (UI Automation plus OCR). |
| `enable_ocr_fallback` | bool | `true` | Run OCR automatically when UI Automation finds too few elements. |
| `ocr_min_uia_elements` | usize | `8` | "Too few" for that fallback. A window with fewer controls that have a name or a value than this, not counting its title bar, menus and scroll bars, counts as one that shows its text only in the picture (see [`wait`](./tools.md#desktop_wait)). |
| `uia_max_depth` | u32 | `14` | How deep the UI Automation tree is walked. |
| `uia_timeout_sec` | f64 | `2.5` | Time limit for collecting UI Automation elements. |

### `isolation`

Only `host` is a complete mode. Read [isolation modes](../concepts/isolation-modes.md) before changing these.

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `default_mode` | string | `"host"` | Mode at start: `host`, `vdesktop`, `sandbox`, `hyperv`. A guest mode here also allows `switch_mode` to the guest modes. |
| `guest_agent_host` | string | `"127.0.0.1"` | Address of the guest agent, used by both `sandbox` and `hyperv`. `switch_mode` to a guest mode is refused while it is a loopback address in any spelling (the default `127.0.0.1`, `localhost`, `[::1]`, `0.0.0.0` and similar), empty or not a plain host name or address, unless `default_mode` is a guest mode. |
| `guest_agent_port` | u16 | `18945` | Port of the guest agent. |
| `guest_agent_token` | string | 32 random letters and digits | **Secret.** Bearer token for the guest agent; also the default `--token` of [`guest-agent`](./cli.md#guest-agent). |
| `hyperv_vm_name` | string | `""` | Not used in this version. |
| `sandbox_shared_dir` | string | `<data_dir>\sandbox_share` | The folder is created at start; it is not otherwise used in this version. |
| `vdesktop_name` | string | `"DeskUseDesktop"` | Not used in this version. |

### `control_guard`

What these protect: [human control](../concepts/human-control.md). `serve --no-guards` turns off everything in this section for one run, except `look_only` and `prefer_background`. Such a server also stands alone: a stop at another DeskUse server on the desktop does not reach it, and its own does not reach the others.

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `look_only` | bool | `false` | `true`: the AI may look, but not change anything. Mouse, keyboard, window changes, program starts, clipboard writes, commands, file writes and everything that acts in the browser fail with [`LOOK_ONLY`](./error-codes.md#look_only). Looking and reading still work. Turning it on in the console or the tray also ends commands that are running and open approval questions. It is "Look, but do not touch" in the console and in the tray menu. |
| `prefer_background` | bool | `false` | `true`: a call that names a window and leaves `background` open uses the window where it is, behind yours, and brings it to the front only when nothing but real input does what is asked. `launch_app` opens its window behind yours. Your mouse and keyboard do not pause what happens in the background. It is "Work in the background where it can" in the console. Guide: [work in the background](../guides/work-in-background.md). |
| `enable_human_yield` | bool | `true` | Watch the physical mouse and keyboard. Input during an AI action pauses the AI. Input just before an action, or before a window is brought to the front, makes the action wait. What the AI does in the background is not affected. |
| `count_remote_input` | bool | `false` | `true`: input that another program sends counts like yours and pauses the AI too. For a person who uses this PC through remote-control software or an input aid that sends its input by program. Any other program that sends input then interrupts the AI as well. Such input never counts as a sign that a person is at the PC when an approval is answered. |
| `resume_after_idle_sec` | u32 | `10` | A pause that your input caused ends by itself after this many seconds without input. The status pill counts them down. `0`: it ends only when you press resume. While `overlay.status` is off it works like `0`, because control must not go back unannounced. If you interrupt the AI again within 30 seconds after it resumed by itself, that pause ends only when you press resume. A takeover and an emergency stop never end by themselves. |
| `human_yield_cooldown_ms` | u64 | `1500` | An action with the mouse or keyboard, and one that brings a window to the front, begins only when you have not used them for this long. It waits for the rest of this time. While you are in control at another DeskUse server, `resume_after_idle_sec` counts instead if it is longer (10 seconds when that is 0 or the pill is off). If you go on for about 4 seconds, it fails with [`USER_CONTROL`](./error-codes.md#user_control). `0` turns the wait off. |
| `enable_amber_border` | bool | `true` | Light up the edges of all screens while the AI is in control. |
| `enable_global_hotkey` | bool | `true` | Stop the AI with Ctrl+Alt+F12 and Ctrl+Alt+Pause. Windows gives a hotkey to one program, so one DeskUse server on the desktop has it and passes the stop on to the others; when it ends, another one takes the hotkey over. While a program of another kind has it, the keys stop the AI only while it is at work, to the end of a command that runs, and for a minute after its last action. This needs `enable_human_yield`. With `false`, this server neither asks for the hotkey nor looks for the keys, but a stop at another server still reaches it. |
| `consent_countdown_sec` | u32 | `0` | Not used in this version. |

What `overlay` contains is described next.

### `control_guard.overlay`

The live overlay shows what the AI is doing on the desktop. These keys change only what is drawn, with one exception: without the status pill, a pause does not end by itself (see `resume_after_idle_sec` above). Clicks go through the overlay, except on the buttons of the pill. It is never in the screenshots that the AI gets.

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `pointer` | bool | `true` | Draw the pointer of the AI with its light and label, the rings of a click, and the frame around the control that is about to be used. Without it, [`point`](./tools.md#desktop_point) fails with `NOT_SUPPORTED`. |
| `status` | bool | `true` | Show the status pill at the top of the screen. It says what is happening, shows what [`notify`](./tools.md#desktop_notify) and [`request_human`](./tools.md#desktop_request_human) say, and has the **Resume** and **Stop** buttons while you are in control. |
| `linger_sec` | u32 | `12` | Seconds the overlay stays after the last action of the AI. Limited to 1 to 600. |
| `motion` | string | `"auto"` | `"auto"` follows the animation setting of Windows, `"full"` always moves, `"reduced"` never does. |
| `show_in_recordings` | bool | `false` | `true`: the overlay is visible in screen recordings and screen sharing too. |

An example that keeps the pill, turns the lit edges and the pointer off, and gives control back after 20 seconds:

```json
{
  "control_guard": {
    "enable_amber_border": false,
    "resume_after_idle_sec": 20,
    "overlay": { "pointer": false }
  }
}
```

### `system_tools`

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `enable_shell` | bool | `true` | Offer the shell tools (`shell_start`, `shell_read`, `shell_input`, `shell_kill`, `sys_list_processes`). |
| `enable_filesystem` | bool | `true` | Offer the file tools (`fs_*`). It also covers `wait` with `path` and `clipboard` with `paths`. |
| `enable_documents` | bool | `true` | Offer the document tools (`doc_*`). |
| `enable_browser` | bool | `true` | Offer the browser tools (`browser_*`). |
| `shell_default_timeout_sec` | u64 | `30` | How long `shell_start` waits before returning when the call gives no `timeout_ms`. |
| `max_file_read_bytes` | usize | `2097152` (2 MiB) | Largest file `fs_read` accepts. Values below 65536 act as 65536. |
| `max_search_results` | usize | `150` | Matches returned by `fs_search` when the call gives no `max_results`, limited to 1 to 500. The `fs_search` schema advertises the same number as its default. |
| `allowed_roots` | string[] | `[]` | When not empty, writes (`fs_write`, `fs_edit`, `doc_excel_write`, `doc_word_write`) outside these folders are denied. It does not limit reading or shell commands. |
| `chrome_cdp_url` | string | `"http://127.0.0.1:9222"` | Chrome DevTools endpoint for the browser tools and `doctor`. |
| `enable_chrome_extension` | bool | `false` | Offer the `chrome_*` tools, which work in your own Chrome through the DeskUse extension. `deskuse chrome-install` sets it to `true` and `chrome-uninstall` back to `false`. Guide: [Chrome extension](../guides/chrome-extension.md). |
| `chrome_blocked_sites` | string[] | 29 entries: `*bank*`, `paypal.com`, `alipay.com`, `dashboard.stripe.com`, `binance.com` and other banking, payment and crypto-exchange hosts | Hosts the `chrome_*` tools refuse, as a tab and as an embedded frame. `example.com` covers that host and its subdomains; `*word*` covers every host that contains `word`. A `config.json` without the key gets the default list; an empty list blocks nothing. |
| `chrome_allow_javascript` | bool | `false` | Offer `chrome_javascript`, which runs the AI's script in your signed-in pages. Off, the action is not listed and its calls fail with `POLICY_DENIED`. See [JavaScript is off by default](../guides/chrome-extension.md#javascript-is-off-by-default). |

A disabled group is removed from the tool list and its calls fail with `POLICY_DENIED`; `sys_list_processes` still runs when called by name. `chrome_upload` reads local files, so it goes with `enable_filesystem`. See [tool reference](./tools.md#one-tool-or-41).

### Keys that are read but not used

In this version these keys are parsed and saved but change nothing: `auto_open_pip`, `start_minimized`, `server.allowed_origins`, `control_guard.consent_countdown_sec`, `isolation.hyperv_vm_name`, `isolation.vdesktop_name`. `isolation.sandbox_shared_dir` only causes the folder to be created. `auth.oauth_signing_secret` is only removed from tool output.

## Secrets and what is stored in plain text

`config.json` stores all values in plain text, including the six secrets marked above: `auth.oauth_signing_secret`, `auth.static_client_secret`, `auth.local_bearer_token`, `tunnel.tsnet_auth_key`, `tunnel.named_tunnel_token`, `isolation.guest_agent_token`. `oauth\store.json` stores OAuth clients and their access and refresh tokens in plain text. Any program running under your Windows account can read both files. `deskuse config --show` prints the configuration with these six secrets masked.

Through the tools, the policy denies reading `config.json`, `oauth\` and `tsnet_state\` in the data folder, and denies shell working folders inside the data folder. `policy.yaml` can be read but not written. `fs_list` makes no policy check and can list the file names. Details: [policy reference](./policy.md). Background: [security model](../concepts/security-model.md).

## Data folder layout

| Path under `data_dir` | Created by | Content |
| --- | --- | --- |
| `config.json` | first start | All settings, including secrets, in plain text. |
| `policy.yaml` | first `serve` | Copy of the built-in default policy; you can edit it; reloaded when it changes. |
| `console-address.txt` | every start in HTTP mode | Address of the console of the server that runs, without a key. A second start opens it. |
| `oauth\store.json` | first OAuth registration or token | Authorized OAuth clients and all tokens, in plain text. |
| `logs\mcp-http.log` | HTTP mode, first request | One line for every request to the MCP, OAuth and discovery endpoints: time, method, path, JSON-RPC method and tool action, the first 8 characters of the session ID, status, size, duration, user agent. No arguments, results or tokens. At 5 MiB it is renamed to `mcp-http.log.1`, replacing the one before. |
| `recipes\` | first [recipe](./tools.md#recipes) | One JSON file per recipe, `recipe-<name>.json`, with its steps in plain text. Delete a recipe in the console, or its file. The policy does not protect this folder; the steps are checked every time they run. |
| `exports\` | every start | Default output folder of `build-skill`. |
| `sandbox_share\` | every start | Created; not otherwise used. |
| `tsnet_state\` | tunnel mode `tsnet` (or `auto` choosing it) | Identity and state of the bundled Tailscale node. Deleted by "Switch Tailscale account" in the console. |
| `cf_quick_home\` | tunnel mode `quick` | Separate home folder for `cloudflared`. |
| `bin\deskuse-tsfunnel.exe` | never created by the program | Optional place for the tunnel sidecar. |

The action log (last 300 entries) and screenshots (last 24 observations) are kept in memory only and are lost when the server exits. Keep the program files in another folder than the data folder.

The Chrome extension's files are not in the data folder. They are always in `%LOCALAPPDATA%\DeskUse`, whatever `data_dir` and `--config` say, because Chrome starts the host with its own environment:

| Path under `%LOCALAPPDATA%\DeskUse` | Created by | Content |
| --- | --- | --- |
| `chrome-extension\` | `chrome-install` | The unpacked extension that Chrome loads. |
| `chrome-host\` | `chrome-install` | The native messaging manifest, which names the `deskuse.exe` that Chrome starts. |
| `chrome-bridge\<pid>.json` | the host, while Chrome runs the extension | Pipe name and token of one running host. Removed when the host ends. |

The policy protects these three folders from the tools; see [policy reference](./policy.md).

## Environment variables

Variables the program reads:

| Variable | Effect |
| --- | --- |
| `DESKUSE_DATA_DIR` | When set and not empty, the default data folder, and with it the default `config.json` location. `--config` still takes precedence. Legacy `GEMINI_WINUSE_DATA_DIR` is also accepted as a fallback. |
| `DESKUSE_LANG` | UI language, for example `ja`. Used when `--lang` is not given; takes precedence over `language` in `config.json`. Empty or `auto` means not set. Legacy `GEMINI_WINUSE_LANG` is also accepted as a fallback. See [UI language](./cli.md#ui-language). |
| `DESKUSE_PRINT_CONSOLE_KEY` | When `1`, `serve` prints the console key (kept only in memory) in its start-up summary. Legacy `WINUSE_PRINT_CONSOLE_KEY` is also accepted. Guide: [run a second instance](../guides/dev-instance.md). |
| `RUST_LOG` | Log filter; overrides `log_level`. |
| `APPDATA`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`, `GEMINI_CLI_HOME`, `CLINE_MCP_SETTINGS_PATH` | Where [`connect`](./cli.md#connect) and the console look for the files of AI clients. The policy also asks about the files that `CODEX_HOME` and `CLINE_MCP_SETTINGS_PATH` name; see [the configuration of an AI client](./policy.md). |
| `LOCALAPPDATA` | Location of the default data folder, which the policy also protects, of the Chrome extension's folders, and of the files of a Claude Desktop that came as an app package. |
| `DESKUSE_CHROME_BRIDGE_DIR` | For tests: another folder for the Chrome bridge's discovery files instead of `%LOCALAPPDATA%\DeskUse\chrome-bridge`. The server and the host that Chrome starts must both see it. The policy protects that folder too. |
| `USERPROFILE` | The folder in which `connect` looks for the files of AI clients. Working folder for shell commands when the server's own folder is inside its data folder. |
| `TMP`, `TEMP` | Read indirectly through the Windows temp folder: the second choice for that working folder. |
| `SystemRoot`, `ProgramFiles`, `ProgramFiles(x86)` | Trusted installation folders for the launch allow-list, and locating Windows programs such as `wscript.exe`. |
| `PATH` | Finding `tailscale.exe`, `cloudflared.exe` and `deskuse-tsfunnel.exe`, the Python launcher for script launches, and the commands `claude` and `gemini` for `connect`. |

There are no other `DESKUSE_*`, `WINUSE_*` or `GEMINI_WINUSE_*` variables. The Windows display language is read through the Windows API, not from an environment variable. (Only a build for another operating system, used for development, reads `LC_ALL`, `LC_MESSAGES` and `LANG` instead.)

Variables passed on to child processes:

- The tunnel sidecar `deskuse-tsfunnel.exe` inherits the server's environment. The Tailscale library inside it reads `TS_AUTHKEY`, `TS_AUTH_KEY`, `TS_CONTROL_URL`, `TS_CLIENT_ID`, `TS_CLIENT_SECRET`, `TS_ID_TOKEN` and `TS_AUDIENCE`, so these can affect its sign-in if they are set. Their precedence over `tunnel.tsnet_auth_key` is not determined.
- `cloudflared` in `quick` mode runs with `HOME` and `USERPROFILE` set to `<data_dir>\cf_quick_home`.

## Related pages

- [Command-line reference](./cli.md)
- [Policy reference](./policy.md)
- [Security model](../concepts/security-model.md)
