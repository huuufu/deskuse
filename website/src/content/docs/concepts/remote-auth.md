---
title: "Remote authentication: OAuth 2.1 and the pairing code"
description: "How remote clients get access to DeskUse: discovery, client registration, PKCE, the 6-digit pairing code, token lifetimes and limits."
sidebar:
  label: Remote authentication
  order: 80
---

A remote AI client gets access to DeskUse through a built-in OAuth 2.1 authorization server: it discovers the server, registers itself, sends you to a consent page where you type a 6-digit pairing code shown only on your PC, and then uses short-lived access tokens on the `/mcp` endpoint.

This applies to HTTP mode, the mode remote clients use. In stdio mode there is no network, OAuth or pairing code. The flow below was verified end to end on Windows 11 (Build 26200) on 2026-12-07 with an independent OAuth 2.1 client; hosted third-party apps (such as the Gemini web/mobile app or claude.ai) have not been tested end to end yet.

## The flow, step by step

1. **Challenge.** The client calls `/mcp` without a token (`POST`, `GET`, `HEAD` or `DELETE`). The server answers `401` with:

   ```text
   WWW-Authenticate: Bearer resource_metadata="https://<name>.<tailnet>.ts.net/.well-known/oauth-protected-resource/mcp"
   ```

2. **Protected-resource metadata (RFC 9728).** The client reads that document. It names the resource (`…/mcp`), the authorization server (the same origin), `bearer_methods_supported: ["header"]` and the scopes.
3. **Authorization-server metadata (RFC 8414).** The client reads `/.well-known/oauth-authorization-server`. The same document is also served at `/.well-known/openid-configuration`, at both paths with `/mcp` appended, and under `/mcp/.well-known/`. It lists:

   | Field | Value |
   |---|---|
   | `authorization_endpoint` | `<origin>/oauth/authorize` |
   | `token_endpoint` | `<origin>/oauth/token` |
   | `registration_endpoint` | `<origin>/oauth/register` |
   | `revocation_endpoint` | `<origin>/oauth/revoke` |
   | `response_types_supported` | `code` |
   | `grant_types_supported` | `authorization_code`, `refresh_token` |
   | `token_endpoint_auth_methods_supported` | `none`, `client_secret_post`, `client_secret_basic` |
   | `code_challenge_methods_supported` | `S256` |
   | `scopes_supported` | `mcp:desktop`, `mcp:system`, `mcp:tools` |

4. **Dynamic Client Registration (RFC 7591).** The client posts its name and redirect URIs to `/oauth/register` and gets a client ID (`dcr_` + 24 hex characters). A public client (`none`) gets no secret; a client that asks for `client_secret_post` or `client_secret_basic` gets one. Registration needs no authentication.
5. **Consent page.** The client opens `/oauth/authorize` in your browser with `response_type=code`, its client ID, a redirect URI and a PKCE `code_challenge` with method `S256`. The page appears only if the client is registered, the redirect URI matches a registered one exactly, and the challenge is valid; otherwise an error page appears that cannot be submitted. The page is shown in the server's interface language. It shows the client's name, marked "chosen by the client, not verified"; the address it will return to (scheme, host and port); what a connected client can do; a note that approval prompts are off unless the PC runs in strict approval mode; and a warning to continue only if you started the connection yourself a moment ago. The client ID and the requested scope are under "Technical details".
6. **Pairing code.** You type the 6-digit code shown on your PC and approve. The server checks the code and replaces it in one step, marks the client as authorized, saves it, writes an `oauth_authorize` entry to the action log, and redirects your browser to the client with a one-time authorization code (`ac_…`, valid 5 minutes). Choosing deny redirects with `error=access_denied`.
7. **Token exchange.** The client posts the code, the same redirect URI and the PKCE verifier to `/oauth/token`. A wrong verifier burns the code. The answer contains an access token (`wuat_…`), a refresh token (`wurt_…`), `token_type: Bearer` and `expires_in`.
8. **Calls.** The client sends `Authorization: Bearer <access token>` on every `/mcp` request.
9. **Refresh.** When the access token expires, the client posts the refresh token to `/oauth/token`. The server rotates the pair and issues a new access token and a new refresh token, and the old access token stops working at once. If the client sends the previous refresh token again (a lost response, a retry, a parallel refresh or a stale copy), the server answers with the same new pair instead of `invalid_grant`, as long as that pair has not itself been refreshed or revoked. For a client that authenticates with its client secret on every refresh, this lasts as long as the old refresh token itself is valid (30 days by default); for a public client (no client secret) it lasts 60 seconds. If the new pair's access token has expired by then, the server refreshes the new pair for the client, so it never hands out a dead access token. Once the new pair has been refreshed in turn, or anything in the chain is revoked with `/oauth/revoke`, the old refresh token gets `invalid_grant`.

