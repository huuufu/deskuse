---
title: "Your first tasks: observe, click, type, run"
description: "A guided first session with DeskUse: look at the screen, click a control by its name or number, type, wait, run a command, and stop the AI at any time."
sidebar:
  label: Your first tasks
  order: 40
---

To use DeskUse, you ask your AI client in plain language; the model then calls the `deskuse` tool to look at the screen, use controls by their name or number, type and run commands, and you can stop it at any time with <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>.

This page assumes a client is already connected (see the [quick start](./quickstart.md)). The JSON blocks show the tool calls the model sends, so you can recognize them in your client's tool log. You do not type them yourself.

:::caution[Approvals are off by default]
High-risk actions, such as clicking a "Delete" or "Send" button, closing a window or running `Remove-Item`, run without asking you. Practise on harmless windows such as Notepad. To confirm such actions first, see [Strict approvals](../guides/strict-approvals.md).
:::

## What you see while it works

As soon as the AI uses the desktop, a second pointer with a soft light shows where it acts, the edges of the screen are lit, and a pill at the top says what is happening. Your own pointer often stays where it is. When nothing has happened for 12 seconds, all of it goes away. What each part means is explained in [the live overlay](../concepts/human-control.md#the-live-overlay).

If you want to go on with your own work meanwhile, add "in the background" to your prompt and name the window: see [work in the background](../guides/work-in-background.md).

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
- **A list of numbered elements**: buttons, fields, list items, links and other controls read from Windows UI Automation, each with its number, type, name and position. When UI Automation finds fewer than 8 elements with a name or a value, Windows OCR adds lines of text as extra elements.
- **An `observation_id`** that names this screenshot.

UI Automation reads the window in front (or the target window), up to 120 elements. Password-manager windows and password fields are blacked out before the image leaves the server.

## Name a control

Ask:

```text wrap
Open the File menu in Notepad.
```

The model knows what the control says, so it needs no observation first. It names it:

```json
{ "action": "click", "find": "File", "role": "menuitem", "target_window": "Notepad" }
```

- `find` is what the control says: its name, its label or its text. Capitals do not matter.
- `role` limits the search to one kind of control. `near` picks the one next to another text, and `nth` the first, second or third of several.
- If several controls fit equally well, the server clicks none of them and answers `AMBIGUOUS` with the list.
- The result contains a fresh screenshot, taken when the screen has come to rest, and says what was hit and whether anything changed.

To choose something from a menu, the model does not have to open the menu first. It gives the way to the entry:

```json
{ "action": "click", "menu": "File > Save as", "target_window": "Notepad" }
```

In a program that draws its menus itself, you see them open one after the other. In the others nothing is drawn, and the entry is chosen all the same.

## Act on a number

Some controls have no name, only a picture. After an observation, the model can use the number of a control instead:

```json
{ "action": "click", "element_id": 3, "target_window": "Notepad", "observation_id": "<id from the observation>" }
```

- `target_window` is part of a window title or process name. The server brings that window to the front and checks it is there before it clicks. If several windows match, it answers `AMBIGUOUS`; if it cannot bring the window forward, `FOCUS_FAILED`.
- The server first tries to click through UI Automation, which does not move your mouse pointer. If that is not possible, it moves the real pointer.
- After the click, the result includes a fresh screenshot and a new `observation_id`.

### Why the server may answer `STALE_ELEMENT`

A number belongs to one observation. Before it acts, the server checks that the element is still what the model saw. It refuses with `STALE_ELEMENT` when:

- the observation is more than 60 seconds old;
- another window covers the element completely;
- the element is gone, or has moved and cannot be told from others that look the same;
- it has become a password field, or the live check of it fails.

An element that has only moved, for example because the page was scrolled, is found again.

This is intended: the model should observe again and pick the new number.

## Type and press keys

Ask:

```text wrap
Open Notepad and type "First line", then press Enter and type "Second line".
```

```json
{ "action": "launch_app", "target": "notepad" }
```

`launch_app` waits until the window of the program is open, at most 5 seconds, and returns it with a screenshot.

```json
{ "action": "type", "text": "First line", "press_enter": true, "target_window": "Notepad" }
```

- `text` can be any Unicode text.
- `press_enter` presses Enter after the text.
- To type into a certain field, the model names it: `"find": "Your name"`. The text is added to what the field contains; `clear_first` replaces it.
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

## Wait for a result

Some things take a moment: a page loads, a file is exported. The model does not have to guess a time. It waits for what it expects:

```json
{ "action": "wait", "find": "Export finished", "timeout_ms": 20000 }
```

It can wait for a control or a text, for a window with a certain title, for a file, or until the screen changes or no longer does. With `gone` it waits until something has disappeared. If it does not happen in time (8 seconds by default, at most 30), the call fails with `TIMEOUT`.

## Batch

Several steps can go in one call with `action` set to `batch`: up to 50 steps, run in order, with one screenshot at the end. Between two steps the server waits until the screen has reacted. The screenshot shows what the last step has led to: the whole monitor, the one window that is locked with `lock_target` or used in the background, or the page when the step was one in Chrome. A batch of only files and commands returns none, unless the model asks for one. After steps on the desktop, the result also names a window by program and title: the one in front, or the one that was used in the background.

```json
{
  "action": "batch",
  "target_window": "Notepad",
  "steps": [
    { "action": "type", "text": "Third line", "press_enter": true },
    { "action": "hotkey", "keys": ["ctrl", "s"] },
    { "action": "wait", "wait_for_window_title": "Save as" }
  ]
}
```

If a step fails, the batch stops there and returns what ran, unless the step says `"on_fail": "continue"`. Batches cannot be nested. The model decides when to use a batch; you can ask for one ("do all of this in one go") but do not need to. Steps that you will need again can be kept under a name: see [Recipes](../guides/recipes.md).

## Stop and resume

| To | Do this |
|---|---|
| Stop everything now | Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> (or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>), or choose **Stop** in the local console or **Emergency stop (Ctrl+Alt+F12)** in the tray menu. This stops the AI in every app that uses DeskUse on this desktop. |
| Interrupt it for a moment | Use the mouse or keyboard while the AI is clicking or typing. The AI lets go, and goes on after 10 seconds without input from you. This does not pause what it does in the background. |
| Pause on purpose | Choose **Pause** in the console or **Pause AI** in the tray menu. This pauses only the clients that are connected to that DeskUse, not a client that started one of its own over stdio. |
| Let it only look | Turn on **Look, but do not touch** in the tray menu or in the **Settings** view of the console. The AI then sees and reads, but changes nothing. Commands that it has started and that still run are ended. |
| Resume | Press **Resume** in the pill at the top of the screen or in the console, or choose **Resume AI control** in the tray menu. There is no resume hotkey. |

The console and the tray menu are there when DeskUse also runs on its own. A server that a client started over stdio has neither.

What the model sees:

- **`EMERGENCY_STOPPED`**: you pressed the emergency stop. Shell sessions the AI started are ended, and every action except a status check is refused until you resume.
- **`CONTROL_RETURNED`**: you interrupted an action with the mouse or keyboard and have stopped since. The action was not carried out to its end; the model looks again and goes on.
- **`USER_CONTROL`**: you are using the PC. Either you keep typing or moving the mouse, or you interrupted the AI twice in a row and have to press **Resume**.

While stopped or paused, the server also refuses screenshots, so the AI cannot watch while you work. While another program owns the hotkey, it stops the AI only while the AI is at work, and for a minute after. Details: [Staying in control](../concepts/human-control.md).

## Prompts that work well

The first, second and fifth follow the guidance the server itself gives the model. All of them are suggestions, not tested scripts.

- **Name the app or window.** "In Notepad, …" lets the model pass `target_window`, so input goes to the right window.
- **Use the words on the screen.** "Click Save as" works better than "click the third button": the server finds the control by its name.
- **Ask it to look first when you are not sure what is there.** "Look at the screen, then …" gets a fresh observation before the first click.
- **Say what not to do.** "Do not click anything", "Do not send anything", "Ask me before saving".
- **Prefer files over clicking.** "Read the file …", "Create a new Excel file with these rows …".
- **Ask it to check its work.** "Then confirm that the text is there."
- **Ask it to show you something.** "Where do I turn on dark mode? Show me, do not click." The AI can point at a place on your screen without touching it.

Avoid, at least while you learn the tool:

- Tasks that involve passwords, payments or two-factor codes. The server refuses to act on password-manager windows, to click a password field, and to type into one that the call targets or that has the keyboard focus. These checks have gaps: a keyboard shortcut or a paste into a focused password field is not checked. The model can use the `request_human` action to hand such a step back to you.
- Open-ended tasks on your real data, such as "clean up my Downloads folder", while approvals are off.
- Leaving private documents, banking sites or messages open. Anything visible in a normal window is sent to the model as an image.

## Next

- [Tool reference](../reference/tools.md): every action and parameter.
- [Error codes](../reference/error-codes.md): what each code means.
- [Security model](../concepts/security-model.md): what runs without asking.
