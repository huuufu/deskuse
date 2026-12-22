---
title: "What is computer use on Windows?"
description: Computer use means an AI model operates a PC through screenshots, mouse and keyboard. How it works on Windows and how it differs from RPA and Playwright.
sidebar:
  label: What is computer use?
  order: 10
---

Computer use is when an AI model operates a computer the way a person does: it looks at the screen, decides what to do next, and clicks, types or presses keys, one step at a time, until the task is done.

The model does not need an API for the application it works in. It works through the same interface a person uses. On Windows that means real desktop apps such as Excel, Settings, an installer or a line-of-business program, with the mouse and keyboard of a real Windows session.

## The loop: observe, decide, act, check

Every computer-use system runs the same four-step loop.

1. **Observe.** Something captures the current state of the screen: a screenshot, a list of the controls on screen, or both.
2. **Decide.** The model reads that observation together with the task and picks one action, for example "click the Save button" or "type the file name".
3. **Act.** Something on the PC carries out the action: a mouse click, keystrokes, a scroll.
4. **Check.** The loop observes again to see whether the action worked, and the model decides the next step. Many tools return a new screenshot with the action, so that observing and checking are one step. The picture has to be taken at the right moment: too early, and the menu that was opened is not in it yet.

Three parts take part in that loop, and they often come from different vendors:

| Part | What it does | Examples |
|---|---|---|
| The model | Reads the observation and chooses the next action | Claude, GPT, Gemini |
| The AI client | Runs the loop: sends observations to the model, passes its chosen actions on | Claude Desktop, Claude Code, Cursor, Codex, the Gemini app |
| The tool on the PC | Captures the screen and carries out the actions on the machine | a built-in feature of the AI app, or a separate program such as an MCP server |

The screenshots and screen text in the observation go to the model provider. Whatever is visible on the screen while the loop runs can leave the PC.

## How an AI can see a Windows screen

There are three common ways to turn a Windows screen into something a model can act on. Most tools combine them.

