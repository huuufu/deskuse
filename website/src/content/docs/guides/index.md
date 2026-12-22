---
title: "How-to guides"
description: Task-focused guides for DeskUse on remote access, approvals, work in the background, recipes, Office documents, Chrome, autostart and building.
sidebar:
  label: Overview
  order: 0
---

How-to guides are task-focused: each one starts from a working installation and ends with a result you can check. If you have not connected a client yet, begin with the [Quick start](../start/quickstart.md).

## Connect from outside the PC

- [Remote access](./remote-access.md): give the server a public HTTPS address through the bundled Tailscale Funnel sidecar and approve clients with the pairing code.
- [Cloudflare Tunnel](./cloudflare-tunnel.md): use `cloudflared` instead of Tailscale.
- [Gemini skill](./gemini-skill.md): build and upload the optional skill ZIP for the Gemini app.

## Stay in control

- [Strict approvals](./strict-approvals.md): confirm high-risk actions before they run.
- [Customize the policy](./customize-policy.md): edit `policy.yaml`.
- [Run it in a VM](./run-in-a-vm.md): get a real boundary around what the AI can touch.

## Work with apps and files

- [Work in the background](./work-in-background.md): let the AI use a window behind yours while you keep the mouse and the keyboard.
- [Recipes](./recipes.md): keep steps that worked under a name and run them again with other values.
- [Office documents](./office-documents.md): read Excel, Word, PDF and CSV files, and create new `.xlsx` and `.docx` files.
- [Chrome extension](./chrome-extension.md): let the AI work in tabs of your own signed-in Chrome, in the background, without moving your mouse.
- [Chrome](./chrome-cdp.md): use the tabs of a Chrome that you started with a remote-debugging port.

## Run and build it

- [Autostart and tray](./autostart-and-tray.md): start with Windows and use the tray menu.
- [Build from source](./build-from-source.md): compile the server and the sidecar yourself.
- [Development instance](./dev-instance.md): run a second instance next to your everyday one.

For the reasoning behind these features read [Concepts](../concepts/index.md); for exact names and defaults use the [Reference](../reference/index.md).
