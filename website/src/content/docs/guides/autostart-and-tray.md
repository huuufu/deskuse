---
title: "Start with Windows, the tray icon and the local console"
description: "Run DeskUse in the tray, start it with Windows without administrator rights, and use the local console to pair clients and stop the AI."
sidebar:
  label: Autostart and tray
  order: 80
---

To keep DeskUse running in the background, start it with one of the bundled launchers or run `deskuse.exe autostart --enable` to start it silently at every Windows sign-in (no administrator rights needed); a tray icon and a local web console then let you copy the connection details, pause or stop the AI, and quit.

This page covers the HTTP mode of the server, the mode you start yourself. When an AI client starts the server with `serve --stdio`, there is no tray icon and no console; see [connect your AI client](../clients/index.md).

:::caution[Starting the server can switch on a public tunnel]
The launchers and autostart use your saved tunnel setting, which is `auto` by default. If a Tailscale client is installed and running, `auto` switches on its Funnel for this server. Otherwise it starts the bundled sidecar `deskuse-tsfunnel.exe` from the release folder, which publishes the server once you have signed in to Tailscale and enabled Funnel; without Tailscale and the sidecar it opens a Cloudflare quick tunnel if `cloudflared.exe` is installed. Read [remote access](./remote-access.md) first, or set the tunnel off with `deskuse.exe config --tunnel-mode none`.
:::

## The three launchers

The release folder contains three small launchers next to `deskuse.exe`. Each one starts the server from its own folder. The first two always use the default configuration; `start-deskuse-autostart.vbs` puts any arguments it is given in front of the command, which autostart uses to pass `--config`.

| Launcher | Window | Command it runs | Use it for |
| --- | --- | --- | --- |
| `start-deskuse.bat` | A console window that shows the start-up banner and logs | `deskuse.exe serve --open-ui` | Seeing what the server prints; stop it with <kbd>Ctrl</kbd>+<kbd>C</kbd> |
| `start-deskuse-tray.vbs` | None (tray icon only) | `deskuse.exe serve --open-ui` | Everyday start by double-click; the console opens in your browser |
| `start-deskuse-autostart.vbs` | None (tray icon only) | `deskuse.exe [its arguments] serve --silent` | Used by autostart; no browser window opens |

Double-clicking `deskuse.exe` itself is the same as `serve --open-ui`, with a console window.

`--silent` also stops the server from opening the Tailscale sign-in page in your browser by itself. If the tunnel still needs a first sign-in, open the console from the tray to see the link.

If the folder has no `deskuse.exe`, the launchers look for `..\target\release\deskuse.exe` (a source build).

## Start with Windows

Autostart adds one value to your user's Run key, `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, named `DeskUseRS`. No administrator rights are needed.

1. Open PowerShell and enable it for the copy you want to start:

   ```powershell
   C:\Tools\deskuse\deskuse.exe autostart --enable
   ```

   The value points at `start-deskuse-autostart.vbs` in the same folder (run with `wscript.exe`), or, if that file is missing, at `deskuse.exe serve --silent`. If the copy that turns autostart on runs with its own `--config` file, the value also carries `--config "<path>"`; with a launcher from an older release that does not pass arguments on, `deskuse.exe` is registered directly instead, with a console window. Enabling also clears a "disabled" mark that Task Manager may have set for this entry.
2. Check it:

   ```powershell
   C:\Tools\deskuse\deskuse.exe autostart --status
   ```

   The JSON shows `enabled`, `approved` (not disabled in Task Manager), `target_exists`, `matches_this_exe`, the registered `command`, `registry_key` and `value_name`. `enabled` is `true` only when the value exists, Task Manager has not disabled it and the target file exists.
3. To turn it off:

   ```powershell
   C:\Tools\deskuse\deskuse.exe autostart --disable
   ```

You can also switch autostart with the **Start at Windows sign-in** checkbox in the tray menu or the switch of the same name in the console.

Things to know:

- **One entry for all copies.** There is a single `DeskUseRS` value per Windows user. Enabling autostart from another copy (for example a test build) replaces it.
- **Moved the folder?** The entry still points at the old path. `--status` then shows `target_exists: false`. Run `autostart --enable` again from the new location.
- **Configuration, not flags.** The autostarted server uses the `--config` file of the copy that turned autostart on, or the default data folder (`%LOCALAPPDATA%\DeskUse`, or `DESKUSE_DATA_DIR` if that variable is set for your user) if that copy had none. Other command-line flags, such as `--strict-approvals`, `--tunnel none`, `--port` or `--full-tools`, are not carried over; put the setting in `config.json` instead.
- **Task Manager.** You can also disable the entry in Task Manager's startup apps list; `autostart --status` then shows `approved: false`.

