---
title: "Error codes"
description: "What each DeskUse error code means and what to do: USER_CONTROL, CONTROL_RETURNED, LOOK_ONLY, POLICY_DENIED, AMBIGUOUS, TIMEOUT and others."
sidebar:
  order: 60
---

When a tool call fails, the result has `isError: true` and a JSON text with an `error` code such as `USER_CONTROL` or `STALE_ELEMENT`; this page lists all 21 codes, what causes each one and what the model or you should do next.

This page documents version 2.2.0 and was checked against its source code (`crates/winuse-common/src/error.rs` and the places that return each code). Protocol, HTTP and OAuth errors are listed at the end.

## Result shape

A failed `tools/call` is still a normal JSON-RPC result. Its first `text` item holds compact JSON:

```json
{
  "content": [
    {
      "type": "text",
      "text": "{\"elapsed_ms\":412.5,\"error\":\"FOCUS_FAILED\",\"message\":\"FOCUS_FAILED: No visible window matched target_window='Notepad'. Call list_windows to inspect available windows.\"}"
    }
  ],
  "isError": true
}
```

| Field | Meaning |
| --- | --- |
| `error` | The code. One of the 21 below. |
| `message` | The code, a colon, and a description in English. Titles of sensitive windows in it are replaced like in other output, the whole message is scrubbed of the server's secrets and by the PII rules, and nothing in it can read as an untrusted-content tag. It is not wrapped in the untrusted-content marker, so the title of an ordinary window or a file name can appear in it. |
| `elapsed_ms` | Time the call took, in milliseconds. |