| Source | What the model gets | Good at | Limits |
|---|---|---|---|
| **Pixels** (a screenshot) | An image of the screen | Anything visible, including canvases, games and remote-desktop windows | The model has to work out where things are; coordinates can miss; the image can contain private data |
| **The UI Automation tree** | A list of controls with names, types and positions, read from [Windows UI Automation](https://learn.microsoft.com/en-us/windows/win32/winauto/entry-uiauto-win32), the accessibility API that screen readers use | Exact names of buttons and fields; actions on a control without moving the mouse | Apps that do not expose UI Automation (some games, custom-drawn or remote UIs) return few or no controls |
| **OCR** (text recognition) | Text lines and their positions, read from the pixels | Apps with no accessibility data | Text, not controls; only the languages the OCR engine has installed |

**Numbered marks** connect the image and the list. The tool draws a small number on each control in the screenshot and returns the same numbers in the list. The model can then say "click 7" instead of guessing pixel coordinates. The technique is known as Set-of-Mark prompting ([Yang et al., 2023](https://arxiv.org/abs/2310.11441)).

**Names** save the look altogether. When the model knows what a control says, it can ask for "the Save button", and the tool finds it in the UI Automation tree or in the text on the screen. That takes one step instead of two: no picture has to be read before the click. It works only for things that have a name, and the tool has to say so when several have the same one.

Acting works in two ways on Windows. **Real input** moves the actual pointer and sends keystrokes, exactly as if you used the mouse and keyboard. **UI Automation patterns** ask the control itself to act ("invoke this button", "set this field's value"), which does not move your pointer but works only on controls that support it. A tool that uses only the second way, and the messages that Windows makes of input, can work in a window behind yours while you go on with your own.

## Computer use, RPA, browser automation and APIs

Computer use is one of several ways to automate work on a PC. They solve different problems.

| Approach | How steps are decided | Works with | Use it when |
|---|---|---|---|
| **An application's API or command line** | A program calls documented functions | Only what the vendor exposes | An API or CLI covers the task. It is the most predictable option. |
| **Browser automation** (for example [Playwright](https://playwright.dev/)) | A script or an agent drives a browser from the inside | Web pages only | The whole task happens in a browser. |
| **RPA** (robotic process automation) | A person records or writes the steps in advance | Desktop and web apps | The steps are the same every time and must run unattended. |
| **Computer use** | A model chooses each step while it looks at the screen | Any app a person can operate | The task changes from run to run, or no API exists. Expect it to be slower and less predictable than a script. |

The main difference from RPA is who decides. An RPA bot follows a fixed script and breaks when the screen changes. A computer-use model decides each step from what it sees. That makes it more flexible and also less predictable: the model can misread the screen or follow instructions that appear on it.

## Who offers computer use on Windows

There are four kinds of computer-use offerings that work on Windows today. Facts about other vendors were last checked on 2026-12-03; follow the links for their current terms.

### Built into an AI app

- **Claude Desktop.** Anthropic's help page says computer use is available in the Claude Desktop app for macOS and Windows, in Cowork and Claude Code, on the Pro, Max and Ultra plans; on Team and Enterprise plans it is in beta and off until an owner turns it on. Claude asks permission per application. ([Anthropic help](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer))
- **ChatGPT desktop app (Codex).** OpenAI's page says Computer Use is available in the ChatGPT desktop app on macOS and Windows, in supported regions, when you use ChatGPT Work or Codex in the app. On Windows it runs on the active desktop and takes over the pointer and keyboard while it works. ([OpenAI docs](https://learn.chatgpt.com/docs/computer-use))
- **Gemini app.** Google's release note of 2026-11-19 introduces computer use in the Gemini app **for Mac**. No Windows version has been announced in the release notes. ([Gemini release notes](https://gemini.google/release-notes/))

These are first-party and need no setup beyond turning them on. Each works only inside its own app. [Built-in computer use vs an MCP server](../compare/built-in-computer-use.md) compares them in detail.

### A computer-use tool in a model API

Anthropic's [computer use tool](https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool) and Google's [Gemini API Computer Use](https://aistudio.google.com/docs/computer-use) let developers build their own agents. The model returns actions; your application runs the loop, takes the screenshots and carries out the actions in an environment you control. Anthropic recommends a dedicated virtual machine or container with minimal privileges.

### MCP servers

An MCP server is a separate program that gives AI clients tools. MCP is the [Model Context Protocol](https://modelcontextprotocol.io/), the protocol AI clients use to call tools. A computer-use MCP server provides the "tool on the PC" part of the loop, and any MCP client can use it: coding agents such as Claude Code, Cursor and Codex, and some hosted apps.

| Project | Platforms | Comparison |
|---|---|---|
| [Windows-MCP](https://github.com/CursorTouch/Windows-MCP) | Windows 10 and 11 | [DeskUse vs Windows-MCP](../compare/windows-mcp.md) |
| DeskUse (this project) | Windows | the rest of this site |
| [clawdcursor](https://github.com/AmrDab/clawdcursor), [agent-desktop](https://github.com/vercel-labs/agent-desktop), [Cua Driver](https://github.com/trycua/cua) | Windows, macOS and Linux | [Cross-platform tools](../compare/cross-platform-tools.md) |

There are many more small projects. [Comparisons](../compare/index.md) has a dated feature table.

### Agents with their own computer

Some projects give the agent a separate virtual machine or container to work in, instead of your own desktop. Anthropic's [reference implementation](https://github.com/anthropics/claude-quickstarts/tree/main/computer-use-demo) runs a Linux desktop in Docker. This is the safest arrangement, because mistakes stay inside the virtual machine, but the agent cannot see the apps and files on your real PC unless you put them there.

## Where an MCP server fits

An MCP server separates the tool from the AI client. That has consequences in both directions.

- **One tool, several clients.** The same server works with every MCP client you use, and you can switch models without changing how the PC is controlled.
- **More than the screen.** A server can offer a shell, file tools or document readers next to the mouse and keyboard, so the model does not have to click through a GUI for every step.
- **Remote use is possible.** A server that speaks MCP over HTTPS can be reached by AI apps that run in the vendor's cloud, not only by programs on the same PC.
- **You are responsible for it.** You install it, keep it updated and decide what it may do. A built-in feature is maintained, supported and secured by the vendor of the AI app.

DeskUse is one such server for Windows. It combines a UI Automation list of the foreground or target window (up to 120 elements), a screenshot with numbered marks, and the offline OCR built into Windows for apps with few UI Automation elements. A control can also be named by what it says, without an observation before it, and every action returns a screenshot that is taken when the screen has come to rest. For clicks on a control and for typing into one, it tries UI Automation patterns first and falls back to real input; coordinate clicks, shortcuts and drags use real input, unless the AI [works in the background](../guides/work-in-background.md). While it works, it draws on the screen what it is doing, and it lets go when you touch the mouse during an action. Its limits are part of the description: OCR recognizes only the languages installed for your Windows user, the screen must be unlocked, and approval prompts for high-risk actions are off by default. [How DeskUse works](./how-it-works.md) and [How it sees the screen](./observation.md) explain the details.

## The risks in one paragraph

A computer-use agent acts with your account's rights on your real desktop. It can click the wrong button, delete or send something, or follow instructions it reads in a web page or document (prompt injection). Anything visible on the screen can be sent to the model provider as an image. Vendors and projects add safeguards (permission prompts, blocked apps, stop keys, rules that deny some actions), and none of them is a sandbox. Run computer use on a machine or account you can afford to experiment with, close what you do not want the model to see, and stay nearby while it works. For DeskUse specifically, read the [security model](./security-model.md), the [threat model](./threat-model.md) and [how to run it in a VM](../guides/run-in-a-vm.md).

## Related pages

- [Quick start](../start/quickstart.md): connect an AI client to DeskUse on your PC.
- [Comparisons](../compare/index.md): DeskUse next to other computer-use tools.
- [Use the Gemini app to control your Windows PC](../clients/gemini-app.md): the remote setup and who can use it.
