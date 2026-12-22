---
title: "Use a Cloudflare Tunnel instead of Tailscale"
description: Run DeskUse behind a Cloudflare quick tunnel for testing or a named tunnel on your own domain, and what changes for OAuth clients.
sidebar:
  label: Cloudflare Tunnel
  order: 70
---

To publish DeskUse through Cloudflare instead of Tailscale, start it with `--tunnel quick` for a temporary `trycloudflare.com` test address, or set a Cloudflare named-tunnel token in `config.json` to serve it on your own domain.

DeskUse is an independent project, not affiliated with Cloudflare or Google. If you want to use this with the Gemini app, check first that your account [can add custom apps](../clients/gemini-app.md#who-can-use-this-today) (Google currently requires 18+, the US, a personal account, History on and English).

Both modes need Cloudflare's `cloudflared.exe`, which is not part of the DeskUse download. The server looks for it at `tunnel.cloudflared_path` in `config.json`, then in `C:\Program Files (x86)\cloudflared\`, `C:\Program Files\cloudflared\` and on `PATH`. Everything in [Remote access](./remote-access.md) about what is exposed, the pairing code and the limits applies here too.

:::danger[A public endpoint for your PC]
Whoever completes pairing can use every action of the server, and approval prompts are off by default. Read [Remote access](./remote-access.md#what-gets-exposed) and the [security model](../concepts/security-model.md) first.
:::

## Choose a mode

| | Quick tunnel | Named tunnel |
|---|---|---|
| Cloudflare account | Not needed | Needed, with a domain added to Cloudflare |
| Address | `https://<random>.trycloudflare.com/mcp` | `https://<your hostname>/mcp` |
| Address after a restart | **Changes every time** | Stays the same |
| Meant for | Testing | Regular use |

Cloudflare's [Quick Tunnels page](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/trycloudflare/), checked 2026-12-03, says quick tunnels are for testing and development, allow up to 200 requests in flight, do not support Server-Sent Events and have no uptime guarantee. The server answers MCP requests with plain JSON and does not need Server-Sent Events.

**What Cloudflare can see.** With both modes, requests pass through Cloudflare's network, and Cloudflare's documentation says it adds its own HTTP headers to requests it sends on to an origin. Unlike Tailscale for Funnel, Cloudflare's tunnel overview does not say that its servers cannot read the traffic; we could not confirm where TLS ends. Plan as if Cloudflare can see request contents, including access tokens and the pairing code you type on the consent page.

## Quick tunnel

1. Install `cloudflared` as described in Cloudflare's documentation (linked from the [Quick Tunnels page](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/trycloudflare/)).
2. Start the server:

   ```powershell
   C:\Tools\deskuse\deskuse.exe serve --tunnel quick --open-ui
   ```

   The server runs `cloudflared tunnel --no-autoupdate --protocol http2 --url http://127.0.0.1:18765`, with its own `cf_quick_home` folder in the data folder, and reads the address from cloudflared's output.
3. Copy the MCP URL from the console or the terminal. The console's **Connect** view shows **The internet, temporary address** above the URL, and the tray tooltip says **temporary public address**.
4. Add it to your client and pair with the 6-digit code.

At the next start the address is different. Clients that stored the old address stop working: in the Gemini app you have to remove the custom app and add the new URL, then pair again.

Mode `auto`, the default, also falls back to a quick tunnel when it finds neither a Tailscale client nor the sidecar but does find `cloudflared.exe` (see [How `auto` chooses a tunnel](./remote-access.md#how-auto-chooses-a-tunnel)). On such a PC, a server started without `--tunnel` and with the default settings is reachable from the internet at once, with no account and no sign-in; OAuth and the pairing code are then what protect it.

## Named tunnel on your own domain

You create the tunnel in Cloudflare, and DeskUse runs `cloudflared` with the tunnel's token.

1. In the Cloudflare dashboard, go to **Networking** > **Tunnels** and create a tunnel. Cloudflare requires that your domain is already added to Cloudflare.
2. Open the tunnel's **Routes** tab, choose **Add route** > **Published application**, enter a subdomain, pick your domain, and set the service URL to `http://127.0.0.1:18765` (or your `server.port`).
3. Copy the tunnel token. Cloudflare's [tunnel permissions page](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/remote-tunnel-permissions/) explains where: it is the long `eyJ…` value inside the connector installation command. Copy the command into a text editor and take the token from it. **Do not run the installation command**; DeskUse starts `cloudflared` itself.
4. Stop DeskUse, open `config.json` (`%LOCALAPPDATA%\DeskUse\config.json` by default) and set these keys in the `tunnel` section:

   ```json title="config.json (tunnel section only)"
   {
     "tunnel": {
       "enabled": true,
       "mode": "named",
       "named_tunnel_token": "<token>",
       "public_hostname": "<subdomain>.<your-domain>"
     }
   }
   ```

   Edit the existing keys; do not replace the file. `config.json` is read only at start. The `config` command can set the mode (`config --tunnel-mode named`) but has no option for the token or the hostname.
5. Start the server. It runs `cloudflared tunnel --no-autoupdate run --token <token>` and shows `https://<public_hostname>/mcp` as the MCP URL.

Things to know:

- **The shown address is not checked.** The server displays whatever you put in `public_hostname`. If it does not match the route you created in Cloudflare, clients get a wrong address. Check `https://<your hostname>/health` from another network.
- **`auto` prefers the named tunnel.** With a token in `config.json`, mode `auto` uses it before any Tailscale option.
- **The token is a credential.** Cloudflare says anyone with the token can run the tunnel. It is stored in plain text in `config.json` and passed to `cloudflared` on its command line, where other programs on the PC can read it. If it leaks, refresh it in the dashboard and update `config.json`.
- **Turn it off** with `serve --tunnel none` for one run, or `config --tunnel-mode none` permanently. The token stays in `config.json`; clear `named_tunnel_token` as well, or `auto` will start the named tunnel again.

## Your own reverse proxy

If you run your own tunnel or reverse proxy (for example `cloudflared` as a Windows service), start DeskUse without a tunnel and tell it its public address:

```powershell
C:\Tools\deskuse\deskuse.exe config --tunnel-mode none
C:\Tools\deskuse\deskuse.exe config --public-base-url https://<your hostname>
```

The server builds its OAuth metadata from the `X-Forwarded-Host` (or `Host`) and `X-Forwarded-Proto` headers of each request. `server.public_base_url` is used only when a request arrives with a local host name. So the proxy must pass the public host name on, or clients are sent to the wrong address.

:::caution[Keep the console private]
The local console and its API accept a request only if it comes from a loopback connection, carries none of the headers `X-Forwarded-Host`, `X-Forwarded-For`, `X-Forwarded-Proto`, `CF-Connecting-IP` or `Forwarded`, and has a loopback `Host`. The same test decides whether the `local_bearer_token` is accepted on `/mcp`. Cloudflare documents that it adds `CF-Connecting-IP` and `X-Forwarded-For` to requests it sends to an origin ([Cloudflare HTTP headers](https://developers.cloudflare.com/fundamentals/reference/http-headers/)); if that holds for tunnel traffic, such requests fail the test, as intended. That page does not mention tunnels specifically, and we have not tested it through a tunnel. A proxy that strips all of these headers and rewrites `Host` to `127.0.0.1` would make the console and the local bearer token reachable from the internet. Do not configure a proxy that way, and do not forward the console paths (`/`, `/ui`, `/api/local/`) at all if your proxy lets you choose.
:::

This setup has not been tested with any proxy.

## What changes for OAuth clients

- **New address, new setup.** A client stores the address you gave it. When the address changes, as it does with every quick-tunnel start, add the server to the client again with the new URL; the client then registers and you pair again. Tokens issued earlier stay valid until they expire or you [revoke them](../concepts/remote-auth.md#revoke-access), whatever the address.
- **Rate limits per client** use the last entry of `X-Forwarded-For`. Going by Cloudflare's header documentation, behind Cloudflare that is the visitor address Cloudflare saw (not tested).
- **Host names.** Hosts ending in `.trycloudflare.com` are always reported as `https`. For your own domain, the server uses `X-Forwarded-Proto` and assumes `https` when it is missing.
- **The Gemini app** does not document which host names it accepts; see [Use the Gemini app](../clients/gemini-app.md).

Related: [Remote access with Tailscale](./remote-access.md) · [Remote authentication](../concepts/remote-auth.md) · [Configuration reference](../reference/config.md) · [How-to guides](./index.md)
