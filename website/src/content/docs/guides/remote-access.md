---
title: "Remote access: a public HTTPS address with Tailscale Funnel"
description: "Give DeskUse a public HTTPS address so hosted AI apps can reach your PC: Tailscale sign-in, Funnel, the pairing code and how to turn it off."
sidebar:
  label: Remote access
  order: 10
---

To let a hosted AI app such as the Gemini app reach your PC, start DeskUse with its bundled Tailscale Funnel sidecar, sign in to Tailscale once, enable Funnel once, and give the app the `https://<name>.<tailnet>.ts.net/mcp` address it prints.

:::danger[You are putting a remote-control endpoint for your PC on the internet]
The address is public. What protects it is OAuth with a 6-digit pairing code that is shown only on your PC, plus rate limits. A client that completes pairing can call every action of the server, and **approval prompts are off by default**. Start with `--strict-approvals` if you want to confirm high-risk actions ([how](./strict-approvals.md)), and read [Turn it off](#turn-it-off) before you begin.
:::

## When you need this

Only for AI clients that run outside your PC, such as the Gemini app or claude.ai, which connect from their vendor's servers. Google currently lets only users who are 18 or over, in the US, on a personal Google Account, with History on and using English add custom apps in the Gemini app; check [who can use it](../clients/gemini-app.md#who-can-use-this-today) before you set up a tunnel for it. A client that runs on the same PC (Claude Code, Cursor, Codex, VS Code) can start the server over stdio with no network, account or tunnel: see the [Quick start](../start/quickstart.md); `serve --stdio` starts no HTTP server and no tunnel.

A server you start yourself without `--tunnel` (double-click, the launchers, autostart, plain `serve`) uses the saved tunnel mode, `auto` by default, and `auto` can put the endpoint on the internet: it switches on the Funnel of a running Tailscale client at once, starts the bundled sidecar if `deskuse-tsfunnel.exe` is next to the program (as in the release folder; the address goes live after your Tailscale sign-in and Funnel approval), or else opens a Cloudflare quick tunnel if `cloudflared.exe` is installed ([how `auto` chooses](#how-auto-chooses-a-tunnel)). If you never use a remote client, start the server with `--tunnel none` or [turn the tunnel off](#turn-it-off) permanently.

## What gets exposed

The server listens on `127.0.0.1:18765` only. The tunnel forwards public HTTPS requests to it. This is what someone on the internet can reach:

| Path | Through the tunnel | What protects it |
|---|---|---|
| `/mcp` | Yes | An OAuth access token. Without one the answer is `401`. |
| `/.well-known/oauth-protected-resource`, `/.well-known/oauth-authorization-server` and variants | Yes | Nothing; this metadata is public by design. |
| `/oauth/register` | Yes | Nothing; anyone may register a client. Limited to 20 registrations per minute. |
| `/oauth/authorize` | Yes | The consent page. Approving needs the current pairing code. |
| `/oauth/token`, `/oauth/revoke` | Yes | Client authentication and PKCE. |
| `/health` | Yes | Nothing. It shows the version, engine state, isolation mode, public URL, tunnel provider and tool count. |
| `/ui`, `/api/local/*` (the local console) | Refused with `403` through the bundled sidecar; untested through an installed Tailscale client or a Cloudflare tunnel (see below) | Accepted only from this PC: loopback connection, none of the usual proxy headers, a loopback `Host`. |

The server refuses every console request that carries a proxy header (`X-Forwarded-Host`, `X-Forwarded-For`, `X-Forwarded-Proto`, `CF-Connecting-IP` or `Forwarded`) or does not come from a loopback connection. The bundled sidecar sets `Host` to the public `*.ts.net` name and adds `X-Forwarded-Host` and `X-Forwarded-Proto` to every request it forwards, so tunnel traffic fails the console check, as intended. That follows from the code of both programs; it has not been run end to end. The same check guards the `local_bearer_token` from `config.json`, which is accepted on `/mcp` only for direct requests from this PC. With the other tunnels the headers come from software outside this project, and the result has not been tested: Tailscale's documentation does not say which forwarding headers an installed client's Funnel adds or what `Host` it passes on, and for Cloudflare see [keep the console private](./cloudflare-tunnel.md#your-own-reverse-proxy). The full flow is in [Remote authentication](../concepts/remote-auth.md).

:::caution[The address is not a secret]
Tailscale issues a public TLS certificate for the address, and Tailscale's documentation says machine names and the tailnet DNS name are then published in the public Certificate Transparency log ([Enabling HTTPS](https://tailscale.com/kb/1153/enabling-https)). The default machine name is `deskuse`. Assume other people can find the URL. Do not put private information in `tunnel.tsnet_hostname`.
:::

## Set it up with the bundled sidecar

The sidecar `deskuse-tsfunnel.exe` runs its own Tailscale node inside the program. It does not need the Tailscale client or a VPN driver, but it does need a Tailscale account. See [Tailscale's pricing page](https://tailscale.com/pricing) for plans; Tailscale's [Funnel documentation](https://tailscale.com/kb/1223/funnel), checked 2026-12-03, says Funnel is available on all plans.

1. **Put both programs in one folder**, for example `C:\Tools\deskuse\deskuse.exe` and `C:\Tools\deskuse\deskuse-tsfunnel.exe`.
2. **Start the server with the sidecar tunnel:**

   ```powershell
   C:\Tools\deskuse\deskuse.exe serve --tunnel tsnet --open-ui
   ```

   `--tunnel tsnet` always uses the sidecar. Double-clicking `deskuse.exe` uses mode `auto` instead, which may pick an installed Tailscale client (see [How `auto` chooses](#how-auto-chooses-a-tunnel)). `--open-ui` opens the local console in your browser.
3. **Sign in to Tailscale.** On the first start the server opens a `login.tailscale.com` sign-in link in your browser. The same link is shown in the console and printed in the terminal as `Action Link`. Use `--no-auto-open-login` if you do not want the browser opened for you.
4. **Enable Funnel.** After sign-in the server shows a second link. It opens a Tailscale page that asks you to approve Funnel for your tailnet. Tailscale requires MagicDNS, HTTPS certificates and a `funnel` attribute in the tailnet policy file; to change the policy file you must be an Owner, Admin or Network admin of the tailnet. The server checks again every few seconds until Funnel works.
5. **Wait for the certificate.** The sidecar requests the HTTPS certificate before it reports the address as ready. Tailscale notes that public DNS records for a tailnet domain can take up to 10 minutes to appear.
6. **Copy the MCP URL.** When the tunnel is ready, the console's **Connect** view shows the URL under **MCP address** with a **Copy** button, the tray menu item **Copy MCP address** copies it, and the terminal prints it. It has the form `https://<name>.<tailnet>.ts.net/mcp`, where `<name>` is `deskuse` unless you changed `tunnel.tsnet_hostname`.
7. **Check it from outside.** On another device, such as a phone on mobile data, open `https://<name>.<tailnet>.ts.net/health`. You should see JSON with `"ok": true`.

The sign-in is stored in the `tsnet_state` folder in the data folder (`%LOCALAPPDATA%\DeskUse` by default). Later starts skip steps 3 to 5 and keep the same address. If the sidecar exits unexpectedly, the server restarts it after a short wait.

Tailscale's documentation says Funnel relay servers do not decrypt the traffic; TLS ends on your PC, in the sidecar, which passes the request to the server on `127.0.0.1`.

## If the Tailscale client is already installed

In mode `auto`, if `tailscale.exe` is installed and running, the server does **not** use the sidecar. It runs this against your installed Tailscale client:

```powershell
tailscale funnel --bg http://127.0.0.1:18765
```

That publishes this PC's own Tailscale name (`https://<machine>.<tailnet>.ts.net`) on port 443 and replaces any Funnel you had on that port. On a clean shutdown the server runs `tailscale funnel --https=443 off`, but only if it was the one that turned Funnel on.

- To use the sidecar anyway: `serve --tunnel tsnet`.
- To use the installed client on purpose: `serve --tunnel tailscale`.
- To use no tunnel: `serve --tunnel none`.

## How `auto` chooses a tunnel

`auto` is the default mode. The first rule that matches wins:

1. `tunnel.named_tunnel_token` is set in `config.json`: Cloudflare named tunnel ([guide](./cloudflare-tunnel.md)).
2. `tailscale.exe` is installed and its status is Running: the installed client's Funnel.
3. `deskuse-tsfunnel.exe` is found (the configured path, next to the program, in `bin\` in the data folder, or on `PATH`): the sidecar.
4. `tailscale.exe` is installed but not running: the installed client (it will ask you to sign in).
5. Otherwise: a Cloudflare quick tunnel, if `cloudflared.exe` is installed. That address changes at every start.

To make a choice permanent, write it to `config.json`:

```powershell
C:\Tools\deskuse\deskuse.exe config --tunnel-mode tsnet
```

## Pair a client

When a remote client connects for the first time, it opens the server's consent page in your browser. You type the pairing code shown on your PC there.

- The code has 6 digits, is valid for 10 minutes and works once. After a successful pairing a new code is generated.
- It is shown in the local console, can be copied from the tray menu, and is printed once in the startup banner as `Pairing Code`. The banner value expires after 10 minutes; the console always shows the current code.
- Only type the code into a consent page that you opened yourself, from your AI client, a moment ago. The consent page shows the client's name and the host it will return to. Anyone can register a client and send you a link to your own consent page; typing the code there would give them access.

Rate limits protect the code against guessing:

| Limit | Value |
|---|---|
| Attempts, all clients together | 5 per minute |
| Failed attempts, all clients together | 15 per hour |
| After 5 wrong codes | The code is replaced, and everyone waits 60 seconds, then 180, then 600 seconds on repeated rounds |
| Per client address and per client ID | Waits of 1, 2, 4 … up to 60 seconds after each failure |

Because these limits are shared, someone who knows your URL can lock you out for a while. The **New code** button in the local console replaces the code and clears all lockouts.

## Turn it off

- **For one run:** start with `serve --tunnel none`.
- **Permanently:**

  ```powershell
  C:\Tools\deskuse\deskuse.exe config --tunnel-mode none
  ```

  This matters if [autostart](./autostart-and-tray.md) is on: the autostart launcher uses the tunnel mode in `config.json` at every sign-in.
- **Stop the server** from the tray menu or with <kbd>Ctrl</kbd>+<kbd>C</kbd> in its terminal. The sidecar stops with it, and the address stops answering.
- **If the installed Tailscale client was used:** after a crash or a forced kill the Funnel can stay on. Check with `tailscale funnel status` and turn it off with `tailscale funnel --https=443 off`. `tailscale funnel reset` clears all Funnel settings of that client, including ones you made yourself.
- **Revoke paired clients:** there is no list or revoke button. Stop the server and delete `oauth\store.json` in the data folder; every client must pair again. Details in [Remote authentication](../concepts/remote-auth.md#revoke-access).
- **Switch Tailscale accounts:** **Switch Tailscale account…** in the console's **Settings** view, under **Public address**, asks for confirmation, then deletes the sidecar's `tsnet_state` folder and starts a new sign-in, whatever tunnel mode is set. Deleting that folder while the server is stopped has the same effect.
- **Remove the machine from your tailnet:** see [Uninstall](../help/uninstall.md).

## Limits

- Tailscale Funnel is a beta feature. Tailscale applies non-configurable bandwidth limits, and Funnel listens only on ports 443, 8443 and 10000 ([Funnel documentation](https://tailscale.com/kb/1223/funnel), checked 2026-12-03).
- OAuth scopes are advertised but not enforced: any valid token can use every action.
- Tokens are stored unencrypted in `oauth\store.json`, and all secrets are plain text in `config.json`.
- `tunnel.tsnet_auth_key`, if you set one for unattended sign-in, is passed to the sidecar on its command line, where other programs on the PC can read it.
- `/health` is public, and the OAuth endpoints send `Access-Control-Allow-Origin: *`.
- No end-to-end test with a hosted client has been recorded yet.

DeskUse is an independent project, not affiliated with Tailscale or Google.

More: [Security model](../concepts/security-model.md) · [Threat model](../concepts/threat-model.md) · [Use the Gemini app](../clients/gemini-app.md) · [How-to guides](./index.md)
