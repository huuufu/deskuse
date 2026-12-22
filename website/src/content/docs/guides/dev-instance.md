---
title: "Run a second instance for development"
description: "Run a development copy of DeskUse next to your normal one: separate config, another port, no tunnel, and the side effects to avoid."
sidebar:
  label: Second instance
  order: 110
---

To run a development build next to your normal DeskUse, start it with its own `--config` file, another `--port`, `--tunnel none` and `--no-tray`; that separates its configuration, tokens and single-instance lock, but the desktop, clipboard, files, the emergency stop and the autostart entry stay shared.

This page is for contributors. The recipe is derived from the code and from `CONTRIBUTING.md`; nobody has yet recorded a run of two HTTP instances side by side, so treat it as untested and watch what happens the first time.

## What is separate and what is shared

| Separate with `--config` | Shared, whatever you do |
| --- | --- |
| `config.json` and its secrets | The real desktop: mouse, keyboard, windows, focus |
| `policy.yaml` | The clipboard |
| OAuth clients and tokens (the `oauth` folder) | Your files and the shell's rights (your Windows user) |
| Tunnel state (`tsnet_state`) | The emergency stop: the hotkeys, and the stop in the tray and the console of either instance |
| The single-instance lock | The autostart entry `HKCU\...\Run\DeskUseRS` |
| The console key and pairing code (in memory) | Protection of console windows by title: each instance refuses to act on any DeskUse console or consent page, its own or the other's |

`--config` moves the data folder to the folder that contains the config file, unless that file sets `data_dir` or `policy_path` itself. It also gives the instance its own lock, derived from the config file's path. Setting only `DESKUSE_DATA_DIR` moves the data but **not** the lock: the new process sees your running installation, opens its console and exits.

## Start the development instance

Approval prompts are off by default (`autonomous_mode`); the recipe below adds `--strict-approvals` so that high-risk actions in the development instance wait for you.

1. Build the code (see [build from source](./build-from-source.md)). `cargo build` is enough; a development instance does not need `scripts\build-release.ps1`.
2. In PowerShell, from the repository root:

   ```powershell
   $dev = Join-Path $env:TEMP "deskuse-dev"
   New-Item -ItemType Directory -Force $dev | Out-Null
   $env:DESKUSE_PRINT_CONSOLE_KEY = "1"
   cargo run -p winuse-cli -- --config "$dev\config.json" serve `
       --port 18799 --tunnel none --no-tray --no-auto-open-login --strict-approvals
   ```

   Keep the folder outside the repository (which also holds the release script's output folder, `release-artifacts\`) and outside `%LOCALAPPDATA%\DeskUse`.
3. The start-up banner (on stderr) prints the console key on a line that starts with `Console Key`. Open `http://127.0.0.1:18799/ui` and type the key on the lock screen.
4. Stop the instance with <kbd>Ctrl</kbd>+<kbd>C</kbd> in its terminal.

What each option does here:

| Option | Why |
| --- | --- |
| `--config "$dev\config.json"` | Separate configuration, data folder and lock. The file is created with new secrets on first start. |
| `--port 18799` | The default port 18765 belongs to your installation. A port that is in use stops the start with an error. |
| `--tunnel none` | No tunnel process and no Tailscale or Cloudflare calls. |
| `--no-tray` | No second tray icon that looks exactly like the first one. |
| `--no-auto-open-login` | Never opens a Tailscale sign-in page by itself. |
| `--strict-approvals` | High-risk actions wait for your answer in a Windows dialog or the development console instead of running. |
| `DESKUSE_PRINT_CONSOLE_KEY=1` | Prints the console key, because without a tray there is no signed-in link. |

Typing `serve` explicitly keeps the browser closed at start. Do not start a development build with the `.bat` or `.vbs` launchers or without a command; those open the console in your browser and use the default configuration.

Your AI clients are not shared: an OAuth client paired with your installation has no token for the development instance. Pair it again, or connect a local client over stdio.