## What this guarantees

- A remote client cannot get a token without the pairing code that is shown on your PC.
- PKCE with S256 is required; a request without it never reaches the consent form, and a token request without the verifier fails.
- Redirect URIs must match exactly. Registered redirect URIs must be `https://` with a host, or plain `http://` on `127.0.0.1`, `localhost` or `::1`, without a fragment.
- Authorization codes work once; refresh tokens rotate on each use, and a replay of the previous refresh token gets the same new pair until that pair is refreshed or revoked (60 seconds for public clients).
- Guessing the pairing code is rate-limited, and the code is replaced after 5 wrong attempts.

## Pairing code and rate limits

The code has 6 decimal digits and is valid for 10 minutes. When the console or tray reads it with less than 15 seconds left, a new one is made, so the console always shows a usable code. It is also printed once in the startup banner. You can replace it at any time from the local console, which also clears every lockout. Setting `auth.require_pairing_code` to `false` removes the code from the consent page; then anyone who reaches the page can approve a client.

| Limit | Value |
|---|---|
| Pairing attempts, all clients | 5 per minute |
| Failed pairings, all clients | 15 per hour |
| After 5 wrong codes | New code; global wait of 60 s, then 180 s, then 600 s on repeated rounds |
| Per client address and per client ID | 1, 2, 4 … up to 60 s after each failure; up to 512 addresses tracked |
| Client registrations | 20 per minute; at most 8 redirect URIs of up to 512 characters each; names up to 128 characters |
| Registered clients | Up to 256; when full, the oldest unpaired registration is dropped, never a paired one |

The client address is the last entry of `X-Forwarded-For`, or the connection's address. Unpaired registrations stay in memory only, so a restart removes them.

## Token lifetimes and storage

| Item | Lifetime | Setting |
|---|---|---|
| Pairing code | 10 minutes, one use | fixed |
| Authorization code | 5 minutes, one use | fixed |
| Access token | 12 hours | `auth.access_token_ttl_sec` (43200) |
| Refresh token | 30 days from issue; replaced at each refresh | `auth.refresh_token_ttl_sec` (2592000) |

Because every refresh issues a new 30-day refresh token, a client that refreshes at least once every 30 days stays connected until you revoke it.

Paired clients and all tokens are saved, **unencrypted**, in `oauth\store.json` in the data folder (`%LOCALAPPDATA%\DeskUse` by default). Anyone who can read that file can use the tokens. Tokens are opaque random strings; they are not signed (`auth.oauth_signing_secret` is generated but not used for signing). Tokens and client secrets that appear in tool output are replaced with `[REDACTED:RUNTIME_SECRET]`.

## Revoke access

- **One token:** a client can post it to `/oauth/revoke` (RFC 7009 style); unknown tokens also get `200`. Revoking either token of a pair revokes both. Whether the Gemini app calls this endpoint when you remove a custom app has not been verified.
- **Every client:** there is no list of clients and no revoke button. Stop the server, delete `oauth\store.json`, and start it again. The file is read only at start. A running server keeps its tokens in memory and writes the file again at the next change, so deleting it while the server runs does not revoke anything. Every client must then pair again.
- **Rotating the pairing code** does not revoke existing tokens. It only affects new pairings.

## The static client

