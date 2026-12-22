---
title: "Let the AI work in the background"
description: "Go on with your own work while the AI uses a window behind yours: how to ask for it, how to make it the default, what stops the AI, and what it cannot do."
sidebar:
  label: Work in the background
  order: 46
---

The AI can use a window that lies behind the one you work in, and you keep the mouse, the keyboard and the focus.

Otherwise DeskUse brings the window it works with to the front, and the AI pauses when you use the mouse or the keyboard during an action. In the background, the window stays where it is. Your pointer does not move, no key is pressed, and the window in front stays in front.

## Ask for it

Say it in your prompt, and name the window:

```text wrap
I go on working here. In the background, look up the total for March in the Ledger window and tell me.
```

The model then adds `background` to its calls. You do not type this yourself:

```json
{ "action": "click", "find": "March", "target_window": "Ledger", "background": true }
```

- **The call has to say which window is meant**, normally with `target_window` or `hwnd`; otherwise it fails. `launch_app` needs neither: it opens the window of the program behind yours.
- **Several steps go in one call.** `background` next to the `steps` of a batch holds for all of them. A single step can say `"background": false`.
- **An entry of a menu** is chosen by the way to it, also in classic programs: `"menu": "File > Export as PDF"`.
- **A minimized window** is shown again, under the one in front and without the focus.

These actions can work this way: `observe`, `click`, `type`, `hotkey`, `scroll`, `read`, `zoom`, `wait`, `launch_app` and `batch`. The picture in the answer shows only that window, with its menus and dialogs, also when other windows cover it. The details are in the [tool reference](../reference/tools.md#working-in-the-background).

## Make it the default

You do not have to ask every time:

1. Open the [console](./autostart-and-tray.md#the-local-console) and go to **Settings**, group **Taking over**.
2. Turn on **Work in the background where it can**. The console asks you to confirm it, because a hand on the mouse does not pause the AI in the background.

It holds at once, also for the AI apps that started a DeskUse of their own from the same program file and with the same `config.json`. Without a console, set this key in `config.json`, keep the others as they are, and restart the server:

```json
{
  "control_guard": { "prefer_background": true }
}
```

From then on, DeskUse tries the background first whenever a call names a window and leaves `background` open, and `launch_app` opens its window behind yours. When only real input does what is asked, the window comes to the front, as it does without the setting. A call that says `"background": false` is carried out as if the setting were off.

## What you see, and what stops the AI

There is no second pointer and no frame, because the screen is yours, and the edges light up only while an approval question waits for you. The pill at the top says what happens, for example "In the background: Clicking “Save”".

| | In the background |
| --- | --- |
| Your mouse and keyboard | Do **not** pause the AI |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>, **Stop**, **Pause AI** | Work [as always](../concepts/human-control.md) |
| **Look, but do not touch** | The AI may look at a window behind yours, but not use it |
| Rules of the policy, approval questions, action log | The same as for a window in front |
| [Strict approvals](./strict-approvals.md) | Enter and Space that are sent as keys are always asked about, because DeskUse cannot tell for certain which control they would press |
| AI apps with a DeskUse of their own | Are not kept waiting by calls with `background`. Opening a program, arranging windows and the clipboard still go one at a time. |

A picture in the background shows only the window that the AI works with. It does not keep the AI from taking a picture of the whole screen in another call.

## Which programs can be used

Browsers, Electron apps, apps from the Store, the Explorer, Office and classic Windows programs. DeskUse asks the control itself to act, through UI Automation, or sends the window the messages that Windows makes of mouse and keyboard input.

- **Programs that run as administrator** cannot be used, unless DeskUse runs as administrator too. The call fails with `INPUT_BLOCKED`. The other way round it works: while such a program is in front, Windows drops all real input, but a window behind it can be used in the background.
- **Password managers, Windows sign-in prompts and DeskUse's own windows** are refused, as in front.
- **Your everyday Chrome** is better used with the [Chrome extension](./chrome-extension.md), which works in a tab behind yours, whether other windows cover it or not.

## What it cannot do

Some things only real input does. They are refused with `NOT_SUPPORTED` before anything is done, and the message tells the model what to do instead, mostly to call again with `background: false`:

- moving the pointer, and dragging;
- a click with the right or the middle button, and with it the context menus that a right click opens;
- a triple click, a long click, and clicks or the wheel with keys held;
- a double click in programs made with WPF, and every click in programs made with Tk;
- holding keys, and shortcuts with the Windows key;
- opening a menu that Windows itself draws for a classic program. It need not be open: the model chooses the entry with `menu`, and the message says so;
- shortcuts and Enter in programs that take no messages, for example many apps from the Store;
- any other control that takes neither UI Automation nor messages.

A window that waits for the answer to one of its own dialogs takes nothing until the dialog is closed. The AI has to answer the dialog first.

## Limits

- **A browser that is covered completely stops drawing.** The same goes for apps that are built on one. It still carries out clicks and text, but its picture and its texts can be old, and the wheel does nothing. The answer has a `note` that says so. Leave a strip of the window visible, and it draws as usual. A page that was never visible while DeskUse looked at it tells nothing of its buttons and fields; the error says so. It needs such a strip once.
- **Some programs ignore what they are sent.** If the window looks the same as before, the answer says so in a `note`, and the model can try again in front. Programs made with Windows Forms lose clicks on labels and pictures, and double clicks in tables, while another window covers that place.
- **Two windows of one browser share the keyboard.** When you use one of them and the AI types in the other, that window comes to the front for a moment, about 0.15 seconds for a short text, and then yours is back. DeskUse waits for a pause in your typing first. In Chrome, the [extension](./chrome-extension.md) does without that.
- **A program can push itself to the front**, most often when it starts. DeskUse gives the front back to your window within moments, also while you are typing. Until then, what you type can end up in the other window. The program stays in front if you went to another window yourself in that moment: with a click on it or on the taskbar, <kbd>Alt</kbd>+<kbd>Tab</kbd>, <kbd>Alt</kbd>+<kbd>Esc</kbd> or the Windows key. A click in your own window does not count. So a window that you open with <kbd>Enter</kbd> or a single click just then can go behind yours if it belongs to the program that the AI uses.
- **Another program can come to the front.** When the AI clicks "Open in Excel" or a link, the window that opens belongs to another program, and DeskUse cannot tell it from one that you have opened. It stays in front.
- **There is one clipboard.** What the AI copies or cuts in the background replaces what you have copied.
- **Use another window than the AI.** Two hands in the same window get in each other's way.
- **Text needs a field.** The model has to name the field it types into. Without one, text goes only to a classic text field, or to a field of a page, that has the cursor of that window.
- **Only on the desktop of this PC.** In the [guest modes](../concepts/isolation-modes.md), `background` has no effect.

## Related pages

- [Tool reference: working in the background](../reference/tools.md#working-in-the-background)
- [Staying in control](../concepts/human-control.md)
- [`NOT_SUPPORTED`](../reference/error-codes.md#not_supported)
- [Known limitations](../help/known-limitations.md)
- [How-to guides](./index.md)
