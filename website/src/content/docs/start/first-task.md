---
title: "Your first tasks: observe, click, type, run"
description: "A guided first session with DeskUse: take an observation, click a numbered element, type text, run a command, and stop the AI at any time."
sidebar:
  label: Your first tasks
  order: 40
---

To use DeskUse, you ask your AI client in plain language; the model then calls the `deskuse` tool to observe the screen, act on numbered elements, type, run commands, and you can stop it at any time with <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>.

This page assumes a client is already connected (see the [quick start](./quickstart.md)). The JSON blocks show the tool calls the model sends, so you can recognize them in your client's tool log. You do not type them yourself.

:::caution[Approvals are off by default]
High-risk actions, such as clicking a "Delete" or "Send" button, closing a window or running `Remove-Item`, run without asking you. Practise on harmless windows such as Notepad. To confirm such actions first, see [Strict approvals](../guides/strict-approvals.md) (HTTP mode only).
:::

## Observe

Ask:

```text wrap
Look at the screen and tell me which windows are open. Do not click anything.
```

The model calls `deskuse` with `action` set to `observe` (or `list_windows` for a list of window titles):

```json
{ "action": "observe" }
```

An observation contains:

- **A screenshot** of the first monitor by default. With `target_window`, the server first brings that window to the front. With a window handle (`hwnd`), or a window the model locked with `window_control`, it captures just that window. Every element found has a colored box and a number.
- **A list of numbered elements**: buttons, fields, list items, links and other controls read from Windows UI Automation, each with its number, type, name and position. When UI Automation finds fewer than 8 elements, Windows OCR adds lines of text as extra elements.
- **An `observation_id`** that names this screenshot.

UI Automation reads the window in front (or the target window), up to 120 elements. Password-manager windows and password fields are blacked out before the image leaves the server.

## Act on a number

Ask:

```text wrap
Open the File menu in Notepad.
```

The model picks the number of the "File" menu item from the observation and clicks it:

```json
{ "action": "click", "element_id": 3, "target_window": "Notepad", "observation_id": "<id from the observation>" }
```

- `target_window` is part of a window title or process name. The server brings that window to the front and checks it is there before it clicks. If several windows match, it answers `AMBIGUOUS`; if it cannot bring the window forward, `FOCUS_FAILED`.
- The server first tries to click through UI Automation, which does not move your mouse pointer. If that is not possible, it moves the real pointer.
- After the click, the result includes a fresh screenshot and a new `observation_id`.

### Why the server may answer `STALE_ELEMENT`

A number belongs to one observation. Before it acts, the server checks that the element is still what the model saw. It refuses with `STALE_ELEMENT` when:

- the observation is more than 60 seconds old;
- a different window now sits at that spot;
- the element's name has changed, or it has become a password field;
- the live check of the element fails.

This is intended: the model should observe again and pick the new number.

## Type and press keys

Ask:

```text wrap
Open Notepad and type "First line", then press Enter and type "Second line".
```

```json
{ "action": "launch_app", "target": "notepad" }
```

```json
{ "action": "type", "text": "First line", "press_enter": true, "target_window": "Notepad" }
```

- `text` can be any Unicode text.
- `press_enter` presses Enter after the text.
- Shortcuts use `hotkey`, for example `{ "action": "hotkey", "keys": ["ctrl", "a"], "target_window": "Notepad" }`.
- Without a target window, the server refuses to type into the browser tab that shows an AI chat (Gemini, AI Studio, Claude, ChatGPT), so text does not land in your own chat by mistake.

## Skip the GUI when you can

Clicking through dialogs takes many steps, and each one can go wrong. For files, documents and commands, the model can call direct actions instead:

| Task | Action | Example |
|---|---|---|
| Read a text file | `fs_read` | `{ "action": "fs_read", "path": "C:\\Users\\<you>\\Documents\\notes.txt" }` |
| Search files | `fs_search` | `{ "action": "fs_search", "path": "C:\\Users\\<you>\\Documents", "pattern": "invoice" }` |
| Read an Excel sheet | `doc_excel_read` | `{ "action": "doc_excel_read", "path": "C:\\Users\\<you>\\Documents\\budget.xlsx" }` |
| Run a command | `shell_start` | `{ "action": "shell_start", "command": "Get-ChildItem $env:USERPROFILE\\Documents" }` |

