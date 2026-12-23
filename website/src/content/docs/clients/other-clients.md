---
title: "Connect any other MCP client"
description: "Generic setup for any MCP client: the stdio command, the Streamable HTTP endpoint, OAuth discovery and the local bearer token."
sidebar:
  label: Any other MCP client
  order: 110
---

Any MCP client that can start a local program can use DeskUse with the command `C:\Tools\deskuse\deskuse.exe serve --stdio`; a client that speaks Streamable HTTP with OAuth 2.1 can use the endpoint `https://<name>.<tailnet>.ts.net/mcp` instead.

This page is for clients without their own page here (OpenCode, for example) and for people writing a client. `deskuse connect` does not know these clients, so you add the server to them by hand.

:::note[Status: derived-untested]
- **Confidence:** derived-untested. Everything below comes from the server's source code; nobody has run it end to end with a client that has no page here.
- **Format:** the `mcpServers` block is the common shape most clients use; your client's own documentation decides the exact file and keys.
- **Last checked:** 2026-12-03
- **Protocol documentation:** [Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers) (Model Context Protocol site)
:::

If you try a client, [report your result](./index.md#report-your-result).

## stdio

| Setting | Value |
| --- | --- |
| Command | `C:\Tools\deskuse\deskuse.exe` (absolute path; a bare name works only if the folder is on `PATH`) |
| Arguments | `serve`, `--stdio` |
| Messages | JSON-RPC 2.0, one message per line on standard input and output |
| Logs | Standard error only. Level from `log_level` in `config.json`, or the `RUST_LOG` environment variable |
| MCP protocol versions | `2024-11-05`, `2025-03-26` (default), `2025-06-18`. Any other requested version falls back to `2025-03-26` |

As JSON, for clients that use the common `mcpServers` shape:

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

Optional arguments:

| Argument | Where | Effect |
| --- | --- | --- |
| `--full-tools` | after `--stdio` | List 41 tools (`deskuse` plus 40 fine-grained ones) instead of `deskuse` alone. See [Tool reference](../reference/tools.md) |
| `--config <path>` | before `serve` | Use another `config.json`. Its folder then also holds `policy.yaml` and the other state files, unless the file says otherwise |
| `--strict-approvals` | after `--stdio` | Turns approvals on: a Windows dialog on the PC asks before each high-risk action. Without an answer it fails with `APPROVAL_TIMEOUT` after 60 seconds |
| `--no-native-dialog` | after `--stdio` | No Windows dialog. With `--strict-approvals`, every high-risk action is then denied when the time is over |
| `--no-guards` | after `--stdio` | Turns off the emergency-stop hotkeys, the pause when you touch the mouse or keyboard, and the live overlay. Not recommended |

With `--config`, the arguments look like this:

```json
{
  "args": ["--config", "C:\\Tools\\deskuse\\my-config.json", "serve", "--stdio"]
}
```

Read [Limits of stdio mode](./index.md#limits-of-stdio-mode) before you rely on stdio: there is no console and no tray; you resume in the pill at the top of the screen and answer approval questions in a Windows dialog. Full flag list: [Command-line reference](../reference/cli.md).

## Streamable HTTP

Start the server in HTTP mode (`deskuse.exe` with no arguments, or `deskuse.exe serve`). It listens on `http://127.0.0.1:18765` by default. Its default tunnel mode, `auto`, also starts a tunnel for a public HTTPS address; if the Tailscale client is installed and running on the PC, `auto` uses it and switches on its Funnel. For local use only, add `--tunnel none`. For a public address, see [Remote access](../guides/remote-access.md).

| Method and path | Behavior |
| --- | --- |
| `POST /mcp` | The MCP endpoint. Takes one JSON-RPC message or a batch array (`initialize` cannot be in a batch). `initialize` returns an `Mcp-Session-Id` header. Notifications get `202` |
| `GET /mcp` | Always `405 Method Not Allowed`. The server offers no server-initiated SSE stream, so SSE-only clients cannot connect |
| `HEAD /mcp` | `200` with `Mcp-Protocol-Version: 2025-03-26` (after authentication) |
| `DELETE /mcp` | Ends the session named in `Mcp-Session-Id` |

Responses are `application/json`. The server answers with a single-event `text/event-stream` body only if the request's `Accept` header lists `text/event-stream` and neither `application/json` nor `*/*`. Every request to `/mcp` needs a bearer token, checked before the body is read. Details: [HTTP endpoints and OAuth reference](../reference/http-api.md).

## OAuth

A request to `/mcp` without a token gets `401` with:

```text
WWW-Authenticate: Bearer resource_metadata="https://<name>.<tailnet>.ts.net/.well-known/oauth-protected-resource/mcp"
```

| Step | What the server offers |
| --- | --- |
| Discovery | Protected-resource metadata (RFC 9728) at `/.well-known/oauth-protected-resource` and `/.well-known/oauth-protected-resource/mcp`. Authorization-server metadata (RFC 8414) at `/.well-known/oauth-authorization-server`, also at the `openid-configuration` paths |
| Registration | Dynamic Client Registration (RFC 7591) at `POST /oauth/register`, open and rate-limited. **Client ID Metadata Documents are not supported**: a client must register first, or `GET /oauth/authorize` answers `400` with an error page ("This connection request was not accepted") that shows `unknown or unregistered client_id` instead of the consent page |
| Redirect URIs | `https://` addresses, or `http://` on `127.0.0.1`, `localhost` or `::1`. Compared exactly, port included, with the registered value |
| Authorization | `GET /oauth/authorize` with `response_type=code` and PKCE `S256` (required). The person types the 6-digit pairing code shown on the PC; it is valid for 10 minutes and works once |
| Token | `POST /oauth/token`, grant types `authorization_code` and `refresh_token`. Client authentication `none`, `client_secret_post` or `client_secret_basic` |
| Lifetimes | Access token 12 hours. Refresh token 30 days, rotated: each refresh returns a new pair, and the old access token stops working at once |
| Revocation | `POST /oauth/revoke` |

Scopes (`mcp:desktop`, `mcp:system`, `mcp:tools`) are advertised but not enforced: any valid token can call every tool. Tokens are stored unencrypted in the data folder. See [Remote authentication](../concepts/remote-auth.md) for the full flow and its limits.

For clients that cannot register, `config.json` has a static client (`auth.static_client_id` and `auth.static_client_secret`), but its redirect URIs are fixed to `https://gemini.google.com` and `http://127.0.0.1`, so it fits few clients.

## Local HTTP without a tunnel

A client on the same PC can call `http://127.0.0.1:18765/mcp` with a fixed bearer token instead of OAuth:

1. Start the server without a tunnel: `C:\Tools\deskuse\deskuse.exe serve --tunnel none`.
2. Open `%LOCALAPPDATA%\DeskUse\config.json` and copy the value of `auth.local_bearer_token` (it starts with `wu_`).
3. Configure the client with the URL `http://127.0.0.1:18765/mcp` and the header `Authorization: Bearer <local_bearer_token>`.

The token is accepted only on a direct loopback connection: from `127.0.0.1`, `localhost` or `::1`, with a loopback `Host` header and no proxy headers such as `X-Forwarded-For`. It does not work through the bundled Tailscale sidecar; whether it is also refused through other tunnels has not been tested ([details](../guides/remote-access.md#what-gets-exposed)).

Unlike stdio, this mode has the console and the tray, so you can also resume and answer approval prompts there, watch what the AI does and change settings. The token is stored in plain text, and any program running under your Windows account can read it and call the server. See [Security model](../concepts/security-model.md).

## What a client must support

- **stdio:** start a program with arguments and exchange newline-delimited JSON-RPC over standard input and output. Or **Streamable HTTP** with `POST`; an SSE-only client will not work.
- **For remote use:** OAuth 2.1 authorization code with PKCE `S256`, Dynamic Client Registration, and a browser step in which the person types the pairing code.
- **Images in tool results:** observations return a screenshot (JPEG by default) as an MCP `image` item next to a text item with the numbered element list. A client that drops images still gets the text.
- **Tools:** one tool, `deskuse`, with an `action` parameter by default. The server sends no resources, no prompts and no progress notifications.

## Report your result

[Report your result](./index.md#report-your-result) with the client name and version, so it can get its own page.

Related: [All clients](./index.md) · [Command-line reference](../reference/cli.md) · [Remote access](../guides/remote-access.md)
