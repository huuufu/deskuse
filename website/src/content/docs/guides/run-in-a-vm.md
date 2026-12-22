---
title: "Run it in a VM or a separate Windows account"
description: The built-in isolation modes are limited. For a real boundary, run DeskUse inside a virtual machine or under a separate Windows account.
sidebar:
  label: Run in a VM
  order: 90
---

To isolate a computer-use agent on Windows, run the whole DeskUse server, and the AI client if it is local, inside a virtual machine or under a separate standard Windows account, because the server's shell, file and GUI tools act on whatever machine and account it runs on.

## Why

- Every tool acts with the rights of the account that started the server: its files, its signed-in browser sessions, its network.
- Approval prompts are off by default, and the deny rules are text patterns, not a sandbox ([security model](../concepts/security-model.md)).
- The built-in isolation modes do not help: `vdesktop` is the host desktop, and in `sandbox` or `hyperv` mode the shell, file, document and browser tools still run on the host ([isolation modes](../concepts/isolation-modes.md)).

A VM or a separate account puts the boundary around all tools at once. The project has not tested these setups end to end; the steps below follow from how the server works.

## Option 1: the whole server inside a VM

This gives the strongest separation. Use any hypervisor that runs Windows 11 with a desktop session, such as Hyper-V.

1. Create a Windows 11 VM and sign in to its desktop. Keep that session open and unlocked while the AI works: a locked or non-interactive session cannot be captured.
2. Copy the release folder into the VM, for example to `C:\Tools\deskuse\`. Verify the checksum as on the [install](../start/install.md) page.
3. Inside the VM, run `C:\Tools\deskuse\deskuse.exe doctor` and check `winrt_ocr_available` and `monitors`.
4. Connect a client in one of two ways:
   - **Client in the VM:** install your coding agent (Claude Code, Cursor, Codex …) in the VM and add the server over stdio, as on the [client pages](../clients/index.md).
   - **Hosted client:** start the server in HTTP mode in the VM and give it a public address from inside the VM, as in [remote access](./remote-access.md). The pairing code is shown in the VM's console.
5. Give the VM only what the task needs. Avoid shared folders with your personal files, a shared clipboard, mapped drives and saved logins. Anything you share is reachable by the AI.

The data folder (`%LOCALAPPDATA%\DeskUse`) is created inside the VM, so its secrets stay there.

Windows Sandbox is also a VM with a desktop, but it is discarded when you close it, so you would copy the release in and connect the client again each time. Running the server inside Windows Sandbox has not been tested.

## Option 2: a separate standard Windows account

This uses no VM, but the separation is weaker: the account shares the PC, the network and any folder that Windows permissions let it read.

1. Create a local **standard** (not administrator) account in Windows Settings.
2. Sign in to it (use "Switch user" to keep your own session open). The server needs that account's desktop to be the active, unlocked session to capture the screen.
3. Copy the release folder to a place the account can read, for example `C:\Tools\deskuse\`, and run your client and the server there.
4. Check what the account can reach. Other accounts' profile folders are protected by default, but folders on other drives or under `C:\` may be readable or writable by every user.
5. Do not sign in to your personal accounts in this account's browser.

Windows itself stops a standard account from changing most of `C:\Windows` and `C:\Program Files`, whatever the policy says, and from starting elevated programs without an administrator password.

## Option 3: GUI actions only, through the guest agent

The `sandbox` and `hyperv` modes send only 12 GUI operations to a guest agent in a VM. Shell, file, document and browser tools keep running on your host. Use this only if you understand that limit; the project has not tested it end to end.

What you have to set up:

1. A VM with Windows and an interactive desktop, and the release folder copied into it. Use the same version as on the host. An agent of DeskUse 2.1.1 or older still works, but refuses what it does not know: `move`, `modifiers`, `hold_ms`, `repeat` and the `via` points of a drag end with `NOT_SUPPORTED` until you update DeskUse in the VM and start the agent again.
2. In the VM, start the agent on an address the host can reach, with a token you choose:

   ```powershell
   & "C:\Tools\deskuse\deskuse.exe" guest-agent --host <vm-address> --port 18945 --token <long-random-token>
   ```

   Allow the port through the VM's firewall. The token is visible on the command line to other processes in the VM. The agent refuses to start without a token: without `--token` it uses `isolation.guest_agent_token` from the VM's own `config.json` (a random value written at the first start), and an empty token stops it with an error.
3. On the host, set `isolation.guest_agent_host`, `isolation.guest_agent_port` and `isolation.guest_agent_token` in `config.json` to the same values and restart the server.
4. Switch with the `switch_mode` action (`sandbox` or `hyperv`; both use the same agent), or set `isolation.default_mode`. The server allows the switch only when `isolation.guest_agent_host` names an address that is not a loopback address (the VM's address) or `isolation.default_mode` is already a guest mode; if you reach the VM through a port forwarded to this PC's own address, set `isolation.default_mode` instead. With `--strict-approvals` every switch asks you.

Limits: the traffic is plain HTTP, so screenshots and typed text cross the VM network unencrypted. The agent uses the built-in default policy and has no emergency-stop hotkey, no pause by your input and no live overlay of its own; the overlay on the host does not show what happens in the guest. `read`, `zoom`, `point` and files on the clipboard do not work in the guest modes. Several host-side checks are skipped in this mode, and with approvals off the AI can switch back to `host` mode itself without asking. Details: [isolation modes](../concepts/isolation-modes.md).

## What not to rely on

- `vdesktop` mode: it is the host desktop under another name.
- `sandbox` or `hyperv` mode alone: the model can still use the shell and file tools on the host.
- `allowed_roots`: it limits file-tool writes only, not reads, shell commands or GUI actions.
- `--strict-approvals` as a boundary: it adds prompts for a list of actions; writes and many commands still run without asking.

## Related

- [Security model and defaults table](../concepts/security-model.md)
- [Threat model](../concepts/threat-model.md)
- [How-to guides](./index.md)
