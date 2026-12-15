---
title: "Error codes"
description: "What each DeskUse error code means and what to do: USER_CONTROL, POLICY_DENIED, STALE_ELEMENT, FOCUS_FAILED, APPROVAL_TIMEOUT and others."
sidebar:
  order: 60
---

When a tool call fails, the result has `isError: true` and a JSON text with an `error` code such as `USER_CONTROL` or `STALE_ELEMENT`; this page lists all 17 codes, what causes each one and what the model or you should do next.

This page documents version 2.1.1 and was checked against its source code (`crates/winuse-common/src/error.rs` and the places that return each code). Protocol, HTTP and OAuth errors are listed at the end.

## Result shape

A failed `tools/call` is still a normal JSON-RPC result. Its single `text` item holds pretty-printed JSON:

```json
{
  "content": [
    {
      "type": "text",
      "text": "{\n  \"error\": \"FOCUS_FAILED\",\n  \"message\": \"FOCUS_FAILED: No visible window matched target_window='Notepad'. Call list_windows to inspect available windows.\",\n  \"elapsed_ms\": 412.5\n}"
    }
  ],
  "isError": true
}
```

| Field | Meaning |
| --- | --- |
| `error` | The code. One of the 17 below. |
| `message` | The code, a colon, and a description in English. Titles of sensitive windows in it are replaced like in other output, the whole message is scrubbed of the server's secrets and by the PII rules, and nothing in it can read as an untrusted-content tag. It is not wrapped in the untrusted-content marker, so the title of an ordinary window or a file name can appear in it. |
| `elapsed_ms` | Time the call took, in milliseconds. |

