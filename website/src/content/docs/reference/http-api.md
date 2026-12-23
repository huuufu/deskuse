---
title: "HTTP endpoints and OAuth reference"
description: "All HTTP routes of DeskUse: the MCP endpoint, OAuth discovery, registration, token and revoke, health, and the loopback-only console API."
sidebar:
  label: HTTP endpoints
  order: 50
---

In HTTP mode the server listens on `127.0.0.1:18765` by default and serves the MCP endpoint `/mcp`, OAuth 2.1 endpoints, `/health`, and a console API that answers only direct loopback requests.

This page documents version 2.2.0 and was checked against its source code (`crates/winuse-mcp/src/http_server.rs`, `console_api.rs`, `guest_server.rs`, `crates/winuse-security/src/oauth.rs`). In stdio mode (`serve --stdio`) none of these routes exist. How a remote client signs in, step by step: [remote authentication](../concepts/remote-auth.md).

## All routes

The address is `server.host`:`server.port` (see [configuration](./config.md#server)). A tunnel forwards every request to it, but the console routes answer only direct requests from this PC and refuse (`403`) any request that carries a proxy header, or, without the local bearer token, a non-loopback `Host` (see [console API](#console-api)). The bundled Tailscale sidecar adds such headers to everything it forwards; whether an installed Tailscale client's Funnel or a Cloudflare tunnel does has not been tested ([details](../guides/remote-access.md#what-gets-exposed)).

**Public routes** (sent with CORS headers, reachable through a tunnel):

| Method | Path | Authentication | Purpose |
| --- | --- | --- | --- |
| GET | `/health` | none | Status JSON. Readable by anyone who can reach the address. |
| POST | `/mcp`, `/mcp/` | Bearer token | Streamable HTTP MCP endpoint. |
| GET | `/mcp`, `/mcp/` | Bearer token | Always `405`: no server-initiated event stream. |
| HEAD | `/mcp`, `/mcp/` | Bearer token | `200` with `Mcp-Protocol-Version: 2025-03-26`. |
| DELETE | `/mcp`, `/mcp/` | Bearer token | Ends an MCP session. |
| GET | `/.well-known/oauth-protected-resource` | none | Protected-resource metadata (RFC 9728). |
| GET | `/.well-known/oauth-protected-resource/mcp` | none | Same document. |
| GET | `/mcp/.well-known/oauth-protected-resource` | none | Same document. |
| GET | `/.well-known/oauth-authorization-server` | none | Authorization-server metadata (RFC 8414). |
| GET | `/.well-known/oauth-authorization-server/mcp` | none | Same document. |
| GET | `/mcp/.well-known/oauth-authorization-server` | none | Same document. |
| GET | `/.well-known/openid-configuration` | none | Same document. |
| GET | `/.well-known/openid-configuration/mcp` | none | Same document. |
| GET | `/mcp/.well-known/openid-configuration` | none | Same document. |
| POST | `/oauth/register` | none (rate-limited) | Dynamic Client Registration (RFC 7591). |
| POST | `/oauth/token` | client authentication for confidential clients; PKCE | Exchange a code or a refresh token for tokens. |
| POST | `/oauth/revoke` | client authentication when the token is known | Revoke a token (RFC 7009). |

**Consent and console routes** (no CORS headers; security headers added):

| Method | Path | Authentication | Purpose |
| --- | --- | --- | --- |
| GET | `/oauth/authorize` | none | Consent page, or an error page. |
| POST | `/oauth/authorize` | pairing code in the form; Origin check | Submit consent. |
| GET | `/` | loopback | `307` redirect to `/ui`. |
| GET | `/ui` | loopback | Console page (contains no secrets). |
| GET | `/ui/auth` | loopback + one-time ticket | Signs the browser tab in to the console. |
| POST | `/ui/auth` | loopback + console key | Signs in with a typed console key. |
| GET | `/api/local/status` | console read | Everything the console shows. |
| GET | `/api/local/autostart` | console read | Autostart status. |
| POST | `/api/local/autostart` | console write | Turn autostart on or off. |
| GET | `/api/local/latest-frame` | console read | The latest screenshot. |
| GET | `/api/local/events` | console read | What happens, as it happens (server-sent events). |
| GET | `/api/local/frames/<observation_id>` | console read | One of the last 24 screenshots. |
| GET | `/api/local/actions` | console read | The action log, page by page. |
| GET | `/api/local/settings` | console read | The settings the console can change. |
| POST | `/api/local/settings` | human only | Change settings. |
| GET | `/api/local/diagnostics` | console read | A report without personal content. |
| GET | `/api/local/grants` | console read | "Allow similar" grants in force. |
| POST | `/api/local/grants/revoke` | console write | End one grant, or all. |
| GET | `/api/local/recipes` | console read | The recipes that the AI has kept. |
| POST | `/api/local/recipes/run` | human only | Run a recipe. |
| POST | `/api/local/recipes/delete` | human only | Delete a recipe. |
| GET | `/api/local/clients` | console read | The AI clients on this PC, and whether they have DeskUse. |
| POST | `/api/local/clients/connect` | human only | Add DeskUse to one of them, or take it out. |
| POST | `/api/local/pairing/rotate` | console write | New pairing code. |
| POST | `/api/local/control/takeover` | human only | Start or end human takeover. |
| POST | `/api/local/control/emergency-stop` | console write | Emergency stop, for every DeskUse server on this desktop. |
| POST | `/api/local/control/resume` | human only | Resume after a stop, takeover or yield. |
| POST | `/api/local/tunnel/reset-tsnet` | console write | Sign the bundled Tailscale node out and start a new sign-in. |
| POST | `/api/local/tunnel/restart` | console write | Restart the configured tunnel. |
| POST | `/api/local/approvals/<ticket_id>` | human only | Answer a pending approval. |

The access levels "console read", "console write" and "human only" are defined under [console API](#console-api).

All routes share a request body limit of 4 MiB.

## Authentication

### MCP endpoint

Every method on `/mcp` checks the `Authorization: Bearer <token>` header before reading the body. Accepted tokens:

| Token | Accepted when |
| --- | --- |
| OAuth access token (`wuat_…`) | Always, locally and through a tunnel, until it expires or is revoked. Scopes are not checked: any valid token can call every tool. |
| `auth.local_bearer_token` (`wu_…`) | Only on a direct loopback connection: the TCP peer is a loopback address, none of the headers `X-Forwarded-Host`, `X-Forwarded-For`, `X-Forwarded-Proto`, `CF-Connecting-IP` or `Forwarded` is present, and `Host` is a loopback name. |

With `auth.require_auth` set to `false`, `/mcp` accepts requests without a token.

A request without an accepted token gets `401` with a JSON body and a `WWW-Authenticate` header that points to the metadata:

```json
{ "error": "unauthorized", "message": "Valid OAuth 2.1 Bearer token required" }
```

```text
WWW-Authenticate: Bearer resource_metadata="<origin>/.well-known/oauth-protected-resource/mcp"
```

If a token was sent but is not valid, `error` is `invalid_token` and the header adds `error="invalid_token", error_description="The access token is invalid or expired"`.

`<origin>` is derived from the request: `X-Forwarded-Host` or `Host`. Host names ending in `.ts.net` or `.trycloudflare.com` always use `https`; other non-local hosts use `X-Forwarded-Proto` (default `https`); local hosts fall back to the tunnel's public URL, then `server.public_base_url`, then `http://<Host>`. The metadata documents use the same origin.

### Console API

The console routes (`/`, `/ui`, `/ui/auth`, `/api/local/*`) first require, in this order:

1. the TCP peer is a loopback address;
2. none of the proxy headers listed above is present;
3. for the "console read" and "console write" levels, a valid `Authorization: Bearer <local_bearer_token>` is accepted at this point and the remaining checks are skipped;
4. `Host` is exactly `127.0.0.1:<port>`, `localhost:<port>` or `[::1]:<port>`;
5. `Sec-Fetch-Site`, if present, is `same-origin` or `none`;
6. `Origin` and `Referer`, if present, match `http://<Host>`.

Failing any check gives `403`. Then, per level:

| Level | Additional requirement | Routes |
| --- | --- | --- |
| loopback | none | `GET /`, `GET /ui`, `GET /ui/auth`, `POST /ui/auth` |
| console read | `X-WinUse-Console-Token: <console key>`, or the local bearer token (step 3) | `GET /api/local/status`, `autostart`, `latest-frame`, `events`, `frames/<observation_id>`, `actions`, `settings`, `diagnostics`, `grants`, `recipes`, `clients` |
| console write | `X-WinUse-Console-Token: <console key>` and `X-WinUse-Local: 1`, or the local bearer token (step 3) | `POST /api/local/autostart`, `/api/local/pairing/rotate`, `/api/local/control/emergency-stop`, `/api/local/tunnel/reset-tsnet`, `/api/local/tunnel/restart`, `/api/local/grants/revoke` |
| human only | `X-WinUse-Console-Token: <console key>` and `X-WinUse-Local: 1`; the local bearer token is not accepted | `POST /api/local/control/takeover`, `/api/local/control/resume`, `/api/local/approvals/<ticket_id>`, `/api/local/settings`, `/api/local/recipes/run`, `/api/local/recipes/delete`, `/api/local/clients/connect` |

Requests that give the AI more room are also refused while the server is sending mouse or keyboard input, and for 1.5 seconds after it, unless physical input came in between: resume, the end of a takeover, an approval, a change of settings, a recipe that is run, and a change to an AI client. They answer `200` with `{"ok": false, "refused": "own_input", …}`, and an approval request goes on waiting; only settings answer with a text in `errors` for each key. Stopping, taking over, denying, deleting a recipe, and a change that does nothing but turn `control_guard.look_only` on are always possible.

The console key is 32 random characters generated at each start and kept only in memory. It is printed only when `DESKUSE_PRINT_CONSOLE_KEY=1`. When the server opens the console itself (at start with `--open-ui`, or from the tray) it uses a one-time ticket valid for 60 seconds; `/ui/auth` stores the key in the browser tab's `sessionStorage` (no cookies). Anyone who can read `config.json` has the local bearer token and so the "console read" and "console write" levels. More: [security model](../concepts/security-model.md).

## MCP endpoint

### `POST /mcp`

- **Body:** one JSON-RPC 2.0 request or notification, or a non-empty array of them (a batch). `initialize` is not allowed inside a batch.
- **Protocol versions:** `2024-11-05`, `2025-03-26` and `2025-06-18`. Any other requested version, or none, gets `2025-03-26`.
- **Sessions:** `initialize` creates a session and returns its ID in `Mcp-Session-Id`. Later requests send that header. An ID the server does not know, as every ID is after DeskUse restarts, carries on as a session, so a client does not lose its conversation when DeskUse is updated or restarted. Only the ID of a session the client ended with `DELETE /mcp` gets `404` with `{"error": "session_not_found", "message": "This MCP session was ended by the client; call initialize again."}`. A request without the header gets a new session silently. Up to 1024 sessions are kept; the record of a session, ended or not, is dropped after 24 hours without use, and its ID then counts as unknown and carries on as a new session.
- **Traffic log:** every request to the MCP, OAuth and discovery endpoints (not `/health`) is written as one line to `logs\mcp-http.log` in the data folder: time, method, path, the JSON-RPC methods of the body and for `tools/call` the tool and its `action`, the first 8 characters of the session ID with `known`, `unknown` or `ended`, `auth=bearer` or `auth=none`, status, response size, the first 160 characters of a JSON-RPC error message, duration, and the first 60 characters of the user agent. It never holds arguments, results, tokens or query strings. The body of a request that gets `401` is counted, not parsed. The file is renamed to `mcp-http.log.1` at 5 MiB.
- **Response:** `200` with `application/json`. If the `Accept` header lists `text/event-stream` but neither `application/json` nor `*/*`, the same JSON is sent as one `text/event-stream` event (`event: message`). Every response carries `Mcp-Session-Id` and `Mcp-Protocol-Version`.
- **Notifications** (no `id`, or a method starting with `notifications/`) get `202` with no body. A batch that produces no responses also gets `202`.
- **Methods:** `initialize`, `ping`, `tools/list`, `tools/call`, `resources/list` (always empty), `prompts/list` (always empty), and the notifications `notifications/initialized` and `notifications/cancelled`. The server sends no progress notifications and declares `listChanged: false`.
- **Errors:** invalid JSON gets `400` with JSON-RPC error `-32700`; a body that is not an object or array, an empty batch, `initialize` in a batch, a single request with `"id": null` or an invalid request object gets `400` with `-32600`. Inside a batch, an invalid item gets a `-32600` entry and the rest run. Error list: [error codes](./error-codes.md#json-rpc-errors).

Tool failures are not JSON-RPC errors: a `tools/call` that fails returns `200` with `isError: true` in the result. See [tool reference](./tools.md#result-format).

```json
{ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "deskuse", "arguments": { "action": "status" } } }
```

### `GET /mcp`

Returns `405 Method Not Allowed` with `Allow: POST, HEAD, DELETE` (after the token check). The server never opens a server-to-client event stream.

### `HEAD /mcp`

Returns `200` with `Mcp-Protocol-Version: 2025-03-26` (after the token check).

### `DELETE /mcp`

Ends the session named in `Mcp-Session-Id` and takes back its calls that still run: `204`, or `404` if the ID is unknown or the session has ended already. Without the header: `204`.

## OAuth endpoints

### Metadata documents

`GET /.well-known/oauth-protected-resource` (and the two other paths) returns:

| Field | Value |
| --- | --- |
| `resource` | `<origin>/mcp` |
| `authorization_servers` | `[<origin>]` |
| `bearer_methods_supported` | `["header"]` |
| `scopes_supported` | `["mcp:desktop", "mcp:system", "mcp:tools"]` (advertised, not enforced) |
| `resource_name` | the product name string |

`GET /.well-known/oauth-authorization-server` (and the five other paths, including the OpenID Connect paths) returns one document:

| Field | Value |
| --- | --- |
| `issuer` | `<origin>` |
| `authorization_endpoint` | `<origin>/oauth/authorize` |
| `token_endpoint` | `<origin>/oauth/token` |
| `registration_endpoint` | `<origin>/oauth/register` |
| `revocation_endpoint` | `<origin>/oauth/revoke` |
| `response_types_supported` | `["code"]` |
| `grant_types_supported` | `["authorization_code", "refresh_token"]` |
| `token_endpoint_auth_methods_supported` | `["none", "client_secret_post", "client_secret_basic"]` |
| `code_challenge_methods_supported` | `["S256"]` |
| `scopes_supported` | `["mcp:desktop", "mcp:system", "mcp:tools"]` |

Client ID Metadata Documents are not supported; clients register with Dynamic Client Registration.

### `POST /oauth/register`

Registers a client. JSON body:

| Field | Required | Meaning |
| --- | --- | --- |
| `redirect_uris` | yes | 1 to 8 URIs, each at most 512 characters, `https://…` or loopback `http://` (`127.0.0.1`, `localhost`, `::1`), without a fragment. Must later match exactly. |
| `client_name` | no | Shown on the consent page; cut to 128 characters. Missing or blank: the client is stored and shown as `Unnamed MCP client`. |
| `token_endpoint_auth_method` | no | `none` (default), `client_secret_post` or `client_secret_basic`. |

Response `201`: `client_id` (`dcr_` + 24 hex digits), `client_id_issued_at`, `client_name`, `redirect_uris`, `grant_types`, `response_types`, `token_endpoint_auth_method`, and for a method other than `none` also `client_secret` and `client_secret_expires_at` (0). A new client lives in memory until a person approves it on the consent page; then it is saved to `oauth\store.json`.

Errors: `400` `invalid_client_metadata`; `429` `temporarily_unavailable` with `Retry-After` (more than 20 registrations per minute, or the table of 256 clients is full of approved clients). When the table is full, the oldest client that was never approved is removed.

### `GET /oauth/authorize`

Shows the consent page if `response_type` is `code` (when given), `client_id` is registered, `redirect_uri` exactly matches one of its URIs, and `code_challenge` (43 to 128 base64url characters) with `code_challenge_method` `S256` is present. Otherwise it shows an error page with `400`. Query parameters also carried: `scope`, `state`, `resource`.

### `POST /oauth/authorize`

The consent form. The person types the 6-digit pairing code shown on the PC (when `auth.require_pairing_code` is on).

- **Allow:** `303` redirect to `redirect_uri` with `code` (`ac_…`, single use, valid 5 minutes) and `state`. The client is marked approved and saved.
- **Deny:** `303` redirect with `error=access_denied`.
- **Wrong or expired code, other form errors:** `400`, the form is shown again with a message.
- **Too many attempts:** `429` with `Retry-After`, the form is shown again.
- **Cross-origin submit:** `403` when an `Origin` header is present and matches neither the server's origin nor the loopback address used.

Pairing-code limits (5 attempts per minute, 15 failures per hour, cool-down periods, rotation after 5 failures): [remote authentication](../concepts/remote-auth.md).

### `POST /oauth/token`

Body: form-encoded or JSON. Client credentials in the body or with HTTP Basic.

| `grant_type` | Required fields | Notes |
| --- | --- | --- |
| `authorization_code` | `code`, `redirect_uri`, `code_verifier`, `client_id` (and the secret for confidential clients) | `redirect_uri` must match exactly; PKCE S256 is required; a wrong verifier uses up the code. |
| `refresh_token` | `refresh_token`; the secret for confidential clients (`client_id` may be omitted by public clients, and must match if sent) | Rotates: a new pair is issued and the old access token stops working. Sending the old refresh token again returns the same new pair until that pair is refreshed or revoked (60 seconds for public clients). |

Response `200` with `Cache-Control: no-store`: `access_token` (`wuat_…`), `token_type` `Bearer`, `expires_in` (`auth.access_token_ttl_sec`, 43200 by default), `refresh_token` (`wurt_…`), `scope`. Refresh tokens live `auth.refresh_token_ttl_sec` (30 days by default).

Errors (`400`, JSON `error` and `error_description`): `invalid_request`, `invalid_client`, `invalid_grant`, `unsupported_grant_type`. See [OAuth errors](./error-codes.md#oauth-errors).

### `POST /oauth/revoke`

Form-encoded body: `token`, optional `client_id`, `client_secret` (or HTTP Basic). An unknown or already revoked token returns `200`. For a known token the owning client must authenticate: `401` `invalid_client` otherwise. Revoking either token of a pair revokes the pair.

## `/health`

`GET /health` needs no token and is reachable through a tunnel. Response:

| Field | Meaning |
| --- | --- |
| `ok` | Always `true`. |
| `service` | `deskuse` |
| `version` | Program version. |
| `state` | Engine state, for example `ready` or `emergency_stopped`. |
| `isolation_mode` | `host`, `vdesktop`, `sandbox` or `hyperv`. |
| `public_url` | The public address, or `null`. |
| `tunnel_provider` | Which tunnel is in use, or `null`. |
| `tools_count` | Number of tools in `tools/list` (1, or 41 in the full list with all groups on). |

## Console API

The console page uses these routes. They are listed for completeness; they are not a stable interface.

| Route | Body | Response |
| --- | --- | --- |
| `GET /ui/auth?ticket=<ticket>` | | Page that stores the console key and redirects to `/ui`. Missing, used or expired ticket: `403`. |
| `POST /ui/auth` | `{"token": "<console key>"}` (JSON or form) | JSON: `{"ok": true}`; form: the sign-in page. Wrong key: `403`. |
| `GET /api/local/status` | | `runtime` (state, isolation mode, locked window, public URL, tunnel provider and phase, latest observation, action count, yield reason, last 30 actions; `runtime.tunnel` has the status `message` in the server's UI language and, when the message comes from the translated texts, `message_i18n` with the same message in every compiled language), `pairing` (code and expiry), `mcp_url`, `pending_approvals`, `tools_count`, `autonomous_mode`, `compact_tool_mode`, `uptime_sec`, `autostart`, `ui_lang`, `version`, `last_mcp_request_sec`, `session_grant_ttl_sec`, `require_auth`, `require_pairing_code`, `look_only`, `guards_enabled`, `hotkey_registered`, `hotkey_at_work`, `asked_for`, `resumes_in_ms`, `resumes_after_ms`, `running`, `frames`. The fields are described below the table. |
| `GET /api/local/autostart` | | Autostart status object (as printed by [`autostart`](./cli.md#autostart)). |
| `POST /api/local/autostart` | `{"enabled": true}` | `{"ok": true, "autostart": {…}}`; `500` with `ok: false` if the registry write fails. |
| `GET /api/local/latest-frame` | | The latest screenshot as JPEG or PNG bytes; `404` if there is none yet. |
| `GET /api/local/events` | | `text/event-stream`, described [below](#events). |
| `GET /api/local/frames/<observation_id>` | | That screenshot as the AI got it, masked, as JPEG or PNG bytes; `404` if it is not one of the last 24. |
| `GET /api/local/actions?before=<id>&limit=<n>` | | `{"actions": […], "more": true}`: the newest first, at most `limit` of them (1 to 200, 50 by default), and only what was logged before the entry `before` when it is given. The server keeps 300. |
| `GET /api/local/settings` | | `path` of the file, `fields` (25 of them) and, when the file is gone or cannot be read, `file_error` (the values are then those in force, and nothing can be changed but `control_guard.look_only`). Each field has `key`, `group`, `kind`, `value`, `default`, where it applies `min`, `max` and `choices`, `live` (in force at once, not at the next start), `loosens` (the change that gives the AI more room: `on`, `off`, `any`, `lower`, or `lower_or_from_zero` for a wait where 0 means that it does not end), `locked_by` (`command_line` or `environment`) and `restart_pending`. |
| `POST /api/local/settings` | `{"changes": {"<key>": <value>}}` | `{"ok": true, "applied": […], "restart_needed": […], "errors": {}}`. If one value is not valid, `ok` is `false`, `errors` says what is wrong with it, and nothing is written. If the file cannot be written, `ok` is `false` too, and only `control_guard.look_only` holds, until the server ends; its text in `errors` says so. A list can also be changed with `{"add": […], "remove": […]}` as its value, which leaves the other entries in the file alone. Other DeskUse servers on this desktop are told as well; which settings reach them is described under [Configuration](./config.md#where-configuration-comes-from). |
| `GET /api/local/diagnostics` | | Windows build, screens, guards, hotkeys, engine state, overlay settings, tunnel, times of the logged actions (median and 95th percentile) and the codes of the last errors. No window titles, paths, addresses or error texts. |
| `GET /api/local/grants` | | `{"grants": [{"id", "scope", "tool", "granted_at", "expires_at"}]}` |
| `POST /api/local/grants/revoke` | `{"id": "…"}` or `{"all": true}` | `{"ok": true, "revoked": 1}`; `ok` is `false` when there is no such grant. Any other body: `400`. |
| `GET /api/local/recipes` | | `{"recipes": […]}`, the newest first, at most 100. The fields are described below. |
| `POST /api/local/recipes/run` | `{"name": "…", "text": "…", "values": {"<gap>": "<value>"}}`: `text` is the file as `GET /api/local/recipes` gave it, and `values` is optional | `{"ok": true}` as soon as the recipe has begun. What becomes of it is in the action log and in the event stream. `{"ok": false, "refused": "<code>"}` when it did not begin: `RECIPE_CHANGED` (the file has other steps by now, or is gone; nothing else than what `text` says is ever run), `INVALID_PARAMS` (a value is missing, for example), or a code that says why the AI may not act now, for example `LOOK_ONLY` or `EMERGENCY_STOPPED`. |
| `POST /api/local/recipes/delete` | `{"name": "…"}` | `{"ok": true}`, or `false` when there is no such recipe. |
| `GET /api/local/clients` | | `command` and `args`: what an AI client is to start. `temporary`: whether this program runs from a temporary folder, so that it cannot be added. `clients`: those that were found on this PC, described below. |
| `POST /api/local/clients/connect` | `{"id": "cursor"}`; to take DeskUse out, with `"remove": true` | The same as `GET /api/local/clients` after the change, with `ok: true`. When the change was not made, `problem` says what stood in the way, `detail` the reason in English: `by_hand` (the file has a form that DeskUse does not change), `temporary`, `client_refused` (Claude Code's own command did not do it), `busy` (another change is running) or `failed`. `404` for an `id` that DeskUse does not know. |
| `POST /api/local/pairing/rotate` | | The new pairing code and expiry. Also clears pairing lockouts. |
| `POST /api/local/control/takeover` | `{"active": true}` | `{"ok": true, "state": "…"}`. Has no effect during an emergency stop. |
| `POST /api/local/control/emergency-stop` | | `{"ok": true, "state": "…"}`. Stops every DeskUse server on this Windows desktop. |
| `POST /api/local/control/resume` | | `{"ok": true, "state": "…"}`. Clears an emergency stop, a human takeover and a human-yield pause of this server. When the stop was one for all servers, the others that were stopped by it go on too. |
| `POST /api/local/tunnel/reset-tsnet` | | Stops the tunnel, deletes `tsnet_state\`, and starts the bundled Tailscale sidecar with a new sign-in, whatever the configured tunnel mode. Returns `provider`, `phase`, `public_url`, `action_url`, `detail`. |
| `POST /api/local/tunnel/restart` | | Restarts the configured tunnel. Same fields. |
| `POST /api/local/approvals/<ticket_id>` | `{"decision": "approve_once" \| "approve_session" \| "deny", "feedback": "…"}` (`feedback` optional) | `{"ok": <ticket found>, "ticket_id": "…"}`. `feedback` of a denial is given to the AI. `approve_session` allows similar actions for `session_grant_ttl_sec` (600 s by default). Approvals exist only with strict approvals, which are off by default. |

Some fields of `GET /api/local/status`:

| Field | Meaning |
| --- | --- |
| `ui_lang` | The server's UI language for this run, for example `en` (see [UI language](./cli.md#ui-language)). The console page starts in it and can switch language in the browser. |
| `version` | Program version. |
| `last_mcp_request_sec` | Seconds since the most recent authenticated MCP request of a live session, or `null` when there is no session. It is not a client count. |
| `session_grant_ttl_sec` | `session_grant_ttl_sec` from `policy.yaml` (600 by default): how long an "allow similar" answer lasts. |
| `require_auth` | `auth.require_auth` from `config.json`. |
| `require_pairing_code` | `auth.require_pairing_code` from `config.json`. |
| `look_only` | The AI may look, but not change anything (`control_guard.look_only`), as it holds now. |
| `guards_enabled` | The guard thread runs (emergency-stop hotkeys, human-yield hooks, amber border); `false` with `serve --no-guards`. |
| `hotkey_registered` | `true` when Ctrl+Alt+F12 stops the AI at any time: Windows gave the hotkey to this server or to another DeskUse server on the desktop, which passes the stop on. `null` until the guard thread has tried. `false` when the guards are off, or when no DeskUse server has the key, because another program owns it or `control_guard.enable_global_hotkey` is `false`. |
| `hotkey_at_work` | `true` when the input hooks look for Ctrl+Alt+F12 and Ctrl+Alt+Pause, so that the keys stop the AI while it works, whoever owns the hotkey. It needs the guards, `enable_global_hotkey` and `enable_human_yield`. |
| `asked_for` | During a takeover that the AI asked for with `request_human`: what it needs the person to do, up to 600 characters. (The status pill shows the first 90.) Otherwise `null`. |
| `resumes_in_ms`, `resumes_after_ms` | While your own input has paused the AI: the time until it goes on by itself, and the whole wait. Otherwise `null`. |
| `running` | The actions that run now, the oldest first: `id`, `action`, `elapsed_ms`, and when there is one `batch` (the ID of the batch it is a step of) and `target`. |
| `frames` | The screenshots that can be read, the oldest first: `observation_id`, `image_size`, `capture_rect` (left, top, right, bottom in physical pixels), `elements`, `total_ms`, `mode`, `at`. |

An entry of the action log (`runtime.recent_actions`, `GET /api/local/actions`, the event `action`) has these fields:

| Field | Meaning |
| --- | --- |
| `id` | Number of the entry in this run of the server. |
| `timestamp`, `elapsed_ms` | When the action ended (RFC 3339), and how long the call took. |
| `tool`, `action` | The tool that was called, and the short name of what it did, for example `click`. An entry that is not a tool call, such as a sign-in, has no `action`. |
| `status`, `summary`, `detail` | `ok` or `error`; one line about it; the error message, or `null`. For a `hotkey` or `chrome_key` that presses a character alone, without Ctrl, Alt or Win, the line says that a character was typed, but not which. |
| `risk_level` | The policy level, for example `L1_LOW`, or `null` for an error. |
| `batch` | The `id` of the batch it was a step of. Missing otherwise. |
| `by_person` | `true` when the person has started it in the console, with **Run** on a recipe. Missing otherwise. |
| `target` | What the call was about, as it named it: a path, command, address, control or window, at most 300 characters. For `launch_app` with its arguments. Typed and written text is never in it. Missing when the call named nothing. |
| `in_window` | `true` when the call named nothing but the window in which it was done; `target` is that window then. Missing otherwise. |
| `observation_id` | The screenshot the action returned. Missing when there was none. |
| `phases` | Where the time went: a list of `name` and `ms`. The names are `check`, `approval` (waiting for an answer), `person` (waiting for the person), `turn` (waiting for another DeskUse server on the desktop), `focus`, `find`, `read`, `settle` (waiting for the screen to come to rest), `open` (waiting for the window of a program) and `screenshot`. Missing when there is none. |

A request for approval, in `pending_approvals` and in the event `approval`, has these fields:

| Field | Meaning |
| --- | --- |
| `ticket_id` | For `POST /api/local/approvals/<ticket_id>`. |
| `created_at`, `timeout_sec` | When it was asked (RFC 3339), and how long it waits for an answer. |
| `tool_name`, `summary` | The tool, and the action in the words of the log. |
| `said` | The action as a sentence for the person, in every compiled language: `{"en": "…", "ja": "…"}`. |
| `quote` | The command, the script, the list of files or the text that is written to a file, word by word. Missing when the action has none. |
| `folder` | The folder in which a command runs. Missing otherwise. |
| `reason` | Why the model wants it, in its own words. Empty when it gave no reason. |
| `risk_rule`, `why` | The policy rule that asks, and its reason in every compiled language. `why` is missing for a rule without such a text. |
| `target_process`, `target_window_title` | The program and the title of the window the action goes to. For a command, the program is the shell. `system` and an empty title when there is no window. |
| `grant_scope_key` | What "allow similar" would cover, or `null` when it is not offered. |

Characters that cannot be seen are made visible in these texts: control characters as a sign, others as `<U+202E>`.

A recipe, in `GET /api/local/recipes`, has these fields:

| Field | Meaning |
| --- | --- |
| `name`, `target_window` | Its name, and the window that its steps are about, or `null`. |
| `background` | `true` when the steps run in a window behind that of the person. |
| `values` | The names of its gaps. All of them need a value for a run. |
| `steps` | For each step `action`, `target` (what it is about, as in the action log) and `says` (what is typed, pressed or written, at most 300 characters). `into` is there for a step that replaces a text or drags something: the new text, or where it goes. `more` has every other argument that changes what the step does, by its name. |
| `age_sec` | Seconds since the file was written. |
| `text` | The file, word by word. |

An AI client, in `GET /api/local/clients`, has these fields:

| Field | Meaning |
| --- | --- |
| `id`, `name` | Its name for [`connect`](./cli.md#connect), for example `cursor`, and as people know it. |
| `file` | The configuration file in which it keeps its servers. |
| `state` | `not_added`; `added` when it starts this program with `serve --stdio`, whatever other options it has; `moved` when it starts another `deskuse.exe`, or this one without these words; `other` when its entry of this name is an address or another program; `unreadable` when the file cannot be read. |
| `command` | Only for `moved` and `other`: the program or the address in that entry. |
| `why` | Only for `unreadable`: the reason. |

The console pages (`/ui`, `/ui/auth`, the consent page and the error page) are rendered in the server's UI language; their page titles start with `DeskUse · `. `/ui?lang=<tag>` gives the console page in another compiled language.

### Events

`GET /api/local/events` stays open and sends one server-sent event for each thing that happens. The page reads it with `fetch()`, because `EventSource` cannot send the console key in a header. Every event has a number as its `id`; there is no replay. A reader that is new, or was too slow, gets a `snapshot` and goes on from there. A comment line comes every 15 seconds when nothing happens. A browser opens at most six connections to one server, so the page holds a stream in no more than three of its tabs; the others read the status instead.

| Event | Data |
| --- | --- |
| `snapshot` | `status`: the same object as `GET /api/local/status`. |
| `started` | An action begins: `id`, `batch`, `action`, `target`, and `by_person` when the person has started it in the console. |
| `action` | An action has ended: its entry in the action log. |
| `cue` | What is drawn on the desktop now: the aim (with `behind` when it is in the background, where nothing but the pill is drawn), a click, a drag, scrolling, a key chord, the number of typed characters, a line of `notify`, a place that `point` shows. Never the typed text; a character that is pressed alone, without Ctrl, Alt or Win, counts as typed. |
| `frame` | A new screenshot: an object as in `frames`. |
| `state` | The control state: `state` and `reason`, `look_only` when it is on, and, when they apply, `resumes_in_ms`, `resumes_after_ms` and `asked_for`. They mean the same as in the status. Sent again when the end of a pause has moved. |
| `approval` | A request (`ticket`), or its answer (`ticket_id`, `decision`). |
| `tunnel`, `pairing` | Empty: the tunnel or the pairing code has changed. Read the status again. |

## Response headers

- **Public routes** send CORS headers: `Access-Control-Allow-Origin: *`, methods `GET`, `POST`, `HEAD`, `DELETE`, `OPTIONS`, any request header, and they expose `WWW-Authenticate`, `Mcp-Session-Id` and `Mcp-Protocol-Version`. Preflight `OPTIONS` requests are answered. `server.allowed_origins` is not used.
- **Consent and console routes** send no CORS headers and add `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, `Cache-Control: no-store` and `Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'`.

## Guest agent API

A separate server started with [`deskuse guest-agent`](./cli.md#guest-agent) inside a VM or Windows Sandbox (default `127.0.0.1:18945`). It is plain HTTP, uses the built-in default policy and runs no guards; the host side makes the policy decisions before forwarding a GUI action. See [isolation modes](../concepts/isolation-modes.md).

| Method | Path | Authentication | Purpose |
| --- | --- | --- | --- |
| GET | `/health` | none | `{"ok": true, "role": "guest_agent", "input": <n>}`. `input` tells the host which kinds of input the agent knows; agents up to 2.1.1 do not send it. |
| POST | `/api/list_windows` | Bearer token | List windows in the guest. |
| POST | `/api/observe` | Bearer token | Observe the guest screen. |
| POST | `/api/click` | Bearer token | Click. |
| POST | `/api/move` | Bearer token | Move the pointer. |
| POST | `/api/type` | Bearer token | Type text. |
| POST | `/api/hotkey` | Bearer token | Press keys. |
| POST | `/api/scroll` | Bearer token | Scroll. |
| POST | `/api/drag` | Bearer token | Drag. |
| POST | `/api/window_control` | Bearer token | Window operations. |
| POST | `/api/launch_app` | Bearer token | Start an app. |
| POST | `/api/clipboard_read` | Bearer token | Read the clipboard. |
| POST | `/api/clipboard_write` | Bearer token | Write the clipboard. |

The token is `--token` or `isolation.guest_agent_token`. The agent does not start without one: an empty or blank `--token` stops it with an error before it listens, and an empty `guest_agent_token` in `config.json` is replaced with a new random value when the agent starts. A request is accepted only with `Authorization: Bearer <token>`. A wrong token gets `401` `{"error": "unauthorized"}`; an input request that cannot be read gets `400`, and a failed action gets `500`, both with `error`. The request and response bodies are internal to the host and guest and are not documented here.

## Related pages

- [Remote authentication](../concepts/remote-auth.md)
- [Remote access](../guides/remote-access.md)
- [Connect any other MCP client](../clients/other-clients.md)
- [Error codes](./error-codes.md)
