---
title: "Help"
description: Get help with DeskUse through troubleshooting steps for common errors, answers to frequent questions, known limitations and where to report problems.
sidebar:
  label: Overview
  order: 0
---

Start here when something does not work or a behaviour is unclear.

| Page | Use it when |
| --- | --- |
| [Troubleshooting](./troubleshooting.md) | you have an error message or a symptom |
| [Frequently asked questions](./faq.md) | you want a short answer about what it is, what it needs and how it behaves |
| [SmartScreen and unsigned binaries](./smartscreen.md) | Windows warns you when you run the program |
| [Gemini app connection problems](./gemini-app-connection.md) | adding the server as a custom app in the Gemini app fails |
| [Known limitations](./known-limitations.md) | you want to know what is not supported before you rely on it |
| [Uninstall](./uninstall.md) | you want to remove the program and its data |
| [Get help and report problems](./support.md) | you want to report a bug or ask a question |

## First checks

1. Run `deskuse.exe doctor`. It prints a JSON report and changes nothing.
2. Look at the local console. It shows the tunnel status, the MCP URL and the current pairing code.
3. If every action returns `EMERGENCY_STOPPED`, `USER_CONTROL` or `HUMAN_TAKEOVER`, the emergency stop, the human-yield guard or a takeover is active. Give control back to the AI with **Resume** in the pill at the top of the screen or in the console, or with **Resume AI control** in the tray menu. A pause that your own input caused also ends by itself after 10 seconds without input.
