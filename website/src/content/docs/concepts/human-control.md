---
title: "Staying in control: emergency stop, human yield and takeover"
description: How to stop DeskUse at once with Ctrl+Alt+F12, what happens when you touch the mouse during an AI action, and how to resume.
sidebar:
  label: Emergency stop and yield
  order: 50
---

Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> (or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>) to stop the AI agent at once (emergency stop); it stays stopped until you press resume in the local console or the tray menu.

Four mechanisms keep the person in charge: the emergency stop, human yield, takeover and the amber border. They are on by default in both HTTP and stdio mode, and `--no-guards` turns off the hotkeys, human yield and the amber border together. They do not ask before risky actions: approval prompts are off by default (see [strict approvals](../guides/strict-approvals.md)). The table shows the three that refuse AI actions, with the cooldown that human yield applies between actions; the amber border only shows when the AI is sending input.

| Mechanism | How it starts | What it does | How it ends |
| --- | --- | --- | --- |
| Emergency stop | Hotkey, console button, tray item | Refuses every tool except `desktop_status`; kills the AI's shell sessions and tracked programs | Resume in the console or tray |
| Human yield | You use the mouse or keyboard while the AI is clicking or typing | Refuses every tool except `desktop_status` | Resume in the console or tray |
| Cooldown (part of human yield) | You use the mouse or keyboard between AI actions | Refuses the next click, type, hotkey, scroll or drag for 1.5 seconds | Ends by itself |
| Takeover | Console or tray "pause", or the AI calls `request_human` | Refuses every tool except `desktop_status`; kills the AI's shell sessions and tracked programs | Resume in the console or tray |

## Emergency stop

**Start it** with any of:

- <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>, from any window;
- the **Emergency stop** button in the local console;
- the **Emergency stop (Ctrl+Alt+F12)** item in the tray menu.

**What happens:**

1. Modifier keys the AI may be holding (Ctrl, Alt, Shift, Win) are released.
2. The server enters the `EMERGENCY_STOPPED` state and hides the amber border.
3. Every shell session and every tracked program started by the AI is killed. Tracked programs are script interpreters, script files, apps that are not on the allow-list and allow-listed apps started with risky arguments.
4. Every tool call except `desktop_status` returns `EMERGENCY_STOPPED`, including screenshots, clipboard reads, file reads and shell output. A batch stops before its next step.

**Resume** with **Resume AI control** in the console or the tray menu. There is no hotkey to resume. While the server is sending mouse or keyboard input, and for 1.5 seconds after, the tray ignores **Resume AI control**, **Open console** and a double-click on the icon unless your own physical click or key press came in between (with `--no-guards` or `control_guard.enable_human_yield: false` the input hooks that notice it are off, so the full 1.5 seconds always apply); if one of them does nothing, try again. Stopping and pausing are never held back.

**Limits:**

- The hotkeys are registered with Windows when the server starts. If another program, or another copy of DeskUse, already owns the combination, registration fails. The log says `Global emergency stop hotkeys registered: F12=false, Pause=false`, and the console replaces its hotkey hint with a note that the hotkey is not active. Then only the console and tray buttons work. Test the hotkey once after you install.
- With two copies running (for example an HTTP instance and a stdio instance started by your client), the hotkey belongs to whichever started first. Pressing it stops that one only.
- A Windows call that is already running is not interrupted; the stop takes effect at the next check.
- Allow-listed apps (Notepad, Excel and others) and web pages the AI opened are not tracked and stay open. A program that keeps running, for example one started through another program, is not held back by the tray rule above: it can still click **Resume AI control**, and a window message posted directly to the tray window can still open a signed-in console.
- "Allow similar for 10 minutes" grants from strict mode end with the stop and do not come back when you resume. An approval prompt that is open at the time of the stop is denied at once (`APPROVAL_DENIED`) and stays denied after you resume. A native approval dialog stays on screen, but its answer is ignored.