## The tray icon

In HTTP mode the server shows an icon in the notification area, unless you start it with `--no-tray`. The icon says who is in control:

- **Grey frame:** ready.
- **Amber frame:** the AI is in control. The frame turns amber when the AI uses the mouse or the keyboard, and stays so until 12 seconds after the last such action. It stays grey while the AI [works in the background](./work-in-background.md).
- **Pause badge:** you are in control.
- **Red badge:** emergency stop.

When Windows Explorer has crashed or was restarted, the icon comes back by itself.

The tray, the console and the approval dialog use the UI language the server chose at start (English, Simplified Chinese or Japanese: `--lang`, then `DESKUSE_LANG`, then `"language"` in `config.json`, which `config --language` sets, then the Windows display language). The labels below are the English ones.

- **Hover:** the tooltip shows `DeskUse ·`, the engine state (**Ready**, **Ready, the AI may only look**, **AI in control**, **Paused, you are in control**, **Paused by your input**, **Emergency stop**) and, in brackets, the tunnel state, for example **public address ready**, **temporary public address**, **waiting for Tailscale sign-in** or **this PC only**.
- **Double-click:** opens the local console in your default browser, already signed in.
- **Right-click** opens the menu. Its first line has the version and the state. What cannot be done at the moment is greyed out. The items, in this order:

| Menu item | What it does |
| --- | --- |
| **Open console** | Opens `/ui` in your browser, signed in |
| **Copy MCP address** | Copies the public MCP URL (`https://<name>.<tailnet>.ts.net/mcp` with a tunnel) or the local one (`http://127.0.0.1:18765/mcp`) |
| **Copy pairing code** | Copies the current 6-digit pairing code |
| **Pause AI** | Human takeover: the AI's actions are refused until you resume; its shell sessions and tracked programs are ended. It pauses only the clients of this server, not those that started a DeskUse of their own over stdio. |
| **Resume AI control** | Ends an emergency stop, a takeover or a pause caused by your mouse or keyboard. Such a pause also ends by itself after 10 seconds without input. After an emergency stop, every DeskUse that was stopped together goes on. |
| **Emergency stop (Ctrl+Alt+F12)** | Stops every DeskUse on this desktop, whichever app started it: refuses every tool call except a status check and ends the AI's shell sessions and tracked programs (scripts and apps outside the allow-list that it started) |
| **Look, but do not touch** (checkbox) | The AI sees the screen and reads files, but changes nothing. Commands that are running and open approval questions end. Holds at once for every DeskUse on this desktop, and after a restart ([look only](../concepts/human-control.md#look-only)) |
| **Start at Windows sign-in** (checkbox) | Turns autostart on or off for this copy |
| **Exit DeskUse** | Shuts the server down: stops the tunnel and ends shell sessions |

The tray shows a notification only when **Look, but do not touch** could not be saved in `config.json`; it then holds until the server ends. While the AI works, and while you are in control, the [live overlay](../concepts/human-control.md#the-live-overlay) shows the state on the screen itself, with **Resume** and **Stop** when you need them. While the server is sending mouse or keyboard input, and for 1.5 seconds after, a double-click, **Open console**, **Resume AI control** and turning off **Look, but do not touch** are ignored unless your own physical click or key press came in between; try again if one of them does nothing. The other menu items always work. What stop, takeover and resume do is explained in [staying in control](../concepts/human-control.md).

## The local console

The console is a web page served by the server itself at `http://127.0.0.1:18765/ui` (another port if you changed it). It only answers direct requests from this PC. Through the bundled Tailscale sidecar it refuses every request; whether it also refuses requests through an installed Tailscale client's Funnel or a Cloudflare tunnel has not been tested ([details](./remote-access.md#what-gets-exposed)).

The title of the page starts with `DeskUse · `. The state of control stays at the top of every view: what the AI is doing and for how long, with **Pause** and **Stop** (**Resume** takes the place of **Pause** while the AI is paused or stopped). Below it the console has seven views:

| View | What it shows or does |
| --- | --- |
| **Live** | The last picture the AI received, with its masking. Over it the console draws what DeskUse draws on the desktop: the AI's pointer, clicks, keys and the frame around the target. The **Timeline** next to it lists the actions with the time each part took. Earlier pictures can be opened again; the server keeps 24. |
| **Activity** | The last 300 actions, grouped by batch: what each one was about, its result, its duration and the picture that belongs to it, with filters and a search. Typed text is not in it, and for a key that types a character it does not say which. Nothing is saved to disk. |
| **Approvals** | Only with approval prompts, which are off by default: one waiting request at a time, the others next to it, with a countdown and **Allow once**, **Allow similar for 10 min** or **Deny**. **Allowed for now** lists what you allowed for a while, and **Ask again** ends it. See [turn on approval prompts](./strict-approvals.md). |
| **Recipes** | The [recipes](./recipes.md) that the AI has kept, step by step, with the file word by word. You can fill in the values and run one without an AI, or delete it. |
| **Connect** | What your client needs, for **Gemini app**, **Another online app** or **Agent on this PC**. For an online app: the **MCP address** and the 6-digit **Pairing code** with its remaining validity and **New code**. For an agent on this PC: under **Found on this PC** the AI clients that DeskUse knows, with **Add**, **Use this one** (when its entry leads to another copy of DeskUse, or does not use the configuration file of this one), **Replace** (when its entry is an address or another program) and **Remove**, as with [`connect`](../reference/cli.md#connect) on the command line; and under **By hand** the entry with the real place of the program, to copy. While a Tailscale tunnel is being set up, it also guides you through **Sign in to Tailscale**, **Enable Funnel**, **HTTPS certificate** and **Address ready**. |
| **Settings** | The settings of [`config.json`](../reference/config.md) that the console can change, and the **Start at Windows sign-in** switch. **Public address** has **Reconnect** and **Switch Tailscale account…**. A change that gives the AI more room asks you first, and one that needs a restart says so. The others count at once, also for the servers that apps started over stdio with the same `config.json`. |
| **Diagnostics** | Whether the hotkey, your mouse and keyboard, the approvals, the public address and the client work, how long actions take, and the last errors. **Copy report** copies them without window titles, file paths and keys. |

Before the first client has connected, the console opens on **Connect**, and it moves on to **Live** when the client arrives. The keys <kbd>1</kbd> to <kbd>7</kbd> open the views in the order of this table, <kbd>Ctrl</kbd>+<kbd>K</kbd> opens a list of commands that you can search, and <kbd>?</kbd> lists the keyboard shortcuts. No key approves a request or gives control back to the AI; that takes a button.

While the server is sending mouse or keyboard input, and for 1.5 seconds after, the console takes no **Resume**, no approval and no changed setting, runs no recipe and changes no AI client, unless your own physical click or key press came in between; press again if it refuses one. **Pause**, **Stop**, **Deny** and turning on **Look, but do not touch** always work.

**Switch Tailscale account…** asks for confirmation, then deletes the bundled sidecar's Tailscale sign-in and starts a new one, whatever tunnel mode is set. Use it only when you mean to.

The page has its own language switcher. It changes the language of the browser pages only, not of the tray, the dialog or the terminal. Theirs is the **Language** setting, which counts from the next start.

### Signing in to the console

The console needs a key that exists only in the server's memory and changes at every start. You never type a password in normal use:

- **From the tray:** double-click the icon or choose **Open console**. The browser opens a one-time link (valid 60 seconds) that signs the tab in.
- **At start:** the launchers and a plain double-click on `deskuse.exe` open the console the same way (`--open-ui`).
- **Without a tray:** start the server with the environment variable `DESKUSE_PRINT_CONSOLE_KEY=1`. The start-up banner then prints the console key; type it on the console's lock screen.

The sign-in lasts as long as that browser tab. After a server restart the old tab shows the lock screen; open the console from the tray again.

## One instance at a time

Only one server in HTTP mode runs per configuration file. If you start a second one with the same configuration (for example by double-clicking again), it prints a notice, opens the console of the running server in your browser, also when that one listens on another port, and exits. That page shows the lock screen; open the console from the tray instead. With `--silent` the second start exits without opening anything.

A copy started with its own `--config` file is a separate instance; see [run a second instance for development](./dev-instance.md).

## Related pages

- [How-to guides](./index.md)
- [Remote access](./remote-access.md)
- [Staying in control](../concepts/human-control.md)
- [Command-line reference](../reference/cli.md)
- [Quick start](../start/quickstart.md)
