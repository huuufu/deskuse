---
title: "Turn on approval prompts (strict approvals)"
description: By default DeskUse runs high-risk actions without asking. Turn on strict approvals to confirm each one in a dialog or in the console.
sidebar:
  label: Strict approvals
  order: 20
---

To be asked before high-risk actions run, start the server with `deskuse.exe serve --strict-approvals` or set `"autonomous_mode": false` in `config.json`; by default approvals are off and those actions run without asking.

## The default: no prompts

A new `config.json` has `"autonomous_mode": true`. In this mode every L3 (high-risk) decision of the policy is carried out at once, with no dialog and no console card. Only the L4 rules, which deny an action outright, stop anything. A `config.json` from an older version that has no `autonomous_mode` key is also treated as `true`, and the server logs a warning about it.

The `Approvals` line of the startup banner and **Approvals** in the **Diagnostics** view of the local console (**On** or **Off**) show the mode the running server uses. `deskuse.exe doctor` prints only the `autonomous_mode` value stored in `config.json`, so it still says `true` for a server started with the `--strict-approvals` flag.

## Turn approvals on

**For one run:**

```powershell
& "C:\Tools\deskuse\deskuse.exe" serve --strict-approvals
```

**Permanently:** turn on **Ask before risky actions** in the **Settings** view of the console and restart the server. Or stop the server, open `config.json` in the data folder (`%LOCALAPPDATA%\DeskUse\config.json` by default) and set the top-level key:

```json
{
  "autonomous_mode": false
}
```

Keep the other keys in the file as they are; the example shows only the key to change. `config.json` is read once at start, so restart the server after editing it. The `.vbs` and `.bat` launchers and autostart do not pass `--strict-approvals`; use the `config.json` setting if you start the server that way.

:::note[Where the question appears]
A server that you start yourself (HTTP mode) asks in a Windows dialog and in the console. A server that an app starts with `serve --stdio` has no console and asks in the Windows dialog; add `--strict-approvals` after `--stdio` in the configuration of the app, or use the `config.json` setting. With `--no-native-dialog` the dialog is left out: over stdio there is then no place to answer, and every high-risk action fails with `APPROVAL_TIMEOUT` after 60 seconds. The status pill at the top of the screen says that an approval is waiting, but it has no buttons for it.
:::

## What asks you