`config.json` contains a pre-registered client, `auth.static_client_id` and `auth.static_client_secret` (auth method `client_secret_post`), for clients that cannot register themselves. Its redirect URIs are fixed to exactly `https://gemini.google.com` and `http://127.0.0.1`, and redirect URIs must match exactly, so it works only for a client that returns to one of those two addresses. It has not been tested with any client. Prefer automatic registration.

## The local bearer token

`auth.local_bearer_token` (`wu_…`, in `config.json`) is a fixed token for local tools. It is accepted on `/mcp` only when the request comes straight from this PC: a loopback connection, none of the headers `X-Forwarded-Host`, `X-Forwarded-For`, `X-Forwarded-Proto`, `CF-Connecting-IP` or `Forwarded`, and a loopback `Host`. A tunnel or proxy that adds those headers cannot use it. Any program running under your Windows account can read `config.json` and use the token locally.

## What is not guaranteed

- **Scopes are not enforced.** They are advertised, requested and stored, but any valid access token can call every action of every tool. There are no per-client permissions.
- **The `resource` parameter** (RFC 8707) is accepted and stored, but not checked when a token is used.
- **Registration is open.** Anyone who can reach the URL can register clients and open your consent page. The consent page shows a name chosen by the client ("Unnamed MCP client" if it sends none), so the name proves nothing. Only type the code into a page you opened yourself a moment ago, and check the host it will return to.
- **The code space is small:** one million possibilities. Protection relies on the rate limits.
- **CORS is open.** The metadata, registration, token, revoke and `/mcp` endpoints send `Access-Control-Allow-Origin: *`. `server.allowed_origins` in `config.json` is not used.
- **`auth.require_auth: false` turns authentication off** on `/mcp` entirely. Never use it with a tunnel.
- **Secrets are plain text** in `config.json` and `oauth\store.json`.

## Notes for client authors

- **Discovery.** `/.well-known/oauth-authorization-server` at the root answers `200`, so clients that try that path first and do not fall back (as Google describes for its Connected Apps platform) find it. The issuer is the public origin, worked out from `X-Forwarded-Host` or `Host`; `*.ts.net` and `*.trycloudflare.com` hosts are always reported as `https`.
- **Client ID Metadata Documents are not supported.** The server offers Dynamic Client Registration only. A client that prefers metadata documents must fall back to registration. Derived from the code; not tested with such clients.
- **Refresh-token rotation (open question R1).** Google's [OAuth 2.1 implementation guide](https://developers.google.com/connected-apps/mcp/oauth) for Connected Apps partners (last updated 2026-09-14) says the server should avoid rotating the refresh token and return the same one with a later expiry. That guide is written for partners, not for user-added custom apps. DeskUse rotates on every refresh. In December 2026, after a week of daily refreshes that worked, a refresh by the Gemini app about 16 minutes after a rotation was refused with `invalid_grant`, most likely because it carried the previous refresh token after the old 60-second window had closed (the log did not record which token it sent). Gemini then dropped the connection until the person connected it again. Since this change DeskUse answers such a late replay with the new pair it already issued. In the six days after this change all nine refreshes were accepted, and Gemini stayed connected; a longer run is not on record yet.
- **Consent page headers.** The consent page sends `X-Frame-Options: DENY`, `Cache-Control: no-store` and a Content-Security-Policy without a `form-action` directive, so the browser may follow the redirect back to the client. A cross-origin form post with a mismatching `Origin` is rejected.
- **Transport.** `/mcp` takes `POST` with JSON-RPC and answers with JSON, or with a one-event `text/event-stream` body only if the client accepts only that. `GET /mcp` answers `405`: there is no server-initiated event stream. Accepted protocol versions: `2024-11-05`, `2025-03-26`, `2025-06-18`.

Related: [Remote access](../guides/remote-access.md) · [HTTP endpoints](../reference/http-api.md) · [Threat model](./threat-model.md) · [Security model](./security-model.md) · [Use the Gemini app](../clients/gemini-app.md) · [Concepts](./index.md)