- Shell commands run in PowerShell by default, with your account's rights. Ordinary commands run without asking. Commands that delete, move or stop things are high risk and, by default, also run without asking. A short list, such as formatting a disk, is always denied.
- The Office actions read Excel, Word, PDF and CSV and create new `.xlsx` and `.docx` files; they do not edit existing documents, and they replace an existing file of the same name without asking. See [Excel, Word, PDF and CSV files](../guides/office-documents.md).
- Text from files and command output is scrubbed of known secret formats, such as private keys and API keys, before it goes to the model.

Ask for these directly, for example: "Read `notes.txt` in my Documents folder and summarize it."

## Batch

Several steps can go in one call with `action` set to `batch`: up to 25 steps, run in order, with one screenshot at the end. Every batch ends with that screenshot, of the whole monitor unless a window is locked with `lock_target`, even when none of its steps is a screen action (for example a batch of file reads); only `return_screenshot: false` turns it off. The result also names the window in front, by program and title.

```json
{
  "action": "batch",
  "steps": [
    { "action": "focus_window", "target_window": "Notepad" },
    { "action": "type", "text": "Third line", "press_enter": true },
    { "action": "wait", "ms": 500 }
  ]
}
```

If a step fails, the batch stops there and returns what ran. Batches cannot be nested. The model decides when to use a batch; you can ask for one ("do all of this in one go") but do not need to.

## Stop and resume

| To | Do this |
|---|---|
| Stop everything now | Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> (or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>), or choose **Emergency stop** in the local console or **Emergency stop (Ctrl+Alt+F12)** in the tray menu. |
| Take over | Use the mouse or keyboard while the AI is clicking or typing. The AI pauses. |
| Pause on purpose | Choose **Pause AI** in the console or the tray menu. |
| Resume | Choose **Resume AI control** in the console or the tray menu. There is no resume hotkey. In stdio mode there is no console or tray: restart your client. |

What the model sees:

- **`EMERGENCY_STOPPED`**: you pressed the emergency stop. Shell sessions the AI started are ended, and every action except a status check is refused until you resume.
- **`USER_CONTROL`**: you used the mouse or keyboard. If that happened while the AI was clicking or typing, the AI stays paused until you resume it. If it happened between two AI actions, clicks, typing and other input actions are refused for 1.5 seconds and then work again by themselves.

While stopped or paused, the server also refuses screenshots, so the AI cannot watch while you work. The hotkey only works if Windows let the server register it; another program, or another running copy of DeskUse, may already own it. Details: [Staying in control](../concepts/human-control.md).

## Prompts that work well

The first and fourth follow the guidance the server itself gives the model. All of them are suggestions, not tested recipes.

- **Name the app or window.** "In Notepad, …" lets the model pass `target_window`, so input goes to the right window.
- **Ask it to look first.** "Look at the screen, then …" gets a fresh observation before the first click.
- **Say what not to do.** "Do not click anything", "Do not send anything", "Ask me before saving".
- **Prefer files over clicking.** "Read the file …", "Create a new Excel file with these rows …".
- **Ask it to check its work.** "Then take a screenshot and confirm the text is there."

Avoid, at least while you learn the tool:

- Tasks that involve passwords, payments or two-factor codes. The server refuses to act on password-manager windows, to click a password field, and to type into one that the call targets or that has the keyboard focus. These checks have gaps: a keyboard shortcut or a paste into a focused password field is not checked. The model can use the `request_human` action to hand such a step back to you.
- Open-ended tasks on your real data, such as "clean up my Downloads folder", while approvals are off.
- Leaving private documents, banking sites or messages open. Anything visible in a normal window is sent to the model as an image.

## Next

- [Tool reference](../reference/tools.md): every action and parameter.
- [Error codes](../reference/error-codes.md): what each code means.
- [Security model](../concepts/security-model.md): what runs without asking.
