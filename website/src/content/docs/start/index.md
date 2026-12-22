---
title: "Getting started"
description: Install DeskUse on Windows 11, start the MCP server and connect your first AI client, locally over stdio or remotely over HTTPS.
sidebar:
  label: Overview
  order: 0
---

DeskUse is an MCP server for Windows 11 (Windows 10 is untested): you run one program, `deskuse.exe`, and an AI client that speaks MCP (the protocol AI clients use to call tools) can see your screen and operate your PC.

## Pick where to start

| If you want to | Read |
| --- | --- |
| Understand what it is and whether it fits | [What is DeskUse?](./introduction.md) |
| Connect a coding agent on the same PC | [Quick start](./quickstart.md) |
| See every install detail, including the SmartScreen warning | [Install](./install.md) |
| Try safe first prompts once it is connected | [Your first tasks](./first-task.md) |

## The short version

1. **Get the program.** Download the latest release from GitHub and unzip it. Keep the files together: `deskuse-tsfunnel.exe`, next to `deskuse.exe`, is the helper for the remote HTTPS address.
2. **Connect a client.**
   - *On the same PC* (for example Claude Code, Cursor or Codex): run `C:\Tools\deskuse\deskuse.exe connect`. It lists the AI clients that it finds, and `connect cursor`, for example, adds DeskUse to one of them. Start the client again; it then starts DeskUse itself. No account, no tunnel.
   - *From a hosted app* (for example the Gemini web app): run `deskuse.exe`, paste the MCP URL from the local console into the app, and type the 6-digit pairing code on the consent page. See [Remote access](../guides/remote-access.md).
3. **Run a harmless first prompt**, such as "List my open windows. Do not click anything."

No Python, Node.js or other runtime is required. The remote path needs a Tailscale account.

## Know the defaults before your first task

:::caution[Approvals are off by default]
Out of the box, actions the policy rates as high-risk run **without asking you**. Start the server with `--strict-approvals` to confirm them first, in a Windows dialog or in the console; without an answer they are denied after 60 seconds. Rules that always deny, and the emergency stop, are active in both modes. Details: [Security model](../concepts/security-model.md).
:::

- **Emergency stop:** press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>. It stops the AI in every app that uses DeskUse on this desktop. The console and the tray menu can do the same.
- **Interrupt it:** use the mouse or keyboard while the AI is acting and it lets go. It goes on after 10 seconds without input from you, or when you press **Resume** in the pill at the top of the screen.
- **One tool by default:** clients see a single tool named `deskuse`. With `--full-tools` they see 41 tools: `deskuse` plus 40 fine-grained ones.
