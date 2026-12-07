DeskUse
=======

DeskUse is an open-source MCP server that lets AI clients such as Gemini (web & mobile),
Claude, ChatGPT, Claude Code, Cursor and Codex see and operate a Windows PC: screen, mouse and
keyboard, shell, files, Office documents and Chrome. It is a native Windows program
with no installer and no runtime to install: keep the files of this folder together,
for example in C:\Tools\deskuse (not in %LOCALAPPDATA%\DeskUse, which is
its data folder).


Files in this folder
--------------------

  deskuse.exe                  The MCP server and command-line tool.
  deskuse-tsfunnel.exe         Bundled Tailscale Funnel helper, used only for the built-in
                               public HTTPS address. Keep it next to deskuse.exe.
  start-deskuse.bat            Starts the server and opens the Console, in a terminal window.
  start-deskuse-tray.vbs       The same without a terminal window (tray icon only).
  start-deskuse-autostart.vbs  Starts the server silently in the tray; used by autostart.
  policy.sample.yaml           Copy of the built-in default policy, for reference. The
                               active policy is created in the data folder.
  deskuse-computer-use.zip     Optional skill for the Gemini app.
  SHA256SUMS.txt               Checksums of the programs, scripts, skill and readme files.
  README_EN.txt, README_ZH.txt, README_JA.txt
                               This text in English, Simplified Chinese and Japanese.
  LICENSE.txt, THIRD-PARTY-LICENSES-*.txt
                               License and third-party notices (in the release zip).


First run
---------

Local AI client (Claude Code, Cursor, Codex and others):
  1. Optional check, changes nothing:  C:\Tools\deskuse\deskuse.exe doctor
  2. Add an MCP server entry to your client that runs
         C:\Tools\deskuse\deskuse.exe serve --stdio
     The client starts and stops the server. In this mode there is no HTTP server, no
     tunnel, no tray icon and no Console. Per-client snippets: see the quick start
     (link below).

Double-click deskuse.exe or start-deskuse.bat:
  This starts the HTTP server on 127.0.0.1:18765 with a tray icon and opens the Console
  (a local page) in your browser. It is meant for remote clients such as the Gemini app,
  Claude.ai and ChatGPT.
  Started this way, without --tunnel, the server uses tunnel mode "auto", which can
  publish it on the internet: it turns on the Funnel of a running Tailscale client, or
  starts the bundled helper (public once you sign in to Tailscale and enable Funnel),
  or else opens a Cloudflare quick tunnel if cloudflared is installed. A remote client
  is admitted only with the 6-digit pairing code shown on this PC. For local HTTP use
  with nothing published:
      deskuse.exe serve --tunnel none --open-ui

The Console, tray menu and dialogs are in English, Simplified Chinese or Japanese and
follow the Windows display language. To choose one, add --lang en, --lang zh-CN or
--lang ja. What the AI model reads is English only.


What the AI client may do by default
------------------------------------

- Approval prompts are OFF by default. The AI clicks, types, runs shell commands,
  writes files and starts programs without asking, with the rights of your Windows
  account. High-risk actions, such as clicking a "Delete" button or running
  Remove-Item, also run without asking.
- --strict-approvals adds a prompt for the high-risk list only. File writes and shell
  commands that match no high-risk pattern still run without asking. Prompts can be
  answered in HTTP mode only; in stdio mode they time out after 60 seconds and the
  action is denied.
- A short list of destructive actions is always denied (formatting a drive, diskpart,
  deleting shadow copies, writing under C:\Windows or C:\Program Files with the file
  tools, touching the server's own settings and secrets). It is a text-pattern filter,
  not a sandbox.
- Each observation, and the result of each screen action, includes a screenshot that
  goes to your AI client and its model provider. Password-manager windows are blacked
  out in every screenshot; their live thumbnails (Alt+Tab, Task View, taskbar
  previews) are not. Password fields are blacked out in observation screenshots,
  and in the screenshot after an action when Windows reports them in time (the server
  waits about 0.4 seconds); a login form that first appears right after an action can
  still be visible in that one image. Other content on the screen is not scanned for
  personal data and is sent as it is.
- Use a PC you can afford to experiment on, run the server as a normal (not
  administrator) user, and use a VM or a separate Windows account for anything
  unattended.


How to stop it
--------------

- Emergency stop: Ctrl+Alt+F12 (or Ctrl+Alt+Pause) from any window, or "Emergency stop"
  in the Console or the tray menu. Every tool except a status check is refused; the
  shell sessions and tracked programs the AI started are ended; "Allow similar for
  10 min" grants end, and waiting approval requests are denied. Choose "Resume AI
  control" in the Console or tray to continue; there is no hotkey to resume.
- To work yourself without the AI acting or watching, choose "Pause AI" in the Console
  or tray menu (human takeover). It ends grants and denies waiting requests the same
  way.
- If you use the mouse or keyboard while the AI is clicking or typing, the AI pauses
  until you choose "Resume AI control" (human yield).
- stdio mode has no Console and no tray: after an emergency stop, or after you used the
  mouse or keyboard during an AI action, restart your AI client so it starts the server
  again. If a tray copy is already running, the hotkey belongs to that copy and stops
  it, not the one your client started.
- If another program owns the hotkey, only the Console and tray work. Try the hotkey
  once after you install.
- To quit the HTTP server: "Exit DeskUse" in the tray menu, or Ctrl+C in its
  terminal window.


The programs are not code-signed
--------------------------------

deskuse.exe and deskuse-tsfunnel.exe are not code-signed. Windows SmartScreen may
show "Windows protected your PC". First compare the zip with SHA256SUMS on the release
page; then choose "More info" and "Run anyway", or unblock the folder in PowerShell:
    Get-ChildItem C:\Tools\deskuse | Unblock-File
With Smart App Control turned on, Windows may block the programs, and Microsoft documents
no per-app exception. An antivirus program may flag them because they capture the screen,
send input and can open a tunnel; verify the files and report a false positive instead of
turning the antivirus off.


Documentation
-------------

  Docs:            https://huuufu.github.io/deskuse/
  Quick start:     https://huuufu.github.io/deskuse/start/quickstart/
  Security model:  https://huuufu.github.io/deskuse/concepts/security-model/
  SmartScreen:     https://huuufu.github.io/deskuse/help/smartscreen/
  Uninstall:       https://huuufu.github.io/deskuse/help/uninstall/
  Source, releases and issues: https://github.com/huuufu/deskuse

Settings, the active policy and paired clients live in %LOCALAPPDATA%\DeskUse,
with secrets in plain text. Keep that folder private; do not sync it or attach it to
issues.


License
-------

MIT License (LICENSE.txt). Third-party components keep their own licenses
(THIRD-PARTY-LICENSES-*.txt).

DeskUse is an independent open-source project. It is not affiliated with,
endorsed by or sponsored by Google.
