---
title: "Install DeskUse on Windows: download, verify, run"
description: How to download the DeskUse release for Windows, verify its SHA-256 checksum, get past the SmartScreen warning and choose where to put it.
sidebar:
  label: Install
  order: 30
---

To install DeskUse, download the Windows zip from the project's GitHub releases, check it against the published SHA-256 checksums, and unzip it into a normal folder such as `C:\Tools\deskuse`; there is no installer and no runtime to install.

To use it with AI clients on the same PC, one more command is enough. Without a name it lists the clients that it finds; with one, for example `connect cursor`, it adds DeskUse to that client ([details](../reference/cli.md#connect)):

```powershell
C:\Tools\deskuse\deskuse.exe connect
```

## Requirements

| Requirement | Details |
|---|---|
| Windows | Developed on Windows 11. The program does not check the Windows version, and Windows 10 has not been tested. |
| Administrator rights | Not needed, also not for autostart (it uses your user's registry key). Running it as a normal user is safer: everything the AI runs gets the same rights as the server. |
| Runtimes | None. No Python, Node.js or .NET. Shell actions use the PowerShell and cmd that come with Windows. |
| Desktop session | Screen capture needs an unlocked, interactive desktop. On a locked screen it fails with `Windows gave no picture of the screen (…)`. |
| Optional | A Tailscale account for the built-in public HTTPS address; `cloudflared` for Cloudflare tunnels; Chrome started with a remote-debugging port for the Chrome tools. |

## What is in the zip

There is one release zip for every interface language, named `DeskUse-v<version>-win64-universal.zip`. For version 2.2.0 it holds these files. If the Releases page is empty, no release has been published yet; the list comes from the release build script and workflow.

| File | Role |
|---|---|
| `deskuse.exe` | The MCP server and command-line tool. This is the program your AI client starts. |
| `deskuse-tsfunnel.exe` | Bundled Tailscale Funnel sidecar. Used only for the built-in public HTTPS address; local stdio use does not need it. Keep it next to `deskuse.exe`. |
| `start-deskuse.bat` | Starts the server with the local console (`serve --open-ui`) in a console window. |
| `start-deskuse-tray.vbs` | Same, without a console window: the server runs in the tray. |
| `start-deskuse-autostart.vbs` | Starts the server silently in the tray (`serve --silent`). Autostart uses it. |
| `policy.sample.yaml` | A copy of the built-in default policy, for reference. The active policy is created in the data folder. |
| `deskuse-computer-use.zip` | Optional skill for the Gemini app. See [Add the DeskUse skill](../guides/gemini-skill.md). |
| `SHA256SUMS.txt` | Checksums of the programs, scripts, skill and readme files inside the zip. |
| `README_EN.txt`, `README_JA.txt`, `README_ZH.txt` | The same short readme in English, Japanese and Simplified Chinese. |
| `LICENSE.txt`, `THIRD-PARTY-LICENSES-rust.txt`, `THIRD-PARTY-LICENSES-go.txt` | The license and the third-party notices. |

## Verify the download

The release workflow publishes two kinds of checks with each release: a `SHA256SUMS` file that lists every file of the release, and a GitHub build attestation for the zip, the MCP Bundle (`.mcpb`) and both `.exe` files.

### Check the SHA-256 checksum

1. From the latest release on the [Releases page](https://github.com/huuufu/deskuse/releases), download the Windows zip and `SHA256SUMS` into the same folder. If the Releases page is empty, the first release is not out yet: [build from source](../guides/build-from-source.md) instead.
2. In PowerShell, print the zip's hash (put the real file name in place of `<release zip>`):

   ```powershell
   Get-FileHash -Algorithm SHA256 '.\<release zip>'
   ```

3. Open `SHA256SUMS` in a text editor and find the line that ends with the zip's file name. The long value at the start of that line must equal the `Hash` that PowerShell printed. Ignore upper and lower case: `Get-FileHash` prints capitals, `SHA256SUMS` uses small letters.

If the values differ, delete the download and do not run it.

After unzipping, `SHA256SUMS.txt` lets you check single files the same way, for example `Get-FileHash -Algorithm SHA256 C:\Tools\deskuse\deskuse.exe`.

### Check the build attestation

For releases built by GitHub Actions, GitHub stores a signed record of which workflow built each file. With the [GitHub CLI](https://cli.github.com/) installed:

```powershell
gh attestation verify '.\<release zip>' --repo huuufu/deskuse
gh attestation verify C:\Tools\deskuse\deskuse.exe --repo huuufu/deskuse
```

A passing check shows that the file was built by the project's release workflow from the repository. It does not show that the program is safe.

## The binaries are not signed

`deskuse.exe` and `deskuse-tsfunnel.exe` are not code-signed. The first time you run them, Windows SmartScreen may show "Windows protected your PC", and on PCs with Smart App Control turned on, Windows may block them. Verify the download first, then follow ["Windows protected your PC": running an unsigned binary](../help/smartscreen.md).

## Where files go

DeskUse keeps the program and its data in two different places.

| Folder | What is in it | Who writes it |
|---|---|---|
| Program folder, for example `C:\Tools\deskuse` | The files from the zip | You. The server does not write here. |
| Data folder, `%LOCALAPPDATA%\DeskUse` by default | `config.json` (settings and secrets, in plain text), `policy.yaml` (the active policy), `oauth\store.json` (remote clients and their tokens, in plain text), `tsnet_state\` (the bundled Tailscale node's login), plus `exports\`, `logs\` and `sandbox_share\`; later also `recipes\`, and `console-address.txt` with the address of the local console | The server, on first start |

- Do not unzip the program into the data folder. The server protects that folder from the AI, and it holds secrets.
- Treat the data folder as secret. Do not sync it to cloud storage or attach it to issues.
- To use another data folder, start the server with `--config <path>\config.json` (data then lives next to that file), or set the environment variable `DESKUSE_DATA_DIR`.
- `serve` creates the data folder and `config.json` if they are missing. `connect`, `doctor` and `tools` do not.

The [configuration reference](../reference/config.md) describes every setting.

## Ways to start it

| How | What runs | Use it for |
|---|---|---|
| Double-click `deskuse.exe` (or `start-deskuse.bat`) | `serve --open-ui` in a console window: HTTP server on `127.0.0.1:18765`, tray icon, local console opened in your browser, tunnel mode `auto` | Remote clients such as the Gemini app |
| `start-deskuse-tray.vbs` | The same, with no console window | The same, running in the tray |
| `C:\Tools\deskuse\deskuse.exe serve --tunnel none --open-ui` | HTTP server, tray and console, with no tunnel | Local HTTP use with nothing exposed to the internet |
| `deskuse.exe serve --stdio` | Started by your AI client, not by you. No HTTP server, tray, console or tunnel. | Local clients such as Claude Code, Cursor or Codex. `deskuse.exe connect` sets them up: see the [quick start](./quickstart.md). |

Only one HTTP server runs per configuration: a second copy started with the same config file (by default, the one in the data folder) opens the console of the running one and exits. To stop the HTTP server, choose **Exit DeskUse** in the tray menu, or press <kbd>Ctrl</kbd>+<kbd>C</kbd> in its console window.

The console, the tray menu and the approval dialog follow the Windows display language: English, Simplified Chinese or Japanese, and English for any other language. Start with `--lang en`, `--lang zh-CN` or `--lang ja` to choose one, or save the choice with `deskuse.exe config --language <tag>`. The language switcher on the console page changes only the web pages, in that browser.

![The view "Connect" of the DeskUse console: a line that says it waits for your client, three choices for where the client runs, the steps for the Gemini app, and next to them the MCP address and the pairing code. The pill at the top has the buttons Pause and Stop.](../../../assets/docs/start/console-ready.webp)

*The console once the public address is ready. The page is real; the address and the pairing code are staged.*

### What tunnel mode `auto` does on first start

Double-clicking the program uses tunnel mode `auto`. It picks the first option that applies:

| Your PC | What `auto` does |
|---|---|
| A Cloudflare named-tunnel token is set in `config.json` | Starts that Cloudflare tunnel. |
| The Tailscale client is installed and running | Turns on that client's Funnel on port 443 and points it at the server, so the server is reachable at your machine's own `*.ts.net` address. If the server turned Funnel on, it turns it off again when it exits normally. |
| `deskuse-tsfunnel.exe` is next to the program (the normal case) | Starts the bundled sidecar. On the first start nothing is public until you sign in to Tailscale and enable Funnel; the console shows a link for each step, and by default the sign-in page opens in your browser. Later starts reuse the saved sign-in and publish the address again by themselves. |
| The Tailscale client is installed but not running | Uses it and reports that it needs a login. |
| None of these | Tries a Cloudflare quick tunnel, which needs `cloudflared` installed. |

Through a tunnel, `/mcp` requires an OAuth token, and a new client gets one only with the 6-digit pairing code shown on your PC. The local console answers only direct requests from this PC: through the bundled Tailscale sidecar it refuses every request, and whether it also refuses requests through an installed Tailscale client's Funnel or a Cloudflare tunnel has not been tested ([details](../guides/remote-access.md#what-gets-exposed)). If you only use local clients, start with `--tunnel none`, or make it the default with `C:\Tools\deskuse\deskuse.exe config --tunnel-mode none`. [Remote access](../guides/remote-access.md) explains the tunnels.

## Update

1. Stop the server (**Exit DeskUse** in the tray menu, or close your AI client for stdio). If you use the [Chrome extension](../guides/chrome-extension.md), close Chrome as well: while it is open, it keeps `deskuse.exe` running, and Windows does not replace a running program.
2. Download and verify the new release.
3. Replace the files in the program folder with the new ones.
4. If you use the Chrome extension, run `deskuse.exe chrome-install` once and open Chrome again. If you use the [skill for the Gemini app](../guides/gemini-skill.md), upload the new one.

Your settings, policy and paired clients stay in the data folder.

An older version ignores the settings it does not know. If you go back to 2.1.1, **Look, but do not touch** no longer holds, and the `config` command of that version removes such settings from `config.json`. Keep a copy of the file before you go back.

If you moved the program to another folder, everything that starts it still has the old path. Run these again with the `deskuse.exe` in the new folder, and with the same `--config` option, if you use one:

- `connect` with the names of your AI clients;
- `autostart --enable`, if you enabled autostart;
- `chrome-install`, if you use the [Chrome extension](../guides/chrome-extension.md).

To remove DeskUse, see [Uninstall and remove all data](../help/uninstall.md).

## Package managers

There is no installer, and DeskUse is not available yet from winget, Scoop, Chocolatey, crates.io or the MCP Registry. The release workflow prepares winget and Scoop manifests, an MCP Registry entry and an MCP Bundle (`.mcpb`) as release files, but none of them has been submitted anywhere, and the bundle has not been tested with any client. Download the release zip.
