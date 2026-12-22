---
title: "Uninstall and remove all data"
description: "Remove DeskUse completely: stop it, turn off autostart, delete the program and data folders, and remove the Tailscale node and client tokens."
sidebar:
  order: 50
---

To remove DeskUse completely, remove it from your AI clients, stop it, run `deskuse.exe autostart --disable`, delete the program folder and the data folder `%LOCALAPPDATA%\DeskUse`, and clean up the Tailscale node or Funnel it used.

There is no installer, so there is no entry in Windows' installed-apps list. Do the steps in this order: steps 1 and 3 need the program, which step 4 deletes.

The commands below use `C:\Tools\deskuse\deskuse.exe`. Use your own program folder.

## 1. Remove it from your AI clients

- **Local clients** (Claude Code, Cursor, Codex, VS Code, and others): this takes the `deskuse` entry out of every client that DeskUse finds on this PC:

  ```powershell
  C:\Tools\deskuse\deskuse.exe connect --remove --all
  ```

  An entry with this name that is an address or another program is left alone, and the command says so. Take it out with the name of the client, for example `connect --remove cursor`.

  In other clients, in the settings of single projects, and if you already deleted the program, delete the entry by hand. Each [client page](../clients/index.md) shows where it is. Then start the client again.
- **The Gemini app:** remove the custom app from Connected Apps in Gemini's settings. If you uploaded the skill, delete it from your skills too. See [the Gemini app](../clients/gemini-app.md) and [the Gemini skill](../guides/gemini-skill.md).
- **claude.ai or Claude Desktop custom connector:** remove the connector. See [Claude Desktop and claude.ai](../clients/claude-desktop.md).
- **Other remote clients:** remove the server from their settings.

The server has no screen that lists or revokes paired clients. Deleting the data folder in step 5 deletes every stored token on the PC side.

## 2. Stop the server

- **Tray copy:** open the tray menu and choose **Exit DeskUse**. If you started it in a console window, press <kbd>Ctrl</kbd>+<kbd>C</kbd> there.
- **stdio copies:** close the AI clients that started them.

Exiting normally also stops the tunnel. If the server had turned on the Funnel of your installed Tailscale client, it turns it off again.

## 3. Turn off autostart

Run:

```powershell
C:\Tools\deskuse\deskuse.exe autostart --disable
```

This deletes the per-user startup entry. It does not need administrator rights. To check, run `autostart --status`; `enabled` should be `false`.

If you already deleted the program, remove the entry by hand. It is the value `DeskUseRS` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`:

```powershell
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'DeskUseRS'
```

There is one such entry per Windows user, shared by every copy of the program.

**If you set up the Chrome extension,** run this too, before you delete the program:

```powershell
C:\Tools\deskuse\deskuse.exe chrome-uninstall
```

It removes the native messaging host registration and the extension folder, and turns the Chrome tools off in `config.json`. Then remove "DeskUse Browser Bridge" in `chrome://extensions`, and in `edge://extensions` if you loaded it in Edge.

If you already deleted the program, remove the leftovers by hand: the folders `chrome-extension`, `chrome-host` and `chrome-bridge` in `%LOCALAPPDATA%\DeskUse` (they are there even when your data folder is somewhere else), and the key `com.deskuse.chrome_bridge` under `HKCU\Software\Google\Chrome\NativeMessagingHosts`, `HKCU\Software\Microsoft\Edge\NativeMessagingHosts` and `HKCU\Software\Chromium\NativeMessagingHosts`. See the [Chrome extension guide](../guides/chrome-extension.md#uninstall).

## 4. Delete the program folder

Delete the folder you unzipped, for example `C:\Tools\deskuse`. Apart from the data folder, the startup entry and, if you set it up, the Chrome extension's folders and registration (step 3), the server keeps no files of its own. If you used `connect`, a copy from before DeskUse was added is next to the configuration file of the client, with `.before-deskuse` at the end of its name, or `.before-deskuse-2` and so on when there are several; delete them if you do not need them. Files that were created at the AI client's request stay where they were saved.

## 5. Delete the data folder

By default the data folder is `%LOCALAPPDATA%\DeskUse`:

```powershell
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\DeskUse"
```

It may be elsewhere:

- If you started the server with `--config <path>\config.json`, the data is in the folder of that `config.json` (unless the file sets `data_dir` or `policy_path`).
- If you set the environment variable `DESKUSE_DATA_DIR`, the data is in that folder. Remove the variable afterwards.

In those folders, delete the items in the table below. Delete the folder itself only if nothing else is in it.

What you are deleting:

| Item | Content |
|---|---|
| `config.json` | Settings and secrets in plain text: the local bearer token, OAuth client secret, tunnel tokens |
| `policy.yaml` | The active policy, including your own edits |
| `oauth\store.json` | Paired remote clients and their access and refresh tokens, in plain text |
| `recipes\` | The [recipes](../guides/recipes.md) that the AI kept, one file each |
| `tsnet_state\` | The login of the bundled Tailscale node |
| `cf_quick_home\` | Only if you used a Cloudflare quick tunnel |
| `console-address.txt` | The address of the local console, so that a second start finds it |
| `exports\`, `logs\`, `sandbox_share\` | The skill ZIP if you built it there; the HTTP request log `mcp-http.log`; an empty folder |

Back up `policy.yaml` first if you want to keep your changes.

## 6. Clean up Tailscale or Cloudflare

What to do depends on which tunnel the server used. With the default tunnel mode `auto`: if the Tailscale client was installed and running, the server used it; otherwise it used the bundled sidecar. If you only used stdio or `--tunnel none`, skip this step.

| Tunnel | What to remove |
|---|---|
| Bundled sidecar (`deskuse-tsfunnel.exe`) | The sidecar joined your tailnet as its own machine, named `deskuse` unless you changed `tunnel.tsnet_hostname`. Remove that machine in the Tailscale admin console. If you ever used **Switch Tailscale account…** in the local DeskUse console, the sidecar may have joined more than one tailnet: check each Tailscale account you signed in with. |
| Your installed Tailscale client | There is no extra machine. **Do not remove your own PC from the tailnet.** If Funnel is still on (for example after a crash), turn it off with `tailscale funnel --https=443 off`. |
| Cloudflare named tunnel | Delete the tunnel and its hostname in your Cloudflare account if you no longer need them. |
| Cloudflare quick tunnel or `--tunnel none` | Nothing. |

## Checklist

- [ ] No AI client lists `deskuse` any more.
- [ ] No `deskuse.exe` or `deskuse-tsfunnel.exe` process in Task Manager.
- [ ] `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` has no `DeskUseRS` value.
- [ ] The program folder and the data folder are gone.
- [ ] If you used the Chrome extension: "DeskUse Browser Bridge" is gone from `chrome://extensions`, and `%LOCALAPPDATA%\DeskUse` has no `chrome-extension`, `chrome-host` or `chrome-bridge` folder.
- [ ] No `deskuse` machine in your Tailscale admin console (sidecar users).

## Related

- [Install](../start/install.md): where files go.
- [Configuration reference](../reference/config.md)
- [Remote access](../guides/remote-access.md)
