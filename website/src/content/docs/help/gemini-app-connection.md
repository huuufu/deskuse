---
title: "The Gemini app cannot connect: checks and fixes"
description: "If the Gemini app will not add or use DeskUse: check eligibility, the HTTPS address, the pairing code, lockouts and re-authorization."
sidebar:
  label: Gemini app cannot connect
  order: 30
---

When the Gemini app will not add or use DeskUse, check four things first: that your account is eligible for custom apps, that the HTTPS address is reachable, that the pairing code was current, and that the authorization has not run out.

The Gemini app flow has not been tested end to end yet (see [Use the Gemini app](../clients/gemini-app.md)), so some problems below are expected from the code, not observed. Work through the sections in order.

## "Custom apps" is missing in Gemini

Your account probably does not meet Google's conditions. Google currently allows custom apps only for users who are 18 or over, in the US, signed in with a personal Google Account, with History on, using Gemini in English, and adding the app works only in the Gemini web app on a computer. The full box with sources is on [Use the Gemini app](../clients/gemini-app.md#who-can-use-this-today).

- Go to `gemini.google.com` on a computer, click **Settings**, then **Connected Apps**. If **Connected Apps** is missing, click **Personal Intelligence** first.
- Work and school accounts are not supported. Switch to a personal account.
- If you are not eligible, use a local client instead: [Connect your AI client](../clients/index.md).

## Gemini does not accept the URL