A failed [`batch`](./tools.md#batch) uses a different shape; see [Batch failures](#batch-failures). The server's MCP instructions tell the model to stop when it receives `USER_CONTROL`, `EMERGENCY_STOPPED`, `POLICY_DENIED` or `FOCUS_FAILED`, and to choose between the candidates on `AMBIGUOUS`.

## Tool error codes

| Code | Short meaning | Who acts |
| --- | --- | --- |
| [`EMERGENCY_STOPPED`](#emergency_stopped) | The emergency stop is on | you |
| [`HUMAN_TAKEOVER`](#human_takeover) | You (or the model) handed control to a person | you |
| [`USER_CONTROL`](#user_control) | You used the mouse or keyboard | you, or wait |
| [`POLICY_DENIED`](#policy_denied) | The policy or a built-in guard refused the action | you |
| [`APPROVAL_DENIED`](#approval_denied) | You answered "deny" to an approval prompt | model |
| [`APPROVAL_TIMEOUT`](#approval_timeout) | Nobody answered an approval prompt in time | you |
| [`ELEMENT_NOT_FOUND`](#element_not_found) | No element with that number | model |
| [`STALE_ELEMENT`](#stale_element) | The screen changed since the observation | model |
| [`STALE_OBSERVATION_ID`](#stale_observation_id) | The observation ID is unknown or expired | model |
| [`WINDOW_NOT_FOUND`](#window_not_found) | The window handle is not valid any more | model |
| [`FOCUS_FAILED`](#focus_failed) | The target window could not be found or brought to the front | model, sometimes you |
| [`AMBIGUOUS`](#ambiguous) | Several windows match `target_window` | model |
| [`INVALID_PARAMS`](#invalid_params) | Missing or wrong arguments | model |
| [`TIMEOUT`](#timeout) | An operation did not finish in time | model |
| [`NOT_SUPPORTED`](#not_supported) | The Chrome extension is not connected, or cannot be used as it is | you |
| [`IO_ERROR`](#io_error) | A file operation failed in Windows | model |
| [`INTERNAL`](#internal) | Anything else, for example the screen could not be captured | depends |

### `EMERGENCY_STOPPED`

**Message:** `EMERGENCY_STOPPED: Global kill switch is active. Reset emergency stop before resuming.`

**Meaning:** the emergency stop is on. It was triggered with Ctrl+Alt+F12 or Ctrl+Alt+Pause, the console button, or the tray menu. Every tool except `desktop_status` (action `status`) returns this code. Running shell sessions and tracked processes started by the AI were ended; a batch stops before its next step. With strict approvals, every "allow similar" grant given before the stop has ended; resuming does not bring it back.

**Model:** stop and tell the person. Do not retry.

**You:** when you want the AI to continue, press resume in the console or the tray menu. There is no hotkey to resume. In stdio mode there is no console or tray: restart the server, for example by reconnecting it in your AI client. See [human control](../concepts/human-control.md).

### `HUMAN_TAKEOVER`

**Message:** `HUMAN_TAKEOVER: User manually took over desktop control.`

**Meaning:** the engine is in human takeover. You started it from the console or tray, or the model called [`request_human`](./tools.md#desktop_request_human). Every tool except `status` returns this code; shell sessions and tracked processes were ended. With strict approvals, every "allow similar" grant given before the takeover has ended.

**Model:** wait for the person to say they are done. Do not retry in a loop.

**You:** finish the manual step, then press resume in the console or the tray menu. In stdio mode, restart the server.

### `USER_CONTROL`

**Message:** `USER_CONTROL: Physical mouse or keyboard input detected (<reason>); control yielded back to the user.`

**Meaning:** you used the physical mouse or keyboard. Two cases:

| Case | `<reason>` contains | Ends |
| --- | --- | --- |
| You clicked, pressed a key or moved the mouse (8 px or more) while the AI was sending input | `physical mouse button click`, `physical keyboard press` or `physical mouse movement` | Only when you press resume in the console or tray. Until then every tool except `status` returns `USER_CONTROL`. |
| You used the mouse or keyboard shortly before a click, type, hotkey, scroll or drag | `physical user input detected <n>ms ago (cooldown 1500ms)` | By itself after `control_guard.human_yield_cooldown_ms` (1500 ms by default). |

**Model:** stop and tell the person. For the cooldown case, a later retry can succeed.

**You:** press resume when you want the AI to continue. Human yield is off with `serve --no-guards` or `control_guard.enable_human_yield: false`. In stdio mode there is no resume control. See [human control](../concepts/human-control.md).

### `POLICY_DENIED`

**Message:** `POLICY_DENIED: <reason>`

**Meaning:** the action was refused. It is not retried and was not executed. Causes:

- an always-denied (L4) policy rule: deny patterns in commands or typed text, starting this program as a server or guest agent from the shell or launch tools (``Starting another DeskUse server or guest agent (this program with `serve`, `guest-agent` or no subcommand) from the shell or launch tools is forbidden.``), sensitive windows (password managers, credential prompts; the message names the program, not the title, for example `Clicking a blocked/sensitive window (<program>) is forbidden.`), password fields (clicked, targeted by `type`, or holding the keyboard focus when `type` has no target), protected system paths, the server's own secret files, writes outside `system_tools.allowed_roots`, the action rate limit (`Exceeded action rate limit (120 actions/min).` by default);
- a GUI action or direct observation aimed at the server's own windows, tray, console, sign-in page, consent or error page, approval dialog or, in HTTP mode, the server's terminal;
- `window_control` on a sensitive window, its child or a dialog it owns, for every operation except `unlock_target`: `window_control '<operation>' on blocked/sensitive window '[REDACTED_SENSITIVE_WINDOW]' (<program>) is forbidden.`;
- an action on a numbered element whose position now lies in a sensitive window: `The cached element's position is now inside a blocked/sensitive window (<program>); acting there is forbidden.`;
- a disabled tool group: `tool group '<group>' is disabled in config.json`;
- a browser tool with a URL that is not `http://` or `https://`, the server's own console, local API or OAuth address (`browser_navigate`), any loopback URL or host name that resolves to one (`browser_scrape`: `Scraping local loopback addresses is forbidden (the host name resolves to this PC).`), a tab showing the server's console, local API or OAuth pages, or a tab with a sensitive title (`Reading the content of a browser tab whose title marks it as sensitive is forbidden.`);
- `switch_mode` to `sandbox` or `hyperv` when no guest agent is configured: `Switching to '<mode>' is refused: no guest agent has been configured by the person at the PC (isolation.guest_agent_host in config.json still points at this PC itself). The mode stays '<current>'.`;
- a shell `cwd` inside the server's data folder.

**Model:** do not retry the same action or work around it. Tell the person what was refused and why.

**You:** if the action was legitimate, change `policy.yaml` or `config.json` (some built-in rules cannot be removed). See [policy reference](./policy.md) and [customize the policy](../guides/customize-policy.md).

### `APPROVAL_DENIED`

**Message:** `APPROVAL_DENIED: <feedback>`, or `APPROVAL_DENIED: User explicitly denied the action.`

**Meaning:** strict approvals are on (`--strict-approvals` or `"autonomous_mode": false`), the action needed approval (L3), and it was denied: you chose "No", Esc or closed the Windows dialog, or chose "deny" in the console; a "Yes" in the Windows dialog that came while the server was sending mouse or keyboard input, or within 1.5 seconds after it with no physical input in between, also counts as "No"; or you stopped the AI while the prompt was open. An emergency stop or a human takeover denies every prompt that is waiting at that moment, with the feedback `The person stopped the AI (emergency stop or human takeover) while this action was waiting for approval, so it was not approved. Do not repeat it unless the person asks.` Such a prompt stays denied after you resume. Approvals are off by default, so this code appears only in strict mode.

**Model:** do not repeat the action. Ask the person how to proceed; the feedback text, if any, says why.

**You:** nothing to fix. See [strict approvals](../guides/strict-approvals.md).

### `APPROVAL_TIMEOUT`

**Message:** `APPROVAL_TIMEOUT: User approval timed out after <n>s (fail-closed).`

**Meaning:** strict approvals are on and nobody answered the prompt within `default_approval_timeout_sec` from `policy.yaml` (60 seconds by default). The action was not executed.

In stdio mode there is no dialog and no console, so with strict approvals every L3 action ends with this code.

**Model:** tell the person an approval is waiting or was missed; retry only after they say they are ready.

**You:** answer the dialog or the console card in time. In stdio mode, either run without strict approvals or use HTTP mode, where the prompts can be answered. See [strict approvals](../guides/strict-approvals.md).

### `ELEMENT_NOT_FOUND`

**Message:** `ELEMENT_NOT_FOUND: SoM element_id=<n> not found in latest observation.`

**Meaning:** `element_id` is not in the observation named by `observation_id`, or in the latest observation, or there is no observation yet in the current isolation mode.

**Model:** call `observe` and use a number from the new result.

### `STALE_ELEMENT`

**Message:** `STALE_ELEMENT: <reason>`, usually ending in `call observe again.`

**Meaning:** the server refused to act on something that may have changed. Causes:

- the observation is more than 60 seconds old;
- it was taken in another isolation mode;
- another window is now at the element's position, or covers the target point (`is occluded by window …`);
- no window is at the target point;
- the element's name changed (`SoM element #<n> no longer matches the control at its position; call observe again.`; the message quotes neither name), or it became a password field (`SoM element #<n> is now a password input; refusing stale action.`);
- the live UI Automation check at that point failed or timed out (the server does not act blind);
- a `type` call without `element_id` or `x`, `y` could not find out which control has the keyboard focus: no answer in time, no UI Automation, an error for the focused control, or a password flag that cannot be read (`Could not check which control has the keyboard focus before typing (…); refusing to type into an unverified control.`), so the password-field check could not run;
- a UI Automation action reported that the element is gone, or that it no longer has the name it was observed with (`UIA element no longer has the name it was observed with; refusing stale invoke`);
- for the `chrome_*` tools: the tab moved to another site since it was checked, the element reference is from an earlier `chrome_read_page`, or Chrome ended DeskUse's debugger session in the middle of the call (`Chrome detached DeskUse's debugger from this tab while the call was running`). The last one happens when another extension shows a frame of its own in the page, such as a password manager's autofill menu; the action may have been carried out only in part.

**Model:** call `observe` again and retry with the new numbers. If a window covers the target, move or close it first, or ask the person. For a `chrome_*` tool, look at the page again with `chrome_screenshot` or `chrome_read_page` before repeating the action.

### `STALE_OBSERVATION_ID`

**Message:** `STALE_OBSERVATION_ID: observation_id='<id>' not found or expired from cache; call observe again.` (or `belongs to mode '<a>' instead of active mode '<b>'`)

**Meaning:** the server keeps the 24 most recent observations, including the screenshots attached after actions. The ID is older than that, unknown, or from another isolation mode.

**Model:** call `observe` and use the new `observation_id`, or omit `observation_id` to use the latest observation.

### `WINDOW_NOT_FOUND`

**Message:** `WINDOW_NOT_FOUND: Window handle hwnd=<n> is invalid or no longer exists.`

**Meaning:** the `hwnd` given does not exist any more, or the window locked with `window_control` `lock_target` was closed (the lock is then cleared). `window_control` also returns it when the window, its top-level window or the window that owns it cannot be described; nothing is done then.

**Model:** call `list_windows` to find the window again, or use `target_window`.

### `FOCUS_FAILED`

**Message:** `FOCUS_FAILED: <reason>`

**Meaning:** the server could not make sure that input goes to the intended window, so it sent nothing. Causes:

- `No visible window matched target_window='<text>'`;
- the window could not be brought to the foreground after two attempts (`refusing to send blind input`), for example because it is minimized, hung, or another program holds the foreground;
- a window lookup or foreground check took longer than 3 seconds;
- `type`, `hotkey` or `scroll` found no foreground window;
- typing or a hotkey without `target_window` or `hwnd` while a browser window showing an AI chat (Gemini, AI Studio, Claude, ChatGPT) is in front (`Refusing keyboard input into AI host browser …`).

**Model:** call `list_windows`, then retry with an exact `target_window` or `hwnd`. If it keeps failing, stop and ask the person.

**You:** restore or click the target window once, close dialogs that keep the focus, then let the AI retry.

### `AMBIGUOUS`

**Message:** `AMBIGUOUS: Multiple windows matched target_window='<text>'; specify exact 'hwnd' or a more specific 'target_window'. Candidates: [hwnd=… '…' (…); …]`

**Meaning:** `target_window` matched more than one visible window. Up to six candidates are listed with their `hwnd`, title and process name.

**Model:** retry with the `hwnd` of the right candidate, or a longer title.

### `INVALID_PARAMS`

**Message:** `INVALID_PARAMS: <reason>`

**Meaning:** the arguments are missing, wrong, or refer to something that does not exist. Common reasons:

- a required argument is missing (`missing 'text'`, `click requires 'element_id' or both '(x, y)' coordinates`, `window_control requires 'window_action' …`);
- `desktop_clipboard` called directly without a valid `action` (`missing 'action' for clipboard (expected "read" or "write")`, `unknown clipboard action '…' (expected "read" or "write")`);
- a `filter` on `list_windows` or `browser_list_tabs` that is not a string (`'filter' must be a string`) or longer than 256 characters (`'filter' is too long (at most 256 characters)`);
- an unknown tool or action (`unknown tool or action '<name>'`);
- `batch` problems: no steps, more than 25, or a nested `batch`;
- a point that is not on any monitor (`does not lie on any active monitor`);
- files: the path does not exist (`fs_list`), is a folder (`fs_read`), is larger than `system_tools.max_file_read_bytes`, or `fs_edit` found `old_text` zero or several times;
- shell: unknown or ended session, or stdin closed because the session was not started with `interactive: true`;
- an invalid regular expression or glob, an unknown sheet, a file that is not a valid `.docx`, PDF or CSV, an unknown Chrome tab, an unknown isolation mode;
- a document over a reader's limit: a Word or spreadsheet file over 64 MiB or a PDF over 256 MiB (`'<path>' is <n> bytes; this reader accepts files of at most <limit> bytes`), a zip container with more than 10,000 entries (`the document has <n> zip entries; at most 10000 are accepted`) or parts that unpack too large (`the document unpacks to more than the document readers accept (one part at most 268435456 bytes, all parts at most 536870912 bytes)`), `word/document.xml is larger than 67108864 bytes when unpacked`, `word/document.xml nests elements deeper than 256 levels`, a sheet whose used area exceeds 5,000,000 cells (`sheet '<name>' spans <n> cells (its used area, including empty cells in between); at most 5000000 are loaded`), a CSV record over 16 MiB (`CSV read failed: …`); a `browser_scrape` response that announces more than 64 MiB (`the response announces a body far larger than the 8388608 bytes this tool reads`).

**Model:** read the message, fix the arguments and retry.

### `TIMEOUT`

**Message:** `TIMEOUT: <reason>`

**Meaning:** an operation did not finish in time:

- a UI Automation action (Invoke or SetValue) started but did not confirm in time. The server then sends no mouse or keyboard input as a fallback, because the first action may already have taken effect (for example a dialog opened);
- a Chrome DevTools command took more than 10 seconds;
- writing to a shell session's stdin timed out because the process does not read it.

**Model:** for the UI Automation case, call `observe` to see what happened before you retry; do not repeat the action blind.

### `NOT_SUPPORTED`

**Message:** `NOT_SUPPORTED: <reason>`

**Meaning:** returned by the `chrome_*` tools of the [Chrome extension](../guides/chrome-extension.md) when the extension cannot be used as it is. The message says which case applies:

| Message begins | Cause | What to do |
| --- | --- | --- |
| `The DeskUse Chrome extension is not connected.` | No running host: Chrome is closed, the extension is not loaded, or `chrome-install` was never run. | Follow the setup steps in the message. |
| `The Chrome extension bridge was set up from another copy of DeskUse` | The host that Chrome started is another `deskuse.exe` file than the server. Only the same file may use the bridge. | Run `chrome-install` from the copy that serves, then reload the extension. |
| `The DeskUse extension in Chrome is older than this deskuse.exe` | The loaded extension lacks checks this server relies on. | Run `chrome-install` again; it updates the extension and reloads it. |
| `Only DeskUse itself may use the Chrome extension bridge` | The host refused the process on the other end of its pipe. | Use the bridge through a DeskUse server started from the installed `deskuse.exe`. |
| `Chrome does not let DeskUse act in this tab right now` | Another extension shows a frame of its own inside the page, for example a password manager's "save this login?" bar or autofill menu. While it is there, Chrome refuses the debugger that screenshots, clicks and typing need. DeskUse waits about a second for it to go away before it answers with this error. | Close that bar or menu in the tab, or let the AI open the address in a new tab. Reloading usually brings the bar back. |

A minimized Chrome window (for screenshots) and a page the extension cannot reach, such as a `chrome://` page, are reported with this code too.

**Model:** do not retry; tell the person what the message asks for.

### `IO_ERROR`

**Message:** `IO_ERROR: <Windows error text>`

**Meaning:** Windows reported an error for a file operation, for example the file does not exist, access is denied, or the file is in use.

**Model:** check the path (for example with `fs_list`) and retry, or tell the person if access is denied.

### `INTERNAL`

**Message:** `INTERNAL: <reason>`

**Meaning:** a failure that has no specific code. Messages you may see:

| Message contains | Cause | What to do |
| --- | --- | --- |
| `BitBlt/GetDIBits captured 0 scanlines (screen locked or non-interactive session)` | The screen cannot be captured: it is locked, or the server runs in a session without a desktop. | Unlock the PC; run the server in your signed-in desktop session. |
| `Chrome CDP unreachable at … (launch Chrome with --remote-debugging-port=9222)` | No Chrome with a debugging port at `system_tools.chrome_cdp_url`. | Start Chrome yourself with that port. See [Chrome through the debugging port](../guides/chrome-cdp.md). |
| `failed spawning shell` | PowerShell, `pwsh` or cmd could not be started. | Check that the chosen shell is installed. |
| `tasklist failed`, `taskkill failed` | A Windows tool failed. | Retry; report it if it persists. |
| `failed opening spreadsheet`, `PDF text extraction error`, `xlsx save failed` and similar | A document could not be read or written. | Check the file. |
| `Guest Agent` | The guest agent in `sandbox` or `hyperv` mode could not be reached or answered badly. | Check the guest agent, or switch back to `host`. |

**Model:** report the message to the person; retry only if the cause is clearly temporary.

## Batch failures

When a step of a [`batch`](./tools.md#batch) fails, the batch stops there and returns `isError: true`. Instead of the shape above, the text item (inside the untrusted-content marker, with a screenshot unless `return_screenshot` is `false`) contains:

| Field | Meaning |
| --- | --- |
| `ok` | `false` |
| `completed_steps` | Number of steps that succeeded before the failure. |
| `failed_step` | 1-based number of the failed step. |
| `error_code` | The code of the failure, when the step failed with one of the codes above. |
| `error` | The message. |
| `steps` | Log of each step run: `step`, `action`, `ok`, and `summary` and `output`, or `error_code` and `error`. |

If the AI was stopped between steps (`EMERGENCY_STOPPED`, `HUMAN_TAKEOVER`, `USER_CONTROL`), `error_code` holds that code.

## JSON-RPC errors

These are protocol errors, returned as a JSON-RPC `error` object instead of a result.

| Code | Message | When |
| --- | --- | --- |
| `-32700` | `Parse error: …` | The request is not valid JSON. Over stdio also a line that is valid JSON but not a single request object, such as a batch array or an object without `method`: stdio takes one request per line and does not support batches. Over HTTP: status `400`. The reply has no `id` member. |
| `-32600` | `Invalid Request: …` | `jsonrpc` is not `"2.0"`, or over HTTP: the request object is malformed, `"id": null`, the body is not an object or array, the batch is empty, or `initialize` is inside a batch (status `400`). |
| `-32601` | `Method not found: <method>` | An unknown method with an `id`. |
| `-32602` | `missing tool name` | `tools/call` without `params.name`. |

Over stdio, a request with `"id": null` gets no reply at all: the server treats it like a notification.

An unknown tool name in `tools/call` is not a JSON-RPC error: it returns a result with `INVALID_PARAMS`.

## HTTP errors

Status codes of the HTTP endpoints. Full route list: [HTTP reference](./http-api.md).

| Status | Body or header | When |
| --- | --- | --- |
| `401` | `{"error": "unauthorized", …}` and `WWW-Authenticate: Bearer resource_metadata="…"` | `/mcp` without an accepted Bearer token. Start the client's OAuth sign-in. |
| `401` | `{"error": "invalid_token", …}` and `error="invalid_token"` in `WWW-Authenticate` | `/mcp` with an expired, revoked or unknown token. Refresh the token or sign in again. |
| `404` | `{"error": "session_not_found", …}` | `POST /mcp` with the `Mcp-Session-Id` of a session the client ended with `DELETE /mcp`. Send `initialize` again. An ID the server does not know (for example after DeskUse restarted) is not refused: it carries on as a session. `DELETE /mcp` with an unknown or already ended ID returns `404` with no body. |
| `405` | `Allow: POST, HEAD, DELETE` | `GET /mcp`. The server offers no event stream; use `POST`. |
| `400` | JSON-RPC error | See [JSON-RPC errors](#json-rpc-errors). |
| `403` | none | A console route (`/ui`, `/api/local/*`) reached through a tunnel or proxy, from another host, with a wrong `Host`, `Origin` or console key, or with a used `/ui/auth` ticket. Open the console from the tray on the PC itself. |
| `413` | none | Request body larger than 4 MiB. |

## OAuth errors

Returned by the OAuth endpoints as JSON `{"error": "<code>", "error_description": "<text>"}`, except where noted.

| `error` | Endpoint and status | Typical `error_description` | What to do |
| --- | --- | --- | --- |
| `invalid_client_metadata` | `/oauth/register`, `400` | `redirect_uris is required`, `too many redirect_uris (max 8)`, `redirect_uri exceeds max length (512 chars)`, `plain http redirect_uri is only allowed for loopback hosts (127.0.0.1, localhost, ::1)`, `unsupported token_endpoint_auth_method '…'` | Fix the registration request. |
| `temporarily_unavailable` | `/oauth/register`, `429` with `Retry-After` | `too many client registrations; retry after <n>s`, `registered client table is full of authorized clients` | Wait and retry. |
| `invalid_request` | `/oauth/token`, `400` | `malformed token request`, `missing code`, `missing redirect_uri`, `missing refresh_token` | Fix the request. |
| `invalid_client` | `/oauth/token` `400`; `/oauth/revoke` `401` | `unknown client_id`, `client_id mismatch`, `missing client_id`, `missing client_secret`, `invalid client_secret` | Register again or send the right client credentials. |
| `invalid_grant` | `/oauth/token`, `400` | `unknown authorization code`, `redirect_uri mismatch`, `PKCE S256 is required`, `missing code_verifier for PKCE`, `PKCE verification failed`, `invalid refresh_token`, `refresh_token expired`, `refresh_token already used or expired` | Start the authorization again. A refresh token works once; use the new one from each refresh. |
| `unsupported_grant_type` | `/oauth/token`, `400` | `unsupported grant_type: <value>` | Use `authorization_code` or `refresh_token`. |
| `access_denied` | `/oauth/authorize` | (in the redirect URL, not JSON) | The person pressed "deny" on the consent page. |

The consent page itself shows errors as a web page: an invalid authorization request (`400`), a wrong or expired pairing code (`400`, the form is shown again), too many attempts (`429` with `Retry-After`), or a cross-origin submit (`403`). How pairing and lockouts work: [remote authentication](../concepts/remote-auth.md).

## Related pages

- [Tool reference](./tools.md)
- [Troubleshooting](../help/troubleshooting.md)
- [Human control](../concepts/human-control.md)