Two codes can come with a second `text` item, inside the untrusted-content marker: [`AMBIGUOUS`](#ambiguous) with the list of the controls that fit, and [`ELEMENT_NOT_FOUND`](#element_not_found) with what is in a menu. A client should pass all text items on to the model, not only the first.

A failed [`batch`](./tools.md#batch) uses a different shape; see [Batch failures](#batch-failures). The server's MCP instructions tell the model to stop when it receives `USER_CONTROL`, `HUMAN_TAKEOVER`, `EMERGENCY_STOPPED` or `POLICY_DENIED`, to observe and go on after `CONTROL_RETURNED`, to send no input after `FOCUS_FAILED` but to call `list_windows` and name the window again, and to choose between the candidates on `AMBIGUOUS`.

## Tool error codes

| Code | Short meaning | Who acts |
| --- | --- | --- |
| [`EMERGENCY_STOPPED`](#emergency_stopped) | The emergency stop is on | you |
| [`HUMAN_TAKEOVER`](#human_takeover) | You (or the model) handed control to a person | you |
| [`USER_CONTROL`](#user_control) | You are using the mouse or keyboard | you |
| [`CONTROL_RETURNED`](#control_returned) | You used the PC and have stopped; the action was not finished | model |
| [`LOOK_ONLY`](#look_only) | The AI may look, but not change anything | you |
| [`CANCELLED`](#cancelled) | The client took the call back | nobody |
| [`POLICY_DENIED`](#policy_denied) | The policy or a built-in guard refused the action | you |
| [`APPROVAL_DENIED`](#approval_denied) | You answered "deny" to an approval prompt | model |
| [`APPROVAL_TIMEOUT`](#approval_timeout) | Nobody answered an approval prompt in time | you |
| [`ELEMENT_NOT_FOUND`](#element_not_found) | No control with that number or name | model |
| [`STALE_ELEMENT`](#stale_element) | The screen changed since the observation | model |
| [`STALE_OBSERVATION_ID`](#stale_observation_id) | The observation ID is unknown or expired | model |
| [`WINDOW_NOT_FOUND`](#window_not_found) | The window handle is not valid any more | model |
| [`FOCUS_FAILED`](#focus_failed) | The target window could not be found or brought to the front | model, sometimes you |
| [`INPUT_BLOCKED`](#input_blocked) | Windows does not let mouse and keyboard input through | you |
| [`AMBIGUOUS`](#ambiguous) | Several windows or controls fit | model |
| [`INVALID_PARAMS`](#invalid_params) | Missing or wrong arguments | model |
| [`TIMEOUT`](#timeout) | Something did not happen, or did not finish, in time, or another AI app keeps the desktop busy | model |
| [`NOT_SUPPORTED`](#not_supported) | This cannot be done here: the mode, the program, the background or the Chrome extension does not allow it | model or you |
| [`IO_ERROR`](#io_error) | A file operation failed in Windows | model |
| [`INTERNAL`](#internal) | Anything else, for example Windows gave no picture of the screen | depends |

### `EMERGENCY_STOPPED`

**Message:** `EMERGENCY_STOPPED: Global kill switch is active. Reset emergency stop before resuming.`

**Meaning:** the emergency stop is on. It was triggered with Ctrl+Alt+F12 or Ctrl+Alt+Pause, the **Stop** button of the status pill or of the console, or the tray menu. The pill stops only the server it belongs to. The others stop every DeskUse server on this Windows desktop, and a server that starts while such a stop is in force is stopped too. (A server with `--no-guards` stands alone: it neither hears the others nor passes a stop on.) Every tool except `desktop_status` (action `status`) returns this code. Running shell sessions and tracked processes started by the AI were ended; a batch stops before its next step. With strict approvals, every "allow similar" grant given before the stop has ended; resuming does not bring it back.

**Model:** stop and tell the person. Do not retry.

**You:** when you want the AI to continue, press resume in the status pill, the console or the tray menu. There is no hotkey to resume, and an emergency stop never ends by itself. The pill fades after a while; the next refused call shows it again. See [human control](../concepts/human-control.md).

- **Several servers:** one resume, at any of them, lets all go on that were stopped together. It reaches only servers that run from the same `deskuse.exe` file, and not one with administrator rights if the server you resume has none. Such a server shows its own pill then, with **Resume**. A server that you had taken over before the stop goes back to `HUMAN_TAKEOVER`, unless you press resume at that very server. One that was stopped with its own pill stays stopped until you resume it there.
- **stdio mode** has no console and no tray. If the pill is off there too (`control_guard.overlay.status` or `--no-guards`), and no other server can resume it, restart the server, for example by reconnecting it in your AI client.

### `HUMAN_TAKEOVER`

**Message:** `HUMAN_TAKEOVER: User manually took over desktop control.`

**Meaning:** the engine is in human takeover. You started it from the console or the tray, or the model called [`request_human`](./tools.md#desktop_request_human). Every tool except `status` returns this code; shell sessions and tracked processes were ended. With strict approvals, every "allow similar" grant given before the takeover has ended.

**Model:** wait for the person to say they are done. Do not retry in a loop. To wait inside the call, use `request_human` with `timeout_ms`; in a batch the next step then follows.

**You:** finish the manual step, then press resume in the status pill, the console or the tray menu. A takeover never ends by itself. A stop and resume at another DeskUse server does not end it either. In stdio mode the pill is the only place to resume; without it, restart the server.

### `USER_CONTROL`

**Message:** `USER_CONTROL: Physical mouse or keyboard input detected (<reason>); control yielded back to the user.`

**Meaning:** you are using the physical mouse or keyboard, so the AI does not. Three cases:

| Case | `<reason>` | Ends |
| --- | --- | --- |
| You clicked, pressed a key, turned the wheel or moved the mouse while the AI was sending input. This pauses the AI. | `physical mouse button click`, `physical keyboard press`, `physical mouse wheel` or `physical mouse movement` | By itself after `control_guard.resume_after_idle_sec` (10 seconds by default) without input, or when you press resume. |
| You were typing or moving the mouse when an action was about to begin or a window was about to come to the front, and went on for about 4 seconds. | `the person is typing or moving the mouse` | By itself, once you pause for `control_guard.human_yield_cooldown_ms` (1500 ms by default). |
| The same, while you are in control at another DeskUse server: its AI has asked you for something, or you paused it. The call waits longer then: for as long as the pause has to be. | `the person is doing something that another AI app has asked them for` | By itself, once you pause for `control_guard.resume_after_idle_sec`, or for 10 seconds when that is 0 or the status pill is off. |

A call that meets a pause waits up to 45 seconds for control to come back. It ends with `USER_CONTROL` only if that does not happen in time, or not by itself at all:

- You interrupted the AI again within 30 seconds after control had gone back to it by itself. Then only resume ends the pause.
- `resume_after_idle_sec` is `0`, or the status pill is turned off (`control_guard.overlay.status`).

If control does come back in time, looking is simply repeated and any other call ends with [`CONTROL_RETURNED`](#control_returned).

When a long text was interrupted, the reason also says how much of it was typed: `…; 128 of 600 characters were typed`. In a batch the reason can be `the person stopped the AI during this batch`: you stopped it, or turned on look only, between two steps.

What the AI does [in the background](./tools.md#working-in-the-background) is not paused by your input, and `observe` with a `target_window` does not end with this code while you go on: it looks at the window where it is.

**Model:** stop, tell the person, and wait for them. Do not retry in a loop.

**You:** press resume in the status pill, the console or the tray menu when you want the AI to continue. Human yield is off with `serve --no-guards` or `control_guard.enable_human_yield: false`. See [human control](../concepts/human-control.md).

### `CONTROL_RETURNED`

**Message:** `CONTROL_RETURNED: The person used the PC (<reason>), so this action was not carried out, or not to its end. They have stopped since, and control is back. The screen may have changed: call observe, then go on with the task.`

**Meaning:** you used the mouse or keyboard, the call waited, and control has gone back to the AI. The action was not carried out, or only in part: a drag was let go, a text was typed up to some point. It is not repeated by itself, because the screen may look different now.

`observe`, `list_windows`, `find`, `read`, `zoom` and `wait` change nothing. They are repeated by the server and do not end with this code.

A batch keeps the code `USER_CONTROL` for the step that was interrupted, and says `"control": "returned"` next to it; see [Batch failures](#batch-failures).

**Model:** call `observe`, look at what was done and what was not, then go on with the task. Do not repeat the action without looking: half of a text may be in the field already.

**You:** nothing to do. To keep control, press **Stop** in the status pill, or pause the AI in the console or the tray menu.

### `LOOK_ONLY`

**Message:** `LOOK_ONLY: The person lets the AI look, but not change anything: no mouse, no keyboard, no windows, no programs, no commands, no files, nothing in the browser. Nothing was done. …`

**Meaning:** "Look, but do not touch" is on: the setting `control_guard.look_only`. Every action that changes something is refused:

| Area | Refused | Still works |
| --- | --- | --- |
| Desktop | `click`, `move`, `type`, `hotkey`, `scroll`, `drag`, `focus_window`, `window_control`, `launch_app`, `switch_mode`, clipboard writes, and any call that would have to bring a window to the front or show a minimized one | `observe`, also with `background: true`, `list_windows`, `find`, `read`, `zoom`, `wait`, `status`, clipboard reads, `lock_target` and `unlock_target` of `window_control` |
| Commands | `shell_start`, `shell_input` | `shell_read`, `shell_kill`, `sys_list_processes` |
| Files and documents | `fs_write`, `fs_edit`, `doc_excel_write`, `doc_word_write` | `fs_list`, `fs_read`, `fs_search`, `doc_excel_read`, `doc_word_read`, `doc_pdf_read`, `doc_csv_query` |
| Browser | `browser_navigate`, and the `chrome_*` actions that act | `browser_list_tabs`, `browser_dom_snapshot`, `browser_scrape`, and the `chrome_*` actions that only read |
| The person | | `point`, `notify`, `request_human` |

The steps of a batch are checked one by one. `save_as` is refused, because it would replace a recipe.

When you turn it on, commands and tracked programs that the AI has started are ended, as with a takeover. An approval question that is open ends with this code, and "allow similar" grants are void.

**Model:** do not try another way to do the same. Tell the person what you would do, or show them where with [`point`](./tools.md#desktop_point).

**You:** to let the AI act again, turn off "Look, but do not touch" in the tray menu or in the console under **Settings**. It holds at once, without a restart. In `config.json` it is [`control_guard.look_only`](./config.md#control_guard); an edit of the file by hand counts from the next start.

### `CANCELLED`

**Message:** `CANCELLED: The client took this call back; it was ended where it was.`

**Meaning:** the client sent `notifications/cancelled` for this call, ended its session, or the app that started a stdio server was closed. Input that was under way stops, and every key and button that the server held is let go. A waiting approval prompt goes away. A `shell_start` that was not answered yet ends its command. What was done before that stays done.

The client gets no answer to a call that it took back, so a model normally never sees this code. It can appear in the action log, in the words `the client took it back or went away before it had ended`.

**Model:** nothing to do for the call itself. Call `observe` before the next action, because the action may have been carried out in part.

**You:** nothing to fix.

### `POLICY_DENIED`

**Message:** `POLICY_DENIED: <reason>`

**Meaning:** the action was refused. It is not retried and was not executed. Causes:

- an always-denied (L4) policy rule: deny patterns in commands or typed text; starting this program as a server or guest agent from the shell or launch tools (``Starting another DeskUse server or guest agent (this program with `serve`, `guest-agent` or no subcommand) from the shell or launch tools is forbidden.``), or running `deskuse connect` there; sensitive windows (password managers, credential prompts; the message names the program, not the title, for example `Clicking a blocked/sensitive window (<program>) is forbidden.`), password fields (clicked, targeted by `type` in whatever way, or holding the keyboard focus when `type` has no target), protected system paths, the server's own secret files, writes outside `system_tools.allowed_roots`, the action rate limit (`Exceeded action rate limit (300 actions/min).` by default);
- a GUI action or direct observation aimed at the server's own windows, tray, console, sign-in page, consent or error page, approval dialog or, in HTTP mode, the server's terminal;
- `window_control` on a sensitive window, its child or a dialog it owns, for every operation except `unlock_target`: `window_control '<operation>' on blocked/sensitive window '[REDACTED_SENSITIVE_WINDOW]' (<program>) is forbidden.`;
- an action on a numbered element whose position now lies in a sensitive window: `The cached element's position is now inside a blocked/sensitive window (<program>); acting there is forbidden.`;
- `find`, `read`, `zoom`, `point`, or a control named with `find`, in a sensitive window: `Looking into the blocked/sensitive window '[REDACTED_SENSITIVE_WINDOW]' (<program>) is forbidden.`;
- `read` of a whole window while a sensitive dialog of it is open: `A blocked/sensitive dialog of '<title>' is open, so the text of this window cannot be read as a whole. Read one control of it with 'find'.`;
- `type` into something whose click put the keyboard focus into a password field: `The click put the keyboard focus into a password field; nothing was typed. …`;
- a folder for the clipboard that holds a link or a file that must not be read: `The folder '<path>' cannot be copied: …`;
- a disabled tool group: `tool group '<group>' is disabled in config.json`;
- a browser tool with a URL that is not `http://` or `https://`, the server's own console, local API or OAuth address (`browser_navigate`), any loopback URL or host name that resolves to one (`browser_scrape`: `Scraping local loopback addresses is forbidden (the host name resolves to this PC).`), a tab showing the server's console, local API or OAuth pages, or a tab with a sensitive title (`Reading the content of a browser tab whose title marks it as sensitive is forbidden.`);
- `switch_mode` to `sandbox` or `hyperv` when no guest agent is configured: `Switching to '<mode>' is refused: no guest agent has been configured by the person at the PC (isolation.guest_agent_host in config.json still points at this PC itself). The mode stays '<current>'.`;
- a shell `cwd` inside the server's data folder.

**Model:** do not retry the same action or work around it. Tell the person what was refused and why.

**You:** if the action was legitimate, change `policy.yaml` or `config.json` (some built-in rules cannot be removed). See [policy reference](./policy.md) and [customize the policy](../guides/customize-policy.md).

### `APPROVAL_DENIED`

**Message:** `APPROVAL_DENIED: <feedback>`, or `APPROVAL_DENIED: User explicitly denied the action.`

**Meaning:** strict approvals are on (`--strict-approvals` or `"autonomous_mode": false`), the action needed approval (L3), and it was denied: you chose **Deny** in the Windows dialog or in the console, or closed the dialog; an **Allow once** in the Windows dialog that came while the server was sending mouse or keyboard input, or within 1.5 seconds after it with no physical input in between, also counts as **Deny**; or you stopped the AI while the prompt was open. An emergency stop or a human takeover denies every prompt that is waiting at that moment, with the feedback `The person stopped the AI (emergency stop or human takeover) while this action was waiting for approval, so it was not approved. Do not repeat it unless the person asks.` Such a prompt stays denied after you resume. (When you turn on look only, open prompts end with [`LOOK_ONLY`](#look_only) instead.) Approvals are off by default, so this code appears only in strict mode.

**Model:** do not repeat the action. Ask the person how to proceed; the feedback text, if any, says why.

**You:** nothing to fix. See [strict approvals](../guides/strict-approvals.md).

### `APPROVAL_TIMEOUT`

**Message:** `APPROVAL_TIMEOUT: User approval timed out after <n>s (fail-closed).`

**Meaning:** strict approvals are on and nobody answered the prompt within `default_approval_timeout_sec` from `policy.yaml` (60 seconds by default). The action was not executed.

A server that an app started over stdio asks with the Windows dialog. With `--no-native-dialog` it has no place to ask, so every L3 action ends with this code.

**Model:** tell the person an approval is waiting or was missed; retry only after they say they are ready.

**You:** answer the dialog or the console card in time. In stdio mode, start the server without `--no-native-dialog`. See [strict approvals](../guides/strict-approvals.md).

### `ELEMENT_NOT_FOUND`

**Message, for a number:** `ELEMENT_NOT_FOUND: SoM element_id=<n> not found in latest observation.`

**Message, for a name:** `ELEMENT_NOT_FOUND: Nothing in window '<title>' (<program>) says '<text>'. <what it may be> Call observe to see what is there.`

**Message, for `menu`:** `ELEMENT_NOT_FOUND: 'File' of window '<title>' (<program>) has no entry 'Print', or more than one. Nothing was chosen. What it has is listed below.`

**Meaning:** there is no such control or entry.

- **A number:** `element_id` is not in the observation named by `observation_id`, or in the latest observation, or there is no observation yet in the current isolation mode.
- **A name:** nothing in the window fits `find`, together with `role` and `near`. Also when the text of `near` is not on the screen. Which places were searched is described under [Naming a target](./tools.md#naming-a-target).
- **What it may be,** in the message for a name:
  - `It may be scrolled out of sight: scroll with the same 'find' looks further.` Not every program can bring a control into view by its name.
  - `There is a Text with this name: look for it without 'role'.` Some programs, and many web pages, do not tell of a check box or a radio button itself, only of its label.
  - `The program has not told of everything in time, so it may be there: call again.`
  - `Other windows cover this browser completely, and it tells nothing of a page that was not in view before: …` The page itself shows up as soon as a strip of the window can be seen.
- **An entry of a closed menu:** the message for a name goes on with `The menus of the window have it, or something like it: click with 'menu' and one of the ways below, which works without opening the menu.` The second `text` item has the ways, for example `File > Export as PDF`. This is said only for menus that Windows draws.
- **`type` at a drop-down list:** none of its entries says the text, or the list did not open or shows none. The second `text` item lists the entries. `None of those that were seen says that, but its list could not be looked through to the end` means that the entry can still be there.
- **`click` with `menu`:** a name on the way is not there, or fits several entries. The second `text` item lists the entries of the menu where the way ended. Where nothing of that menu can be read, the message ends with `Nothing of it can be read; call observe to see what is there.` Or the entry is there and cannot be used now: `The program does not offer '<way>' now: the entry is gray. Nothing was chosen.`
- **`scroll` with `find`:** the message says whether the view was scrolled as far as it goes, there is more to come, or none of the rows in the lists of the window says it, also of those that cannot be seen. When there is more to come, the same call goes on from there.

The action `find` does not end with this code. It answers with `"found": 0`, and with `in_menus` when a menu has it.

**Model:** for a number, call `observe` and use one from the new result. For a name, do what the message says. Else check that `target_window` is the right window, try fewer words, or call `observe` to see how the control is called. For an entry of a menu, take a name from the list; a gray entry needs something else first, for example a selection.

### `STALE_ELEMENT`

**Message:** `STALE_ELEMENT: <reason>`, usually ending in `call observe again.`

**Meaning:** the server refused to act on something that may have changed. Causes:

- the observation that `element_id` comes from is more than 60 seconds old;
- it was taken in another isolation mode;
- another window covers the target point (`is occluded by window …`), or all places where the control could be hit;
- something else in the same window lies over the control: a banner, a dialog or an open list in a page, when scrolling does not free the control (`Something else in the page lies over this control, …`, or `… over a part of this field, …` for a date), or another control of the program (`Another control of the window lies over this one, …`);
- the control has moved, and looking for it in its window did not lead to exactly one control of the same kind, name and automation ID;
- a page answered while a date or a time was typed: it opened a dialog, moved the cursor on to another field, or drew the field anew (`The page has opened a dialog …`, `The page has moved the cursor on …`, `This field has changed while the date or time was typed, …`). A part of the date can be in the field, so look at it first;
- several controls have this name, and what stood beside the one with the number is beside none of them now (`Several controls have the name of element #<n>, …`);
- no window is at the target point;
- the element's name changed (`SoM element #<n> no longer matches the control at its position; call observe again.`; the message quotes neither name), or it became a password field (`SoM element #<n> is now a password input; refusing stale action.`);
- the program at the target did not answer the live UI Automation check in time (`The program at the target does not answer (…); wait a moment and call observe again.`), or, for `type`, the control could not be checked (`The control at the target could not be checked before typing (…)`);
- with strict approvals, something else is there after the person was asked: `What <tool> was aimed at changed while the person was asked for approval; nothing was done. Call observe again.`;
- a `type` call without a target could not find out which control has the keyboard focus: no answer in time, no UI Automation, an error for the focused control, or a password flag that cannot be read (`Could not check which control has the keyboard focus before typing (…); refusing to type into an unverified control.`), so the password-field check could not run;
- a UI Automation action reported that the element is gone, or that it no longer has the name it was observed with (`UIA element no longer has the name it was observed with; refusing stale invoke`);
- for the `chrome_*` tools: the tab moved to another site since it was checked, the element reference is from an earlier `chrome_read_page`, another element is at the click point (or has the keyboard focus) than the one DeskUse checked a moment before, or the page gave that element another text (nothing was pressed then), or Chrome ended DeskUse's debugger session in the middle of the call (`Chrome detached DeskUse's debugger from this tab while the call was running`). The last one happens when another extension shows a frame of its own in the page, such as a password manager's autofill menu; the action may have been carried out only in part.

**Model:** call `observe` again and retry with the new numbers, or name the control with `find`, which looks for it at that moment. If a window covers the target, move or close it first, or ask the person. For a `chrome_*` tool, look at the page again with `chrome_screenshot` or `chrome_read_page` before repeating the action.

### `STALE_OBSERVATION_ID`

**Message:** `STALE_OBSERVATION_ID: observation_id='<id>' not found or expired from cache; call observe again.` (or `belongs to mode '<a>' instead of active mode '<b>'`)

**Meaning:** the server keeps the 24 most recent observations, including the screenshots attached after actions and the pictures of `zoom`. The ID is older than that, unknown, or from another isolation mode.

**Model:** call `observe` and use the new `observation_id`, or omit `observation_id` to use the latest observation.

### `WINDOW_NOT_FOUND`

**Message:** `WINDOW_NOT_FOUND: Window handle hwnd=<n> is invalid or no longer exists.`

**Meaning:** the `hwnd` given does not exist any more, or the window locked with `window_control` `lock_target` was closed (the lock is then cleared). `window_control` also returns it when the window, its top-level window or the window that owns it cannot be described; nothing is done then. The same code comes when Windows does not carry out the operation, for example because the window hangs.

**Model:** call `list_windows` to find the window again, or use `target_window`.

### `FOCUS_FAILED`

**Message:** `FOCUS_FAILED: <reason>`

**Meaning:** the server could not make sure that input goes to the intended window, so it sent nothing. Causes:

- `No visible window matched target_window='<text>'`. If an action was carried out in the last 2.5 seconds, the window was waited for until then;
- the window could not be brought to the foreground after two attempts (`refusing to send blind input`), for example because it hangs or another program holds the foreground;
- a window lookup or foreground check took longer than 3 seconds;
- an action without a target found no foreground window, or `find` had no window to look in;
- `read` with `selection` was asked for a window that is not in front (`'<title>' is not in front, so its selection cannot be read. …`);
- typing or a hotkey without `target_window` or `hwnd` while a browser window showing an AI chat (Gemini, AI Studio, Claude, ChatGPT) is in front (`Refusing keyboard input into AI host browser …`).

**Model:** send no input. Call `list_windows`, then retry with an exact `target_window` or `hwnd`. If it keeps failing, stop and ask the person.

**You:** restore or click the target window once, close dialogs that keep the focus, then let the AI retry.

### `INPUT_BLOCKED`

**Message:** `INPUT_BLOCKED: <reason>`

**Meaning:** Windows does not let the mouse and keyboard input of DeskUse through, so nothing useful can be sent. Three cases:

| Message begins | Cause | What you can do |
| --- | --- | --- |
| `The window in front belongs to '<program>', which runs with administrator rights` | Windows drops all input from programs with fewer rights while such a window is in front, wherever the input is aimed. Nothing was sent. | Bring another window to the front, or start DeskUse as administrator. When nobody has used the PC for ten seconds, a call with `target_window` takes the front by itself. A window behind it can be used [in the background](./tools.md#working-in-the-background). |
| `'<program>' runs with administrator rights, and Windows lets no program without them use its windows.` | The call wanted to use the window of such a program in the background. Nothing was done. | Do this step yourself, or start DeskUse as administrator. |
| `Windows did not take the mouse or keyboard input.` | The desktop is locked or disconnected, shows a UAC prompt, or another program blocks input. | Unlock the PC, open the Remote Desktop window again, or answer the prompt. |

A key or button that the server held at that moment is let go as soon as Windows takes input again.

**Model:** do not retry. Tell the person what the message says and wait for them. [`status`](./tools.md#desktop_status) says in `desktop` whether the desktop can be used again. Looking may still work.

### `AMBIGUOUS`

**Message, for windows:** `AMBIGUOUS: Multiple windows matched target_window='<text>'; specify exact 'hwnd' or a more specific 'target_window'. Candidates: [hwnd=… '…' (…); …]`

**Message, for controls:** `AMBIGUOUS: <n> controls fit '<text>' in window '<title>'. Say which one: with 'nth', with 'near' (a text next to it), with 'role', or with more of its name.` When `nth` is larger than their number: `'nth' is <nth>, and only <n> controls fit '<text>' in window '<title>'. These can be meant:`

**Meaning:** what the call names is not exactly one thing. Nothing was done.

- **Windows:** `target_window` matched more than one visible window. Up to six candidates are listed in the message with their `hwnd`, title and process name.
- **Controls:** several controls fit `find` equally well, or `nth` is larger than their number. For an end of a drag the message names the parameters with their prefix, for example `end_nth`.

The controls are listed in a second `text` item, inside the untrusted-content marker: the first 20, with the `nth` to use and their place in the last picture.

```text
nth=1: Button 'Delete' at [860, 212, 918, 236]; nth=2: Button 'Delete' at [860, 244, 918, 268]
```

A control that the last picture does not show is listed without a place. In a batch this list is the field `screen` of the failed step.

**Model:** for windows, retry with the `hwnd` of the right candidate, or a longer title. For controls, retry with `near` if there is a text next to the right one, else with `nth`. If it is not clear which one is meant, look with `observe` or ask the person.

**Client:** show the model both text items. Without the second one it has to look at the screen again.

### `INVALID_PARAMS`

**Message:** `INVALID_PARAMS: <reason>`

**Meaning:** the arguments are missing, wrong, or refer to something that does not exist. Common reasons:

- a required argument is missing (`missing 'text'`, `click requires 'find', 'element_id', 'menu' or both '(x, y)' coordinates`, `window_control requires 'window_action' …`);
- `desktop_clipboard` called directly without a valid `action` (`missing 'action' for clipboard (expected "read" or "write")`, `unknown clipboard action '…' (expected "read" or "write")`);
- `type` of something else than a date into a field for one (`This field takes a date, written like 2026-12-24. Nothing was typed.`; the same for a time and a month), of a date that does not exist, or that a field of a page does not allow (`… its month can only be from 3 to 10. Nothing was typed.`), or of something else than a number between its limits into a slider;
- a `filter` on `list_windows` or `browser_list_tabs` that is not a string (`'filter' must be a string`) or longer than 256 characters (`'filter' is too long (at most 256 characters)`);
- an unknown tool or action (`unknown tool or action '<name>'. The actions are: …`), or an unknown operation of `window_control` (`unknown window action '<name>' (one of: …)`);
- `find` without a text or with more than 200 characters, an empty `near`, or an unknown `role`;
- `menu` together with `find`, `element_id` or coordinates (`say what to click either with 'menu', or with …`), or a way that is empty or has more than 8 names (`'menu' needs the way to an entry, …`);
- `batch` problems: no steps, more than 50, a nested `batch`, or an unknown `on_fail`;
- recipes: there is none with this name (the message lists the names), a gap has no value (`'values' lacks: …`), or steps that cannot be kept (`this cannot be kept as a recipe: …`), for example a step in a page of Chrome;
- a key that does not exist (`key 2 of 2 is not one that can be pressed; …`; the message does not repeat the key), or one that cannot be held during a mouse action;
- `background: true` without a window (`In the background it has to be said which window is meant: …`);
- `repeat` with a high-risk shortcut (`'alt+f4' can close or start something, so it is pressed only once per call`);
- an unknown `until`, `level` or `clipboard_action`, a `region` that is not `[left, top, right, bottom]`, more than 200 points in `via`;
- a `path` for `wait` or `paths` for the clipboard that are not absolute, more than 50 paths, or a folder with more than 5,000 files;
- a point that is not on any monitor (`does not lie on any active monitor`);
- files: the path does not exist (`fs_list`), is a folder (`fs_read`), is larger than `system_tools.max_file_read_bytes`, or `fs_edit` found `old_text` zero or several times;
- shell: unknown or ended session, or stdin closed because the session was not started with `interactive: true`;
- an invalid regular expression or glob, an unknown sheet, a file that is not a valid `.docx`, PDF or CSV, an unknown Chrome tab, an unknown isolation mode;
- a document over a reader's limit: a Word or spreadsheet file over 64 MiB or a PDF over 256 MiB (`'<path>' is <n> bytes; this reader accepts files of at most <limit> bytes`), a zip container with more than 10,000 entries (`the document has <n> zip entries; at most 10000 are accepted`) or parts that unpack too large (`the document unpacks to more than the document readers accept (one part at most 268435456 bytes, all parts at most 536870912 bytes)`), `word/document.xml is larger than 67108864 bytes when unpacked`, `word/document.xml nests elements deeper than 256 levels`, a sheet whose used area exceeds 5,000,000 cells (`sheet '<name>' spans <n> cells (its used area, including empty cells in between); at most 5000000 are loaded`), a CSV record over 16 MiB (`CSV read failed: …`); a `browser_scrape` response that announces more than 64 MiB (`the response announces a body far larger than the 8388608 bytes this tool reads`).

**Model:** read the message, fix the arguments and retry.

### `TIMEOUT`

**Message:** `TIMEOUT: <reason>`

**Meaning:** something did not happen, or did not finish, in time:

- **`wait`:** what the call waited for did not come: `Waited 8.0 s: nothing says 'Done'. Call observe to see what is there instead.` The message says what was missing: a control, a window, a complete file, a change, or a still screen. It can also mean that DeskUse could not tell: `the program did not answer, so it is not known whether 'Done' is there`. Or, with `gone`: `The program did not answer, or its text could not be read.` When nothing says it, the message goes on with [what it may be](#element_not_found). In the background, a browser that other windows cover completely shows no change, and the message says so. If no window had the name in `target_window`, the message says that. Versions up to 2.1.1 answered `matched: false` instead, which counted as a success.
- **A program that is busy:** `Window '<title>' (<program>) does not answer, so it is not known whether anything there says 'Save'. Nothing was done.` The call has waited for about 2.5 seconds. In the background also `The program does not answer in time, so nothing was done.`: it was asked to act, and has not begun with it for 2 seconds.
- **Another AI app:** several DeskUse servers share this desktop, and another one kept using it: `Another AI app has been using this desktop for 45 s, so nothing was done. Try again later, or ask the person which of the two should go on.` The other server may also be waiting for an approval.
- **`type` of a date or a time:** `This field did not follow the keys in time, so not all of it was filled in. …` or `The program does not tell what this field shows, so nothing more was typed. …` The program was too busy. Look at the field before you type it again.
- **UI Automation:** an action (Invoke or SetValue) started but did not confirm in time. The server then sends no mouse or keyboard input as a fallback, because the first action may already have taken effect (for example a dialog opened).
- **`menu`:** `The program did not answer when it was asked for its menu. Nothing was chosen.`
- **A picture of a window that others cover:** `the program does not answer, so there is no picture of its window`. When only a window inside of it hangs, the message says `a part of the window does not answer`, and the other controls can still be used by name.
- **Chrome DevTools:** a command took more than 10 seconds.
- **Shell:** writing to a shell session's stdin timed out because the process does not read it.

**Model:** after a `wait`, call `observe` to see what is there instead. If the program is still working, wait again, with a larger `timeout_ms` (at most 30000). When another AI app uses the desktop, try again later or ask the person. In the UI Automation case, call `observe` to see what happened before you retry; do not repeat the action blind.

### `NOT_SUPPORTED`

**Message:** `NOT_SUPPORTED: <reason>`

**Meaning:** what the call asks for cannot be done here. On the desktop:

| Message | Cause | What to do |
| --- | --- | --- |
| `'<action>' works on the desktop of this PC only; use observe in a guest mode.` | `read`, `zoom` or `point` in a guest mode. | Use `observe`. |
| `files can only be put on the clipboard of this PC` | `clipboard` with `paths` in a guest mode. | Copy the file in the guest. |
| `The guest agent is an older version that cannot do this (…).` | `move`, `modifiers`, `hold_ms`, `repeat` or `via`, and the guest runs DeskUse 2.1.1 or older. | Update DeskUse in the guest. |
| `The drawn pointer is turned off on this PC, so nothing can be pointed out.` | `point` while `control_guard.overlay.pointer` is off, or with `--no-guards`. | Describe the place in words. |
| `The text cannot be read: …` | `read` of a password field, or of a program that does not answer. | Do not try another way for a password field. |
| `… cannot be done in the background, so nothing was done. Call it again with background=false to bring the window to the front.` | Only real input does it: a drag, a right click, `type` without a field where the program does not tell where its cursor is, and [more](./tools.md#working-in-the-background). | Call it again with `background: false`. The window comes to the front then. For `type`, naming the field is enough in most cases. |
| `The click did not put the cursor into …, so nothing was typed. …` | `type` at a control that takes no text, for example a label that belongs to no field. | Name the field, for example by its number in `observe`. |
| `This field is read-only, so nothing was typed.`, `This field is disabled, so nothing was typed.` | `type` into a field that nobody can change now. | Look for what makes it available, or use another field. |
| `This is a box to tick, and it takes no text, …`, `This is a colour, and it takes no text, …` | `type` at a control that is used in another way. | Do what the message says. |
| `This entry of the list is disabled, so nothing was chosen.` | `type` with the text of an entry of a drop-down list that cannot be chosen. | Choose another entry. |
| `The order of the parts of this field is not known, …` | `type` of a date into a field that shows it in a way DeskUse cannot read, for example with two digits for the year. | Click a part of the field and use the arrow keys. |
| `This field does not show whether its time is before or after noon, …` | `type` of a time into a field that counts its hours to 12 and does not say which half of the day it means. The time could be wrong by half a day. | Click a part of the field and use the arrow keys. |
| `This field did not take this date or time, so it says again what it said before. …` | `type` of a date or a time outside of the limits of the field, or one that its program changes into another. | Use one that the field allows. When the message says that it could not be put back, look at the field first. |
| `This menu opens only in the window in front, so nothing was done. …` | A click in the background on a menu that Windows draws. | Choose the entry with [`menu`](./tools.md#entries-of-menus), which works there. |
| `A dialog of this window is open, and the window takes nothing until that is closed.` | A click, a text or a `menu` for a window that waits for the answer to one of its own dialogs. | Call `observe` and answer the dialog first. |
| `… draws the entries of the menu '…' itself, so their names cannot be read. …` | `menu` in an older program whose menu entries have no names. | Open the menu with `find` and `role: "menuitem"`, with `background: false`, and click the entry in the picture. |
| `Using a menu of a window that has one open cannot be done in the background, …` | `menu` with `background: true` while a menu of that window is open, for example because the person has opened it. | Call it again with `background: false`, which closes the open menu first, or a little later. |
| `No text was found in this window, …` | `read` found nothing in any way. | Use `observe` or `zoom`. |

From the `chrome_*` tools of the [Chrome extension](../guides/chrome-extension.md), when the extension cannot be used as it is:

| Message begins | Cause | What to do |
| --- | --- | --- |
| `The DeskUse Chrome extension is not connected.` | No running host: Chrome is closed, the extension is not loaded, or `chrome-install` was never run. | Follow the setup steps in the message. |
| `The Chrome extension bridge was set up from another copy of DeskUse` | The host that Chrome started is another file than the server, in another folder or under another name. Only the same program may use the bridge. | Run `chrome-install` from the copy that serves, then reload the extension. |
| `The DeskUse extension in Chrome is older than this deskuse.exe` | The loaded extension lacks checks this server relies on. | Run `chrome-install` again; it updates the extension and reloads it. |
| `Only DeskUse itself may use the Chrome extension bridge` | The host refused the process on the other end of its pipe. | Use the bridge through a DeskUse server started from the installed `deskuse.exe`. |
| `Chrome does not let DeskUse act in this tab right now` | Another extension shows a frame of its own inside the page, for example a password manager's "save this login?" bar or autofill menu. While it is there, Chrome refuses the debugger that screenshots, clicks and typing need. DeskUse waits about a second for it to go away before it answers with this error. | Close that bar or menu in the tab, or let the AI open the address in a new tab. Reloading usually brings the bar back. |

A minimized Chrome window (for screenshots) and a page the extension cannot reach, such as a `chrome://` page, are reported with this code too.

With `control_guard.prefer_background`, a call that left `background` open does not end with the messages about the background: it is carried out in front.

**Model:** do not repeat the same call. Do what the message says, or tell the person what it asks for.

### `IO_ERROR`

**Message:** `IO_ERROR: <Windows error text>`

**Meaning:** Windows reported an error for a file operation, for example the file does not exist, access is denied, or the file is in use.

**Model:** check the path (for example with `fs_list`) and retry, or tell the person if access is denied.

### `INTERNAL`

**Message:** `INTERNAL: <reason>`

**Meaning:** a failure that has no specific code. Messages you may see:

| Message contains | Cause | What to do |
| --- | --- | --- |
| `Windows gave no picture of the screen` | The screen cannot be captured: it is locked, the window of the Remote Desktop client is minimized, or the server runs in a session without a desktop. | Unlock the PC, open the Remote Desktop window again, or run the server in your signed-in desktop session. |
| `another program keeps the clipboard busy` | Another program did not let go of the clipboard. | Try again. |
| `The pointer was pulled away again and again` | Another program or the Remote Desktop client keeps moving the mouse pointer, so the mouse input did not happen, or not all of it. | Look at the screen before going on. |
| `the program stopped taking text after <n> characters` | A field took only a part of the text. | Look at the field before going on. |
| `Chrome CDP unreachable at … (launch Chrome with --remote-debugging-port=9222)` | No Chrome with a debugging port at `system_tools.chrome_cdp_url`. | Start Chrome yourself with that port. See [Chrome through the debugging port](../guides/chrome-cdp.md). |
| `failed spawning shell` | PowerShell, `pwsh` or cmd could not be started. | Check that the chosen shell is installed. |
| `tasklist failed`, `taskkill failed` | A Windows tool failed. | Retry; report it if it persists. |
| `failed opening spreadsheet`, `PDF text extraction error`, `xlsx save failed` and similar | A document could not be read or written. | Check the file. |
| `Guest Agent` | The guest agent in `sandbox` or `hyperv` mode could not be reached or answered badly. | Check the guest agent, or switch back to `host`. |

**Model:** report the message to the person; retry only if the cause is clearly temporary.

## Batch failures

When a step of a [`batch`](./tools.md#batch) fails, the batch stops there and returns `isError: true`. (A step with `on_fail: "continue"` does not stop it. If the batch then reaches its end, `isError` is `false`, `ok` is `false`, and `failed_steps` says how many failed.) Instead of the shape above, the text item (inside the untrusted-content marker, with a picture of what the last step has led to, unless `return_screenshot` is `false`) contains:

| Field | Meaning |
| --- | --- |
| `ok` | `false` |
| `completed_steps` | Number of steps that worked. |
| `failed_step` | 1-based number of the failed step. |
| `error_code` | The code of the failure, when the step failed with one of the codes above. |
| `error` | The message. |
| `control` | `returned` when you interrupted the batch and control has come back since. The batch waits for that up to 45 seconds. |
| `hint` | What to do then: observe, and go on with the task. |
| `steps` | Log of each step run: `step`, `action`, `ok`, and `summary` and `output`, or `error_code` and `error`. For `AMBIGUOUS` between controls, and for `ELEMENT_NOT_FOUND` with a menu, also `screen`: the list of these controls or entries. |

If the AI was stopped between steps (`EMERGENCY_STOPPED`, `HUMAN_TAKEOVER`, `USER_CONTROL`), `error_code` holds that code, and there is no screenshot unless control has come back.

**Model:** the steps before the failed one are done. Do not send the whole batch again; look at the screenshot and go on from there.

## JSON-RPC errors

These are protocol errors, returned as a JSON-RPC `error` object instead of a result.

| Code | Message | When |
| --- | --- | --- |
| `-32700` | `Parse error: …` | The request is not valid JSON. Over HTTP: status `400`. The reply has no `id` member. |
| `-32600` | `Invalid Request: …` | `jsonrpc` is not `"2.0"`, the request object is malformed (for example without `method`), `"id"` is `null`, the message is not an object or array, the batch is empty, or `initialize` is inside a batch. Over HTTP, a message that is refused as a whole has status `400`. |
| `-32601` | `Method not found: <method>` | An unknown method with an `id`. |
| `-32602` | `missing tool name` | `tools/call` without `params.name`. |
| `-32603` | `Internal error in this tool call` | A bug in the server ended this call. The server goes on. The details are in its log. |

Both transports take several requests in one message (a JSON-RPC batch, part of protocol version 2025-03-26). Over stdio each message is one line.

An unknown tool name in `tools/call` is not a JSON-RPC error: it returns a result with `INVALID_PARAMS`.

## HTTP errors

Status codes of the HTTP endpoints. Full route list: [HTTP reference](./http-api.md).

| Status | Body or header | When |
| --- | --- | --- |
| `401` | `{"error": "unauthorized", …}` and `WWW-Authenticate: Bearer resource_metadata="…"` | `/mcp` without an accepted Bearer token. Start the client's OAuth sign-in. |
| `401` | `{"error": "invalid_token", …}` and `error="invalid_token"` in `WWW-Authenticate` | `/mcp` with an expired, revoked or unknown token. Refresh the token or sign in again. |
| `404` | `{"error": "session_not_found", …}` | `POST /mcp` with the `Mcp-Session-Id` of a session the client ended with `DELETE /mcp`. Send `initialize` again. An ID the server does not know (for example after DeskUse restarted) is not refused: it carries on as a session. `DELETE /mcp` with an unknown or already ended ID returns `404` with no body. |
| `405` | `Allow: POST, HEAD, DELETE` | `GET /mcp`. The server offers no event stream; use `POST`. |
| `400` | JSON-RPC error | See [JSON-RPC errors](#json-rpc-errors). |
| `403` | none | A console route (`/ui`, `/api/local/*`) reached through a tunnel or proxy, from another host, with a wrong `Host`, `Origin` or console key, or with a used `/ui/auth` ticket. Open the console from the tray on the PC itself. |
| `413` | none | Request body larger than 4 MiB. |

## OAuth errors

Returned by the OAuth endpoints as JSON `{"error": "<code>", "error_description": "<text>"}`, except where noted.

| `error` | Endpoint and status | Typical `error_description` | What to do |
| --- | --- | --- | --- |
| `invalid_client_metadata` | `/oauth/register`, `400` | `redirect_uris is required`, `too many redirect_uris (max 8)`, `redirect_uri exceeds max length (512 chars)`, `plain http redirect_uri is only allowed for loopback hosts (127.0.0.1, localhost, ::1)`, `unsupported token_endpoint_auth_method '…'` | Fix the registration request. |
| `temporarily_unavailable` | `/oauth/register`, `429` with `Retry-After` | `too many client registrations; retry after <n>s`, `registered client table is full of authorized clients` | Wait and retry. |
| `invalid_request` | `/oauth/token`, `400` | `malformed token request`, `missing code`, `missing redirect_uri`, `missing refresh_token` | Fix the request. |
| `invalid_client` | `/oauth/token` `400`; `/oauth/revoke` `401` | `unknown client_id`, `client_id mismatch`, `missing client_id`, `missing client_secret`, `invalid client_secret` | Register again or send the right client credentials. |
| `invalid_grant` | `/oauth/token`, `400` | `unknown authorization code`, `redirect_uri mismatch`, `PKCE S256 is required`, `missing code_verifier for PKCE`, `PKCE verification failed`, `invalid refresh_token`, `refresh_token expired`, `refresh_token already rotated, or its grace window is over` | Start the authorization again. Use the newest refresh token from each refresh; an older one is accepted again only until its replacement is refreshed or revoked. |
| `unsupported_grant_type` | `/oauth/token`, `400` | `unsupported grant_type: <value>` | Use `authorization_code` or `refresh_token`. |
| `access_denied` | `/oauth/authorize` | (in the redirect URL, not JSON) | The person pressed "deny" on the consent page. |

The consent page itself shows errors as a web page: an invalid authorization request (`400`), a wrong or expired pairing code (`400`, the form is shown again), too many attempts (`429` with `Retry-After`), or a cross-origin submit (`403`). How pairing and lockouts work: [remote authentication](../concepts/remote-auth.md).

## Related pages

- [Tool reference](./tools.md)
- [Troubleshooting](../help/troubleshooting.md)
- [Human control](../concepts/human-control.md)
