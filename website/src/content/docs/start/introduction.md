---
title: "What is DeskUse? A Windows MCP server for computer use"
description: DeskUse is an open-source MCP server that lets AI clients such as Claude Code, Cursor and the Gemini app see and operate a Windows PC.
sidebar:
  label: What is DeskUse?
  order: 10
---

DeskUse is an open-source MCP server that lets AI clients such as Claude Code, Cursor, Codex and the Gemini app see and operate a Windows PC: the screen, mouse and keyboard, a shell, files, Office documents and Chrome.

## What it is

DeskUse is a native Windows program, `deskuse.exe`. It speaks MCP, the protocol AI clients use to call tools. Your AI client sends it tool calls; the server takes a screenshot, clicks, types or runs a command on the PC it runs on, and sends the result back.

This is what people call computer use on Windows: the model works with real applications through what it sees on the screen, instead of through an app's API. [What is computer use?](../concepts/computer-use.md) explains the idea in general.

- There is no Python, Node.js or .NET runtime to install. The built-in public HTTPS address uses a second bundled program, `deskuse-tsfunnel.exe`.
- It runs on Windows only. It is developed on Windows 11. Windows 10 has not been tested, and the program does not check the Windows version.
- It is released under the MIT license.

## What your AI client can do with it

| Capability | What it does | Limit |
|---|---|---|
| See the screen | A screenshot with a number on every button and field, read from Windows UI Automation. The model can say "click 7", and the server checks that element 7 is still there before it acts. | An observation lists only the foreground or target window, up to 120 elements. Numbers are valid for 60 seconds. |
| Find things by name | The model names a control ("click Save", "type into Your name") or the way to an entry of a menu ("File > Export as PDF") and needs no screenshot first. It can wait until something appears, read the text of a window and enlarge a small part of the screen. | A control without a name needs a number or a position. When several fit, the model has to say which one. |
| Read text other tools miss | When an app exposes few UI elements, the OCR built into Windows reads the text on screen, offline. | Only languages installed for your Windows user are recognized. OCR gives text lines, not controls. |
| Use the mouse and keyboard | Click, type, press shortcuts, scroll, drag and arrange windows, one by one or up to 50 steps in one call. For a click it tries UI Automation first, so many clicks do not move your pointer. | Typing, coordinate clicks, right and double clicks, shortcuts and drags use real input, so you share the mouse and keyboard with the AI. In [the background](../guides/work-in-background.md) it needs neither, but cannot do everything. |
| Run commands and work with files | PowerShell and cmd sessions; read, write, edit, list and search files. | Commands and file changes run with the rights of your Windows account. There is no sandbox. |
| Work with documents | Reads Excel, Word, PDF and CSV files without Office installed, and creates new `.xlsx` and `.docx` files. | It does not edit existing documents. PDF reading is text extraction only. |
| Work behind your window | On request, the AI uses a window that lies behind yours, and you keep the mouse, the keyboard and the focus. See [work in the background](../guides/work-in-background.md). | Drags and right clicks need the window in front. A browser that is covered completely does not draw. |
| Read and navigate Chrome tabs | Lists tabs, opens a URL and reads page text in a Chrome you started yourself with a remote-debugging port. | The server never starts Chrome with that port for you. It cannot click or fill forms through Chrome's debugging port. |

By default your client sees all of this as one tool, `deskuse`. Starting the server with `--full-tools` lists 41 tools instead: `deskuse` plus 40 fine-grained ones. The [tool reference](../reference/tools.md) has every action.

The screen has to be unlocked: on a locked or non-interactive desktop, screen capture fails.

## Two ways to connect

| | Local (stdio) | Remote (HTTPS + OAuth) |
|---|---|---|
| Who it is for | AI clients that run on the same PC: Claude Code, Cursor, Codex, VS Code with GitHub Copilot, Gemini CLI, Antigravity, Cline | AI apps that run in the vendor's cloud, such as the Gemini app or claude.ai |
| How it works | The client starts `deskuse.exe serve --stdio` itself and talks to it over standard input and output. | The server runs on your PC and is reached over Streamable HTTP. New clients sign in with OAuth 2.1 and a 6-digit pairing code shown only on your PC. |
| What you need | The program. `deskuse.exe connect` adds it to the clients it knows; any other client needs one block in its MCP configuration | A public HTTPS address. The bundled Tailscale Funnel sidecar can provide one; it needs a Tailscale account. |
| Start here | [Quick start](./quickstart.md) | [Remote access](../guides/remote-access.md), then [the Gemini app](../clients/gemini-app.md) |

The Gemini app limits custom MCP servers to some accounts (for example, users in the US who are 18 or older with a personal Google Account). The [Gemini app page](../clients/gemini-app.md) has the current conditions.

None of the client setups has been tested end to end yet. Each is derived from the client vendor's documentation. [Connect your AI client](../clients/index.md) lists the status of each one.

## What it does without asking

By default, approval prompts are off: actions the policy rates as high risk, such as clicking a "Delete" button, typing into a terminal or running `Remove-Item`, run without asking you. Start the server with `--strict-approvals` to confirm each of them first. A Windows dialog asks you; a server that you started yourself also asks in its local console.

Some actions are always denied, such as formatting a disk or writing under `C:\Windows` with the file tools. These rules match text patterns; they are not a sandbox. The full defaults are in the [security model](../concepts/security-model.md).

You see what it does, and you can stop it. While the AI works, a second pointer, lit screen edges and a pill at the top of the screen show what is happening. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> is an emergency-stop hotkey, and using your mouse or keyboard while the AI is acting makes it let go. All of this has limits; see [Staying in control](../concepts/human-control.md).

## What it is not

- **Not a sandbox.** Commands and file changes happen on your real PC, with your account's rights. The built-in isolation modes are limited; see [Isolation modes](../concepts/isolation-modes.md).
- **Not a privacy filter for screenshots.** Password-manager windows are blacked out in every screenshot, and password fields in observation screenshots and, in most cases, in the screenshot returned after an action (see [known limitations](../help/known-limitations.md#security-limits)), but anything else visible on screen is sent to your AI client and its model provider as an image. See [What leaves your PC](../concepts/privacy.md).
- **Not cross-platform.** Windows only.
- **Not code-signed.** Windows SmartScreen warns the first time you run it. See ["Windows protected your PC"](../help/smartscreen.md).
- **Not a Google product.** DeskUse is an independent open-source project. It is not affiliated with, endorsed by or sponsored by Google.

## Next steps

- [Quick start](./quickstart.md): connect Claude Code, Cursor or Codex on this PC.
- [Install](./install.md): download, verify the checksum, choose a folder.
- [Security model](../concepts/security-model.md): what the AI can do by default.
- [Known limitations](../help/known-limitations.md): what it does not do yet.