With strict approvals on, these actions wait for you. The full list of rules is in the [policy reference](../reference/policy.md#decisions-by-action).

- Clicking or typing inside a terminal or admin tool: Command Prompt, PowerShell, Windows Terminal, Registry Editor, MMC, Task Manager. Dragging into or out of one.
- Clicking a control whose name or automation ID matches a risk keyword in English, Japanese or Chinese, such as Pay, Checkout, Transfer, Delete, Uninstall, Send, Publish, Approve, or a short name that starts with Buy, Donate, Submit, Post, Remove, Discard or Install. The short-name words are in the `policy.yaml` of new installations only: a file written by an older version keeps its old list ([customize the policy](./customize-policy.md#add-risk-keywords-in-your-language)).
- Pressing Enter or Space (alone or in any key combination, on the desktop and in Chrome) while such a control has the keyboard focus, typing a line break or `press_enter` into a field whose name matches, or a `type` call aimed at such a button. Space in a text field only types a space and does not ask. When the server cannot find out which control has the focus, Enter and Space ask too. In a window [in the background](./work-in-background.md) that is always so. In `sandbox` and `hyperv` mode Enter and Space are not rated this way.
- Pressing Enter (or Ctrl+Enter, Alt+S) to send in a chat or mail app, recognized by its program name. A line break inside typed text is not covered by this rule.
- The hotkeys Alt+F4, Shift+Delete, Win+R, Win+X, Ctrl+Alt+Delete and Ctrl+Shift+Escape, whatever the model calls the keys (`del` or `delete`, `super` or `win`) and in whatever order it names them. Such a hotkey is pressed only once per call, also when approvals are off: a `repeat` above 1 fails with `INVALID_PARAMS`.
- Closing any window. Moving, resizing and arranging windows does not ask.
- Starting an app that is not on the allow-list, a script interpreter with a command, a script, installer or shortcut file, a loopback address, or an allow-listed app with risky arguments. Navigating Chrome to a loopback address with `browser_navigate`.
- Shell commands that delete, move or overwrite files (also through the .NET file API, `robocopy /MIR`, Python or Node delete calls, `git clean`), change the registry or services, stop processes, change firewall or file permissions, uninstall software, force-push or hard-reset a git repository, pipe a download into a shell, or use `Invoke-Expression`.
- Shell commands that send keyboard or mouse input or drive other windows (`SendKeys`, `SendInput`, `user32`, `WScript.Shell`, UI Automation, GUI automation libraries, `wscript`, `cscript`, `mshta`). These ask every time, with no "allow similar".
- Changing the configuration that tells an AI client which programs to start, for example `.claude.json`, `mcp.json` or the `config.toml` of Codex: with the file tools, or with a command such as `claude mcp add`. The prompt shows what is written. These ask every time, with no "allow similar".
- Changing the isolation mode with `switch_mode`, every time, with no "allow similar".

## What still runs without asking

Strict approvals add a prompt to the L3 list only. Everything rated L0 to L2 still runs without asking, including actions that change your data:

- **Putting files on the clipboard.** The AI can copy files (`clipboard` with `paths`) and paste them into a chat or a mail. The step that sends them asks, if it is one that the lists above cover.
- **Writing files.** `fs_write`, `fs_edit` and the Excel and Word writers create, overwrite and edit files anywhere outside the protected system folders (L2). Only the configuration of an AI client asks.
- **Shell commands not on the list.** Running a script (`powershell -File cleanup.ps1`, `python cleanup.py`), downloading a file (`Invoke-WebRequest`), copying over files (`Copy-Item`), `git push` without `--force`. A script the AI writes with `fs_write` and then runs is two L2 actions.
- **Clicks without a matching name.** "Confirm", "OK", "Yes", "Next", a longer text that only contains a word such as "submit" in the middle, and controls without a UI Automation name do not match the keyword list. With a `policy.yaml` from an older version, "Submit", "Buy" (without "now"), "Remove" and "Install" do not match either. The keywords exist in English, Japanese and Chinese only, so a button labeled in another language never matches.
- **What Enter does around the focused control.** Enter and Space are rated by the control that has the keyboard focus, not by what the key does in the page or dialog around it: Enter in a text field can submit a default button whose label is not looked at. Access keys, and controls that UI Automation does not describe, are not rated.
- **Chat and mail in a browser.** The send rule checks the program name, so webmail and web chat in Chrome or Edge are never matched.

If you need a stricter boundary than this, run the server in a VM or a separate Windows account: [run it in a VM](./run-in-a-vm.md).

## How you answer

The question is a sentence in the language of the dialog or the page, for example "Click “Delete”" or "Run a PowerShell command in C:\Projects", with the reason why DeskUse asks. A command, a script or a list of files follows word by word. The question also says:

- in which folder and in which shell a command runs;
- which running command gets the input of `shell_input`;
- which button Enter or Space would press, and how often a hotkey is pressed;
- which field a text goes into, and whether Enter is pressed after it;
- which keys are held during a click;
- what a control is called now, if DeskUse asks because of that name and the AI saw another one.

A question about [your own Chrome](./chrome-extension.md) says the same: the button or field in the page, which mouse button and how many clicks, the keys that are held and how often a key is pressed. For a click into an embedded page that DeskUse cannot look into, it gives the address of that page.

Characters that cannot be seen are made visible: a NUL as a sign, others with their number, such as `<U+202E>`, which can turn a file name around.

The console card, in the **Approvals** view, and the Windows dialog show the same question, the window it is about, the reason text written by the model and the time that is left (for example **Denied in 45 s**). **Details** has the name of the rule, and in the console also the name of the tool and the summary as the server wrote it. For an action on the desktop the console also marks the place the AI wants to use on the last picture the AI took. When several requests wait, the card shows one of them and the others are listed next to it.

A shell command is shown whole up to 6,000 characters (also the pending input line of `shell_input` and the arguments of `launch_app`). The console card wraps it and scrolls when it is long. A longer command is shown with its first 4,000 and last 1,500 characters and a line that says how many are left out. The dialog cannot scroll: it shows up to 900 characters, else the first 600 and the last 250 with a note. In HTTP mode the console shows the whole text; over stdio, deny and ask the AI for it if you want to read it first. Where there are two places to answer, the first answer wins.

| Where | Choices | Notes |
| --- | --- | --- |
| Windows dialog | **Allow once**; **Deny**. Enter, Esc and closing the dialog deny, too | Always on top, with a bar for the time left. It closes by itself when the question was answered in the console, when the client took the call back, and when the time is up. Not shown with `--no-native-dialog`. An **Allow once** given while the server is sending mouse or keyboard input, or within 1.5 seconds after it with no physical input from you in between, counts as **Deny**. |
| Local console card | **Allow once**; **Allow similar for 10 min** (only for actions that can get a grant); **Deny** | The console must be open in a browser on the same PC. For 0.8 seconds after a card appears or goes away, **Allow once** and **Allow similar for 10 min** do not react and are dimmed; **Deny** always works. When you answer a card, the keyboard focus moves to the text of the next request, never to a button. An approval given while the server is sending mouse or keyboard input, or within 1.5 seconds after it with no physical input from you in between, is refused and the request goes on waiting: press again. With a denial you can tell the AI why. |

- No answer within 60 seconds (`default_approval_timeout_sec` in `policy.yaml`): the action is denied with `APPROVAL_TIMEOUT`.
- Deny: the model receives `APPROVAL_DENIED`.
- An emergency stop or a pause (**Pause** in the console, **Pause AI** in the tray, or the AI asking for your help) denies every open prompt at once with `APPROVAL_DENIED`; the dialog closes. Turning on **Look, but do not touch** ends them too, with `LOOK_ONLY`. A pause because you used the mouse or keyboard does not end prompts.
- When the client takes the call back while you decide, the card and the dialog go away.
- While a question about the mouse, the keyboard, a window or the clipboard is open, other apps that use DeskUse on this desktop wait with theirs, unless it is about something in the background. After 45 seconds their call fails with `TIMEOUT`.
- After an approval, the server checks again for an emergency stop or takeover, and looks at the target again. If another control or window is there now, nothing is done, and the call ends with `STALE_ELEMENT`. In Chrome, the extension compares the element right before it acts, with the same result.

### "Allow similar for 10 minutes"

**Allow similar for 10 min** in the console stores a grant for `session_grant_ttl_sec` (600 seconds). During that time, L3 actions with the same scope run without a prompt. Scopes are broader than the single action you saw:

- Approving one high-risk shell command allows later shell commands that contain the same high-risk commands, with **any arguments**, for 10 minutes: allowing similar for `Remove-Item` on one folder lets `Remove-Item` on any other path run without asking, but not `reg delete` or `taskkill`.
- Approving a click on a control named "Delete" allows clicks on any control named "Delete", and Enter or Space on it, in any program. The scope is the name only: a grant given on a control without a name covers every control without a name that matches a keyword.
- Approving typing in PowerShell allows all typing in PowerShell.

Some actions never get a grant, and their card has no "allow similar" button: a script interpreter (`cmd`, `powershell`, `python` and others) or a script, installer or shortcut file, with or without arguments; an app outside the allow-list started with arguments; an allow-listed app started with executable, script or loopback-URL arguments, or `explorer` with any argument; opening a loopback address with `launch_app` or `browser_navigate`, or a host name that resolves to a loopback address with `browser_navigate`; a shell command that sends input or drives other windows; a shell command longer than 6,000 characters; a change of isolation mode or of the configuration of an AI client; and Enter or Space when the focused control cannot be determined. An app outside the allow-list started without arguments gets a grant for that program name only. Grants are kept in memory until they expire, the server exits, or the AI is stopped: an emergency stop, **Pause** in the console, **Pause AI** in the tray, the AI asking for your help (`request_human`), or turning on **Look, but do not touch** ends every grant, and resuming does not bring them back. You can end them earlier yourself: **Allowed for now** in the console's **Approvals** view lists them, each with **Ask again**. The full list of scopes is in the [policy reference](../reference/policy.md#session-grants-strict-approvals).

## Limits

- **No "allow similar" over stdio.** A server that an app started has no console, and the dialog allows one action at a time. Later tool calls of that app wait until you have answered or the time is up ([stdio limits](../clients/index.md#limits-of-stdio-mode)).
- **Not a boundary against the model.** With the shell tools enabled, strict approvals are still not a containment boundary. Shell commands that send input are recognized by their text, so a renamed copy of a program, a script file or a call assembled at run time is not recognized, and a program the model starts can still answer an approval prompt or operate a protected window. Strict approvals guard against mistakes and against a model that follows your instructions. When they must hold against a model that works against you, run the server in a VM ([run it in a VM](./run-in-a-vm.md)); turning the shell tools off (`"enable_shell": false` under `system_tools` in `config.json`) removes only the shell tools.
- **The reason text comes from the model.** It describes what the model says it is doing, which may be wrong or written by a prompt injection. Read the question and the target window, not only the reason.
- **What the question leaves out.** For typing, it gives the number of characters, the field and whether Enter is pressed at the end, but not the text; a line break inside the text also presses Enter and is not shown. For a drag, it gives the two ends, but not the points in between or the keys that are held. A shell command longer than 6,000 characters is shown with its beginning and end only, and the dialog shows at most 900 characters: answer long commands in the console. **Allow similar for 10 min** given on a shell command also covers the same command with other arguments.
- **The dialog has no picture.** Only the console card marks the target on a picture. It is the last one the AI took, so the screen may have changed since.
- **The dialog can only allow once.** It has only **Allow once** and **Deny**. To allow similar actions for 10 minutes, answer in the console, which offers that button only for actions that can get a grant.
- **Not a sandbox.** Strict approvals ask about a list of known risky actions. They do not limit what an approved program does after it starts.

## When to use it

If you are deciding whether it is safe to let an AI agent control your PC, human approval for high-risk actions is the first setting to turn on. Use it:

- While you learn how your model and client behave on your PC.
- For runs you will not watch: L3 actions then fail after 60 seconds instead of running.
- With hosted clients that act on content from the web, where prompt injection is more likely.

For what runs in each mode at a glance, see the [defaults table](../concepts/security-model.md#what-runs-without-asking). For stopping the AI at once, see [staying in control](../concepts/human-control.md). Other guides: [How-to guides](./index.md).
