---
title: "Threat model"
description: "Who could misuse a desktop-control MCP server and how: prompt injection, a public endpoint, local malware, a wrong click. What is and is not mitigated."
sidebar:
  order: 70
---

DeskUse is an MCP server that gives an AI model the mouse, keyboard, shell and files of a real Windows PC, so the main threats are a model that makes mistakes or follows a prompt injection, a remote party that reaches the OAuth-protected endpoint, and other software on the same PC; this page lists each threat, what happens in the default configuration, what mitigates it and what risk remains.

It describes version 2.2.0 in its default configuration: approval prompts off (`autonomous_mode: true`), the shipped `policy.yaml`, tunnel mode `auto` in HTTP mode. The [defaults table](./security-model.md#what-runs-without-asking) lists what runs without asking.

## What is being protected

- **Your files and data:** documents, source code, anything your Windows account can read or change.
- **Your accounts:** whatever is signed in on the PC: browser sessions, mail, chat, banking, cloud consoles.
- **The PC itself:** its system configuration, boot settings, backups and security software.
- **The server's own secrets and controls:** `config.json` (local bearer token, OAuth client secret, tunnel keys), the OAuth token store, the Tailscale node state, the pairing code, the console key, the policy file and the emergency stop.

## Trust boundaries

| Boundary | Crossing it requires | Notes |
| --- | --- | --- |
| Remote client → server (HTTP mode, through a tunnel) | An OAuth access token, obtained only with the 6-digit pairing code shown on the PC | Scopes are not enforced: any token can call every tool |
| Local client → server (stdio) | Starting the process | No network listener in stdio mode |
| Local process → server (loopback HTTP) | The local bearer token from `config.json`, or an OAuth token | The bearer token is accepted on direct loopback connections only |
| Model → your PC | A tool call that the policy does not deny | In the default mode, L0 to L3 all run without asking |
| Model → server controls | Own files, console URL and console windows are denied by text and title checks | Text- and title-based checks; see the threat table below for what they miss |
| Screen and web content → model | Nothing: it is data the model reads | Prompt injection lives here |

The AI client and the model provider are trusted: whatever you connect sees everything the server observes and can call every tool.

## Threats

| Threat | What happens by default | Mitigations | Residual risk |
| --- | --- | --- | --- |
| **Prompt injection:** a web page, document, e-mail or chat message tells the model to do something | The model may follow it. Any action up to L3 runs without asking: overwrite files, run commands, click "Send" or "Pay", download and start programs. | L4 deny rules; sensitive-window and password-field blocks; screen and web text wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>`; `--strict-approvals`; look only; emergency stop | The wrapper is a marker that nothing enforces; file, document and shell results are not wrapped, and error messages are scrubbed but not wrapped; data can leave through allowed channels (a web request from the shell, `browser_navigate`, `browser_scrape`, typing into a web form, files pasted into a chat); strict approvals miss L0 to L2 actions |
| **The model makes a mistake:** deletes the wrong folder, sends a message, buys something | L3 actions run. Recursive deletes of system and user folders, disk formatting and similar are denied. | L4 rules; strict approvals; touch the mouse during an input action; emergency stop; look only; taking the call back in the client; risk keywords | Deletes outside the protected targets, overwrites with `fs_write`, clicks on controls without a risk keyword, and anything written in a form the patterns do not match. What was already clicked or typed is not undone, and after a pause the AI goes on by itself when you have been idle for 10 seconds, unless you turn that off |
| **Someone finds the public URL** | `/health` answers without a token and shows version, state and public URL. `/mcp` returns `401`. The OAuth endpoints answer. | Bearer token on `/mcp`; tokens only after the pairing code; PKCE S256; exact redirect URIs; pairing attempts rate-limited, code rotated after 5 failures; console returns `403` to requests through the bundled Tailscale sidecar | Open client registration (bounded and rate-limited); the 6-digit code has a million values and relies on rate limits; CORS `*` on MCP and OAuth endpoints; whether the console also refuses requests through an installed Tailscale client's Funnel or a Cloudflare tunnel depends on the headers those services add and is untested ([details](../guides/remote-access.md#what-gets-exposed)); Tailscale Funnel or Cloudflare availability is outside the server's control |
| **A stolen or leaked token** | An access token works for 12 hours, a refresh token for 30 days, with full tool access | Refresh tokens rotate on every use, and an old one only ever gets back the pair already issued for it, until that pair is refreshed; `/oauth/revoke`; the server scrubs its tokens from tool output | No screen to list or revoke clients; scopes not enforced; tokens stored unencrypted in `oauth\store.json`. To cut off every client, stop the server, delete `oauth\store.json` and start it again |
| **Another program on the PC running as you** | It can read `config.json` and `oauth\store.json`, call `/mcp` on loopback with the bearer token (full tool access), call the console's maintenance API (emergency stop, pairing-code rotation, autostart, tunnel restart) and fetch the last 24 screenshots and the action log | Resume, takeover, approvals, changed settings, running a recipe and adding DeskUse to an AI client require the in-memory console key, not the stored token; the console checks loopback peer, Host, Origin and fetch metadata | This is out of scope: such a program already has your rights. Input that it sends does not pause the AI, unless `control_guard.count_remote_input` is on; it can also press **Resume** in the tray or the status pill |
| **The AI tries to change its own policy or reach the console** | Denied | File tools cannot write `policy.yaml` or `config.json` or read the secret files (`fs_search` skips them); shell and launch commands that mention them or the console URL, or that start this program as a server or guest agent, are denied; console, sign-in, consent, error and approval windows and, in HTTP mode, the server's terminal are blocked and masked; browser tools refuse console addresses; resuming after an emergency stop, turning look only off, and opening the console from the tray are not available to the AI's own clicks and key presses (the tray and the status pill ignore them while the server sends input and for 1.5 seconds after); a switch to a guest mode is refused unless you configured a guest agent | Shell checks match text, so a path built at run time, a renamed copy of the program or a script file is not recognized; with strict approvals, shell commands that send input ask every time, but one that builds the call at run time is not recognized, and a program the model starts can answer an approval prompt, operate a protected window or press "Resume AI control" in the tray, and so could the AI of another app that uses its own DeskUse server ([details](./security-model.md#what-the-table-does-not-say)); a window message posted directly to the tray window can open a signed-in console; window protection relies on window titles (the prefix `DeskUse · `, and the titles of earlier releases); with approvals off a mode switch runs without asking, and in a guest mode the host-side window checks are skipped for GUI actions |
| **Secrets on screen** | Sent to the model as part of the screenshot, or as text when it reads the window | Password managers, credential prompts and sensitive titles masked; password fields masked in full observations and, when UI Automation answers in time or the fields were seen in that window shortly before, in post-action screenshots; known secret formats scrubbed from text | No pixel scanning; a password field can reach the model unmasked in a post-action screenshot, for example a login form that first appears right after an action; browser-based vaults not recognized by program name |
| **A compromised release download** | You run whatever you downloaded | The checksums and, where available, build attestations described on the [install](../start/install.md) page | Binaries are not code-signed; a checksum published next to the file proves integrity only if the release page itself is genuine |

## Not in scope

- Code already running as your Windows user, or as an administrator. It can read the secrets and drive the PC without this server.
- Vulnerabilities in Windows, Tailscale, Cloudflare `cloudflared`, Chrome, the AI clients or the model providers.
- What the model provider does with the screenshots and text it receives.
- Physical access to an unlocked PC.
- Configurations that remove protections on purpose: `auth.require_auth: false`, `--no-guards`, running elevated, or a `policy.yaml` edited to remove non-baseline lists.
- The `vdesktop`, `sandbox` and `hyperv` isolation modes, which do not isolate the shell, file, document or browser tools (see [isolation modes](./isolation-modes.md)).
- Volumetric denial of service against a public tunnel address.

## Reducing the risk

- Run without a tunnel (`--tunnel none` or stdio) unless a hosted client needs one.
- Turn on [strict approvals](../guides/strict-approvals.md) for tasks that read web pages, mail or documents you did not write.
- Run the server in a VM or under a separate standard account that holds no personal data: [run it in a VM](../guides/run-in-a-vm.md).
- Turn on **Look, but do not touch** when the AI only has to watch or explain. It refuses input, commands, file changes and browser actions ([look only](./human-control.md#look-only)); reading files and fetching web pages with `browser_scrape` still work, so turn off the file and browser tools as well if the AI needs none.
- Close sensitive windows; sign out of accounts the task does not need.
- Keep the data folder private. If you think a token leaked, stop the server, delete `oauth\store.json` and start it again; deleting the file while the server runs revokes nothing ([revoke access](./remote-auth.md#revoke-access)).

## Reporting a vulnerability

Report security problems privately as described in [SECURITY.md](https://github.com/huuufu/deskuse/blob/main/SECURITY.md); do not open a public issue. The scope there matches this page. See also [get help and report problems](../help/support.md).

## Related

- [Security model and defaults table](./security-model.md)
- [Remote authentication](./remote-auth.md)
- [What leaves your PC](./privacy.md)
- [Concepts overview](./index.md)
