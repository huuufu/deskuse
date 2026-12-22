---
title: "Staying in control: overlay, pause, takeover and emergency stop"
description: What DeskUse draws on your screen while the AI works, what happens when you touch the mouse, how control returns, and how to stop it at once.
sidebar:
  label: Staying in control
  order: 50
---

While the AI works on your desktop, DeskUse shows what it is doing; touch the mouse or the keyboard during an action and the AI lets go, and press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> to stop it at once.

These mechanisms are on by default in both HTTP and stdio mode. They do not ask before risky actions: approval prompts are off by default (see [strict approvals](../guides/strict-approvals.md)).

| Mechanism | How it starts | What it does | How it ends |
| --- | --- | --- | --- |
| [Pause by your input](#human-yield) | You use the mouse or keyboard while the AI is clicking, typing, pressing keys, scrolling, dragging or moving the pointer | The action ends where it is; the next calls wait | By itself after 10 seconds without input, or with **Resume** |
| [Takeover](#human-takeover) | **Pause AI** in the console or tray, or the AI calls `request_human` | Refuses every tool except `desktop_status`; ends the AI's shell sessions and tracked programs | Only with **Resume** |
| [Emergency stop](#emergency-stop) | Hotkey, **Stop** in the status pill, console, tray | Refuses every tool except `desktop_status`; ends the AI's shell sessions and tracked programs | Only with **Resume** |
| [Look only](#look-only) | A setting in `config.json` | The AI may look at the desktop but not touch it | When you change the setting |

**Resume** is in three places: the status pill on the screen, the local console, and the tray menu (**Resume AI control**). A server that an app started over stdio has no console and no tray, but it has the pill.

## The live overlay

The overlay is drawn on your screen while the AI works with the desktop. It only shows: it decides nothing, no action waits for it, and every click goes through it to the window below, except clicks on its two buttons. It never takes the keyboard focus.

| What you see | What it means |
| --- | --- |
| A second pointer with a soft light and the words "Controlling the pointer" | Where the AI acts. It is a drawing: your own pointer stays where it is when an action needs no mouse. While text is typed, the words are "Typing"; for a shortcut, the keys are shown. |
| A ring at the pointer, small arrows, a pointer that is pressed down | A click, scrolling, a drag |
| A frame around a control | The control that is about to be used. Nothing is framed when the control fills a third of the screen or more. |
| Lit edges on all screens | The AI is in control. The light is weaker while it only looks. |
| A dark pill at the top of the screen | What is happening now, and who is in control. It is on the screen where the AI works. |

Everything goes away 12 seconds after the last action. The overlay belongs to actions on the desktop. Shell, file and document actions and the `browser_*` actions do not show it, so a task can be running while nothing is drawn.

### What the pill says

| Text | Meaning | Buttons |
| --- | --- | --- |
| "Looking at the screen", "Clicking “Save”", "Typing in “Name”", "Opening notepad", … | The AI is doing this now | None. The pill names <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> when that hotkey works. |
| "Waiting for the next step" | The last action is done, and the model is thinking | None |
| "AI: …" | A message from the model, at most 90 characters | None. The words are the model's, not DeskUse's. |
| "Showing you where it is" | The AI points something out to you with the `point` action. Nothing is clicked. | None |
| "Waiting for your approval" | Strict approvals are on and a question is open. Answer it in the Windows dialog or the console. In stdio mode there is no place to answer; the action is denied after 60 seconds. | None |
| "Paused, you are in control" | Your input paused the AI, or you took over. "resumes in 8 s" counts down when control returns by itself. | **Resume**, **Stop** |
| "AI: …" with buttons | The AI handed control to you and says what it needs | **Resume**, **Stop** |
| "Emergency stop" | The AI is stopped | **Resume** |

**Stop** is the emergency stop. **Resume** gives control back to the AI. While the server is sending input, and for 1.5 seconds after, a click on **Resume** is ignored unless you moved the real mouse or pressed a real key in between, so that no click of the AI can press it. **Stop** always works.

While you are in control, the pill does not stay forever: one minute after your input paused the AI, 12 seconds after you took over, 30 seconds after an emergency stop, and up to 10 minutes when the AI asked you to do something. It comes back whenever the AI tries to act.

### What the overlay does not do

- **It is not in the AI's pictures.** Screenshots never contain it. Screen recordings and screen sharing leave it out too, unless you set `control_guard.overlay.show_in_recordings`.
- **It does not show or keep what is typed.** It gets the number of characters, never the text, the clipboard, or the name of a password field. A single letter that is sent as a key is not shown either. What it draws is not stored.
- **It is not a safety check.** If something keeps it from being drawn, the action runs all the same.
- **It is not in the guest.** In `sandbox` and `hyperv` mode the actions happen on another desktop, and only the state of the server is shown here ([isolation modes](./isolation-modes.md)).

It uses the language of the interface and follows the animation setting of Windows. In a Remote Desktop session and in battery-saver mode its light does not pulse. When several servers work on one desktop, their pills line up below each other. The [settings](#switches) turn each part off.

## Emergency stop

**Start it** with any of:

- <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>, from any window;
- **Stop** in the status pill, while you are in control;
- the **Emergency stop** button in the local console;
- the **Emergency stop (Ctrl+Alt+F12)** item in the tray menu.

**What happens:**

1. The keys and mouse buttons that the AI holds are released, and an action that is under way ends.
2. The server enters the `EMERGENCY_STOPPED` state. The AI's pointer and the lit edges disappear.
3. Every shell session and every tracked program started by the AI is killed. Tracked programs are script interpreters, script files, apps that are not on the allow-list and allow-listed apps started with risky arguments.
4. Every tool call except `desktop_status` returns `EMERGENCY_STOPPED`, including screenshots, clipboard reads, file reads and shell output. A batch stops and does not go on after you resume.

**Resume** in the status pill, in the console or in the tray menu. There is no hotkey to resume, and an emergency stop never ends by itself. While the server is sending mouse or keyboard input, and for 1.5 seconds after, the pill and the tray ignore a click on resume, and the tray ignores **Open console** and a double-click on its icon, unless your own physical click or key press came in between (with `--no-guards` or `control_guard.enable_human_yield: false` the input hooks that notice it are off, so the full 1.5 seconds always apply); if one of them does nothing, try again. Stopping and pausing are never held back.

**Limits:**

- The hotkeys are registered with Windows when the server starts. If another program, or another copy of DeskUse, already owns the combination, registration fails. The log says `Global emergency stop hotkeys registered: F12=false, Pause=false`, the pill does not name the hotkey, and the console replaces its hotkey hint with a note that the hotkey is not active. Test the hotkey once after you install.
- With two copies running (for example an HTTP instance and a stdio instance started by your client), the hotkey belongs to whichever started first. Pressing it stops that one only.
- The pill has no **Stop** button while the AI works. If the hotkey does not work, touch the mouse during an action: the AI lets go, and the pill then has **Stop**.
- A Windows call that is already running is not interrupted; the stop takes effect at the next check.
- Allow-listed apps (Notepad, Excel and others) and web pages the AI opened are not tracked and stay open. A program that keeps running, for example one started through another program, is not held back by the rule for the tray above: it can still click **Resume AI control**, and a window message posted directly to the tray window can still open a signed-in console.
- "Allow similar for 10 minutes" grants from strict mode end with the stop and do not come back when you resume. An approval prompt that is open at the time of the stop is denied at once (`APPROVAL_DENIED`) and stays denied after you resume. A native approval dialog stays on screen, but its answer is ignored.

Code: hotkeys and hooks in `crates/winuse-win32/src/guards.rs`, the states in `crates/winuse-common/src/state.rs`, the overlay in `crates/winuse-win32/src/overlay/`.

## Human yield

The server notices a person at the physical mouse and keyboard and lets go of them.

**What counts as your input:** a press of any key or mouse button, also the side buttons, the wheel, and a movement of the mouse that covers about 12 pixels in one direction. A desk that shakes and a sensor that drifts do not count.

**During an action with the mouse or keyboard** (`click`, `move`, `type`, `hotkey`, `scroll`, `drag`):

1. The action ends. A drag lets go of the button, and a long text stops between two pieces.
2. The pill says "Paused, you are in control", and the AI gets nothing done until control returns.
3. Control returns to the AI after 10 seconds without input from you (`control_guard.resume_after_idle_sec`). The pill counts down. Any input starts the 10 seconds again. **Resume** ends the pause at once.
4. If you interrupt again within 30 seconds after control returned by itself, you keep it: the pause then ends only with **Resume**.

**What the AI sees:** the call does not fail at once. It waits up to 45 seconds for control to return.

- A call that only looks (`observe`, `list_windows`, `find`, `read`, `zoom`, `wait`) is then carried out.
- Any other call ends with `CONTROL_RETURNED`: it was not carried out, or not to its end. The message tells the model to look at the screen again before it goes on. A batch ends at the step that was interrupted, with a picture of where things stand.
- When control does not return in time, or only you can return it, the call fails with `USER_CONTROL`.

**Right after your input:** you press Enter in the chat window, and the AI's first call arrives a moment later. An action with the mouse or keyboard then waits until there was no input for 1.5 seconds (`control_guard.human_yield_cooldown_ms`). If you go on typing or moving the mouse, it gives up after about 4 seconds with `USER_CONTROL`, without a pause that you would have to end. Other actions do not wait.

**Limits:**

- Only an action with the mouse or keyboard can be interrupted this way. Touching the mouse while the AI looks at the screen or runs a shell command does not stop it; use the emergency stop.
- The `chrome_*` actions of the [Chrome extension](../guides/chrome-extension.md) use neither your mouse nor your keyboard and are not paused by your input. A takeover and an emergency stop end them too.
- The pause ends by itself only while the status pill is turned on. With `control_guard.overlay.status: false`, or `control_guard.resume_after_idle_sec: 0`, it ends only when you resume.
- Windows does not show the server what you do in a window of a program that runs as administrator. A pause does not end while such a window is in front and you use it.
- A yield does not end "allow similar for 10 minutes" grants from strict mode or deny open approval prompts, and the AI's shell sessions go on. An emergency stop and a takeover do all three.
- Turning off `control_guard.enable_human_yield` in `config.json` removes both the pause and the wait after your input.

### When the server listens to the mouse

To notice you, the server installs two low-level Windows hooks that see every mouse movement and key press on the PC. They look at the kind and the time of an event and pass it on; keys are not recorded. The hooks are installed when the AI begins to work with the desktop and removed after a minute without such an action. A server that no app uses does not listen.

### Remote-control software and input aids

Input that another program sends does not count as yours by default. If you use this PC through remote-control software, or with an input aid that sends its own events, the AI does not notice you.

Set `control_guard.count_remote_input` to `true` to let such input interrupt the AI. Every other program that sends input, for example a macro tool, then interrupts it too. This input never counts as a sign that a person is at the PC when an approval question or **Resume** is answered. Input of another DeskUse on the same desktop never counts.

In a session of Windows Remote Desktop your input counts without this setting.

## Human takeover

Use takeover when you want to do something yourself, such as typing a password, without the AI acting or watching.

- **You start it:** **Pause AI** in the console or the tray menu.
- **The AI starts it:** the `request_human` action. It is meant for passwords, CAPTCHAs, two-factor codes and payments. The status pill shows what the AI asks you to do, next to **Resume**. The AI can wait for you in the same call (`timeout_ms`, at most 10 minutes) and then goes on as soon as you press **Resume**.

In takeover every tool except `desktop_status` returns `HUMAN_TAKEOVER`, so the AI cannot take screenshots or read the clipboard while you work. The AI's shell sessions and tracked programs are killed when takeover starts, "allow similar for 10 minutes" grants end, and open approval prompts are denied, as with an emergency stop. A takeover never ends by itself: press **Resume** in the pill or **Resume AI control** in the console or tray.

## Look only

With `"look_only": true` in the `control_guard` section of `config.json`, the AI may look at your desktop but not touch it. The setting is read when the server starts.

| Still works | Fails with `LOOK_ONLY` |
| --- | --- |
| `observe`, `list_windows`, `find`, `read`, `zoom`, `wait`, reading the clipboard | `click`, `move`, `type`, `hotkey`, `scroll`, `drag` |
| `point`, which shows you a place on the screen, and `notify` | Bringing a window to the front, moving, resizing or closing it |
| `status`, `request_human` | `launch_app`, writing the clipboard |

Naming a window that is not in front (`target_window`) also fails, because it would have to be brought to the front. Look only is about the desktop. Shell, file, document and browser actions still run, and so do the `chrome_*` actions; turn those groups off with the `system_tools` keys if you want none of them ([configuration reference](../reference/config.md)).

## Taking a call back

An AI client can take a call back that is still running (`notifications/cancelled` in MCP). In Claude Code, <kbd>Esc</kbd> does this. The server then:

- ends input that is under way and lets go of every key and button;
- skips a call that was still waiting for its turn;
- withdraws an approval question that belongs to the call (a native dialog stays on screen, but its answer has no effect);
- ends the command of a `shell_start` that has not been answered yet.

Closing the app that started a stdio server has the same effect on its running calls, and so has ending an HTTP session. What was already clicked, typed or written is not undone. Whether a client sends this message is up to the client.

## Switches

| Setting | Effect |
| --- | --- |
| `serve --no-guards` | No hotkeys, no pause by your input, no overlay for that run |
| `control_guard.enable_global_hotkey: false` | No hotkeys |
| `control_guard.enable_human_yield: false` | No pause and no wait after your input |
| `control_guard.resume_after_idle_sec` | Seconds without input until a pause ends by itself (default 10; 0 = only with **Resume**) |
| `control_guard.human_yield_cooldown_ms` | How long you must have been idle before an action starts (default 1500) |
| `control_guard.count_remote_input: true` | Input of other programs interrupts the AI too |
| `control_guard.look_only: true` | The AI may look but not touch |
| `control_guard.enable_amber_border: false` | No lit edges |
| `control_guard.overlay.pointer: false` | No drawn pointer, click rings or frames |
| `control_guard.overlay.status: false` | No status pill, and a pause no longer ends by itself |
| `control_guard.overlay.linger_sec` | Seconds the overlay stays after the last action (default 12) |
| `control_guard.overlay.motion` | `auto` follows Windows, `full` always moves, `reduced` never does |
| `control_guard.overlay.show_in_recordings: true` | The overlay is visible in screen recordings and screen sharing |

These keys live in `config.json`, which is read at start. The keys `enable_human_yield` and `enable_amber_border` in `policy.yaml` are not used. See the [configuration reference](../reference/config.md).

## In stdio mode

A client that starts the server with `serve --stdio` gets the hotkeys, the pause and the overlay, but no console and no tray. The status pill is the place to resume and to stop. If you turned the pill off (`control_guard.overlay.status: false`) or start the server with `--no-guards`, nothing can press resume: after an emergency stop, a pause or a `request_human` call, restart the server from your client. See the [stdio limits](../clients/index.md#limits-of-stdio-mode).

## Related

- [Security model and defaults table](./security-model.md)
- [Error codes](../reference/error-codes.md): `EMERGENCY_STOPPED`, `USER_CONTROL`, `CONTROL_RETURNED`, `HUMAN_TAKEOVER`, `LOOK_ONLY`
- [Start with Windows, the tray icon and the local console](../guides/autostart-and-tray.md)
- [Concepts overview](./index.md)
