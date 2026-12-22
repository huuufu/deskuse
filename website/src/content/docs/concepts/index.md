---
title: "Concepts"
description: How DeskUse works, covering computer use on Windows, observation with UI Automation, numbered marks and OCR, and the security model with its limits.
sidebar:
  label: Overview
  order: 0
---

This section explains how DeskUse works and what its safety layer does and does not protect against.

## Start with these

- [What is computer use?](./computer-use.md): the idea, and how an MCP server fits into it.
- [How it works](./how-it-works.md): what happens between a tool call and a click.
- [Security model](./security-model.md): what runs without asking, what is always denied, and the limits.

## How the AI sees the screen

An observation combines a **screenshot**, the **UI Automation tree** (Windows' own description of buttons, fields and menus), **numbered marks** drawn on each element so the AI can say "click 12", and **offline OCR** built into Windows for apps that expose few elements. When the AI knows what a control says, it can name it ("click Save") without an observation. See [Observation](./observation.md).

## Safety, in one table

| Protection | Default |
| --- | --- |
| OAuth 2.1 with PKCE and a 6-digit pairing code for remote clients | on |
| Rules that always deny: a pattern-based list of destructive commands and protected paths (not a sandbox), clicking a password field or typing into one (the field the call targets, or the focused control when the call has no target), acting on sensitive windows | on |
| Scrubbing of known secret formats in text; black-out of sensitive windows in every screenshot, and of password fields in observation screenshots and, only when UI Automation answers in time or the fields were seen shortly before, in the screenshot returned after an action | on |
| Emergency-stop hotkey, <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>, for every DeskUse server on the desktop | on |
| Pause when you use the mouse or keyboard during an AI action; it ends by itself after 10 seconds without input | on |
| Live overlay: what the AI does, drawn on your screen, with **Resume** and **Stop** while you are in control | on |
| Work in the background: windows stay behind yours, and your input does not pause the AI there | **off** until you or the AI ask for it in a call, or you turn on **Work in the background where it can** in the console |
| Look only: the AI may look and read, but change nothing | **off** until you turn on **Look, but do not touch** in the console or tray, or set it in `config.json` |
| Approval prompts for high-risk actions | **off** until you start with `--strict-approvals` |

:::caution[Limits to know]
- Screenshots are not scanned for personal data. Anything visible outside the blacked-out areas is sent to the AI client as an image.
- The deny rules match text patterns. Commands run with your Windows account's rights and are not sandboxed.
- Isolation modes other than `host` are limited: shell, file, document and browser tools always run on the host.
:::

Read more in [Staying in control](./human-control.md), [Privacy](./privacy.md), [Threat model](./threat-model.md), [Remote authentication](./remote-auth.md) and [Isolation modes](./isolation-modes.md).
