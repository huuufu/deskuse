---
title: "Built-in computer use (Claude, Codex, Gemini) vs an MCP server"
description: Claude Desktop and the ChatGPT desktop app have computer use on Windows; Gemini's is for Mac. When a client-neutral MCP server such as DeskUse fits.
sidebar:
  label: vs built-in computer use
  order: 20
---

Claude Desktop and OpenAI's ChatGPT desktop app (with Codex) have computer use built in on Windows, and the Gemini app has it only on Mac; an MCP server such as DeskUse is a separate program that gives computer use on Windows to any MCP client, at the cost of setting it up and securing it yourself.

:::note[Status of this comparison]
**Last checked: 2026-12-03.** Vendor facts come from each vendor's own page, linked in the table. Plans, regions and names change often; the vendor page is always the authority. DeskUse facts come from its source code.
:::

## What each vendor ships today

| | Claude Desktop | ChatGPT desktop app (Codex) | Gemini app |
|---|---|---|---|
| Platforms | macOS and Windows | macOS and Windows | Mac only |
| Who can use it | Pro, Max and Ultra plans, in Cowork and Claude Code. Team and Enterprise: beta, off until an owner turns it on | "ChatGPT Work and Codex", in supported regions; workspace admins can restrict it | Google AI Plus, Pro and Ultra subscribers in the US, 18+, personal Google accounts, English |
| Permissions | Asks before accessing each application; a blocklist of apps; browsers and many investment, trading and crypto apps are view-only; in terminals and code editors it can click and scroll but not type | Asks before using an app, with an "Always allow" option; cannot automate terminal apps or ChatGPT itself | You choose which apps it can use; pauses for logins and payments and may ask before sensitive actions |
| How it uses the screen | Directly on your desktop. The page states: "Computer use has no sandbox between Claude and your applications." | On Windows it runs on the active desktop and cannot work in the background; expect it to move the pointer and take over the foreground | Works in its own separate window, so you can keep using your screen |
| Other safeguards named | Scans for signs of prompt injection; you can stop it at any point | You can stop the task or take over at any time | Stop in one click |
| Source | [Anthropic help](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer) | [OpenAI docs](https://learn.chatgpt.com/docs/computer-use) | [Gemini release notes, 2026-11-19](https://gemini.google/release-notes/) |

OpenAI's page now describes the feature as Computer Use in the ChatGPT desktop app, available "with ChatGPT Work and Codex". The page does not name a minimum Windows version.

### Gemini computer use on Windows

There is no Gemini computer use for Windows as of 2026-12-03. Google's release note of 2026-11-19 introduces it in the Gemini app for Mac, and the release notes announce nothing for the Windows desktop app. A press report on 2026-09-24 ([Android Authority](https://www.androidauthority.com/gemini-tasks-mode-desktop-leak-3715259/)) described Google testing a Tasks mode and computer-use settings in "the Gemini desktop app"; it did not say which platform, and it is not an announcement.

What exists on Windows today is the Gemini app's **custom apps**: you can add your own MCP server by its HTTPS address, and Gemini then calls that server's tools. DeskUse can be such a server. Google limits custom apps to some accounts; the [Gemini app page](../clients/gemini-app.md) has the conditions and the setup.

### Computer use in model APIs

Anthropic's [computer use tool](https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool) and Google's [Gemini API Computer Use](https://aistudio.google.com/docs/computer-use) are for developers. The model proposes actions; your own application takes the screenshots, carries out the clicks and runs the loop. That is a third option next to built-in features and MCP servers: you write the "tool on the PC" part yourself.

## What the built-in versions do better

- **First-party and supported.** The vendor builds, secures and supports it. You install nothing extra and run no unsigned program.
- **Per-app permission.** Claude and ChatGPT ask before they use each application, and Claude lets you block apps. DeskUse has no per-app prompt: by default it acts in any window except sensitive ones (password managers, credential prompts), and high-risk actions run without asking unless you start it with `--strict-approvals`.
- **Terminals.** Claude cannot type into terminals and ChatGPT cannot automate terminal apps. With DeskUse in its default mode, typing into a terminal window and running shell commands both happen without asking, apart from a list of destructive commands that is always denied.
- **Prompt-injection checks.** Anthropic says it scans for signs of prompt injection. DeskUse only marks screen text as untrusted content for the model; nothing enforces that the model treats it as data.
- **Working beside you.** Gemini's Mac feature works in its own window. Claude on macOS 15 or later can work in background windows. On Windows, OpenAI's feature takes over the foreground. DeskUse shares your mouse and keyboard whenever it sends real input. On request it [works in a window behind yours](../guides/work-in-background.md) without them, but drags, right clicks and some menus need the front.

## What an MCP server adds

- **One program for several clients.** The same DeskUse install works with Claude Code, Cursor, Codex, VS Code, Gemini CLI, Antigravity, Cline and other MCP clients. You can change AI clients without changing how the PC is controlled. None of these setups has been tested end to end yet; each follows the vendor's documentation.
- **A remote endpoint.** Hosted apps that accept custom MCP servers (the Gemini app's custom apps, claude.ai's custom connectors) can reach your PC over HTTPS. DeskUse bundles a way to get a public address through Tailscale Funnel (a Tailscale account is needed) and protects new clients with OAuth and a pairing code. Neither hosted flow has been tested end to end yet, and the Gemini app limits who can add custom apps.
- **More than the GUI in one tool.** Shell sessions, file tools, Excel, Word, PDF and CSV reading, and creating new `.xlsx` and `.docx` files sit next to the mouse and keyboard, so the model does not have to click through a GUI for every step.
- **Rules you can read and change.** The policy is a file on your PC. You can see which actions are rated high risk, add your own words and apps, and see which rules are always on. The rules are text patterns, not a sandbox.
- **Source you can read.** The whole server is open source under the MIT license.

The costs are real. You install it, keep it updated and decide its settings. The binary is not code-signed. Approval prompts are off by default. Read the [security model](../concepts/security-model.md) before you connect it to anything.

## Which to use

Use the built-in computer use of your AI app if:

- you only use that one app, and it supports computer use on your platform and plan;
- you want the vendor's per-app permission prompts and support;
- you do not want to run or maintain a separate program.

Use an MCP server such as DeskUse if:

- you use several AI clients, or one that has no built-in computer use on Windows (Cursor, VS Code, Gemini CLI, Cline, the Gemini app);
- you want a hosted app to reach your Windows PC over HTTPS;
- you want shell, files and documents in the same tool as the screen;
- you want to read and change the rules that decide what runs without asking.

The two can live side by side. If you run both on the same desktop, run one task at a time: both move the same mouse and type into the same windows.

## Related pages

- [All comparisons](./index.md)
- [DeskUse vs Windows-MCP](./windows-mcp.md)
- [What is computer use on Windows?](../concepts/computer-use.md)
- [Connect your AI client](../clients/index.md)