1. **Use the full MCP URL**, ending in `/mcp`, starting with `https://`: for example `https://<name>.<tailnet>.ts.net/mcp`. An `http://127.0.0.1:18765/mcp` address cannot work, because Gemini connects from Google's servers.
2. **Wait until the tunnel is ready.** The MCP address in the console must be the public `https://…/mcp` address, not the local `http://127.0.0.1:18765/mcp`. While the console's **Connect** view reads "Setup step 1 of 3" (Tailscale sign-in) or "Setup step 2 of 3" (enable Funnel), the tunnel is not ready. See [Remote access](../guides/remote-access.md).
3. **Check the address from outside your PC**, for example from a phone on mobile data: `https://<name>.<tailnet>.ts.net/health` must return JSON with `"ok": true`.
4. **Check the OAuth answers** from any PowerShell window:

   ```powershell
   curl.exe -i -X POST https://<name>.<tailnet>.ts.net/mcp
   curl.exe https://<name>.<tailnet>.ts.net/.well-known/oauth-authorization-server
   ```

   The first must answer `401` with a `WWW-Authenticate: Bearer resource_metadata="…"` header. The second must return JSON that includes `registration_endpoint`. If the host name in these answers is not your public host name, a proxy in front of the server is not passing it on (see [Cloudflare Tunnel](../guides/cloudflare-tunnel.md#your-own-reverse-proxy)).

Google does not document which host names or transports custom apps accept. If all four checks pass and Gemini still refuses the URL, please [report it](#what-to-include-in-a-report).

## Gemini asks for a client ID or secret

Leave **Advanced features** empty. The server supports Dynamic Client Registration, which is what Gemini uses when no credentials are entered. The `auth.static_client_id` in `config.json` has fixed redirect addresses and has not been tested with the Gemini app.

## The consent page says the request is invalid

The browser shows "This connection request was not accepted", with the server's English detail line under "Message from the server". The common ones:

### `unknown or unregistered client_id`

The registration Gemini made is gone. Registrations are kept in memory until a client is paired, so a server restart between "Add" and "Approve" loses them. Remove the custom app in Gemini and add it again.

### `redirect_uri does not exactly match any registered URI for this client`

The client asked to return to an address it did not register. Start again from Gemini. If it repeats, report it.

### `code_challenge_method must be 'S256'`

The server requires PKCE with S256. A client that does not send it cannot connect.

## The consent page says the code is wrong or expired

The consent page says "That pairing code is wrong or has expired. Look up the current code in the console on this PC."

- The code is valid for 10 minutes and works once. The code printed in the startup banner may already be old; use the one in the local console or choose **Copy pairing code** in the tray menu.
- After a successful pairing the code changes. Each new client needs the new code.
- After 5 wrong codes the server replaces the code by itself, and the page says "Too many wrong codes, so the pairing code was replaced. Look up the new code in the console on this PC and try again in … seconds." Copy the new one.

## "Too many attempts" or a waiting time on the consent page

The consent page says "Too many attempts. Try again in … seconds." The rate limits are shared by everyone who reaches your consent page: 5 attempts per minute and 15 failures per hour in total, and waits of 60, 180, then 600 seconds after rounds of 5 wrong codes. Someone else who knows your URL can trigger them.

Choose **New code** next to the pairing code in the local console. That clears every lockout. Then try once more with the new code.

## Pairing worked, but Gemini shows an error afterwards

If the console's **Activity** view shows "Client signed in" (the action `oauth_authorize`), the server accepted the code and sent Gemini back with an authorization code. The next step, Gemini exchanging that code for tokens, happens between Google and your server and is not logged.

- The authorization code is valid for 5 minutes and can be used once. If the exchange did not happen in time, remove the app in Gemini and add it again.
- A [community report on the Google AI Developers Forum](https://discuss.ai.google.dev/t/gemini-spark-custom-mcp-oauth-stops-after-302-callback-and-never-calls-token/177327) found that a `form-action` rule in another server's consent page blocked Google's redirect, so Gemini never asked for tokens. This server's consent page sets no `form-action` rule.

## It worked, then stopped

- **The address changed.** A Cloudflare quick tunnel gets a new address at every start. Remove the custom app in Gemini and add it with the new URL, or switch to a [stable address](../guides/remote-access.md).
- **The server or the tunnel is not running**, or the PC is asleep or locked.
- **The tokens were removed.** Deleting `oauth\store.json` while the server was stopped, or using a different `--config` or data folder, removes every pairing. Add the app again and pair.
- **The refresh token was not accepted (open question R1).** Access tokens last 12 hours. On refresh the server issues a new refresh token. If a client sends the previous one again, the server answers with the new pair it already issued, until that pair has been refreshed or revoked. Google's partner OAuth guide asks servers not to rotate refresh tokens. In December 2026 a refresh by the Gemini app about 16 minutes after a rotation was refused with `invalid_grant`, most likely because it carried the previous refresh token after the old 60-second window had closed. In the six days after the server was changed all nine refreshes were accepted, and the app stayed connected. If you see it all the same, disconnect and reconnect the app in Gemini, pair again, and please report the timing.
- **Thirty days without use.** Each refresh gives the client a new refresh token that is valid for 30 days. A client that has not refreshed for 30 days, for example because the app was not used, has to connect and pair again.

## Gemini keeps asking for confirmation

That prompt comes from Gemini, not from the server. Google says Gemini currently asks you to confirm write actions, and the server marks its `deskuse` tool as one that can change things. The server cannot turn Gemini's prompt off.

If you see a dialog on the PC itself titled "DeskUse · Approval needed", that is the server's own approval prompt, which appears only with `--strict-approvals`. See [Turn on approval prompts](../guides/strict-approvals.md).

## Gemini describes no image, or says it cannot see the screen

This may be open question R2: one third-party README states that the Gemini app drops image blocks from MCP results. We have not verified it. An observation still returns a text list of elements on the screen; ask Gemini to list the elements it received, or to observe with OCR. Please report what you see.

If the tool returned an error instead, read its code: `EMERGENCY_STOPPED` or `HUMAN_TAKEOVER` means the AI is stopped until you press **Resume** in the pill at the top of the screen or in the console, or **Resume AI control** in the tray menu, `USER_CONTROL` means that you are using the PC, and a capture error that mentions a locked screen means the desktop is locked. See [Troubleshooting](./troubleshooting.md).

## What to include in a report

Use the [client compatibility form](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml) and include:

- the DeskUse version (`deskuse.exe --version`) and the tunnel mode;
- the date and time, and which step failed (add, consent page, first chat, later);
- the exact message shown by Gemini or on the consent page;
- the output of `deskuse.exe doctor`, with `tailscale_permanent_mcp_url` and any host names removed.

Never include your MCP URL or tailnet name, pairing codes, tokens (`wuat_…`, `wurt_…`), `config.json`, `oauth\store.json`, or anything from the `tsnet_state` folder. A pairing code or token in a public issue gives access to your PC.

Related: [Remote authentication](../concepts/remote-auth.md) · [Troubleshooting](./troubleshooting.md) · [Help](./index.md)
