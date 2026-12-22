---
title: "Staying in control: overlay, pause, takeover and emergency stop"
description: What DeskUse draws on your screen while the AI works, what happens when you touch the mouse, how control returns, and how to stop it at once.
sidebar:
  label: Staying in control
  order: 50
---

While the AI works on your desktop, DeskUse shows what it is doing; touch the mouse or the keyboard during an action and the AI lets go, and press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> to stop it at once.

The mechanisms below are on by default in both HTTP and stdio mode, except look only. They do not ask before risky actions: approval prompts are off by default (see [strict approvals](../guides/strict-approvals.md)).

| Mechanism | How it starts | What it does | How it ends |
| --- | --- | --- | --- |
| [Pause by your input](#human-yield) | You use the mouse or keyboard while the AI is clicking, typing, pressing keys, scrolling, dragging or moving the pointer, but not while it works in the background | The action ends where it is; the next calls wait | By itself after 10 seconds without input, or with **Resume** |
| [Takeover](#human-takeover) | **Pause** in the console, **Pause AI** in the tray, or the AI calls `request_human` | Refuses every tool except `desktop_status`; ends the AI's shell sessions and tracked programs | Only with **Resume** |
| [Emergency stop](#emergency-stop) | Hotkey, **Stop** in the status pill or the console, **Emergency stop** in the tray | Refuses every tool except `desktop_status`; ends the AI's shell sessions and tracked programs | Only with **Resume** |
| [Look only](#look-only) | **Look, but do not touch** in the console or tray, or `look_only` in `config.json` | The AI may look, read and show you something, but it changes nothing | When you turn it off |

**Resume** is in three places: the status pill on the screen, the local console, and the tray menu (**Resume AI control**). A server that an app started over stdio has no console and no tray, but it has the pill.

Every app that uses DeskUse over stdio starts a server of its own, so you may have several at once. Some of these mechanisms reach all of them and some only one: see [which one reaches what](#in-stdio-mode-and-with-several-ai-apps).

## The live overlay

The overlay is drawn on your screen while the AI works with the desktop. It only shows: it decides nothing, no action waits for it, and every click goes through it to the window below, except clicks on its two buttons. It never takes the keyboard focus.

| What you see | What it means |
| --- | --- |
| A second pointer with a soft light and the words "Controlling the pointer" | Where the AI acts. It is a drawing: your own pointer stays where it is when an action needs no mouse. While text is typed, the words are "Typing"; for a shortcut, the keys are shown. |
| A ring at the pointer, small arrows, a pointer that is pressed down | A click, scrolling, a drag |
| A frame around a control | The control that is about to be used. Nothing is framed when the control fills a third of the screen or more. |
| Lit edges on all screens | The AI is in control. The light is weaker while it only looks. |
| A dark pill at the top of the screen | What is happening now, and who is in control. It is on the screen where the AI works. |

Everything goes away 12 seconds after the last action. The overlay belongs to actions on the desktop. Shell, file and document actions and the `browser_*` actions do not show it, so a task can be running while nothing is drawn. When the AI [works in the background](../guides/work-in-background.md), only the pill is shown: no pointer, no frame and no lit edges. The edges light up there only while a question of [strict approvals](../guides/strict-approvals.md) is open.

In HTTP mode, the icon in the notification area says who is in control, too. Its frame is grey when the server is ready and amber while the AI is in control. A badge is added while the AI is paused (two bars) or stopped (red). The icon knows only its own server, not those that other apps have started.

### What the pill says

| Text | Meaning | Buttons |
| --- | --- | --- |
| "Looking at the screen", "Clicking “Save”", "Typing in “Name”", "Opening notepad", … | The AI is doing this now | None. The pill names <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> when the hotkey can stop the AI. |
| "In the background: Clicking “Save”" | The AI does this in a window behind yours. Your input does not pause it. | None |
| "Waiting for the next step" | The last action is done, and the model is thinking | None |
| "AI: …" | A message from the model, at most 90 characters | None. The words are the model's, not DeskUse's. |
| "Showing you where it is" | The AI points something out to you with the `point` action. Nothing is clicked. | None |
| "Waiting for your approval" | Strict approvals are on and a question is open. Answer it in the Windows dialog, or in the console if the server has one. Without an answer the action is denied after 60 seconds. | None |
| "Paused, you are in control" | Your input paused the AI, or you took over. "resumes in 8 s" counts down when control returns by itself. | **Resume**, **Stop** |
| "AI: …" with buttons | The AI handed control to you and says what it needs. The pill has room for 90 characters; the console shows up to 600. | **Resume**, **Stop** |
| "Emergency stop" | The AI is stopped | **Resume** |

**Stop** is the emergency stop, but only for the server that this pill belongs to. **Resume** gives control back to the AI. While the server is sending input, and for 1.5 seconds after, a click on **Resume** is ignored unless you moved the real mouse or pressed a real key in between, so that no click of the AI can press it. **Stop** always works.

While you are in control, the pill does not stay forever: one minute after your input paused the AI, 12 seconds after you took over, 30 seconds after an emergency stop, and up to 10 minutes when the AI asked you to do something. It comes back whenever the AI tries to act. After a stop of all servers you see only the pills of those that used the mouse or keyboard in the last minute or were waiting for you.

### What the overlay does not do

- **It is not in the AI's pictures.** Screenshots never contain it. Screen recordings and screen sharing leave it out too, unless you set `control_guard.overlay.show_in_recordings`.
- **It does not show or keep what is typed.** It gets the number of characters, never the text, the clipboard, or the name of a password field. A single letter that is sent as a key is not shown either, and the action log does not say which one it was. What it draws is not stored.
- **It is not a safety check.** If something keeps it from being drawn, the action runs all the same.
- **It is not in the guest.** In `sandbox` and `hyperv` mode the actions happen on another desktop, and only the state of the server is shown here ([isolation modes](./isolation-modes.md)).

It uses the language of the interface and follows the animation setting of Windows. In a Remote Desktop session and in battery-saver mode its light does not pulse. When several servers work on one desktop, their pills line up below each other. The [settings](#switches) turn each part off.

## Emergency stop

**Start it** with any of:

- <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>, from any window;
- the **Stop** button in the local console;
- the **Emergency stop (Ctrl+Alt+F12)** item in the tray menu;
- **Stop** in the status pill, while you are in control.

The first three stop every DeskUse server on this Windows desktop, whichever app started it. **Stop** in the pill stops only the server that the pill belongs to.

**What happens:**

1. The keys and mouse buttons that the AI holds are released, and an action that is under way ends.
2. The server enters the `EMERGENCY_STOPPED` state. The AI's pointer and the lit edges disappear.
3. Every shell session and every tracked program started by the AI is killed. Tracked programs are script interpreters, script files, apps that are not on the allow-list and allow-listed apps started with risky arguments.
4. Every tool call except `desktop_status` returns `EMERGENCY_STOPPED`, including screenshots, clipboard reads, file reads and shell output. A batch stops and does not go on after you resume.

**Resume** in the status pill, in the console or in the tray menu. One **Resume** lets all servers go on that were stopped together, with [two exceptions](#in-stdio-mode-and-with-several-ai-apps). There is no hotkey to resume, and an emergency stop never ends by itself. While the server is sending mouse or keyboard input, and for 1.5 seconds after, the pill and the tray ignore a click on resume, and the tray ignores **Open console** and a double-click on its icon, unless your own physical click or key press came in between (with `--no-guards` or `control_guard.enable_human_yield: false` the input hooks that notice it are off, so the full 1.5 seconds always apply); if one of them does nothing, try again. Stopping and pausing are never held back.

**Limits:**

- Windows gives a hotkey to one program only. One DeskUse server has it and passes the stop on to the others; when that server ends, another one takes the hotkey over.
- If another program has <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>, the keys stop the AI only while it is at work, to the end of a command that is running, and for a minute after its last action, and not while a window of a program that runs as administrator is in front. The console and the start-up banner say so. DeskUse asks Windows for the hotkey again every 5 seconds. An older DeskUse (2.1.1 or earlier) counts as another program.
- The hotkey does nothing when it is turned off, or for a server that was started with `--no-guards`. Test it once after you install.
- The pill has no **Stop** button while the AI works. If the hotkey does not work, touch the mouse during an action: the AI lets go, and the pill then has **Stop**.
- A Windows call that is already running is not interrupted; the stop takes effect at the next check.
- Allow-listed apps (Notepad, Excel and others) and web pages the AI opened are not tracked and stay open. A program that keeps running, for example one started through another program, is not held back by the rule for the tray above: it can still click **Resume AI control**, and a window message posted directly to the tray window can still open a signed-in console.
- "Allow similar for 10 minutes" grants from strict mode end with the stop and do not come back when you resume. An approval prompt that is open at the time of the stop is denied at once (`APPROVAL_DENIED`), stays denied after you resume, and its Windows dialog closes.

Code: hotkeys in `crates/winuse-win32/src/stop_keys.rs`, hooks in `guards.rs` and what the servers tell each other in `neighbours.rs` next to it, the states in `crates/winuse-common/src/state.rs`, the overlay in `crates/winuse-win32/src/overlay/`.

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

**Right after your input:** you press Enter in the chat window, and the AI's first call arrives a moment later. The call then waits until there was no input for 1.5 seconds (`control_guard.human_yield_cooldown_ms`). This holds for two kinds of actions:

- those with the mouse or keyboard;
- everything that brings a window to the front, so that the rest of what you type does not end up there: `focus_window`, `launch_app`, `window_control` when it brings a window to the front or changes the one in front, and `observe` with `target_window`.

If you go on typing or moving the mouse, the call gives up after about 4 seconds with `USER_CONTROL`, without a pause that you would have to end. `observe` does not give up: it looks at the window where it is. Other actions do not wait.

**Limits:**

- Only an action with the mouse or keyboard can be interrupted this way. Touching the mouse while the AI looks at the screen, runs a shell command or [works in the background](../guides/work-in-background.md) does not stop it; use the emergency stop.
- Your input pauses only the server whose action it interrupts. The AI of another app that waits for its turn can begin as soon as you have not touched the mouse or the keyboard for 1.5 seconds. While you are in control at one server because its AI asked you for something or because you paused it, the AIs of other apps wait for a longer pause: the time in `resume_after_idle_sec`, or 10 seconds when that is 0 or the pill is off.
- The `chrome_*` actions of the [Chrome extension](../guides/chrome-extension.md) use neither your mouse nor your keyboard and are not paused by your input. A takeover and an emergency stop end them too.
- The pause ends by itself only while the status pill is turned on. With `control_guard.overlay.status: false`, or `control_guard.resume_after_idle_sec: 0`, it ends only when you resume.
- Windows does not show the server what you do in a window of a program that runs as administrator. A pause does not end while such a window is in front and you use it.
- A yield does not end "allow similar for 10 minutes" grants from strict mode or deny open approval prompts, and the AI's shell sessions go on. An emergency stop and a takeover do all three.
- Turning off `control_guard.enable_human_yield` in `config.json` removes both the pause and the wait after your input.

### When the server listens to the mouse

To notice you, the server installs two low-level Windows hooks that see every mouse movement and key press on the PC. They look at the kind and the time of an event and pass it on, except for a small step of the mouse that would divert a click of the AI at that moment. A key is only compared with those of the emergency stop and with those that lead to another window (Alt+Tab, Alt+Esc, the Windows key); none is recorded. The hooks are installed when the AI begins to use the mouse, the keyboard or a window in the background, and removed after a minute without such an action. While another program has the emergency-stop hotkey, they are there for everything the AI does, so that they can look for the keys. A server that no app uses does not listen.

### Remote-control software and input aids

Input that another program sends does not count as yours by default. If you use this PC through remote-control software, or with an input aid that sends its own events, the AI does not notice you.

Turn on **Remote input counts as mine** in the console's **Settings** view (`control_guard.count_remote_input`) to let such input interrupt the AI. It holds at once. Every other program that sends input, for example a macro tool, then interrupts it too. This input never counts as a sign that a person is at the PC when an approval question or **Resume** is answered. Input of another DeskUse on the same desktop never counts.

In a session of Windows Remote Desktop your input counts without this setting.

## Human takeover

Use takeover when you want to do something yourself, such as typing a password, without the AI acting or watching.

- **You start it:** **Pause** in the console or **Pause AI** in the tray menu.
- **The AI starts it:** the `request_human` action. It is meant for passwords, CAPTCHAs, two-factor codes and payments. The status pill shows what the AI asks you to do, next to **Resume**. The AI can wait for you in the same call (`timeout_ms`, at most 10 minutes) and then goes on as soon as you press **Resume**, also with the next step of a batch.

In takeover every tool except `desktop_status` returns `HUMAN_TAKEOVER`, so the AI cannot take screenshots or read the clipboard while you work. The AI's shell sessions and tracked programs are killed when takeover starts, "allow similar for 10 minutes" grants end, and open approval prompts are denied, as with an emergency stop. A takeover never ends by itself: press **Resume** in the pill or the console, or **Resume AI control** in the tray.

**A takeover holds one server only:** the one whose console or tray you used, or whose AI asked you. The AI of another app can go on, and it can see the screen. It leaves the mouse, the keyboard and the front to you until you have paused for a while ([limits](#human-yield)). When several AI apps are at work and none of them may look, use the emergency stop.

## Look only

With look only, the AI may look and read, but it changes nothing: not on the desktop, not in files, not in the browser, and it runs no commands. Turn it on with **Look, but do not touch**, in the console's **Settings** view or in the tray menu, or with `"look_only": true` in the `control_guard` section of `config.json`.

| | Still works | Fails with `LOOK_ONLY` |
| --- | --- | --- |
| Desktop | `observe`, `list_windows`, `find`, `read`, `zoom`, `wait`, reading the clipboard | `click`, `move`, `type`, `hotkey`, `scroll`, `drag`, `launch_app`, writing the clipboard, bringing a window to the front, moving, resizing or closing it |
| Commands | `shell_read`, `shell_kill`, `sys_list_processes` | `shell_start`, `shell_input` |
| Files and documents | Listing, reading, searching | `fs_write`, `fs_edit`, `doc_excel_write`, `doc_word_write`, keeping a [recipe](../guides/recipes.md) |
| Browser | `browser_list_tabs`, `browser_dom_snapshot`, `browser_scrape`, and the `chrome_*` actions that only read | `browser_navigate`, and the `chrome_*` actions that open, click, type or change something |
| You | `point`, which shows you a place on the screen, `notify`, `request_human`, `status` | |

- **It holds at once** when you turn it on in the console or the tray, for every DeskUse server on the desktop, also for those that other apps have started. A server that starts later goes by its own `config.json`. It works with `--no-guards` too, but such a server only follows its own switch.
- **Turning it on always works.** If `config.json` cannot be written, it holds until the server ends, and the console or a notification of the tray icon says so.
- **Turning it off takes a person.** While the server is sending mouse or keyboard input, and for 1.5 seconds after, it is refused unless your own input came in between.
- **Turning it on ends what is in progress**, like a takeover: commands that the AI has started and that still run, [tracked programs](#emergency-stop) and Chrome actions. Open approval questions end with `LOOK_ONLY`, and "allow similar for 10 minutes" grants end.
- An `observe` that names a window which is not in front (`target_window`) also fails, because the window would have to be brought to the front. With `background: true` it works, unless the window is minimized.
- It does not make anything private: what the AI sees and reads still goes to your AI client.

## Taking a call back

An AI client can take a call back that is still running (`notifications/cancelled` in MCP). In Claude Code, <kbd>Esc</kbd> does this. The server then:

- ends input that is under way and lets go of every key and button;
- skips a call that was still waiting for its turn;
- withdraws an approval question that belongs to the call, and closes its dialog;
- ends the command of a `shell_start` that has not been answered yet.

Closing the app that started a stdio server has the same effect on its running calls, and so has ending an HTTP session. What was already clicked, typed or written is not undone. Whether a client sends this message is up to the client.

## Switches

| Setting | Effect |
| --- | --- |
| `serve --no-guards` | For that run: no hotkeys, no pause by your input, no overlay, and no word from other servers (a stop, look only) |
| `control_guard.enable_global_hotkey: false` | This server does not ask for the hotkeys. A stop at another server still reaches it. |
| `control_guard.enable_human_yield: false` | No pause and no wait after your input. The hotkey then does not work at all while another program has it. |
| `control_guard.resume_after_idle_sec` | Seconds without input until a pause ends by itself (default 10; 0 = only with **Resume**) |
| `control_guard.human_yield_cooldown_ms` | How long you must have been idle before an action starts or a window comes to the front (default 1500) |
| `control_guard.count_remote_input: true` | Input of other programs interrupts the AI too |
| `control_guard.look_only: true` | The AI may look but change nothing |
| `control_guard.prefer_background: true` | The AI [works in the background](../guides/work-in-background.md) where it can, and your input does not pause it there |
| `control_guard.enable_amber_border: false` | No lit edges |
| `control_guard.overlay.pointer: false` | No drawn pointer, click rings or frames |
| `control_guard.overlay.status: false` | No status pill, and a pause no longer ends by itself |
| `control_guard.overlay.linger_sec` | Seconds the overlay stays after the last action (default 12) |
| `control_guard.overlay.motion` | `auto` follows Windows, `full` always moves, `reduced` never does |
| `control_guard.overlay.show_in_recordings: true` | The overlay is visible in screen recordings and screen sharing |

These keys live in `config.json`, which is read at start, and most of them are in the console's **Settings** view. Look only, everything about the overlay, `prefer_background`, `count_remote_input` and `resume_after_idle_sec` hold at once when you change them there, also for the other running servers with the same `config.json`. The rest needs a restart. The keys `enable_human_yield` and `enable_amber_border` in `policy.yaml` are not used. See the [configuration reference](../reference/config.md).

## In stdio mode, and with several AI apps

A client that starts the server with `serve --stdio` gets the hotkeys, the pause, the overlay and, with strict approvals, the Windows dialog, but no console and no tray. The status pill is the place to resume and to stop. If you turned the pill off (`control_guard.overlay.status: false`) or start the server with `--no-guards`, it has no place to resume: after a pause or a `request_human` call, restart the server from your client. See the [stdio limits](../clients/index.md#limits-of-stdio-mode).

Each app has a server of its own, so several can share one desktop: one that you started yourself, with its console and tray, and one for each app that uses stdio.

| What you do | Which servers it reaches |
| --- | --- |
| Press the hotkey, **Stop** in the console, **Emergency stop** in the tray | All, except those named under "Not reached" below |
| **Stop** in a status pill | Only the one that the pill belongs to |
| **Resume**, at any of them | All that were stopped together |
| Use the mouse or keyboard | Only the one whose action you interrupt |
| **Pause** in the console, **Pause AI** in the tray, or the AI asks you (`request_human`) | Only this one |
| Turn **Look, but do not touch** on | All, with the same exceptions |
| Turn it off, or change what the overlay shows, whose input counts, the wait before control returns, or whether the AI prefers the background | Those that run from the same `deskuse.exe` file and use the same `config.json`. When look only is turned off, one of the same file with another `config.json` goes back to what its own `config.json` says |

**After a stop of all servers:**

- One **Resume** ends it for all of them, with two exceptions. A server that you had taken over before, or whose pause only you could end, goes back to that state. A server that you had stopped with its own pill stays stopped.
- A server that starts while the stop is in force is stopped, too. It is in force as long as one of the stopped servers is running and you have not resumed.
- A **Resume** reaches only servers that run from the same `deskuse.exe` file. It does not reach a server that runs as administrator from one that does not. Any other server shows its own pill when it does not take the **Resume**: press **Resume** there. The console and the tray offer **Resume** only while their own server is paused or stopped.

**One at a time:** only one server at a time uses the mouse, the keyboard, windows or the clipboard. The others wait for their turn, 45 seconds at most. Then the call fails with `TIMEOUT` ("Another AI app has been using this desktop for 45 s ..."), and nothing was done. A batch that uses one of these keeps its turn to its end, except while it waits for you in a `request_human` step. Looking does not wait, except an `observe` with `target_window`, which brings the window to the front. What an AI does with `background: true` does not wait either, except opening a program, arranging windows and the clipboard. Commands, files and the browser do not wait either. A server with `--no-guards` takes turns too; one of version 2.1.1 or earlier does not.

**Your buttons are yours:** DeskUse refuses every action of an AI on the tray menu or a window of a DeskUse server on this desktop, its own or another one. Programs that the AI has started are not held back by this.

**Not reached:** a server with `--no-guards` (it hears nothing from the others and tells them nothing), a server of version 2.1.1 or earlier, and a server in the Windows session of another user. They have to be stopped on their own. A server that an app started over stdio with `--no-guards` has no key and no button for that: close the app.

## Related

- [Security model and defaults table](./security-model.md)
- [Let the AI work in the background](../guides/work-in-background.md)
- [Error codes](../reference/error-codes.md): `EMERGENCY_STOPPED`, `USER_CONTROL`, `CONTROL_RETURNED`, `HUMAN_TAKEOVER`, `LOOK_ONLY`
- [Start with Windows, the tray icon and the local console](../guides/autostart-and-tray.md)
- [Concepts overview](./index.md)
