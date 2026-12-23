# Security Policy

DeskUse lets an AI model see and operate a Windows PC: it takes
screenshots, clicks and types, runs shell commands, reads and writes files and
drives a browser, using the Windows account that runs the server. Started on
its own with default settings, it can also publish an authenticated endpoint on
the public internet through a tunnel. Please read this page before you run it
on a computer that matters to you.

- [Supported versions](#supported-versions)
- [Reporting a vulnerability](#reporting-a-vulnerability)
- [Scope](#scope)
- [Security design and its limits](#security-design-and-its-limits)
- [Known limitations](#known-limitations)
- [Recommended setup](#recommended-setup)

## Supported versions

| Version | Supported |
| ------- | --------- |
| 2.2.x   | Yes       |
| < 2.2   | No        |

2.2.0 is the latest release; 2.0.0, released on 2026-12-07, was the first. Fixes
are made on the latest release line only, so please reproduce the problem on the
latest release before reporting, and name the version you tested (or the commit,
if you built from `main`).

## Reporting a vulnerability

**Please do not open a public issue, discussion or pull request for a security
problem.**

Report it privately through GitHub:

1. Go to the repository's **Security** tab.
2. Choose **Report a vulnerability**
   ([direct link](https://github.com/huuufu/deskuse/security/advisories/new)).
3. Describe the problem, the affected version or commit, your Windows build,
   the tunnel mode and client you used, and the steps to reproduce. A proof of
   concept helps. Remove real tokens, pairing codes and public URLs from what
   you send.

GitHub's documentation on this form:
[Privately reporting a security vulnerability](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability).
This form is the only reporting channel; the project does not use email for
security reports.

### What to expect

This is a small project with one maintainer. Response times are best effort and
cannot be promised, but we aim to:

- acknowledge your report within **7 days**;
- tell you within **30 days** whether we consider it a vulnerability and how we
  plan to handle it;
- keep you informed in the advisory thread while a fix is prepared.

We ask you to give us **90 days** from your report, or until a fix is released if
that is sooner, before you disclose details publicly. If we cannot fix the issue
in that time, we will tell you and agree on a date together. With your
permission we credit reporters in the published advisory and in
[CHANGELOG.md](CHANGELOG.md).

## Scope

### In scope

- Getting access to `/mcp` or the OAuth endpoints without a valid token, or
  getting a token without the 6-digit pairing code shown on the local machine.
- Flaws in the OAuth 2.1 implementation: PKCE, redirect URI checks, code or
  refresh-token reuse, client registration, revocation.
- Reaching the Console (the local web page at `/ui`) or `/api/local/*` through
  a tunnel or from another machine, or bypassing its loopback, Host and Origin
  checks.
- Ways for the AI (through tool calls) to read or change the server's own
  `config.json`, `policy.yaml`, OAuth store or Tailscale state, to reach the
  Console, or to turn off the emergency stop.
- Ways for the AI (through tool calls) to read or change the files of the
  Chrome extension bridge (`chrome-bridge`, `chrome-extension` and
  `chrome-host` in `%LOCALAPPDATA%\DeskUse`), to use the `chrome_*` tools in a
  tab outside the DeskUse tab group or on a page they refuse, to send text or
  keys to a password field with them, or to keep them working after Stop. The
  limits listed under [Known limitations](#known-limitations) apply.
- Ways around an L4 rule, the protected-window checks, the sensitive-window
  masking or the text redaction of the server's own secrets. Because L4 rules
  are pattern checks (see below), we treat a bypass of a pattern as a hardening
  report unless it also crosses one of the boundaries above.
- Emergency stop, human takeover, user-yield or look-only states that do not
  stop the tool calls they are meant to stop, ways for the AI to give control
  back to itself, and "allow similar" grants that survive an emergency stop or
  a takeover.
- Vulnerabilities in the tunnel sidecar (`sidecars/tsfunnel`) code in this
  repository.
- Problems with the integrity of release artifacts, checksums or build
  provenance attestations.

### Out of scope

- Actions the software performs by design. In the default configuration the AI
  can run any shell command that is not L4-denied, delete or overwrite any file
  your Windows account can change (the protected-folder rule applies to the
  file tools only), send messages and click "buy" buttons without asking. That
  is the documented behavior, not a vulnerability; see
  [Approvals are off by default](#approvals-are-off-by-default).
- A model being persuaded by content on screen or in a web page (prompt
  injection) to take actions the policy allows. Please do report injection that
  makes the *server* bypass a guard.
- Attacks that need code already running as the same Windows user. Such code can
  read `config.json` and the OAuth store, which are stored in plain text, and
  can call the loopback API with the local bearer token.
- Configurations that deliberately remove protections, such as
  `auth.require_auth: false`, running elevated, or an edited policy file.
- The `vdesktop`, `sandbox` and `hyperv` isolation modes not isolating
  anything; this is documented below.
- Issues already listed under [Known limitations](#known-limitations), unless
  you found a way to exploit one with a larger impact than described there.
- Vulnerabilities in Tailscale, Cloudflare `cloudflared`, Chrome, Windows or the
  MCP clients. Please report those to their vendors.
- Volumetric denial of service against a public tunnel URL.

## Security design and its limits

This section describes what the code does today, including the parts that are
weaker than you might assume.

### Approvals are off by default

Every tool call is classified by a local policy engine into five levels:

| Level | Examples | Default behavior | With `--strict-approvals` |
| ----- | -------- | ---------------- | ------------------------- |
| L0 read-only | screenshots, list windows, read files | runs | runs |
| L1 low | normal clicks and typing, launching an allow-listed app, opening an `http(s)` address | runs | runs |
| L2 medium | shell commands that match no high-risk pattern, file and document writes outside protected folders | runs | **runs: never asks**, except about the configuration of an AI client |
| L3 high | typing into a terminal, pressing Enter in a chat app, clicking a "Pay", "Delete" or "Submit" button, `Remove-Item`, `taskkill`, launching a script interpreter or an app that is not allow-listed, opening a loopback address, changing the configuration of an AI client | **runs without asking** | waits for a person to approve; denied after 60 s |
| L4 deny | `format C:`, `diskpart`, deleting shadow copies, writing to `C:\Windows` or `C:\Program Files` with the file tools, touching the server's own secrets | denied | denied |

`autonomous_mode` is `true` in a new `config.json`, so **L3 actions run without
any prompt**. Start the server with `deskuse serve --strict-approvals`, or
set `"autonomous_mode": false` in `config.json`, to get an approval prompt (a
native Windows dialog and a card with a countdown in the Console) for every L3
action. Further limits of the approval flow:

- A server that an app started in stdio mode (`serve --stdio`) has no Console;
  it asks in the Windows dialog. With `--no-native-dialog` it has no place to
  answer, so every L3 action times out and is denied.
- The native dialog can only allow once or deny. "Allow similar for 10 minutes"
  is available in the Console only. Such a grant covers every action of the
  same kind, not only the one shown; for a shell command, every later command
  that contains the same high-risk commands, with any arguments (the same
  delete command on another path). It ends when it expires, when you end it in
  the Console, when the server exits, when look only is turned on, and at every
  emergency stop and human takeover, also when the answer and the stop arrive at
  the same moment; resuming does not bring it back.
- Shell commands that send keyboard or mouse input or drive other windows
  (`input_control_shell_patterns`), a change of isolation mode or of the
  configuration of an AI client, and Enter or Space when the focused control
  cannot be determined are asked every time, with no "allow similar". With strict approvals, on the host desktop, Enter
  and Space, in whatever chord, are rated by the control that has the keyboard
  focus, like a click on it; so they are in a page of the Chrome extension. For a
  window in the background the focus is not known for certain, so they are always
  asked about.
- The prompt says in the language of the interface what is going to happen: the
  control, the shortcut and how often it is pressed, the keys that are held
  during a click, the field a text goes into, the button that Enter or Space
  presses, and the name a control has now if that name is why DeskUse asks and
  the AI saw another one. For a shell command it shows the shell, the folder and
  the command. Characters that cannot be seen are made visible: one that turns
  the writing direction around appears as `<U+202E>`. For an action in Chrome it
  names the element, the mouse button and the number of clicks, the keys, and the
  address of an embedded page that DeskUse cannot look into.
- The prompt shows the whole shell command up to 6,000 characters; a longer one
  is shown with its first 4,000 and last 1,500 characters and cannot be answered
  with "allow similar". For input to a command that is running, it also names
  that command. The native dialog shows up to 900 characters (both ends) and
  says that the Console shows the whole text, or, without a Console, that you
  can deny and ask the AI for it.
- A shortcut from the high-risk list (Alt+F4 and others) is recognized whatever
  names its keys have in the call (`del` or `delete`) and in whatever order they
  stand, and it is pressed only once per call.
- "Allow once" on the native dialog given while the server is sending mouse or
  keyboard input, or within 1.5 seconds after it with no physical input in
  between, counts as "Deny". In the Console the server refuses an approval in the
  same case, and the request goes on waiting. The approving buttons there do
  not react for 0.8 seconds after a card appears or goes away, and the keyboard
  focus never moves to one of them by itself. A denial is always taken.
- An emergency stop or a human takeover also denies every request that is
  still waiting for an answer (`APPROVAL_DENIED`), and an answer given later
  for such a request is ignored. Turning on look only ends such requests with
  `LOOK_ONLY`. The native dialog closes by itself then, and also
  when the request was answered in the Console, the client took the call back or
  the time is over.
- The prompt shows the reason text supplied by the model, and says that it is the
  model's.
- **Strict mode does not cover L2.** Creating, overwriting or editing files with
  the file and document tools, and shell commands that match no high-risk
  pattern (running a script, `Copy-Item`, `Invoke-WebRequest`, `git push`),
  never ask, even with `--strict-approvals`. Writing a script to a file and
  running it therefore never asks. Only what tells an AI client which programs
  to start is asked about.

### One policy for every language

The default policy (`config/default_policy.yaml`, compiled into the program and
written to `policy.yaml` in the data folder on first start) is the same in
every build. Its risk keywords, sensitive window titles and chat and mail
program names cover English, Japanese and Chinese at once, and it carries both
national ID redaction rules. None of this depends on the UI language. A
`policy.yaml` that already exists is not rewritten; see
[Known limitations](#known-limitations).

### L4 rules are pattern checks

L4 rules match regular expressions and words against command lines, typed
text, clipboard writes and paths. They also decode PowerShell
`-EncodedCommand` and strip PowerShell backticks and cmd carets before
matching; the L3 shell lists see these forms too. Starting this program as a
server or guest agent (`serve`, `guest-agent` or no subcommand) from the shell
or launch tools is denied by a built-in rule that reads the command position.
The same reading refuses this program's Chrome bridge commands
(`chrome-install`, `chrome-uninstall`, `chrome-status`) and its start as
Chrome's native messaging host (a `chrome-extension://` argument), under the
rule `own_chrome_bridge_command_blocked`: you set up the extension, not the AI.
`connect`, which changes what your AI clients start, is refused the same way
under `own_connect_command_blocked`.

- **Each rule applies to the channel that checks it.** The protected folders
  (`C:\Windows`, `C:\Program Files` and the others) and `allowed_roots` are
  checked only for the file and document tools. A shell command such as
  `Copy-Item tool.dll C:\Windows\System32\` matches no rule and is rated L2;
  only Windows file permissions decide whether it works.
- **What a user can edit.** The shipped entries of `blocked_processes`,
  `deny_text_patterns`, `protected_path_prefixes` and the L3 lists
  `high_risk_shell_patterns` and `input_control_shell_patterns` are added back
  every time `policy.yaml` is loaded,
  so deleting them has no effect. The shipped `sensitive_window_title_patterns`
  are **not** added back: removing them from `policy.yaml` removes that
  protection. The rules compiled into the program cannot be edited.
- **Text, not behavior.** The destructive-command rules no longer depend on
  the order of the arguments: `Remove-Item C:\projects\old -Recurse -Force` is
  denied like `Remove-Item -Recurse -Force C:\projects\old`. Paths are still
  read as written, not resolved: `Remove-Item .\build -Recurse -Force` matches
  no deny rule, whatever the working folder is. A model that writes a script
  to a file and runs it, or uses a command the rules do not know, is not
  stopped. See [Known limitations](#known-limitations) for wrapped commands.

Everything that is not denied runs with the full rights of the Windows account
running the server, and with administrator rights if the server was started
elevated.

### Remote access: OAuth 2.1 and the pairing code

- `serve --stdio` starts no HTTP server and no tunnel. Started any other way,
  the HTTP server listens on `127.0.0.1:18765` by default, and in a new
  `config.json` the tunnel is enabled with mode `auto`. A server started
  without `--tunnel` therefore uses `auto`, which takes the first of these
  that applies: a Cloudflare named tunnel if you configured one; a running
  Tailscale client, whose Funnel it switches on; the bundled Tailscale sidecar,
  which is public after you sign in and enable Funnel; an installed but
  stopped Tailscale client; and finally a Cloudflare quick tunnel if
  `cloudflared` is installed.
  **`auto` can publish the endpoint without a further step:** a running
  Tailscale client that is allowed to use Funnel is public at once, and a
  sidecar that was signed in on an earlier start comes back with the same
  public address. Use `--tunnel none` for local-only use.
- `/mcp` requires a bearer token. Remote clients get one through OAuth 2.1 with
  dynamic client registration, mandatory PKCE S256, exact redirect URI
  matching and single-use, rotating refresh tokens. Granting access requires
  the 6-digit pairing code that is shown only on the local machine (in the
  Console and the startup output; the tray menu can copy it). The code is
  valid for 10 minutes, is single-use, and is rotated after 5 failed attempts;
  attempts are rate-limited globally and per client. The consent page names
  the client as the client describes itself (not verified; a client that
  registered without a name is shown as "Unnamed MCP client") and the address
  it returns to, and says that access is all or nothing.
- Limits: access tokens last 12 hours and refresh tokens 30 days. OAuth scopes
  are advertised but not enforced, so every token can call every tool. Tokens,
  client secrets and all other secrets are stored unencrypted in the data folder
  (`%LOCALAPPDATA%\DeskUse` by default). Client registration is open to
  anyone who can reach the URL (bounded and rate-limited). `/health` is public
  and reveals the version, state and public URL. The Tailscale auth key and the
  Cloudflare tunnel token are passed to child processes on the command line.
- The static `local_bearer_token` is accepted only for direct loopback requests
  without proxy headers, so it cannot be used through a tunnel.
- There is no screen that lists or revokes authorized clients. To cut off all
  remote clients, stop the server and delete `oauth\store.json` in the data
  folder; clients then have to pair again.
- Every request to the MCP, OAuth and discovery endpoints is written as one
  line to `logs\mcp-http.log` in the data folder (rotated at 5 MiB, one older
  file kept): the time, method and path, the JSON-RPC method names and, for a
  tool call, the tool and its action, the first 8 characters of the session
  ID, whether a bearer header was sent, the status, size and duration, the
  first 160 characters of a JSON-RPC error message, and the first 60
  characters of the client's user agent. It holds no tool arguments, results,
  tokens or query strings, and it cannot be turned off. The body of a request
  that is refused with `401` is counted, not parsed. Values that come from the
  client are cut by characters and stripped of line breaks before they are
  written. The file tools can read this log.

### The Console

The Console at `http://127.0.0.1:18765/ui` accepts only requests from a
loopback peer that carry no proxy headers and the exact loopback `Host` and
`Origin`; everything else gets 403. That is how requests through the bundled
sidecar are refused. Whether an installed Tailscale client's Funnel or a
Cloudflare tunnel always adds such headers has not been tested.
It authenticates with a key that is generated at start-up and kept in the
server's memory; the Console page keeps it in the browser's `sessionStorage`.
Answering approval requests, human takeover (Pause), resuming, changing
settings, running or deleting a recipe, and adding DeskUse to an AI client or
taking it out need that key, together with the `X-WinUse-Local: 1` header; the
bearer token stored on disk is not enough. The other `/api/local` endpoints
(status, the event stream, the last screenshots, the action log, reading the
settings, the recipes and the list of AI clients on this PC, diagnostics,
emergency stop, ending "allow similar" grants, pairing-code rotation, autostart,
tunnel restart, switching the Tailscale account) also accept the stored bearer
token on a direct loopback connection, without the key or the Host and Origin
checks, so any program running as the same user can use them.

Resuming, ending a takeover, an approval, a change of settings, running a recipe
and changing an AI client are refused when they arrive while the server sends
mouse or keyboard input, or within 1.5 seconds after it with no physical input
in between. Pause, Stop and Deny are not. No key of the Console approves a
request, gives control back or loosens a setting. A request for approval ends
with its call: when the client goes away, an answer has no effect and leaves no
"allow similar" grant. The Console reads and changes a fixed list of settings;
tokens and secrets are not on it. Options of the command line stand above the
settings and cannot be changed there.

A recipe that you run in the Console goes the way of any batch: every step is
rated, and asks if it has to. Adding DeskUse to an AI client (also with
`deskuse connect`) writes one entry into the configuration of that client, which
starts this `deskuse.exe` with `serve --stdio`. It knows eight clients and their
files, and changes no others. Nothing is written when the result differs from
the file in more than that entry. The file as it was before DeskUse came into it
stays next to it, with `.before-deskuse` at the end of its name, and so does each
file whose entry had something of yours in it, with `.before-deskuse-2` and so
on; such a copy holds whatever the file held, also keys of other servers. Claude Code is told with its
own command instead, and there is such a copy only when Claude Code refuses the
new entry and does not take the old one back.

What stands in these files is started later on, so the AI may not decide about
it alone. It cannot run `deskuse connect` in its shell or with the launch tools.
With `--strict-approvals` it asks each time before it writes the configuration
of an AI client, and shows what it writes; `claude mcp add` and similar commands
ask as well. That goes by the names of the files and by the text of the command
(see "Known limitations"), and without strict approvals nothing asks.

What the Console shows is kept in memory and ends with the server: the last 24
screenshots as the AI got them (masked), and the last 300 actions with the path,
command, address or window that each call used. Typed and written text is not
part of that log, and a character that is pressed alone is logged without its
name. Commands are: a password in a command is shown in the Console, as it is in
an approval request, and to any program that reads the log with the stored
bearer token.

The launch and browser tools refuse the Console URL, and shell commands that
name it are denied (a text check: a URL assembled at run time is not
recognized). The server's own windows (Console, sign-in page, consent and
error pages, approval dialog, and in HTTP mode the terminal that shows the
startup output) are masked in screenshots and cannot be clicked, typed into
or managed. They are recognized by the title prefix `DeskUse · ` that
all their titles start with, whatever follows it, and by the titles that
copies from before the rename to "DeskUse" (`Gemini WinUse · `, `Gemini WinUse RS `) used; any other window whose
title contains the prefix is treated the same way. The pages carry
`translate="no"` and the `notranslate` markers so that browsers do not
translate them. A window whose title no longer contains the prefix loses the
protection. The tray icon opens a signed-in Console on a double-click or
"Open console"; both, and "Resume AI control", are ignored while the server
sends input and for 1.5 seconds after it, unless physical input followed. See
[Known limitations](#known-limitations).

### Keeping the person in control

- **Emergency stop:** Ctrl+Alt+F12 or Ctrl+Alt+Pause, or the button in the
  Console, the tray or the status pill. It ends the action that is under way,
  kills the shell sessions and tracked processes started by the AI (programs
  outside the allow-list, scripts and interpreters), denies requests that are
  waiting for approval, ends every "allow similar" grant and refuses every tool
  except `desktop_status` until you resume. The hotkeys, the Console and the tray
  stop every DeskUse server on this Windows desktop, also those that other apps
  started in stdio mode; the button in the pill stops only the server it belongs
  to. A server that starts during such a stop is stopped, too. If another program
  owns the hotkeys, they work only while the AI is at work, to the end of a
  command that is running, and for a minute after its last action; if they are
  turned off, only the buttons work. The Console and the startup output say which
  of these is the case. Apps launched from the
  allow-list and opened URLs are not closed.
- **Human takeover:** Pause in the Console, Pause AI in the tray, or the model
  asking for a person, refuses every action until you resume. It ends the same
  sessions, programs, waiting requests and grants as an emergency stop. It holds
  only the server it was given to, not those that other apps started.
- **Human yield:** physical mouse or keyboard input during an AI input action
  ends the action and pauses the AI. The pause ends by itself after 10 seconds
  without input (`control_guard.resume_after_idle_sec`; 0 turns that off), and
  the status pill counts them down; with the pill turned off, only you can end
  the pause. If you interrupt again within 30 seconds after control went back to
  the AI by itself, only you can end that pause. Takeover and emergency stop
  never end by themselves. Right after your input, the AI's click, move, type,
  hotkey, scroll and drag actions, and everything that would bring a window to
  the front, wait until you have been idle for 1.5 seconds. While you are in
  control at one server, the AIs of the others wait for a longer pause
  (`resume_after_idle_sec`, or 10 seconds).
  Input injected by other software does not count unless
  `control_guard.count_remote_input` is on, and never as a sign that a person is
  at the PC.
- **Work in the background:** with `background: true`, or with
  `control_guard.prefer_background` on (off by default; the Console asks before
  it is turned on), the AI uses a window behind the one you work in, through UI
  Automation and window messages. Your input does not pause this. A program that
  pushes itself to the front meanwhile goes back behind your window, unless you
  went to another window yourself. The checks of the window and the control, the
  policy, the approvals and the log are the same as for a window in front, and
  so are the emergency stop, a takeover and look only. A sensitive window or one
  of the server's own is refused. Typing without a target is not done there
  unless a classic text field that is not a password field has the cursor of
  that window. The pill says what happens; no pointer and no frame are drawn.
- **Look only:** `control_guard.look_only` refuses everything that changes
  something: input, window changes, program starts, clipboard writes, shell
  commands, file and document writes, `browser_navigate` and the Chrome
  extension tools that act. A tool that is not on the list of reading tools is
  refused. Turned on in the Console or the tray, it holds at once for every
  DeskUse server on the desktop, also when `config.json` cannot be written; a
  server that starts later goes by its own `config.json`. It also ends the
  commands and tracked programs that the AI has started, requests that are
  waiting for approval and "allow similar" grants. Turning it off is refused
  while the server sends input and for 1.5 seconds after it, unless physical
  input followed.
- **Several servers on one desktop:** each app that uses DeskUse in stdio mode has
  a server of its own. Only one of them at a time uses the mouse, the keyboard,
  windows or the clipboard; the others wait up to 45 seconds and then fail
  without having done anything. Clicks, text, shortcuts, the wheel and pictures
  in the background (`background: true`) need no turn. The servers tell each
  other about a stop, a resume, look only and changed settings with window
  messages. A stop and look only are believed whoever sends them, because they
  only hold the AI back. A resume and changed settings count only when the sender
  is a DeskUse server that runs from the same file and confirms that it has said
  so; for settings the receiver reads `config.json` itself. A server that does
  not take a resume shows its own pill, where you can resume it. No action of an
  AI on the tray menu or a window of any DeskUse server on the desktop is carried
  out.
- **Live overlay:** a drawn pointer, lit screen edges and a status pill show
  what the AI does on the desktop and who is in control. The pill has Resume
  and Stop while you are in control, also in stdio mode, where there is no
  Console and no tray. A click on Resume is ignored while the server sends
  input and for 1.5 seconds after it, unless physical input followed, and no
  tool may click it. The overlay only draws: it is not a check. It gets the
  names of controls and programs, shortcuts, and messages of the model, never
  typed text, clipboard text or anything about a password field, and it stores
  nothing. It is left out of the server's screenshots, and out of screen
  recordings unless `control_guard.overlay.show_in_recordings` is on.
- **Taking a call back:** a client can end a call that runs or waits
  (`notifications/cancelled`), and so does closing the app that started a stdio
  server or ending an HTTP session. Keys and buttons are let go. What was done
  is not undone.
- The input hooks that notice a person see every key press and mouse movement of
  the PC while they are installed. They note the time and the kind of an event.
  A key is only compared with those of the emergency stop and with those that
  lead to another window (Alt+Tab, Alt+Esc, the Windows key), and none is kept.
  The hooks pass events on, except a small movement of the mouse that would
  divert a click the server is sending at that moment. They are installed when
  the AI begins to use the mouse, the keyboard or a window in the background (or
  does anything at all, if another program owns the emergency-stop hotkey) and
  removed after a minute without such an action.
- `--no-guards` turns off the hotkeys, human yield and the overlay, and cuts the
  server off from what the other servers are told.

### Redaction and sensitive windows

- Windows of password managers and Windows credential, UAC and sign-in
  prompts, windows with sensitive titles and the server's own windows are
  masked in screenshots before they are sent to the model, at the places they
  had before and after the capture. A place that lies under another window is
  left as it is only when nothing can shine through that window for certain:
  ordinary windows with a title bar and browser windows count, terminals,
  transparent windows and windows that have just opened do not. The AI cannot
  click, type, send hotkeys, scroll or drag in them, move the pointer over
  them, observe them directly, look for controls (`find`) or text (`read`) in
  them, or focus, move, resize or close them, their child windows or the
  dialogs they own with `window_control`. Refusals name the program, not the
  window title; `target_window` finds such windows by program name only, and
  `wait` never matches them.
- Password fields found through UI Automation are masked in full observations
  and reported without their value. Clicking a password field is denied.
  Typing into one is denied when the call targets it by element, name or
  position, also through its label, and, on the host desktop, when the call
  names no target and the field has the keyboard focus (if UI Automation cannot
  say which control has the focus, because it does not answer in time, returns
  an error or cannot read the password flag, the call is refused; if it answers
  that nothing has the focus, the text is typed).
- The screenshot returned after each action masks sensitive windows, and
  password fields under one condition. It asks UI Automation once for the
  password fields of the captured window and waits at most about 400 ms. A
  window that answers more slowly is masked from its previous answer, kept for
  60 seconds, while the new answer arrives in the background. See
  [Known limitations](#known-limitations) for the frame this can miss.
- Programs are recognized by executable name: a password manager running in a
  browser tab is `chrome.exe` or `msedge.exe` to the policy and is protected
  only if its window title matches a sensitive-title pattern.
- `read` returns the text of a window or control, also what is scrolled out of
  sight, and `find` the names and field contents of controls that fit. Both
  refuse the windows above, never return the content of a password field, and
  compare with scrubbed text, so that a hidden secret cannot be guessed.
- Files can be put on the clipboard (`paths`) to be pasted into another
  program. Each is checked like a file that is read, and a folder is copied
  only when everything in it may be read. Nothing asks before it.
- Batches that are kept as recipes are plain text files in the `recipes` folder
  of the data folder. Steps that contain what looks like a secret are not kept,
  and neither are steps in a page of Chrome. Every step is rated again when a
  recipe runs. You can read, run and delete them in the Console.
- Text sent to the model (UI Automation text, file contents, shell output,
  clipboard, web pages, browser tab titles and addresses) is scrubbed with
  regular expressions for private keys, common API key formats, payment card
  numbers and two national ID formats (Japanese My Number and Chinese resident
  ID), and for the server's own secrets.
- `browser_list_tabs` returns only the id, type, title and address of each tab.
  The Chrome DevTools WebSocket URL is not given to the model. A tab with a
  sensitive title is listed without its title and cannot be read with
  `browser_dom_snapshot`.
- The server's own secret files are refused by path in every tool that reads
  files; `fs_search` skips them before it opens them, so its result does not
  depend on their content.
- Limits: **there is no detection of personal data in screenshot pixels.**
  Anything visible on screen in a normal window, such as an email, a card
  number or a document, is sent to the model provider as an image. No rules
  for email addresses, phone numbers, postal addresses or names are shipped.
- Screen text, window lists, web page text, browser tab lists and the status
  result are wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>` tags, and anything
  inside that reads as one of these tags is neutralized. This is a marker for
  the model, not an enforcement mechanism. Error messages are scrubbed but not
  wrapped (the names of controls that come with `AMBIGUOUS` are), and file
  contents, shell output, process lists and folder listings are not wrapped.

### The Chrome extension

The `chrome_*` tools work in your own signed-in Chrome through the DeskUse
extension. They exist only after you ran `deskuse chrome-install` and loaded
the extension; that command sets `system_tools.enable_chrome_extension`, and
`chrome-uninstall` turns it off again.

- **Where the tools work.** Only in tabs of the tab group named "DeskUse".
  Cancel on Chrome's debugging bar, Stop in the extension's popup or Stop in
  the page stops everything until you press Resume in the popup. Emergency stop
  and human takeover stop the Chrome tools too and detach the debugger; a yield
  to physical input does not, because these tools do not use the mouse or the
  keyboard. Each of these stops also ends a call that is already running, before
  its next input, and what was checked before a stop is not done after it, even
  if you let DeskUse go on in between. Dragging a tab out of the group, or
  renaming the group, does the same for the tabs concerned. A call that has
  timed out does nothing more either. In `sandbox` and `hyperv` mode the tools
  are refused.
- **Who decides.** The server, not the extension. Before each call it judges
  the tab's address and title and refuses DeskUse's own Console and sign-in
  pages, the hosts on `system_tools.chrome_blocked_sites` (banking, payment
  and crypto-exchange sites by default) and tabs with a sensitive title. AI
  chat pages can be read but not operated. Until the server has allowed a page
  for an action, the extension tells only its address and title: it does not
  look into it, scroll it or attach the debugger. Clicks, typing and keys are
  rated like the desktop actions. Right before it acts, the extension checks
  that the tab is still on the origin the server checked (for a tab that is
  not `http(s)`, on the very same address), and that the element that was
  rated is still there with the same tag, role, name and input type. It
  refuses otherwise. When the very same element has more text than before
  (many buttons show their shortcut when the mouse arrives), the server rates
  it once more with that text before anything is pressed. Once a call has put
  text into a field, the field may have another name, because many pages count
  the characters in the label, but it must be the same field (in a frame of
  another site, where elements have no reference, one of the same kind). Enter
  and Space press what has the focus, so the element is compared before each
  of several presses; the other keys may move the focus on, and only the first
  press is sure to go to the element that was rated. A dialog of the page is
  answered only if it is the one that was rated, and a script runs in the
  document that was checked or not at all. After a read, the server judges the
  address and title again, as the page and the tab reported them together with
  the result.
- **Frames from other sites.** A click or a key can land in an embedded frame
  (a payment form, a sign-in box). For the point of a click and for the
  keyboard focus the extension reports the element inside such frames and the
  address of every frame around it. The address rules apply to each of those
  addresses, and the extension refuses to act when the point or the focus is
  in other frames by the time it acts. A frame it cannot look into is never
  guessed at: typing and keys are refused there (except Tab, Shift+Tab and
  Escape), and a click into it is an L3 action that is asked every time with
  strict approvals.
- **Password fields.** `chrome_type`, `chrome_form_input` and `chrome_key`
  never send text or keys to one: while a password field has the keyboard
  focus, only Tab, Shift+Tab and Escape are pressed. The extension checks the
  focus again right before each text or key is sent. In screenshots, password
  fields are blacked out, also inside frames from other sites; a frame that
  shows a refused page, or a web page the extension could not look into, is
  blacked out whole, and the result says what was hidden.
- **What the page shows.** In a tab that is in front the extension draws what
  DeskUse does: a pointer, a frame around the element, and a pill that names
  the action and the element, with a Stop button. It never shows text that is
  typed. The drawing sits in a closed shadow root and is made by the
  extension's own script, which the scripts of the page cannot call or read.
  The extension trusts that script with one thing: a message from a tab can
  stop DeskUse, and gets no answer. Resume, reconnecting and the state are
  only for the extension's popup, so a page cannot make DeskUse go on. Stop
  takes real clicks only, not ones that a script makes up, and DeskUse's own
  clicks cannot land on it: before a click the pill moves to the other end of
  the page or lets clicks through. The drawing is hidden while a screenshot is
  taken; if that fails, no screenshot is taken. It is not in what the AI reads
  from the page either.
- **`chrome_javascript` is off** unless you set
  `system_tools.chrome_allow_javascript` to `true`. A script in a signed-in
  page can read password fields, tokens in the page's storage and the cookies
  scripts may read, and do whatever you can do on that site, so the rules
  about elements mean nothing for it. When it is on it is an L3 action: it runs
  without asking by default, and with strict approvals it is asked every time,
  with no "allow similar"; the prompt shows the script the way it shows a
  shell command (whole, up to 6,000 characters).
- **`chrome_upload`** exists only while the file tools are on
  (`enable_filesystem`). It refuses the files `fs_read` refuses and sends the
  resolved path it checked. With strict approvals it is asked every time, with
  the files listed and no "allow similar".
- **The bridge.** Chrome starts `deskuse.exe` as the extension's native
  messaging host, and the host serves only DeskUse's extension, by its two
  fixed IDs: the one of the copy loaded unpacked and, from 2.1.1 on, the one
  the Chrome Web Store gave it. DeskUse servers reach the host through a
  named pipe that only your Windows account can open, with a token from a
  discovery file in
  `%LOCALAPPDATA%\DeskUse\chrome-bridge`. The host answers only a process that
  runs the same `deskuse.exe` file as itself, and a server sends its token only
  to the process the discovery file names, and only if that process runs the
  same file. A server whose file was renamed while it ran, to make room for a new
  one, goes on: the file lies beside `deskuse.exe`, its name begins with
  `deskuse`, and it got that name after the process had started. A copy that is started
  later is refused, because it could have been given settings of its own. A
  bridge set up from one copy of the program therefore serves that copy only: run
  `chrome-install` again after you move or update it. A server also refuses to
  drive an extension older than itself, which would lack the checks above.
- **The bridge's files.** `chrome-bridge` (the pipe tokens), `chrome-extension`
  (the code Chrome loads) and `chrome-host` (the manifest that names the
  program Chrome starts) in `%LOCALAPPDATA%\DeskUse` cannot be written with the
  file and document tools, and `chrome-bridge` cannot be read with them. Shell
  commands and launches that name these folders, or the host's registration
  name `com.deskuse.chrome_bridge`, are denied (a text check, like the other
  rules for the server's own files).

See [Known limitations](#known-limitations) for what these checks do not cover.

### Isolation modes are limited

Only `host` is fully implemented. `vdesktop` currently behaves exactly like
`host` (no separate desktop is created). `sandbox` and `hyperv` forward
GUI actions over plain HTTP to a guest agent that you must install and start
inside a VM or Windows Sandbox yourself; nothing creates or configures the VM.
The guest agent refuses to start without a token and rejects requests that do
not carry it. **Shell, file, document and browser tools always run on the
host**, in every isolation mode. The `chrome_*` tools of the Chrome extension
are refused in `sandbox` and `hyperv` mode: they would act in the Chrome of
this PC, not in the guest. `switch_mode` is an L3 action (asked every
time with strict approvals), and a switch to `sandbox` or `hyperv` is refused
unless `isolation.guest_agent_host` is set to an address whose text is not a
loopback address (names are not resolved) or a guest mode is the start mode.

### Process handling

Shell sessions and risky launched programs are placed in Windows Job Objects so
they can be killed together. Job Objects are used only for termination: the
processes have the same rights and access as the server.

## Known limitations

This list describes version 2.2.0 and the code on the `main` branch. An
item is removed when its fix is merged, and the fix is recorded in
[CHANGELOG.md](CHANGELOG.md).

**Approvals (strict mode)**

- Approval prompts are off by default.
- File and document writes, and shell commands that match no high-risk
  pattern, never ask for approval, even with `--strict-approvals`, except when
  they change the configuration of an AI client.
- In stdio mode only the Windows dialog can ask. Started with
  `--no-native-dialog`, such a server denies every L3 action after 60 seconds.
- The approval prompt for typing shows the number of characters, the field if it
  is known, and whether Enter is pressed after it, not the text; a line break
  inside the text also presses Enter and is not shown. The reason text is written
  by the model and may be wrong. The Windows dialog shows no picture of the
  target; the Console marks the place on the last picture the AI took, which can
  be older than the request.
- "Allow similar" still covers the same command with other arguments (for
  example the same delete command on another path).
- With shell tools enabled, strict approvals are still not a containment
  boundary: the input-control and own-server rules match command text, so a
  renamed copy of the program, a script file, or a call assembled at run time
  is not recognized; a program the model starts can still answer an approval
  prompt or operate a protected window. Turning the shell tools off
  (`"enable_shell": false` under `system_tools` in `config.json`) narrows this
  but does not close it: the file, launch and GUI tools can still create and
  start a program without a prompt.
- With approval prompts off, the AI can switch the isolation mode itself
  (`switch_mode` is L3; a switch to `sandbox` or `hyperv` is refused unless a
  guest agent is configured). In `sandbox` and `hyperv` mode the host-side
  window checks for GUI actions (sensitive windows, terminal and messaging
  programs, the server's own windows, occlusion, the focused-control checks)
  do not run.

**Stopping and taking over**

- A program with the same rights as you can do what you can do. It can press
  Resume, answer an approval prompt, change `config.json`, end the server, or
  keep the lock with which the servers take turns so that every AI has to wait.
  This holds for a program that the AI has started, too.
- A human takeover and a pause caused by your input hold one server only. The AI
  of another app can go on, and can see the screen while you type a password.
  Only the emergency stop and look only reach all of them.
- An emergency stop does not reach a server started with `--no-guards`, one of
  version 2.1.1 or earlier, or one in another Windows session.
- The checks that keep the AI from giving control back to itself know the input
  of their own server. The windows and the tray menu of every server on the
  desktop are refused as targets for each AI, but shell commands and programs
  that it has started are not held back by that.
- Your mouse and keyboard do not pause what the AI does in the background. A
  window that a program pushes to the front meanwhile goes back behind yours
  within moments, but what you type until then can end up in it. It stays in
  front when you went to another window in that moment: with a click on it or on
  the taskbar, Alt+Tab, Alt+Esc or the Windows key. A click in your own window
  does not count. With `--no-guards`, and while a window of a program that runs
  as administrator is in front, any input of yours counts. A window of another
  program than the one the AI works with stays in front, too.
- While another program owns Ctrl+Alt+F12, the keys are seen by the input hooks
  only. They do not work then while a window of a program that runs as
  administrator is in front, or with human yield turned off.
- The hooks do not see your input in a window that runs as administrator, unless
  DeskUse does, too. A pause goes on while such a window is in front and used.
- A resume is accepted from a process that runs the same `deskuse.exe` file. The
  check compares the path of the file; it does not verify what is loaded into
  the process.
- A Windows call that is already running is not interrupted. The stop takes
  effect at the next check, and what was done is not undone.
- Look only does not keep data on the PC: screenshots and texts still go to the
  AI client, and `browser_scrape` still fetches web addresses the AI chooses.

**Deny rules**

- The built-in word rules for shadow copies, backups, boot settings
  (`bcdedit /set`) and Defender settings look only at the first command of
  each command segment.
  Wrapped in `cmd /c …`, `powershell -Command …` or a script block, these
  commands match no deny rule: `cmd /c vssadmin delete shadows /all` and
  `powershell -Command Set-MpPreference -DisableRealtimeMonitoring $true` are
  rated L2 and run without asking in either mode. A change that inspected
  wrapped commands was taken back because it also denied harmless commands
  that only quote such text (`echo "vssadmin delete shadows /all"`). Rules that
  match text anywhere, such as `diskpart`, `format <drive>:` and
  `bcdedit /delete`, still apply inside a wrapper.
- Some delete forms are rated L3 (run without asking by default) instead of
  denied: a delete that gets its target from a pipeline
  (`Get-ChildItem C:\projects\old | Remove-Item -Recurse -Force`), a forced
  recursive delete through an alias the reordering rule does not list, a path
  written relative to the working folder, and `Remove-Item -Recurse` on a
  system folder without `-Force`, passed as one quoted string to
  `powershell -Command` (`powershell -Command "Remove-Item -Recurse C:\Users"`).
- The protected folders and `system_tools.allowed_roots` restrict file-tool
  **writes** only; reads, listing and shell commands are not limited by them.
  `fs_list` has no policy check and can list any folder. `sys_list_processes`
  works even when `enable_shell` is off.
- `fs_list` still shows the names and sizes of the server's protected files;
  hard links or custom network shares to them are not recognized; masking of
  secrets in ordinary files is a display filter, not access control.
- The 5,000,000-cell limit applies to `.xlsx`, `.xlsm` and `.xlsb` only: `.xls`
  and `.ods` are parsed fully when opened, bounded only by the 64 MiB file
  limit. A parser bug that panics costs the answer to that call; a stack that
  overflows, or memory that runs out, ends the server process.

**Sensitive windows and password fields**

- Hotkeys (for example Ctrl+V) and clipboard pastes sent while a password
  field has the keyboard focus are not checked. In the guest-agent modes the
  host cannot see the focused control, so typing without a target is not
  checked there either.
- The screenshot returned after an action can show a password field
  unmasked in one frame: when a login form first appears right after the
  action in a window that answers UI Automation slowly (or not at all), there
  is no earlier answer to mask from. The next observation masks it. A field
  that scrolled is masked where it is now; while one password query is stuck
  on a hung window, other windows without remembered fields are returned with
  password fields unmasked.
- Chromium pages with a coarse accessibility tree can hide a password field
  from the probes that look for it before typing.
- A `policy.yaml` that already exists in the data folder is not rewritten. On
  load the server adds back only the shipped entries of `blocked_processes`,
  `deny_text_patterns`, `protected_path_prefixes`,
  `high_risk_shell_patterns` and `input_control_shell_patterns`. An installation whose `policy.yaml` was written
  by an earlier build keeps that build's `high_risk_element_patterns`,
  `sensitive_window_title_patterns`, `messaging_processes`,
  `allowed_launch_apps` and `pii_regex_rules` until you edit the file or
  delete it so it is recreated from the new default.
- Risk keywords are a list. Generic labels such as "OK", "Confirm", "Yes",
  "Next" and "Continue" are left out on purpose, and the newer English words
  (buy, donate, submit, post, remove, discard, install) match only at the
  start of a short control name. The check reads UI Automation names and
  automation IDs, so apps that expose no names are never flagged. Enter in a
  text field can submit a default button whose label is not looked at; access
  keys and controls UI Automation does not describe are not rated.
- The risk keywords exist in English, Japanese and Chinese only, and the only
  national ID numbers redacted are the Japanese My Number and the Chinese
  resident ID. On a Windows in another language, buttons labeled in that
  language do not trigger the risk-keyword rule, even with
  `--strict-approvals`.
- A window whose title no longer contains the prefix `DeskUse · ` (a
  browser's "name window", an extension that renames tabs or rewrites the
  separator, a translator that ignores the page's request not to be
  translated) is not recognized as protected.
- A window message posted directly to the tray window by another process can
  still open a signed-in Console; the Console's approve and resume buttons in the
  browser are protected by the title check and refused while the server sends
  input and for 1.5 seconds after it, but a program the AI has started can press
  them later; the Console key is in the browser's `sessionStorage` while the tab
  is open.
- Live thumbnails (Task View, Alt+Tab, taskbar previews) can show protected
  windows unmasked in screenshots; the URL of a sensitive tab is still listed;
  a terminal that ignores application titles is not protected.
- Whether a window hides what is behind it is decided by the kind of window. A
  kind of see-through window with a title bar that the rules do not know would
  count as cover for a sensitive window behind it.
- Error messages are scrubbed but not wrapped; file, document and shell
  results are not marked as untrusted content.
- `browser_navigate`: Chrome resolves the name again itself, so a name that
  changes its answer in between gets through; a name that does not resolve in
  time is rated by its text; `launch_app <url>` still rates by spelling.

**Chrome extension**

- With approval prompts off (the default), every L3 Chrome action runs without
  asking: `chrome_upload`, `chrome_javascript` once you turned it on, a click
  on a "Pay" or "Delete" button, OK on a page dialog with such a text, and a
  click into a frame the extension could not look into.
- The page rules are not a containment boundary while the shell tools are on.
  The rule against starting this program again matches command text, so a
  script file or a command assembled at run time can start a second server
  with a configuration of its own (no blocked sites, `chrome_allow_javascript`
  on). That server runs the same `deskuse.exe`, so the bridge serves it. Any
  other program running as your Windows user can do the same. The bridge's
  check compares the path of the program file; it does not verify what is
  loaded into the process.
- `chrome_blocked_sites` is a list of host names and patterns. A bank or a
  payment provider that is not on it is not refused: add the ones you use.
- `chrome_read_page`, `chrome_find` and `chrome_get_text` do not read frames
  from other sites, and element references, `chrome_form_input` and
  `chrome_upload` do not reach into them. The AI works in such frames with
  `chrome_screenshot` and x/y.
- The element at a click point is rated before the click. Right before the
  click the extension compares the element's tag, role, name and input type
  again: a page that puts another element with the same four there gets the
  click. For text and keys the element with the focus is compared the same way,
  for repeated keys only before the first one. A few milliseconds also pass
  between the extension's last check and the input it sends, and between its
  search for password fields and frames and the capture of a screenshot: a field
  that appears in that moment is in the picture.
- A page with more than 200 frames cannot be captured (the screenshot fails),
  and a screenshot looks into at most 32 frames from other sites within 4
  seconds; the rest are blacked out. To find password fields it reads the
  whole document of each such frame, which took about 0.03 seconds per 1,000
  elements on the one PC it was measured on (Chromium 145): ten frames of
  3,000 elements added about a second to a screenshot, and beyond roughly
  100,000 elements in such frames in total the time ran out. The AI cannot
  see into a blacked-out frame; clicks into it are still checked at the
  point.
- The risk keywords are the same list the desktop actions use, read from the
  page's element names: a button whose label is an icon, an image or a word in
  another language is not rated high.
- The pointer and the pill in a page are for your information, not proof. The
  page cannot read them, but it can see that an element was added, cover it,
  take it away (it comes back within a second) or draw a pill of its own that
  looks the same and does nothing. The extension's popup and Chrome's debugging
  bar are out of a page's reach. On a page that swallows every mouse event, a
  press on Stop that ends before Chrome has drawn the next frame is missed;
  press again.
- `chrome_network` returns the full address of each request, and
  `chrome_console` what the page logged. Both are scrubbed with the same
  patterns as other text; a token of an unknown format in an address or a log
  line reaches the model.
- While another extension shows a frame of its own inside a page (a password
  manager's autofill menu or "save this login?" bar), Chrome ends DeskUse's
  debugger session for that tab and refuses a new one. The acting tools and
  screenshots then fail there instead of running unchecked, but a call that
  was running when the frame appeared may have reached the page in part.
- For a tab that is not in front, the picture of a frame from another site is
  taken after a first capture that makes the frame draw. The black boxes are
  placed from what the page reports between the two captures; a page that
  moves a password field in the tenths of a second after that is not covered.

**Remote access**

- Refresh tokens rotate on every refresh, and the old access token stops working
  at once. A replay of the previous refresh token gets the pair that was already
  issued, as long as that pair has not been refreshed or revoked in turn: for 60
  seconds from a public client; from a client that sends its client secret with
  every refresh (the Gemini app's custom apps do), for as long as the old refresh
  token itself is valid (30 days by default). So a stolen previous refresh token
  of such a client works until the client next refreshes, and only together with
  the client secret. It gets the pair the client was given, or, once that pair's
  access token has expired, a refresh of that pair, which cuts off the client's
  own copy; it never opens a second grant. Explicit revocation ends the whole
  chain.
- In December 2026, after a week of daily refreshes that worked, a refresh by
  the Gemini app about 16 minutes after a rotation was refused with
  `invalid_grant`, and Gemini dropped the connection until the person connected
  it again. The log did not record which token it sent; most likely it was the
  previous refresh token, which the 60-second limit then applied to every client
  refused. In the six days after the change above all nine refreshes were
  accepted, and the app stayed connected.
- The MCP and OAuth endpoints answer cross-origin requests from any origin
  (`Access-Control-Allow-Origin: *`); `server.allowed_origins` is not used.
- In `auto` tunnel mode, if an installed Tailscale client is running, the server
  turns on that client's Funnel for its port instead of using the bundled
  sidecar.
- The sidecar inherits the server's environment, so Tailscale variables such as
  `TS_AUTHKEY` set for the server also affect the sidecar's login.

**Guest agent and start at sign-in**

- The guest agent speaks plain HTTP, applies only the built-in default policy,
  and has no emergency stop, human-yield guards or overlay of its own.
- Start at sign-in registers the `--config` file of the running instance but
  no other command-line option (`--strict-approvals`, `--tunnel`, `--port`,
  `--full-tools`). An option you need at sign-in belongs in `config.json`. One
  registry value is shared by all copies of the program.

**Not tested, not measured, not signed**

- No AI client has a recorded end-to-end test against this server. The Gemini
  skill ZIP now has `SKILL.md` at its root, as Google's help page asks, and has
  not been tried with the Gemini app.
- Release binaries are not code-signed.
- The minimum Windows version is unknown. The program does not check it;
  development happens on Windows 11 and Windows 10 is untested.
- Performance was measured for single steps on one PC only; the figures are in
  [CHANGELOG.md](CHANGELOG.md). There are none for whole tasks.
- The `browser_*` tools need a Chrome started with a remote-debugging port, and
  Chrome 136 and later accept that port only with a separate profile folder.
  That combination is untested.
- The Chrome extension's handling of frames from other sites was tested with
  Chromium 145, by calling the extension's request handlers in a browser
  started for the test, and once on Chrome 158 through the whole path (a
  DeskUse server, the host that Chrome started, the installed extension) with
  a script that is not part of this repository. Fenced frames and embedded PDF
  documents were not tested. The tests in
  `scripts/extension-tests` call the request handlers in a test browser; no
  test in this repository covers the whole path from an AI client through a
  host that Chrome started to a page.

## Recommended setup

Two of these recommendations are not the defaults: a new installation runs
with approval prompts off and with tunnel mode `auto`. Choose them anyway while
you learn how your model and client behave: strict approvals give you a chance
to refuse a high-risk action you did not expect, and `--tunnel none` keeps the
server off the internet when your client runs on the same PC.

- Run the server only while you use it, and from a standard (non-administrator)
  Windows account. A separate Windows account or a VM with no access to your
  personal data limits the damage of a mistake.
- Use `--strict-approvals` until you trust your setup and model.
- Start with `--tunnel none`, or save it with
  `deskuse config --tunnel-mode none`, unless a remote client such as the
  Gemini app needs a public address. The default mode is `auto`, which can
  publish the endpoint. A client that starts the server over stdio starts no
  tunnel.
- Close password managers, banking sites and private documents before you let
  the AI observe the screen.
- Expect prompt injection: text on screen, in files and on web pages can try
  to instruct the model, and the model may follow it as far as the policy
  allows. The untrusted-content marker on screen and web text is a mitigation,
  not a guarantee.
- Treat the data folder (`%LOCALAPPDATA%\DeskUse`, or the folder of a
  custom `--config`) as secret. Do not share it, sync it to cloud storage or
  attach it to issues.
- Release binaries are not code-signed, so Windows SmartScreen may warn about
  them. Check each download against the `SHA256SUMS` file attached to the
  GitHub release, and verify its build provenance with
  `gh attestation verify <file> --repo huuufu/deskuse`. Inside the zip,
  `SHA256SUMS.txt` lists the checksums of the program files it contains.
