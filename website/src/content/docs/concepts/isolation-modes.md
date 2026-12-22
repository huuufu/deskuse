---
title: "Isolation modes and their limits"
description: "What the host, vdesktop, sandbox and hyperv modes of DeskUse really do today. Only host is complete; shell and file tools always run on the host."
sidebar:
  label: Isolation modes
  order: 90
---

Of the four isolation modes only `host` is complete: `vdesktop` acts on the same desktop as `host`, `sandbox` (meant for Windows Sandbox) and `hyperv` (meant for a Hyper-V VM) send GUI actions to a guest agent you must set up yourself, and shell, file, document and browser tools always run on the PC where the server runs.

None of the modes is a security boundary for the server's own PC. If you need one, run the whole server in a VM or a separate Windows account: [run it in a VM](../guides/run-in-a-vm.md).

## Status of each mode

| Mode | What the code does | Status |
| --- | --- | --- |
| `host` (default) | Captures the screen and sends input on your interactive desktop | Complete |
| `vdesktop` | The same host driver under another label. No separate desktop or Windows virtual desktop is created; `isolation.vdesktop_name` is never read. The status text says so: "Same as host: acts on the interactive desktop, no separate desktop and no isolation". | Not implemented: behaves exactly like `host` |
| `sandbox` | Sends each GUI action over HTTP to a guest agent at `isolation.guest_agent_host:guest_agent_port` | Partial: nothing starts Windows Sandbox, writes a `.wsb` file, copies the program in or sets up networking. `isolation.sandbox_shared_dir` is created as an empty folder and not used. |
| `hyperv` | The same client, pointed at the same address and token as `sandbox` | Partial, identical to `sandbox` apart from the label. `isolation.hyperv_vm_name` is never read; no Hyper-V call exists. |

The mode starts as `isolation.default_mode` in `config.json` and can be changed at run time by the `switch_mode` action. That action is L3: with `--strict-approvals` you are asked every time, with no "allow similar"; with approval prompts off (the default) it runs without asking. A switch to `sandbox` or `hyperv` is refused in every approval mode unless you configured a guest agent: `isolation.default_mode` is `sandbox` or `hyperv`, or `isolation.guest_agent_host` names another machine (a loopback address in any spelling, such as the default `127.0.0.1`, `localhost` or `[::1]`, does not count; the check reads the text and does not resolve names). Switching clears the cached observations. Code: `crates/winuse-isolation/src/lib.rs`.

The status report marks `sandbox` and `hyperv` as available only when a guest agent is configured in this way. It does not contact the agent.

## What never goes through isolation

Only 12 GUI operations go to the guest: list windows, observe, click, move the pointer, type, hotkey, scroll, drag, window control, launch an app, read and write clipboard text. `find`, and actions that name their target with `find`, work through an observation of the guest: they know what is in its picture, up to 120 elements, and nothing that is scrolled out of sight. Everything else runs on the host in every mode:

- `shell_start`, `shell_read`, `shell_input`, `shell_kill`, `sys_list_processes`;
- `fs_list`, `fs_read`, `fs_write`, `fs_edit`, `fs_search`;
- `doc_excel_read`, `doc_excel_write`, `doc_word_read`, `doc_word_write`, `doc_pdf_read`, `doc_csv_query`;
- `browser_list_tabs`, `browser_navigate`, `browser_dom_snapshot`, `browser_scrape`.

A `wait` for a file looks for it on the host too. Three actions work on the desktop of the host only and are refused with `NOT_SUPPORTED` in a guest mode: `read`, `zoom` and `point`. So is putting files on the clipboard.

So in `sandbox` mode a request such as "delete the downloads folder" still runs on your real PC if the model uses the shell or file tools.

## The guest agent

`deskuse.exe guest-agent` runs a small HTTP server that performs the GUI operations on the machine it runs on.

| Property | Value |
| --- | --- |
| Address | `127.0.0.1:18945` by default (`--host`, `--port`). With the default address the host cannot reach it; to make it reachable you must bind it to a network address. |
| Transport | Plain HTTP. Screenshots, typed text and clipboard contents cross the network unencrypted. |
| Authentication | `Authorization: Bearer <token>`. The token is `--token`, or `isolation.guest_agent_token` from the `config.json` the agent loads. In a VM that is the guest's own file, with a different random value from the host's; on the server's own PC with the default data folder it is the same file, so the agent and the host share the token. An empty `guest_agent_token` in `config.json` is replaced with a new random value when the agent starts. The agent refuses to start with an empty or blank token (`--token ""` included), and its check never accepts a request when the expected token is empty. |
| Policy | The default policy built into the program. Your `policy.yaml` is not read in the guest. |
| Guards | None: no emergency-stop hotkeys, no pause by your input, no live overlay inside the guest |
| Approvals | None in the guest; the host decides before it forwards the call |

`/health` on the agent answers without a token.

### Agents of an older version

An agent of DeskUse 2.1.1 or older does not know everything that this version can ask for. The host finds that out and refuses `move`, `modifiers`, `hold_ms`, `repeat` and `via` with `NOT_SUPPORTED`; what the older version knew works as before. Update DeskUse in the guest and start the agent again.

## Checks that are skipped in guest modes

In `sandbox` and `hyperv` mode the host has no live window information for the guest, so these host-side checks do not run for GUI actions:

- verifying that the target window is in the foreground before input;
- refusing clicks on a point covered by another window;
- refusing actions on the server's own windows and console;
- refusing coordinates that are not on a monitor;
- the live UI Automation probe that makes sure a numbered element has not changed, and the search for one that has moved;
- the policy rules that depend on the window: sensitive windows (also the `window_control` refusal), terminal and admin programs, messaging apps. A click by coordinates gets no element check at all; a click on a numbered element is checked only against the name recorded in the observation, and a `type` call with no target gets no check of the control that has the keyboard focus;
- the strict-mode rating of Enter and Space by the control that has the keyboard focus.

The post-action screenshot is a full observation from the guest without numbered marks. It is taken after a fixed time, because the host cannot see when the screen of the guest has come to rest, and the answer has no `screen` field. `launch_app` does not wait for the window of the program, and `background` has no effect.

The [live overlay](./human-control.md#the-live-overlay) does not show what happens in the guest: no pointer, no frames, no lit edges. The status pill still appears on the host when you stop the AI or take over, and for messages from the AI.

The emergency stop, takeover, [look only](./human-control.md#look-only) and the policy rules that need no window (deny patterns on typed text and clipboard writes, the launch rules, the high-risk hotkey list, the rate limit) still apply on the host, because every call passes the host first. The host watches its own mouse and keyboard, not the guest's: input on the host makes the next action wait, but it does not interrupt an action that is running in the guest. Actions in a guest do not wait for the DeskUse servers of other apps on the host.

## What to do instead

- **For a real boundary:** install and run the whole server inside a VM, or under a separate standard Windows account. Then the shell and file tools act inside that boundary too. See [run it in a VM](../guides/run-in-a-vm.md).
- **Do not rely on `vdesktop`.** It is the host desktop.
- **Do not run a guest agent on the same PC as the server.** A guest mode skips the host-side window checks. With the default address the server refuses to switch to a guest mode, and the shell and launch tools refuse to start `guest-agent`; but if you set `isolation.default_mode` to a guest mode, or forward a port of another address to this PC, whatever answers there receives the GUI actions without those checks.

## Related

- [Security model and defaults table](./security-model.md)
- [Threat model](./threat-model.md)
- [Configuration reference](../reference/config.md) (`isolation` section)
- [Concepts overview](./index.md)