### Without the console in a browser

For scripted checks against the console API, send the headers `X-WinUse-Console-Token: <key>` and `X-WinUse-Local: 1`. The request must come from this PC with `Host` exactly `127.0.0.1:18799` (or `localhost:18799`), with no proxy headers and no other origin; anything else gets `403`. In a headless browser you can also open `/ui` and store the key in the page's `sessionStorage` under `winuse_console_token`, then reload. The routes are in the [HTTP reference](../reference/http-api.md).

### A stdio development instance

To test with a local AI client, register the development binary with its own config:

```json
{ "command": "C:\\path\\to\\repo\\target\\debug\\deskuse.exe", "args": ["--config", "C:\\path\\to\\deskuse-dev\\config.json", "serve", "--stdio"] }
```

stdio mode takes no lock, starts no HTTP server, tunnel or tray, and has no console. With `--strict-approvals` it asks in a Windows dialog.

## Side effects to avoid

:::danger[These are not separated by --config]
1. **Autostart.** There is one `DeskUseRS` value per Windows user. The console's **Start at Windows sign-in** switch, the tray checkbox or `autostart --enable` / `--disable` in the development instance overwrite or delete the entry of your installation. Turned on there, the entry starts the development copy with its `--config` file at your next sign-in instead of your installation. Do not touch autostart there.
2. **The tunnel.** Never leave out `--tunnel none`. In `auto` mode a development instance can switch the Funnel of an installed Tailscale client to itself (and turn it off at exit), or register a second Tailscale node.
3. **"Switch Tailscale account…".** This console button ignores the tunnel mode: it deletes the development `tsnet_state` folder and starts the sidecar if it can find one, which begins a new Tailscale sign-in. Do not press it in a development console.
4. **The emergency stop and look only.** <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>, <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>, **Stop** in either console and **Emergency stop** in the tray stop both instances, and also every DeskUse that an app started over stdio. **Look, but do not touch** holds for both, too, as soon as it is turned on in one of them. Going on is different: **Resume** and turning look only off reach only servers that run from the same `deskuse.exe` file. Your build is another file, so do both in each instance. An installed version 2.1.1 or older takes no part in this; it stops with its own tray, console or hotkey.
5. **The real desktop.** GUI actions sent to the development instance move your mouse, type into your windows and use your clipboard. The two instances take turns: an action waits up to 45 seconds until the other one is done with the desktop, and then fails with `TIMEOUT`. An installed version 2.1.1 or older does not take turns. Shell and file actions work on your real files.
6. **The AI clients on this PC.** `connect`, and **Add** and **Remove** in the console's **Connect** view, change the configuration of your real AI clients. Run from the development build, they have the client start that build instead of your installation. Use the entry above by hand, in a project of its own if the client can do that.
7. **Stopping by name.** `Stop-Process -Name deskuse` stops every copy, including your installation. Use <kbd>Ctrl</kbd>+<kbd>C</kbd> or stop the one process ID.
:::

### With or without `--no-guards`

The guards are the emergency-stop hotkeys, the low-level mouse and keyboard hooks that pause the AI when you touch the mouse or keyboard, and the live overlay.

- **Without `--no-guards`** (the recipe above): the hooks, the overlay and the emergency stop work in the development instance. One of the instances has the hotkeys and passes the stop on. Use this when you work on human yield or the overlay. When both instances work at the same time, their status pills appear below each other.
- **With `--no-guards`**: the development instance has no hotkeys, no human yield and no overlay at all, and it does not hear a stop or look only from your installation. Your installation keeps its hotkeys. Use this only together with `--strict-approvals` and only when you do not need those features.

## Related pages

- [How-to guides](./index.md)
- [Build from source](./build-from-source.md)
- [Start with Windows, the tray icon and the local console](./autostart-and-tray.md)
- [Staying in control](../concepts/human-control.md)
- [Security model](../concepts/security-model.md)