Code: hotkeys and hooks in `crates/winuse-win32/src/guards.rs`, the states in `crates/winuse-common/src/state.rs`.

## Human yield

The server watches the physical mouse and keyboard with low-level Windows hooks.

**During an AI input action** (one click, type, hotkey, scroll or drag call while it runs):

- A mouse button press, a key press, or a mouse movement of 8 pixels or more counts as your input.
- Your input releases the modifier keys the AI may be holding and switches the server to `USER_YIELDED`.
- Every later tool call except `desktop_status` returns `USER_CONTROL` until you press resume in the console or tray. It does not resume by itself.

**Between AI actions:**

- A mouse button press, a key press, or a movement of 15 pixels or more only records the time.
- For the next 1.5 seconds (`control_guard.human_yield_cooldown_ms`, default 1500) the click, type, hotkey, scroll and drag tools return `USER_CONTROL`. Other tools still run. The cooldown ends by itself.

**Limits:**

- An "action" lasts only as long as one tool call. Input that falls between two calls starts the cooldown, not a yield.
- The hooks ignore input that Windows marks as injected. Input sent by other software (remote-control tools, macro tools) is not seen as yours.
- Observing, shell commands, file tools and browser tools are not input actions. Touching the mouse while the AI runs a shell command does not stop it; use the emergency stop.
- Turning off `control_guard.enable_human_yield` in `config.json` removes both the yield and the cooldown.
- A yield does not end "allow similar for 10 minutes" grants from strict mode or deny open approval prompts; an emergency stop or a takeover does both.

## Human takeover

Use takeover when you want to do something yourself, such as typing a password, without the AI acting or watching.

- **You start it:** **Pause AI** in the console or the tray menu.
- **The AI starts it:** the `request_human` action. It is meant for passwords, CAPTCHAs, two-factor codes and payments. The AI passes a message saying what you should do; the server enters takeover at once.

In takeover every tool except `desktop_status` returns `HUMAN_TAKEOVER`, so the AI cannot take screenshots or read the clipboard while you work. The AI's shell sessions and tracked programs are killed when takeover starts, "allow similar for 10 minutes" grants end, and open approval prompts are denied, as with an emergency stop. Press **Resume AI control** in the console or tray to give control back.

## Amber border

A 5-pixel amber border (`#F59E0B`) is drawn around the primary monitor while an AI input action runs. It is click-through and does not take focus.

- It covers the primary monitor only, even when the AI acts on another monitor.
- It shows only during click, type, hotkey, scroll and drag calls, not while the AI observes the screen or runs shell, file or browser tools. A task can be running while no border is shown.
- It appears in the screenshots the AI receives.

## Switches

| Setting | Effect |
| --- | --- |
| `serve --no-guards` | No hotkeys, no human yield, no cooldown hooks, no amber border for that run |
| `control_guard.enable_global_hotkey: false` | No hotkeys |
| `control_guard.enable_human_yield: false` | No yield and no cooldown |
| `control_guard.enable_amber_border: false` | No border |
| `control_guard.human_yield_cooldown_ms` | Length of the cooldown (default 1500) |

These keys live in `config.json`, which is read at start. The keys of the same names in `policy.yaml` are not used. See the [configuration reference](../reference/config.md).

## In stdio mode

A client that starts the server with `serve --stdio` gets the hotkeys, human yield and the border (unless `--no-guards`), but no console and no tray. Nothing can press resume. After an emergency stop, a yield or a `request_human` call, the stdio server refuses every tool except `desktop_status` until your client restarts it. See the [stdio limits](../clients/index.md#limits-of-stdio-mode).

## Related

- [Security model and defaults table](./security-model.md)
- [Error codes](../reference/error-codes.md): `EMERGENCY_STOPPED`, `USER_CONTROL`, `HUMAN_TAKEOVER`
- [Start with Windows, the tray icon and the local console](../guides/autostart-and-tray.md)
- [Concepts overview](./index.md)
