---
title: "Frequently asked questions"
description: "Can Gemini or Claude control my Windows PC? Is it safe? Does it need Python? Is it from Google? Short answers about DeskUse."
faq: true
sidebar:
  label: FAQ
  order: 1
---

Short answers about letting an AI client control your Windows PC with DeskUse, each with a link to the page that has the details.

## About the project

### What is DeskUse?

DeskUse is an open-source native Rust MCP server that lets remote AI clients (such as the Gemini web & mobile app, claude.ai and ChatGPT) and local coding agents (Claude Code, Codex, Cursor) see and operate a Windows PC: screen, mouse and keyboard, shell, files, Office documents and Chrome — with no Python or Node.js runtime to install. Released under the MIT license. See [What is DeskUse?](../start/introduction.md).

### Is DeskUse made by Google?

No. DeskUse is an independent open-source project and is not affiliated with, endorsed by or sponsored by Google. The Gemini app is one of several AI clients it can connect to. See [What is DeskUse?](../start/introduction.md#what-it-is-not).

### Is DeskUse free?

DeskUse itself costs nothing: it is open-source software under the MIT license. The AI client and model you connect may have their own prices, and the built-in public HTTPS address needs a Tailscale account, whose plans are set by Tailscale. See [Remote access](../guides/remote-access.md).

### How is it different from Windows-MCP?

Both are MCP servers for computer use on Windows, but Windows-MCP is the established project and runs on Python with `uv`, while DeskUse is a native program with no runtime to install. DeskUse differs with numbered marks on screenshots and an offline OCR fallback, a built-in OAuth endpoint with a pairing code for hosted apps, and readers for Excel, Word and PDF files. Windows-MCP is ahead in maturity: far more users, a consent dialog and a listing in the MCP Registry. See [DeskUse vs Windows-MCP](../compare/windows-mcp.md).

## Connecting AI clients

### Can Gemini control my Windows PC?

Yes, through the Gemini app's custom MCP apps — Google's own built-in Gemini Computer Use is Mac-only, so DeskUse bridges Windows over MCP. Google's documentation lists eligibility as 18+, in the US, personal Google Account, Activity/History on and English, though as of December 2026 some personal accounts outside the US also see the `+ Custom` option in the Gemini web app. Gemini connects from Google's servers, so DeskUse exposes a public HTTPS address and requires a 6-digit pairing code shown on your PC. The server's full OAuth 2.1 + `/mcp` + desktop flow was verified end to end locally on Windows 11 (2026-12-07), while the hosted Gemini app itself has not been tested end to end yet. Gemini CLI and Antigravity can also start DeskUse locally over stdio. See [Use the Gemini app](../clients/gemini-app.md).

### Can Claude, Cursor or Codex control my Windows PC?

Yes: run `deskuse.exe connect` with the name of the client, and the client starts DeskUse on your PC over stdio from then on. For a client that this command does not know, you add an entry to its MCP configuration by hand. No account, tunnel or open port is needed for this. Several clients can use DeskUse side by side; only one of them at a time uses the mouse and the keyboard. The server's stdio JSON-RPC 2.0 handshake and tool listing were verified locally on Windows 11 (2026-12-07), while the entry for each third-party client follows the vendor's documented format and is marked untested until someone records a run. See the [Quick start](../start/quickstart.md) and [Connect your AI client](../clients/index.md).

### Why does my AI client see only one tool?

By default DeskUse exposes one tool, `deskuse`, and the AI picks an operation with its `action` parameter; start the server with `--full-tools` to list 41 tools instead: `deskuse` plus 40 fine-grained ones. One tool keeps the list short, and every client sees the same list. The trade-off is that allowing the tool once in your client allows every action, from a screenshot to a shell command. See [Tool reference](../reference/tools.md#one-tool-or-41).

### Do I need a tunnel?

Only if your AI client runs outside your PC, such as the Gemini app or claude.ai. A client on the same PC starts the server over stdio and needs no network. If you never use a remote client, start the server with `--tunnel none`, because the default tunnel mode `auto` can publish it to the internet, for example by switching on Funnel of an installed Tailscale client. See [Remote access](../guides/remote-access.md#when-you-need-this).

### Do I need a Tailscale account?

Only for the built-in public HTTPS address through Tailscale Funnel. Local stdio clients need no account. A Cloudflare tunnel or your own reverse proxy can provide the address instead. See [Remote access](../guides/remote-access.md) and [Cloudflare Tunnel](../guides/cloudflare-tunnel.md).

### How is it different from the computer use built into Claude or Codex?

Built-in computer use works only inside its own app, while DeskUse is one separately installed server that any MCP client can use. The built-in versions in Claude Desktop and the ChatGPT desktop app (with Codex) are first-party, need no setup, ask before using each app and come with vendor support. DeskUse adds a remote endpoint for hosted apps, shell, file and document actions in the same tool, and a policy file you can read, but you install, secure and update it yourself. Gemini's own computer use in the Gemini app is for Mac apps only. See [Built-in computer use vs an MCP server](../compare/built-in-computer-use.md).

## Safety and privacy

### Is it safe to let an AI control my PC?

It runs real actions on your real PC with the rights of your Windows account, and approval prompts are off by default, so the risk depends on the setup you choose. A short list of destructive actions is always denied, but those rules match text patterns and are not a sandbox. Turn on strict approvals while you learn the tool, close sensitive windows, and for a real boundary run it in a VM or a separate Windows account. See the [Security model](../concepts/security-model.md).

### What does it do without asking me?

By default it runs everything except a short always-denied list without asking you, including high-risk actions such as clicking "Delete", typing into a terminal or running `Remove-Item`. Start the server with `--strict-approvals` to be asked before high-risk actions, in a Windows dialog or in the console; file writes and ordinary shell commands still never ask. Formatting a disk, writing under `C:\Windows` with the file tools and touching password managers are always denied. See [What runs without asking](../concepts/security-model.md#what-runs-without-asking).

### How do I stop it?

Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>, or choose **Stop** in the local console or **Emergency stop** in the tray menu. Every app that uses DeskUse on this desktop is stopped, and every action except a status check is refused until you press **Resume**. To interrupt it for a moment, move the mouse while it clicks or types: it lets go at once, and a pill at the top of the screen offers **Resume** and **Stop**. While another program owns the hotkey, it stops the AI only while the AI is at work, and for a minute after, so test it once. See [Staying in control](../concepts/human-control.md).

### What happens when I touch the mouse while the AI works?

The AI lets go of the mouse and the keyboard, and you are in control. If you then do nothing for 10 seconds, control goes back to the AI, and the model is told to look at the screen again first; the pill at the top of the screen counts the seconds down. If you interrupt a second time soon after that, the AI waits until you press **Resume**. The time can be changed, or turned off, with `control_guard.resume_after_idle_sec`. What the AI does in the background goes on while you use the mouse. See [Human yield](../concepts/human-control.md#human-yield).

### Can I go on working while the AI uses my PC?

Yes, if the AI works in the background: it then uses a window behind yours, and you keep the mouse, the keyboard and the focus. Ask for it in your prompt ("in the background") and name the window, or turn on **Work in the background where it can** in the **Settings** view of the console. Some things, such as dragging and right clicks, still need the window in front. Your input does not pause the AI in the background; the emergency stop does. See [Work in the background](../guides/work-in-background.md).

### What is the second pointer on my screen?

It is a drawing that shows where the AI acts. It belongs to the live overlay, together with the lit edges of the screen, a frame around the control that is about to be used, and the pill that says what is happening. Clicks go through it, and it is not in the screenshots the AI gets or in screen recordings. You can turn each part off in `config.json`. See [The live overlay](../concepts/human-control.md#the-live-overlay).

### Can the AI look at my screen without touching anything?

Yes: turn on **Look, but do not touch** in the tray menu or in the **Settings** view of the console. The AI can then look at the screen, read files, documents and web pages, and point something out to you, but it changes nothing: no mouse, no keyboard, no windows, no programs, no commands, no files, nothing in the browser. It holds at once, for every app that uses DeskUse on this desktop, and ends commands that are still running. Without a tray icon, set `look_only` to `true` in the `control_guard` section of `config.json` and restart the apps that use DeskUse. See [Look only](../concepts/human-control.md#look-only).

### What is sent to the AI provider?

Everything the AI observes goes to your AI client and its model provider: screenshots of the screen, the names of on-screen elements, the text of windows it reads, file and document contents and shell output. Before that, the server blacks out password managers and password fields and scrubs known secret formats from text, but anything else visible on screen is sent as an image. The server keeps observations in memory only; in HTTP mode it writes one line per request to a log file, without arguments or results. See [What leaves your PC](../concepts/privacy.md).

### Can the AI see my passwords?

Yes, if a password is visible on screen somewhere the server does not mask. Password-manager windows and Windows credential prompts are blacked out in every screenshot, and password fields are blacked out in full observations and never read. The screenshot after each action masks password fields too, but a login form that appears right after the action can still show unmasked in that one image; a vault in a browser tab is not recognized by program name, and a password shown as plain text is sent like any other pixels. Close what you do not want seen, and use takeover when you type a password. See [What leaves your PC](../concepts/privacy.md#screenshots).

## Requirements

### Does it need Python, Node.js or uv?

No. DeskUse is a native Windows program with no Python, Node.js or .NET runtime to install. The built-in public HTTPS address uses a second bundled program, `deskuse-tsfunnel.exe`, and shell actions use the PowerShell and cmd that come with Windows. See [Install](../start/install.md#requirements).

### Does it work on Windows 10?

Windows 10 has not been tested. DeskUse is developed on Windows 11, and the program does not check the Windows version, so it may start on Windows 10. If you try it, please report the result. See [Install](../start/install.md#requirements).

### Does it need administrator rights?

No. It runs as a normal user, and autostart writes only your user's registry key. Running it as administrator is not recommended, because everything the AI starts then runs as administrator too; `deskuse.exe doctor` shows `elevated_admin`. See [Install](../start/install.md#requirements).

### Why does Windows show a warning when I run it?

The binaries are not code-signed yet, so SmartScreen shows "Windows protected your PC" for a program it does not know. Verify the download against `SHA256SUMS`, then choose "More info" and "Run anyway". Smart App Control, where it is on, may block the program outright. See ["Windows protected your PC"](./smartscreen.md).

### Does it work while the screen is locked?

No. Screen capture needs an unlocked, interactive desktop, so on a locked screen observations fail with `Windows gave no picture of the screen (…)`. Keep the PC on, signed in and unlocked while the AI works, and do not minimize the window of a Remote Desktop client it works in. See [Troubleshooting](./troubleshooting.md#windows-gave-no-picture-of-the-screen-).

## Features and limits

### Can it use the Chrome I am signed in to?

Yes, with the DeskUse extension: the AI then reads, clicks and fills in forms in tabs of a "DeskUse" tab group in your everyday Chrome, without your mouse and keyboard. It is off until you install it, because the AI can then act on the sites you are signed in to. See [the Chrome extension](../guides/chrome-extension.md). Without the extension, the AI can operate any Chrome window through screenshots, mouse and keyboard. A third way, a Chrome that you start with a remote-debugging port, needs a separate profile and can only list tabs, open addresses and read page text. See [Chrome through the debugging port](../guides/chrome-cdp.md).

### Can it edit my Excel and Word files?

It reads Excel, Word, PDF and CSV files and creates new `.xlsx` and `.docx` files, but it does not edit existing documents; writing to the name of an existing file replaces that file without asking. PDF reading is text extraction only, with no OCR for scanned pages. To change an existing document, the AI can work in the real Excel or Word window instead. See [Work with Excel, Word, PDF and CSV files](../guides/office-documents.md).

### Can it repeat a task without working it out again?

Yes, as long as the steps are the same: the AI can keep a sequence of steps under a name and run it again in one call, with other values such as another month. Ask it to "keep these steps as a recipe". You can also run it yourself, without an AI, in the **Recipes** view of the console. It finds the controls by name, so a recipe stops working when the program changes its labels. See [Recipes](../guides/recipes.md).

### Which languages does it support?

You can talk to your AI client in any language it supports; the server's own messages to the model are in English. The console, tray menu and approval dialog are in English, Simplified Chinese or Japanese: the server follows the Windows display language, falls back to English for any other language (including Traditional Chinese), and `--lang`, the `DESKUSE_LANG` variable or `deskuse.exe config --language <tag>` choose one. The web pages also have a language switcher. Windows OCR reads only the languages installed for your Windows user, and the default policy's risk keywords cover English, Japanese and Chinese; a `policy.yaml` created by an earlier version keeps its old lists. See [Policy reference: languages](../reference/policy.md#languages).

### Can it run inside a sandbox or virtual machine?

Yes: install and run the whole server inside a virtual machine or under a separate Windows account, and connect your AI client to that copy; that is the way to get a real boundary. The built-in isolation modes do not give you one: the `vdesktop` mode acts on your normal desktop, and the `sandbox` and `hyperv` modes send only GUI actions to a guest agent you set up yourself, while shell and file actions stay on the host. See [Run it in a VM or a separate Windows account](../guides/run-in-a-vm.md) and [Isolation modes](../concepts/isolation-modes.md).

## More help

If your question is not here, see [Troubleshooting](./troubleshooting.md), [Known limitations](./known-limitations.md) or [Get help and report problems](./support.md). All help pages: [Help overview](./index.md).
