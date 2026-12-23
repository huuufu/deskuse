# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [2.2.0] - 2026-12-23

### Added

- Work in the background: with `background: true` the AI uses a window where it
  is, behind the one the person works in. It can look, click, type, press
  shortcuts, scroll, read and run a batch there, and open a program. The pointer
  does not move, no key is pressed, and the window in front stays there.
  Browsers, apps from the Store, the Explorer and classic programs can be used
  that way. When a program comes to the front by itself meanwhile, the person's
  window gets it back at once. What takes the real mouse, a drag for example, is
  refused before anything is done. It also works while a window with
  administrator rights is in front.
- `batch` takes steps in a page of Chrome: `chrome_form_input`, `chrome_click`
  and the other actions that do something there. A whole form is filled in with
  one call, and the picture at the end shows the page.
- `deskuse connect` adds DeskUse to the AI clients on this PC: Claude Code,
  Claude Desktop, Codex, Cursor, VS Code with GitHub Copilot, Gemini CLI,
  Antigravity and Cline. Without a name it lists what is there. Only its own
  entry in the file of the client changes, with the options that a person has
  added to it left in place. A copy from before stays next to the file, and
  `--remove` takes the entry out again. After an update into another folder it
  brings the entries up to date. The Connect view of the console has a button for
  each client.
- The console has a view for the recipes: what the AI has kept, step by step,
  with the file word by word. A person can fill in the values and run one
  without an AI, and delete it (`/api/local/recipes`). Only the steps that the
  page shows are run, or nothing.
- "Work in the background where it can" in the settings of the console
  (`control_guard.prefer_background`, off by default): windows stay where they
  are whenever that works, without the AI having to ask for it. It holds at
  once.
- `find` names a control by what it says: `click` with `find: "Save"`, `type`
  with `find: "Your name"`, `drag` from `start_find` to `end_find`. No
  screenshot is needed before, which saves the model a whole turn. `role`,
  `near` ("Delete" near "Invoice 42") and `nth` tell twins apart, and
  `AMBIGUOUS` lists them. A control that is scrolled out of sight is brought
  into view first, and words that only the pixels show are read.
- `click` takes the way to an entry of a menu: `menu: "File > Export as PDF"`. A
  menu that Windows draws need not be opened for that, so it takes one call and
  works in the background as well. Where a program draws its menus itself, they
  are opened and clicked one after the other. `menu: "File"` tells what is in
  the menu, with the shortcuts and what is gray, and `find` says so when what it
  looks for is in a menu.
- What tells no name is called by what a person reads on it: a button by the word
  next to its picture or by its tool tip, a row of a list by its texts when its
  name is only the class of its data. The policy looks at these words as well.
- `observe` and `find` say which box is ticked (`checked`), which radio button,
  tab or entry is chosen (`selected`), and which branch or section is open
  (`open`).
- The heads of columns are listed, found and clicked like other controls (`role:
  "header"`), and a date field of Windows is a field with its date.
- An editor to which its page gives no role, as many libraries make them, and a
  field for a time are fields like any other. They were not in the list.
- What a call names is waited for when the action before it may only be about to
  bring it: a menu, a dialog, the next page, a button that is still grey. What
  slides open in a page is used once it stays in its place. The steps of a batch
  need no `wait` in between. When nothing was done in the last 2.5 seconds, the
  answer comes at once.
- The action `find` lists what fits without touching anything. `scroll` with
  `find` scrolls until it is in view, also in lists that make their entries only
  then. In a list that is in order it goes right to where the entry has to be.
- When nothing fits, the answer says what it may be: out of sight, of another
  role, or in a page that nobody can see. A program that is too busy to answer
  ends the call with `TIMEOUT` instead.
- `type` takes more than text for a field: for a drop-down list the text of one of
  its entries, which is clicked then, for a slider a number, and for a date or a
  time `2026-12-24`, `18:05` or `2026-12-24T18:05`. Each part of a date goes to
  where the field has it, in the order of the country, in pages as well as in the
  fields of Windows and of Qt.
- `type` fills in the cells of a table, in Windows Forms, WPF and Qt and in pages
  that have one: it opens the cell, and adds the text to what is in it or replaces
  that.
- When a field shows something else than what was typed into it, because it has a
  limit, changes the text or did not take all of it, the answer says what it
  shows (`shows`).
- `wait` waits for what is expected: with `find` until a control or a text is
  there, with `until: "change"` or `until: "rest"` until the screen changes or
  no longer does. `gone: true` waits until something has disappeared, which also
  works for windows.
- `read` returns the text of a window (a page, a document, the output of a
  terminal), of one control, or of what is selected, also what is scrolled out
  of sight. Programs that keep their text from UI Automation, many editors and
  chats, are asked in other ways; at last it is read from the pixels. Of a form
  it returns what all fields and buttons say and which boxes are ticked, with an
  open dialog before them.
- `zoom` returns a small part of the screen enlarged, for what is too small to
  read in a screenshot. Coordinates in that picture can be used in the next
  call.
- `window_control` puts a window into a half or a quarter of the screen, in the
  middle, or on the next monitor.
- `notify` shows the person one line of the AI in the status pill, for example
  how far a longer task is.
- `request_human` shows on the screen what the person is asked to do, next to
  the button that gives control back, and can wait for that (`timeout_ms`).
- Several AI apps can share one desktop. Each app that starts DeskUse over stdio
  has a server of its own; now only one of them at a time uses the mouse, the
  keyboard and the windows, and the others wait for it. A click of one could
  land in the middle of the drag of another.
- A client can take a call back (`notifications/cancelled`; Esc in Claude Code).
  Input that is under way ends within a few milliseconds and lets go of every
  key and button. Before, the action was carried out to its end.
- `control_guard.count_remote_input`: a person who uses the PC through
  remote-control software or an input aid can interrupt the AI with their mouse
  and keyboard. It can be changed in the console, too. Off by default, because
  every other program that sends input would interrupt it too. Such input never
  counts as a sign that a person is at the PC when an approval is answered.
- `status` says whether the desktop can be used at all, and if not why: it is
  locked, the window of the Remote Desktop client is minimized, or a program
  with administrator rights is in front.
- `clipboard` puts files there (`paths`), which become attachments when they are
  pasted into a chat or a mail. Reading also returns the names of copied files
  and a copied picture.
- `wait` with `path` waits until a file is complete, for example the end of a
  download or an export. The name may contain `*`.
- Recipes: `batch` with `save_as` keeps its steps under a name once all of them
  have worked, and `recipe` runs them again in one call. `{{month}}` in a text
  is a gap that `values` fills. `status` lists the recipes. Steps that hold only
  for one screenshot, numbers and coordinates, are refused, and so are texts
  that look like a secret.
- `point` shows the person where something is: the drawn pointer goes there and
  a frame marks it, with a few words of the AI. Nothing is clicked or moved, so
  it also works while the AI may only look.
- A new console. It was one long status page that asked the server every 1.5
  seconds; now it has seven views (Live, Activity, Approvals, Recipes, Connect,
  Settings, Diagnostics) and is told what happens while it happens. The state of
  control with Pause and Stop is above every view and does not scroll away.
- Live view: the last picture the AI saw, with the AI's pointer, the click rings,
  the frame around the target and the keys drawn over it as on the desktop, its
  age, the pictures before it, and a timeline of the actions with the time that
  each part took.
- Activity view: every action, grouped by batch, with filters and a search, the
  median and the 95th percentile of the times, and a detail page per action with
  the picture before and after it.
- The action log says what each action was about: the path, command, address or
  window that the call used, at most 300 characters. Typed and written text is
  never in it, and a character pressed alone is not named. The console names it
  in the pill, the timeline and the activity view, and shows the picture that
  belongs to the action.
- A call that its client dropped is logged as `CANCELLED` instead of staying
  among the actions that run.
- Settings can be changed in the console. What gives the AI more room asks
  first, also a shorter wait after your own input, and what needs a restart says
  so. Only the changed values are replaced in `config.json`. A small animated
  desktop shows what the overlay settings do.
- Approvals show one request at a time, with the queue next to it and the place
  the AI wants to use marked on the picture. The request and why DeskUse asks
  are in the language of the page. A denial can carry a reason for the AI.
  "Allow similar" can be ended early.
- The icon in the notification area says who is in control: its frame is amber
  while the AI is, and it has a badge while the AI is paused or stopped. It was
  the empty window that Windows shows for programs without an icon. It comes
  back when the Explorer has crashed.
- The tray menu begins with the state, offers only what can be done at the
  moment, and has "Look, but do not touch".
- A first start opens on Connect, waits for the client and moves on to the live
  view when it arrives.
- Command palette (Ctrl+K) and keyboard shortcuts (`?` lists them). No key
  approves a request, gives control back to the AI or loosens a rule.
- Live overlay: while the AI works, DeskUse draws a pointer of its own that flies
  to where the AI acts, with a soft light around it and the words "Controlling
  the pointer". Clicks, drags, scrolling, typing and shortcuts each have their
  sign, and a frame marks the control that is about to be used. The edges of all
  screens are lit while the AI is in control, and a pill at the top of the screen
  says what is happening, in the language of the interface.
- While a person is in control, the pill has a Resume and a Stop button. A
  server that an app started in stdio mode has no tray icon and no console;
  until now nothing could end a pause there.
- `control_guard.look_only`: the AI may look, but not change anything. The mouse,
  the keyboard, windows, programs, the clipboard, commands, files and the browser
  are refused with `LOOK_ONLY`; reading any of them still works. Commands that are
  running end, and so do open questions. It can be switched in the console and in
  the tray menu, and holds at once, for every DeskUse on the desktop.
- `move` rests the pointer on something, for menus and hints that open by
  themselves. `click`, `scroll` and `drag` take `modifiers` (Ctrl, Shift, Alt,
  Win), `click` and `hotkey` take `hold_ms`, `hotkey` takes `repeat`, and `drag`
  passes through the points in `via` and can start and end at numbered controls.
- The answer to an action says what was hit, whether anything on the screen
  changed, and where.
- `on_fail: "continue"` for a step of a batch. A batch takes 50 steps instead
  of 25.
- `control_guard.overlay` in `config.json`: `pointer`, `status`, `linger_sec`,
  `motion` (`auto`, `full`, `reduced`) and `show_in_recordings`. The overlay lets
  every click through, never takes the focus and is left out of screenshots and
  screen recordings.
- The console's API tells the page what happens as it happens
  (`GET /api/local/events`, server-sent events): actions when they begin and when
  they end, what is drawn on the desktop, new pictures, the state, approvals and
  the tunnel. The page had to ask every 1.5 seconds and missed what was shorter.
- The last 24 pictures the AI saw can be read by their ID
  (`GET /api/local/frames/<id>`), and the action log page by page
  (`GET /api/local/actions`, up to 300 entries; the status has the last 30, the
  actions that run now and the list of the pictures).
- 25 settings can be read and changed through the console's API
  (`/api/local/settings`) and no longer only in `config.json`: the overlay, how
  a person takes over, the picture, the tool groups, approvals and the language.
  What is drawn on the desktop, look only, the preference for the background,
  whose input counts, and the wait before control returns change at once, also
  in the other servers of the same installation, and the rest at the next start.
  Only a person can change them: the server refuses a change that comes with the
  token stored on disk, or right after its own mouse or keyboard input. Options
  of the command line are never written to the file.
- "Allow similar for 10 minutes" can be taken back. The console's API lists the
  grants that are in force and ends one of them, or all (`/api/local/grants`);
  before, only an emergency stop or a takeover ended them early.
- A diagnostics report (`GET /api/local/diagnostics`): Windows build, screens,
  guards and hotkeys, the tunnel, the times of the last actions (median and 95th
  percentile, for each kind of action) and the codes of the last errors. It holds
  no window titles, paths, addresses or texts of errors, so it can be pasted into
  an issue.
- The Chrome extension shows in the page what DeskUse does there, while the tab
  is in front: a pointer that flies to where DeskUse acts, a ring for a click,
  arrows for the wheel, a frame around the button or field, light along the edges
  of the page, and a pill that says what is going on, in the eight languages of
  the extension. It is not in the AI's screenshots or in what the AI reads, lets
  clicks through and leaves when DeskUse lets go of the tab. With animation
  effects off in Windows nothing flies.
- That pill has a Stop button. It can only stop: Resume stays in the extension's
  popup, where no web page can press it.
- The guide to the Chrome extension is also in Simplified Chinese and Japanese.
- `wait` for `chrome_open` and `chrome_navigate`: `interactive` returns when the
  page can be read and used, while pictures and frames still load; `complete`,
  the default, waits for those too.

### Changed

- With strict approvals, a change of the configuration that tells an AI client
  which programs to start is asked about each time, with the text that is to be
  written: `fs_write` and `fs_edit` on `.claude.json`, `mcp.json`, the
  `config.toml` of Codex, the files with hooks (`.claude\settings.json`,
  `hooks.json`) and the like, and commands such as `claude mcp add`. These ran
  without a question.
- When you use the mouse or the keyboard while the AI clicks or types, it no
  longer stays paused until you resume it. It goes on by itself after ten
  seconds without your input, and the pill counts them down. When you interrupt
  it again within 30 seconds, it waits for Resume, as it does after a takeover
  and an emergency stop, which never end by themselves. Set
  `control_guard.resume_after_idle_sec` to 0 to be asked every time as before;
  with the pill turned off it is so as well.
- `type` into a field works as from a keyboard: the field is clicked, and the
  program gets one character after the other. The text used to be set through UI
  Automation wherever that was possible. The field showed it then, but a program
  that checks what is typed, fills in a mask, looks something up or stores the
  text when the field is left heard nothing of it. Only texts of more than 500
  characters still go in as a whole.
- An action waits until the screen has come to rest instead of a fixed 180 ms:
  about 150 ms when nothing changes, longer while a menu slides open, a dialog
  is about to open or a program is still working. A blinking text cursor, a
  video and DeskUse's own overlay do not count. `wait_after_ms` still waits for
  an exact time.
- Between two steps of a batch the screen gets a moment to react. Until now the
  next step started at once, and models had to add waits of their own.
- A batch in which only files and commands were used returns no screenshot,
  unless `return_screenshot` asks for one.
- Answers about pages in Chrome are written without filling spaces, which are
  tokens as well.
- A window that has to come to the front is waited for as long as it takes, not
  for a fixed 95 ms.
- Right after the person's last key press an action waits for the rest of the
  pause (`human_yield_cooldown_ms`) instead of failing.
- When the person's input interrupts an action and control returns by itself,
  the call waits for that. It then ends with `CONTROL_RETURNED` and the advice to
  look again; looking is simply repeated. `USER_CONTROL` means that the person
  is still using the PC.
- A control that has moved since it was observed is looked up again in its
  window. When something lies over its middle, another place on it is used.
  Both used to end with `STALE_ELEMENT`.
- The number of a control stands for the one that was seen, also in a list of
  equal ones. After a new mail had come in at the top, the number of the box
  beside one mail ticked the box of another. What stands beside it tells now
  which one it is.
- After an approval the target is looked at again, and nothing is done when it
  is not what the person approved.
- `observe` finds all controls of a window with one question to UI Automation,
  also in menus and lists that float above it, and reads the screen through
  desktop duplication. On the PC it was measured on, observing a small window
  takes 50 to 55 ms instead of 460 to 485, a page in Chrome about 100 instead of
  285 to 320, and the picture after an action 28 to 45 ms instead of 93 to 102.
- Answers are compact JSON, and a control is described without what models do not
  use: `center`, `patterns`, and the id of its programmer when it has a name.
  Whether a control is disabled is new. While a dialog is open, that is said of
  the controls of the window behind it, which waits for the answer.
- A row of a list with columns is one element instead of one for each cell: the
  first column is its name, the others are its value.
- Text recognition keeps apart what stands apart. A whole menu bar or a row of a
  table used to be one numbered line, and a click on its number hit whatever was
  in the middle. Chinese and Japanese text no longer has a space after every
  character, and a Latin word that was read in pieces is one word again.
- Text recognition finds small letters: the picture is enlarged before it is
  read, depending on the scaling of the monitor. In windows at 100 % three
  quarters of the words were found instead of less than a third. `observe` uses
  it as well for a program that tells many controls, but no names for them, or
  only its title bar, menus and scroll bars, and leaves out what a control says.
- A `wait` that ends without what it waited for fails with `TIMEOUT`, so a batch
  stops there. It used to answer `matched: false` and to count as a success.
- `launch_app` waits for the window of the program, at most five seconds, and
  returns its handle and a screenshot. `timeout_ms` changes the wait.
- `window_control` returns a screenshot after everything it does. After `close`
  it shows whether the program asks to save something.
- `move_resize` places the visible edges of a window. The invisible border
  around it used to count, so two windows next to each other had a gap.
- `--full-tools` lists 41 tools: `desktop_find`, `desktop_move`, `desktop_read`,
  `desktop_zoom`, `desktop_point` and `desktop_notify` are new.
- The default of `max_actions_per_minute` is 300 instead of 120. It is there to
  stop a model that runs in circles, and batches of 50 steps reach 120 in normal
  work. A `policy.yaml` that already exists keeps its number.
- The hooks that notice a person at the mouse or the keyboard are installed when
  the AI begins to work and removed after a minute without an action. Every
  running server had them all day, also those of apps that did not use them, and
  each made every movement of the mouse a little slower.
- Taking secrets out of the names of 200 controls takes 0.2 ms instead of 13.
  The date of the policy file was read once for every name; now it is looked at
  four times a second at most.
- The skill for Gemini (`deskuse build-skill`) teaches the new way of working:
  name a control instead of observing first, use the screenshot that every
  action returns, and wait for what is expected.
- The Windows dialog that asks for an approval says what is going to happen as a
  sentence in the language of the interface, names the window, and says why
  DeskUse asks. It counts down the time for the answer, and closes itself when
  the question was answered in the console or nobody waits for it any more.
  Enter, Esc and closing it still deny.
- A server that an app has started (stdio) asks in that dialog, too. With
  `--strict-approvals` there was no place to answer, and every action that needs
  an approval was denied after a minute.
- The console works in windows from 320 pixels wide and follows the reduced
  motion and high contrast settings of Windows. Each page carries the texts of
  its own language only; the language switcher fetches the others.
- "Allow once", "Allow similar" and "Resume" in the console are refused while
  DeskUse sends mouse or keyboard input, and for 1.5 seconds after it unless
  physical input came in between; the request goes on waiting. The tray icon and
  the Windows dialog had this rule already. Pause, Stop and Deny always work.
- An approval says so when the AI gave no reason. It used to show a sentence that
  DeskUse had made up.
- After Pause or Stop in the console the keyboard focus moves to the status text.
  It used to move to Resume, so a held Enter key paused and resumed in turns.
- `control_guard.enable_amber_border` now switches the lit screen edges. The old
  border was on the main screen only, and so late that short actions ended before
  it appeared.
- Chrome clicks, text and keys no longer end with a fixed pause (370 ms after
  every click). A dialog or a tab that opens within about 40 ms is in the answer;
  a tab that opens later is named in the next answer about the same tab,
  whichever tool that is.
- A click in a tab behind another one no longer waits for that tab's next frame.
  A few seconds after its first click such a tab draws only once a second.
- `return_screenshot` in Chrome waits until the page has stopped changing (0.4
  seconds at most), or until the next page can be read (3 seconds at most), and
  then takes the picture.
- A click, text or a key in Chrome takes two round trips to the extension
  instead of three or four, in a tab DeskUse knows already.
- The extension is version 0.4.0. Close Chrome before the update, because it
  keeps `deskuse.exe` running, and run `deskuse chrome-install` once after it. An
  older extension is refused with a message that says so.
- The extension's popup shows whether DeskUse is ready, working, stopped or not
  connected, the tabs of the DeskUse group (a click goes to the tab), which of
  them are in use, and how long ago the last action was. It follows the light or
  dark theme and links to the guide. The badge on the icon is amber while DeskUse
  works and red after a stop.
- A Chrome screenshot of a tab in front takes a frame or two longer (about 40 ms
  on the one PC it was measured on), because Chrome draws the page without the
  pointer first. If it cannot be hidden, there is no screenshot. Scrolling right
  after another action takes about 20 ms longer there while the pointer still
  moves.
- `chrome_click` by reference scrolls the page only when the element cannot be
  clicked where it is, and clicks a point where the element is really on top: a
  link that wraps onto a second line used to be missed. When something covers the
  element, the answer names it (`covered_by`).
- `chrome_type` by reference refuses an element that does not take the keyboard
  focus. The text used to go to whatever had the focus.
- A Chrome screenshot with nothing to black out, taken at the size it is returned
  in, goes to the AI as Chrome made it. It used to be decoded and encoded again
  every time. On a screen scaled above 100% Chrome scales the picture itself when
  the tab is behind another one and the page is not zoomed.
- A screenshot of a tab behind another one no longer waits for frames that come
  once a second.
- `chrome_scroll` returns when the page has come to rest instead of after 0.3
  seconds, and at once in a tab behind another one. The answer says whether
  anything moved, so that the AI notices the end of a page.
- `chrome_open` and `chrome_navigate` return when Chrome reports that the page has
  loaded. They looked every 150 ms before. A "leave page?" dialog, or one that
  the new page opens, is reported at once; the call used to wait 20 seconds.

### Fixed

- The Gemini app lost its connection to DeskUse when a refresh about 16 minutes
  after a rotation was answered with `invalid_grant`, most likely because it
  carried the previous refresh token, which the server took back only within 60
  seconds. A client that sends its client secret with every refresh, as Gemini's
  custom apps do, now gets the pair already issued for as long as that pair has
  not been refreshed or revoked in turn and the old refresh token has not
  expired. A client without a secret keeps the 60 seconds. Explicit revocation
  still ends the whole chain.
- The first screenshot of a Chrome tab in front was measured before Chrome's bar
  about debugging had made the page lower. Password fields were blacked out a
  little beside their place then, and a click at a point of the picture went
  beside it, too.
- A `config.json` with a byte order mark is read. Windows PowerShell 5.1 and some
  editors write one, and DeskUse ended with `expected value at line 1 column 1`.
- The request log (`logs\mcp-http.log`) wrote an OAuth refusal as
  `error=null invalid_grant`, without its reason. It now writes the error code
  and the `error_description`, for example
  `error=invalid_grant refresh_token expired`.
- A window with a long list, tree or table is seen as quickly as any other, with
  20,000 rows as well. UI Automation goes through every row, and until it was
  through, the program did not answer the person, and its buttons were "not
  there". Now only the rows that can be seen are asked about, as details, icons
  or in groups. A row that is out of sight is found among all of them by its
  name, in a table by what stands in its cells, and the list goes right there.
  When no row says it, `scroll` tells so and does not go through the list.
- A click on a row of a list with columns, or on a tile, hits its name. The
  middle of it was clicked, and nothing was chosen when the name was shorter.
- Of a text field with more than 200 characters `observe` tells the beginning. It
  looked like an empty one.
- While the picker of a date or a colour is open in a browser, every control is
  listed once, and what stands behind the field is listed as well.
- The first looks at a page with thousands of rows wait for the page. They had
  only the buttons of the browser.
- Looking at a window that others cover does not wait for ever when its program,
  or a part of the window, hangs.
- A command that had ended was looked after until DeskUse itself ended when its
  console took a moment longer: the handle was kept, and an emergency stop
  counted it as one more command that it had stopped.
- `type` with `clear_first: false` replaced the text of a field that UI Automation
  can set. It is added at the end now.
- `type` makes sure that its click has put the cursor into the field, and types
  nothing otherwise. The text used to go to whatever had the keyboard focus: into
  the field before it when the call named a label, a disabled field or one that
  cannot be changed, and in a page to its keyboard shortcuts.
- A click on an option of an open drop-down list in a page chooses that option. The
  browser tells the places of all options as if the list had not been scrolled,
  and the mouse could choose another one.
- Clicks that follow each other at once at the same place, for example in a batch,
  stay single clicks. Together they were a double click, which opened the entry
  of a list, or selected a word that the next text replaced. Buttons still take
  one click after the other without a pause.
- A click with the mouse on a control of a page no longer goes to what the page
  itself has put over it: a header that stays at the top, a banner, a dialog. The
  page is scrolled until the control is free. When that does not help, as behind a
  dialog, the page goes back to where it was, and nothing is clicked.
- A check box, a radio button or a toggle button of a program made with WPF is
  clicked with the mouse. UI Automation only set it, and the program did not hear
  that it was clicked.
- The screenshot after an action that closes a window shows the monitor on which
  something is in front now, no longer always the first one.
- The answer to an unknown action lists all actions that there are.
- A click on an entry of the menu bar opens its menu and leaves it open. UI
  Automation opened it, closed it and mostly, but not always, opened it again.
  For a menu that Windows draws it pressed Alt and a letter for that, twice, so
  such a menu gets the mouse now.
- All entries of an open menu are found in programs made with Windows Forms. All
  but the first say that they are not on the screen.
- A button that opens a dialog ended with `TIMEOUT` in programs made with
  Windows Forms or Qt, because their controls answer only when the dialog is
  closed. They are clicked with the mouse now, and so are the menus of Qt. For
  the same time, up to 20 seconds, no control of the dialog was found; that is
  over as well.
- With strict approvals, a key is the same one whatever it is called.
  `shift+del`, `super+r` and "Return" in a chat went through without a question,
  because the rules say `shift+delete`, `win+r` and `enter`.
- `scroll` with a window but no place turns the wheel in that window. It turned
  wherever the pointer of the person was, in another program for example.
- With strict approvals, a question about Chrome says what would be done: which
  button or field, a right or a double click, the keys that are held, how often
  a key is pressed, and the address of an embedded page that DeskUse cannot look
  into. "Press Enter" on "Delete account" did not name the button.
- In a batch, reading the clipboard after Ctrl+C waits until the program has
  copied something. It came too early and returned what was on the clipboard
  before. What is written to the clipboard after Ctrl+V no longer replaces what
  was to be pasted.
- No window is brought to the front while the person types or uses the mouse.
  Only clicks and keys waited for a pause before; opening a program,
  `focus_window`, `window_control` and `observe` with `target_window` did not,
  and the rest of a password could end up in the other window. While the person
  does what one AI has asked them for, the AIs of other apps wait for a longer
  pause. `observe` looks at the window where it is when the person goes on.
- The AI of one app cannot use the tray menu of another DeskUse server, and with
  it resume an AI that the person has paused.
- Ctrl+Alt+F12 stops the AI also while the terminal of the server holds its
  output back, because text is selected in it. The keys waited for a line in the
  log then, and nothing was stopped. The log is written by a thread of its own
  now.
- With the mouse buttons swapped in Windows, for the left hand, a click with the
  pointer is a left click. It opened the context menu.
- A click on a file or another entry of a list selects it, as with a hand.
  DeskUse asked UI Automation to do what the entry is for, which opened it. In
  lists that Windows brings along, the program was not even told that something
  was chosen.
- With strict approvals the question says everything that is being approved: the
  folder and the shell of a command, the button that Enter or Space presses, the
  field that a text goes into, the keys that are held during a click, and the
  name that a control has now when it is not the one the AI has seen: "Pay 499
  EUR" for "Pay". Characters that cannot be seen are shown. A NUL cut off the
  rest of the text in the Windows dialog, and marks for the writing direction
  could turn a file name around.
- The list of actions shows what a program was started with, not only its name.
  A key that cannot be pressed is no longer quoted in the log.
- Stopping and resuming between two steps of a batch ends the batch.
- In programs made with Windows Forms, the entries of an open menu and the buttons
  of a tool bar can be clicked by their name and by their number. Asked what is at
  such a place, the program names the whole bar, and the click was refused because
  the control seemed to be another one. With strict approvals, a click at a point
  there is rated by the name of the entry or the button now.
- `INPUT_BLOCKED` while a program that runs as administrator is in front: Windows
  drops all input then, and every action reported success. When nobody has used
  the PC for ten seconds, an action with `target_window` takes the front for it,
  so that a forgotten window, or a hidden one, does not stop the work.
- Password fields that a search for controls had not reached stayed visible in
  the picture of `observe`, and their content could be read by the text
  recognition.
- Typing at a point is refused when the control there cannot be read, because it
  may be a password field.
- Coordinates from a screenshot that was scaled down hit the middle of what the
  pixel stands for, no longer its corner.
- Text that was read from pixels can be clicked in programs that draw everything
  themselves. It was compared with the name of the window behind it and refused
  with `STALE_ELEMENT`.
- In stdio mode the server answers while an action runs. A client that asked
  whether it was still there got no answer until the action was over.
- When the app that started the server is closed in the middle of an action, the
  action ends too.
- A line that is not valid UTF-8 no longer ends a server in stdio mode, and
  neither does an internal error in one tool call.
- A click on a numbered control and a drag counted twice for
  `max_actions_per_minute`.
- `scroll` on a control goes as far as `amount` says. It knew only a small and a
  large step, so 20 went no further than 5.
- `clipboard` waits a moment when another program holds the clipboard, a
  clipboard history for example, instead of failing at once.
- A password manager that is open behind other windows no longer leaves a black
  hole in every screenshot: a sensitive window is hidden only where it shows.
  Its menus and windows without a title are hidden now too.
- stdio: several requests in one line (a JSON-RPC batch, part of protocol
  version 2025-03-26) are answered. They got a single error without an id.
- Guest modes: an agent of an older version is not asked for what it does not
  know. It would type into the field that happens to have the focus instead of
  the one at the given place, and click without the keys that are to be held,
  and report success.
- A key or a mouse button that the server holds, for a drag for example, no
  longer stays down when a UAC prompt or the lock screen comes up in between.
- A tool call that runs into a bug, for example in the parser of a damaged PDF,
  fails with an error. It ended the whole server.
- `deskuse.exe` has an icon, a name and a version. Task Manager, the list of
  startup apps and the dialogs of Windows showed a nameless program, and its own
  dialogs looked like those of an old Windows version.
- Starting DeskUse a second time opens the console of the one that is running
  also when that one listens on another port.
- When the `deskuse.exe` that is running is renamed to make room for a new one,
  the AI apps that are open can go on using Chrome. Their servers were refused as
  another copy of DeskUse until the apps were started again.
- Ctrl+Alt+F12 stops every DeskUse on the desktop. Windows gives a hotkey to one
  program only, so with several AI apps it stopped the server that was started
  first, and the AI of the others went on. The tray menu and the console stop
  all of them as well, and one Resume lets all of them go on, except an AI that
  the person had taken over from before. A server that starts during the stop is
  stopped, too. When the server that has the hotkey ends, another one takes it
  over. A server that runs from another copy of the program, or with
  administrator rights, does not take the word of this one that it may go on: it
  shows the pill again, and Resume there ends its stop.
- Ctrl+Alt+Pause works. With Ctrl held down, Windows takes the Pause key for
  another one.
- The emergency-stop hotkey could fail while an action was running. The keyboard
  hook answered every key press of the person by releasing the modifier keys, and
  so took Ctrl and Alt out of Ctrl+Alt+F12.
- A hand on the mouse is noticed at every report rate. Only single steps of eight
  pixels counted, which a mouse that reports 1,000 times per second never makes in
  normal use. Now the way covered counts, and a shaking desk does not.
- The mouse wheel and the side buttons count as input of the person too.
- On a remote desktop session the client repeats the pointer movements of the
  server a moment later. They are no longer taken for the person's hand and no
  longer pull the pointer back.
- When Windows drops the input hooks without a word, for example after waking up,
  they are installed again.
- Clicks near the left and the top edge of the desktop could land one pixel off:
  27 columns of a screen 1,920 pixels wide could not be hit at all.
- A click is sent as one batch that moves the pointer, presses and releases, and
  a drag ends with one that moves it to the end and lets go. A hand on the mouse,
  or a remote desktop client that repeats an old position, can no longer redirect
  them: a press, a release or a turn of the wheel that would happen somewhere else
  is kept from the program there and sent again.
- A person can interrupt a drag and a long text. Until now their input was not
  noticed before the whole action had been sent. The error says how much of the
  text was typed.
- `INPUT_BLOCKED` when Windows does not take the input (a locked or disconnected
  desktop, a UAC prompt). The action used to report success.
- Key presses carry their scan codes, so remote desktop clients, virtual machines
  and games see them, and the right-hand Ctrl and Alt keys are the right-hand
  ones.
- The pointer returns to the person 60 ms after a click instead of at once:
  programs read its position while they handle the click.
- Scrolling sends one wheel event per notch.
- A request for approval stayed open when its client had given up on the call or
  closed the connection. Approving it had no effect, but "Allow similar" on it
  allowed such actions for ten minutes though none was waiting. It is closed with
  its call now.
- When `config.json` could not be replaced, for example because an editor had it
  open, `config.json.tmp` stayed next to it with the tokens and secrets in it.
- Chrome extension: an emergency stop, a takeover, and Stop in the extension's
  popup now also end a call that is already running there. A click into an
  embedded frame of another site used to attach the debugger again after the
  stop and to go through. A stop between the check of a page and the action, for
  example while you are asked for approval, ends the call as well.
- Chrome extension: a call that has timed out does nothing more. An input for a
  page that was busy for half a minute used to be carried out after the AI had
  been told that it failed.
- Chrome extension: when Chrome ended the extension's background process, its
  debugger stayed attached to the tabs, Stop could not detach it, and every
  action in such a tab failed with `ATTACH_FAILED`.
- Chrome extension: a click, text or a key reaches the element that was rated, or
  nothing. If the page has put another element there, or given it another text,
  the call ends with `STALE_ELEMENT` and nothing is pressed. A click by reference
  follows an element that has moved. A button that shows more text when the mouse
  arrives is rated once more with that text.
- Chrome extension: `chrome_key` with Enter or Space and an `amount` above 1
  stops when another control has the focus, or when the page has made another one
  of it. The remaining presses used to go to whatever came next, such as the
  button of a question that the first press had opened. `times` in the answer
  says how many presses were made.
- With strict approvals, Enter and Space together with a modifier (Shift+Enter,
  Ctrl+Enter) are rated in Chrome like Enter and Space alone.
- Chrome extension: `chrome_dialog` answers the dialog that was rated, or none.
  The page could have opened its next one in the meantime.
- Chrome extension: a password field is blacked out at its place also in a page
  that the person has zoomed in with two fingers. The black box lay beside the
  field. A screenshot whose size does not fit the page any more is refused.
- Chrome extension: `chrome_javascript` runs in the page that was checked, or not
  at all. The tab could have gone to another site while the debugger was being
  attached.
- Chrome extension: clicks into a frame of another site could be lost in a tab
  behind another one, most of all right after the tab was opened. DeskUse now
  waits until the frame has seen the mouse, and has Chrome draw the tab if it
  does not.
- Chrome extension: the first screenshot of a tab with a frame of another site
  could fail with "Chrome did not draw the tab in time" after ten seconds, when
  the tab had just been opened behind another one.
- Chrome extension: scrolling over a frame of another site scrolled the page
  around it as well, or only the page while Chrome had not drawn the frame yet.
- Chrome extension: a tab the AI has just opened stays in front when you switch to
  it. In its first second it was sent back behind your tab.
- Chrome extension: dragging a tab out of the DeskUse group detaches the debugger
  at once and ends a running call, instead of 20 seconds after the last action.

### Security

- A path with a drive letter and no slash behind it, `C:..\notes.txt`, was rated
  as a file in the current folder, while Windows opens another one. With it the
  file tools could read and write DeskUse's own `config.json` and the protected
  folders of Windows, also with the default settings, and get out of
  `allowed_roots`. A path is read as Windows reads it now, and rated after that.
- A tab with a site on `chrome_blocked_sites` is listed without its title and its
  address, also when another address has led to it, and a dialog of such a page
  without its message. They can hold the balance of an account.
- The rule that keeps shell commands from starting another DeskUse looks into
  commands for Windows Terminal (`wt`) and for scheduled tasks as well, and knows
  other copies of the program that lie beside it.

## [2.1.1] - 2026-12-15

### Added

- The extension's name, description and popup in Traditional Chinese, Korean,
  Spanish, Brazilian Portuguese and German, next to English, Simplified Chinese
  and Japanese: the eight languages of the README. Chrome picks the language of
  its own interface and falls back to English. `chrome-install` writes all eight.
- The native messaging host also serves the ID that the Chrome Web Store gave
  the extension (`hdkfnkgnognedhpofckdaohhoibondph`), next to the ID of the
  copy loaded unpacked (`pdjokdgbgnffblhilfnendldimkccgck`), and
  `chrome-install` registers both. The store listing is not published yet.
- The READMEs describe the extension: a row in "What it can do", a safety item
  and the missing Chrome Web Store listing among the known gaps.
- A "Privacy" section in the extension guide: what the extension reads, where
  it goes, and that it sends nothing anywhere else.

### Changed

- Extension version 0.3.0.

## [2.1.0] - 2026-12-14

### Added

- DeskUse browser extension (`browser-extension/`, for Chrome 125 or later) and
  18 `chrome_*` actions that work in the person's own signed-in Chrome, in the
  background, in tabs of a "DeskUse" tab group: open, navigate, close,
  screenshot, read the page with element references, find, read text, click,
  type, keys, scroll, fill in form fields, upload files, run JavaScript,
  console and network records, answer page dialogs. Input reaches the page
  through Chrome's debugger, so the mouse pointer and keyboard focus stay with
  the person; the debugger detaches 20 seconds after the last action. Off by
  default (`system_tools.enable_chrome_extension`). `chrome_javascript` needs a
  second switch, `system_tools.chrome_allow_javascript` (off by default), and
  `chrome_upload` goes with the file tools (`enable_filesystem`).
- `deskuse chrome-install`, `chrome-uninstall` and `chrome-status`. Chrome starts
  `deskuse.exe` as the extension's native messaging host, which serves DeskUse
  server processes over a named pipe that only the current user can open. The
  host answers only processes that run the same `deskuse.exe` file, and a
  server sends its token only to the host its discovery file names; a server
  refuses an extension older than itself. `chrome-uninstall` also turns
  `enable_chrome_extension` off. The shell and launch tools cannot run these
  commands or start the host (rule `own_chrome_bridge_command_blocked`).
- Safeguards for the Chrome actions: DeskUse's console and sign-in pages,
  banking, payment and crypto-exchange sites (`system_tools.chrome_blocked_sites`)
  and tabs with sensitive titles are refused, AI chat pages are read-only, and
  actions are rated by the policy engine like desktop actions. The same rules
  apply to embedded frames from other sites at the point of a click and at the
  keyboard focus; the extension checks the tab and those frames again right
  before it acts. Password fields get no text and no keys (only Tab, Shift+Tab
  and Escape) and are blacked out in screenshots, also inside such frames;
  frames that show a refused page, or that could not be looked into, are
  blacked out whole. With strict approvals, JavaScript and uploads are asked
  every time, with the script or the file list in the prompt. Page text is
  scrubbed and marked untrusted. Cancel on Chrome's debugging bar or Stop in
  the extension stops everything until the person resumes. Emergency stop and
  Pause AI also stop the Chrome actions; a yield to physical input does not,
  as they do not use the mouse or keyboard. In `sandbox` and `hyperv` mode the
  Chrome actions are refused.
- The Chrome bridge's folders in `%LOCALAPPDATA%\DeskUse` are protected like
  the server's other files: the file and document tools cannot write
  `chrome-bridge`, `chrome-extension` or `chrome-host` or read `chrome-bridge`
  (the pipe tokens), and shell commands and launches that name them or the
  native messaging host `com.deskuse.chrome_bridge` are denied.
- `logs\mcp-http.log` in the data folder: one line for every request to the
  MCP, OAuth and discovery endpoints (method, path, JSON-RPC method and tool
  action, start of the session ID, status, size, duration, user agent; no
  arguments, results or tokens), so that a client's report of a lost connection
  can be checked. Rotated at 5 MiB.
- The chrome-only parameters can also be given under names every version of
  the `deskuse` tool's parameter list has (`target` for `ref`, `text` for
  `query`, `command` for `code`, and so on), for clients that keep the list they
  fetched before the extension was switched on. Errors name the alternative and
  list the arguments received.

### Changed

- An `Mcp-Session-Id` the server does not know, as every ID is after DeskUse
  restarts, now carries on as a session instead of getting `404`, so a client
  conversation survives an update or restart of DeskUse (Gemini reported the
  connection as terminated instead of initializing again). Only the ID of a
  session the client ended with `DELETE /mcp` still gets `404`.

### Fixed

- A shell command or launch that names the data folder as
  `%LOCALAPPDATA%\DeskUse` or `$env:LOCALAPPDATA\DeskUse` and a protected file
  relative to it (`cd $env:LOCALAPPDATA\DeskUse; type config.json`) is now
  denied. Before, only the folder name of copies from before the rename to
  DeskUse was recognized in this form.

### Security

- Updated `serde_json` from 1.0.154 to 1.0.157 (RUSTSEC-2026-0649,
  RUSTSEC-2026-0650, RUSTSEC-2026-0659) and `serde` from 1.0.229, which was
  yanked, to 1.0.230.

## [2.0.0] - 2026-12-07

Version 2.0.0 is the first public release. It is a rewrite of the earlier
Python implementation as a Rust workspace of eight crates plus a Go sidecar,
and it reads `config.json` files written by the Python version.

Builds made from this repository before the first release called themselves
"Gemini WinUse RS" and came as separate Japanese and Chinese packages. If you
ran one of them, read [Changed](#changed) first: it lists what behaves
differently now.

### Added

- Single `deskuse.exe` binary with the subcommands `serve`, `doctor`,
  `benchmark`, `tools`, `config`, `autostart`, `build-skill` and `guest-agent`.
- MCP server over Streamable HTTP (`/mcp`) and over stdio
  (`deskuse serve --stdio`) for local coding agents.
- Desktop tools: screen capture with Set-of-Mark element labels, UI Automation
  tree reading, offline Windows OCR fallback, mouse and keyboard input with a
  UI Automation first / background message / `SendInput` fallback chain,
  window control, clipboard and app launch.
- Shell tools: interactive PowerShell and CMD sessions with paged output.
  Processes started by the server are tracked in Job Objects so they can be
  stopped together.
- File tools: list, read, write, exact-match edit and fast search that respects
  `.gitignore`.
- Document tools: read Excel (`.xlsx`, `.xls`), Word (`.docx`) and PDF text,
  query CSV files, and create simple new `.xlsx` and `.docx` files, without
  Office installed.
- Browser tools: control of a running Chrome through the DevTools protocol and a
  browserless HTML scraper.
- By default `tools/list` shows a single `deskuse` tool that dispatches to all
  other tools (with `winuse` kept as a backward-compatible alias), so a client
  only has to allow one tool. `--full-tools` lists 35 tools: `deskuse` plus 34
  fine-grained ones.
- OAuth 2.1 authorization server for remote clients: protected-resource and
  authorization-server metadata (RFC 9728, RFC 8414), dynamic client
  registration (RFC 7591), PKCE S256, refresh-token rotation with a 60-second
  idempotent retry grace window, token revocation (RFC 7009) and a 6-digit
  pairing code shown only on the local machine.
- Tunnel modes for remote access: `auto`, an embedded Tailscale Funnel sidecar
  (`deskuse-tsfunnel.exe`, built on `tsnet`, no VPN driver needed), an installed
  Tailscale client, Cloudflare quick tunnels, Cloudflare named tunnels and `none`.
  The sidecar requests the TLS certificate before the first client connects.
- The Console, a local web page at `/ui`: control status with pause, resume and
  emergency stop; pending approvals with a countdown; where the server is
  reachable from, whether a client is active and whether approval prompts are
  on; the MCP address, the pairing code and connection steps per kind of
  client; the latest observation; the activity log; settings. Dark and light
  themes. It loads nothing from the network.
- A consent page for remote clients that says who is asking, what is granted
  and that approval prompts are off unless strict approval mode is on.
- A Windows tray icon and optional start at sign-in through the per-user
  `HKCU\...\Run` key (no administrator rights needed).
- UI languages chosen at run time: English (default and fallback), Simplified
  Chinese (`zh-CN`) and Japanese (`ja`). The language comes from
  `--lang <tag>`, the `DESKUSE_LANG` environment variable (falling back to
  `GEMINI_WINUSE_LANG`), the `"language"` key in `config.json`
  (`deskuse config --language <tag>`), or the Windows display language,
  in that order. The browser pages have their own language switcher. Text
  sent to the AI model is English only.
- UI text lives in one JSON catalog per language in `locales/`; the build
  validates every catalog. `deskuse doctor` reports
  `ui_locale_untranslated_keys`, the number of keys still shown in English per
  language. Each translation is a `locale-<tag>` Cargo feature, on by default;
  `--no-default-features` builds an English-only binary.
- Isolation mode setting with the values `host`, `vdesktop`, `sandbox` and
  `hyperv`. Only `host` is fully implemented: `vdesktop` currently behaves like
  `host`, and `sandbox` / `hyperv` send desktop actions (not shell, file or
  browser actions) to a guest agent (`deskuse guest-agent`) that you run
  inside the VM or Windows Sandbox yourself.
- `filter` on `desktop_list_windows` and `browser_list_tabs` (a
  case-insensitive substring, matched after redaction) and `recent_limit` on
  `desktop_status` (1 to 50, default 12).
- `scripts/build-release.ps1` builds one universal release zip,
  `DeskUse-v<version>-win64-universal.zip`, with every UI language, a
  readme in English, Japanese and Chinese, `SHA256SUMS.txt` and the
  `deskuse-computer-use.zip` skill bundle.
- A release workflow that publishes the zip, `SHA256SUMS`, build attestations
  and third-party license notices, together with an MCP Bundle (`.mcpb`), an
  MCP Registry `server.json`, winget manifests and a Scoop manifest rendered
  with the hashes of the published files. The workflow submits nothing to any
  registry or package manager; see `packaging/README.md`.
- Continuous integration: rustfmt, clippy with `-D warnings`, the tests of four
  language variants (universal, English only, Japanese only, Simplified Chinese
  only), the Go sidecar, cargo-deny and the third-party notices.
- A documentation site in English, Simplified Chinese and Japanese.

### Changed

Compared with builds made before the first release:

- The product is renamed to **DeskUse** (`deskuse.exe`, `deskuse-tsfunnel.exe`,
  default data folder `%LOCALAPPDATA%\DeskUse`, unified tool `deskuse`,
  release zip `DeskUse-v<version>-win64-universal.zip`) across the Console,
  consent page, tray, approval dialog, startup banner, CLI and docs. Window
  titles of the server's own pages start with `DeskUse · ` (while earlier
  `Gemini WinUse · ` and `Gemini WinUse RS ` titles remain protected).
- What MCP clients read follows: `serverInfo.name` in the `initialize` result
  is `DeskUse` (it was "Gemini WinUse RS — Windows 11 Super Computer Use"),
  the first sentence of `instructions` and the OAuth `resource_name` lost their
  hype wording, and so did the Gemini skill and the `--help` text. Legacy
  aliases (`winuse` tool name, `GEMINI_WINUSE_DATA_DIR`, `GEMINI_WINUSE_LANG`,
  `WINUSE_PRINT_CONSOLE_KEY`, `winuse-tsfunnel.exe`) continue to work as
  fallbacks.
- The description of the `deskuse` tool states the approval mode the server
  runs in. It no longer promises "zero internal confirmation dialogs", which
  was wrong with `--strict-approvals`.
- `desktop_request_human` is no longer annotated as read-only: it starts a
  human takeover.
- A remote client that registered without a name appears on the consent page
  as "Unnamed MCP client" (it was "Google Gemini Custom Connector").
- The executables link the C runtime statically and no longer need the Visual
  C++ Redistributable (`VCRUNTIME140.dll`). The release script checks the
  import table of both executables.
- The local page is now the Console (it was the "Control Center") and has a new
  layout; the consent, error and sign-in pages were redesigned with it.
- The UI language is chosen when the program starts and English is the default.
  One universal package replaces the separate Japanese and Chinese packages,
  and the `lang-zh` Cargo feature is gone. A copy that used to start in
  Japanese or Chinese now follows the Windows display language unless you set
  one.
- One default policy for every build, `config/default_policy.yaml`. It contains
  the risk keywords, sensitive window titles and chat and mail programs of
  English, Japanese and Chinese, and both national ID redaction rules
  (`JP_MY_NUMBER` and `CN_ID_CARD`). The launch allow-list no longer includes
  WPS Office (`wps`, `et`, `wpp`). An existing `policy.yaml` in a data folder is
  not rewritten and does not receive the new lists; see SECURITY.md.
- `desktop_clipboard` (the fine-grained tool): `action` is required. A missing
  or unknown value is `INVALID_PARAMS`; it used to be treated as "read". The
  unified `deskuse` tool still infers read or write when `clipboard_action` is
  left out.
- `desktop_drag`: `duration_ms` is limited to 60–3000 ms, as its schema says
  (the code used to accept 50–5000).
- `desktop_request_human`: `prompt` is optional in the schema, as it already
  was in the code.
- `fs_search`: a call without `max_results` returns at most 150 matches, the
  default its schema advertises (the built-in value of
  `system_tools.max_search_results` was 200). A `config.json` that stores
  another value keeps it, and the schema then shows that value.
- The status text of the `vdesktop` isolation mode says that it is the same as
  `host` and isolates nothing, and the `--full-tools` help text counts the
  tools correctly.
- `browser_list_tabs`, and `browser_navigate` with `new_tab`, return only the
  id, type, title and address of a tab. The `webSocketDebuggerUrl` field is
  gone, titles and addresses are scrubbed, and the result is wrapped as
  untrusted content.
- `deskuse guest-agent` refuses to start with an empty token.
- Start at sign-in registers the `--config` file of the running instance, so a
  separate instance comes back as itself. Other command-line options are still
  not carried over.
- The Gemini skill ZIP has `SKILL.md` at its root (it was inside a
  `winuse-computer-use` folder). Not yet tried with the Gemini app.
- The model-facing descriptions of `include_ocr` (what happens when it is left
  out) and of `observe` with `target_window` (the window is brought to the
  front, the whole monitor is captured) say what the code does.
- `scripts/build-release.ps1` takes `-Locales`, `-OutDir`, `-SkipChecks`,
  `-SidecarExe` and `-SelfTest` instead of `-Target`. It writes to
  `release-artifacts\` by default, refuses `dist\` and `dist-zh\`, and never
  stops running processes. `SHA256SUMS.txt` uses lowercase hex and LF line
  endings.
- The minimum Rust version is 1.89, declared in `Cargo.toml` and inherited by
  every crate.
- Dependencies: `zip` 9, `quick-xml` 0.42, `lopdf` 0.47 and `rust_xlsxwriter`
  0.105; `chrono` is replaced by a small UTC timestamp type on top of `time`.
  The JSON form of timestamps is unchanged.
- `switch_mode` to `sandbox` or `hyperv` fails with `POLICY_DENIED` and an
  explanation unless a guest agent is configured (`isolation.guest_agent_host`
  names an address that is not a loopback address, or `isolation.default_mode`
  is a guest mode). A setup
  that forwards a port of this PC to a VM sets `isolation.default_mode`
  instead. `status` reports these modes as available only when configured.
- In HTTP mode the terminal window of the server is titled
  "DeskUse · Server" while it runs; the old title comes back on exit.
- The tray ignores a double-click, "Open console" and "Resume AI control" for
  1.5 seconds after the AI's own mouse or keyboard input, unless you used the
  mouse or keyboard in between. Try again if a click there does nothing.
- The document readers refuse files above fixed limits with `INVALID_PARAMS`:
  Word and spreadsheet files over 64 MiB, PDFs over 256 MiB, `.xlsx`, `.xlsm`
  and `.xlsb` sheets whose used area exceeds 5,000,000 cells, and CSV rows
  over 16 MiB. `doc_pdf_read` stops
  at `max_chars`, and its `extracted_pages` lists the pages actually read.
  `browser_scrape` reads at most 8 MiB of a page.
- The Console, sign-in, consent and error pages ask the browser not to
  translate them.

### Security

- YAML policy engine that classifies every action from L0 (read-only) to
  L4 (always denied), with rate limiting and hot reload. The policy is evaluated
  locally and does not trust risk levels reported by the model.
- L4 rules deny destructive shell commands (disk formatting, recursive deletes of
  system folders, boot configuration changes and similar), file-tool writes to
  protected system folders, and access to the server's own config, OAuth store
  and Tailscale state and changes to its policy, including through PowerShell
  `-EncodedCommand`; the file tools can still read `policy.yaml`. The rules are
  text patterns, not a sandbox.
- Approval broker with native and web approval prompts that fail closed on
  timeout. Prompts are off by default (`autonomous_mode` is `true`) and are
  turned on with `--strict-approvals`; see SECURITY.md.
- Emergency stop on Ctrl+Alt+F12 / Ctrl+Alt+Pause, and "human yield": physical
  mouse or keyboard input during an AI input action pauses the AI until it is
  resumed, and input between actions blocks AI input for a short cooldown. An
  amber border is shown on the primary monitor while an input action runs.
- Redaction before data leaves the machine: windows of password managers and
  other sensitive windows are blacked out in screenshots and excluded from UI
  Automation and OCR results; API keys, private keys, card numbers and national
  ID numbers are replaced in text; the server's own secrets are scrubbed from
  tool output, including shell output read across page boundaries.
- Pairing-code and client-registration rate limits; the pairing code rotates
  after 5 failed attempts.
- The local bearer token is accepted only on direct loopback connections without
  proxy headers; requests that arrive through a tunnel need an OAuth access
  token. The Console uses a separate in-memory session key.
- Browser tools accept only `http(s)` URLs and refuse the server's own Console;
  `browser_scrape` also refuses loopback addresses and redirects to them.
- `desktop_launch_app` runs launched programs from `System32` as the working
  directory, resolves Windows script hosts to absolute paths, and only trusts
  allow-listed executables with a path when they are under administrator-owned
  install folders.
- A single-instance mutex prevents two servers from sharing one data folder.
- Release binaries are checked for leaked local paths before packaging.

Hardening before the first release:

- "Allow similar for 10 minutes" grants end at every emergency stop and human
  takeover, and resuming does not bring them back. They used to last their full
  time. Approval requests that are still waiting at that moment are denied
  (`APPROVAL_DENIED`), and a later answer to them is ignored.
- The screenshot returned after each action masks password fields, not only
  sensitive windows. It asks UI Automation once and waits a bounded time; a
  window that answers slowly is masked from its previous answer. SECURITY.md
  describes the frame this can still miss.
- Typing without a target is checked against the focused control: a password
  field is denied, and the call is refused if UI Automation cannot say which
  control has the focus (no answer in time, an error, or an unreadable
  password flag). Hotkeys and pastes into a focused password field are still
  not checked.
- `window_control` refuses blocked and sensitive windows, as clicks and typing
  already did.
- `browser_navigate` is rated by the policy engine like launching the same
  address: it counts toward the action rate limit, and a loopback address needs
  approval in strict mode.
- The destructive-command deny rules no longer depend on the order of the
  arguments (`Remove-Item <path> -Recurse -Force`, `rd <path> /s`,
  `format /q c:`, `net user /add <name>`, `reg delete /f HKLM\...`,
  `cipher /e /w:...`, `rm <root> -rf`).
- The default risk keywords gain common English button labels: buy, donate,
  submit, post, remove, discard and install at the start of a short control
  name, and more payment, order, account and data phrases. "OK", "Confirm",
  "Yes" and "Next" are left out on purpose. Only new installations get them.
- The windows the server refuses to automate (Console, sign-in page, consent
  and error pages, approval dialog, the server's terminal) are recognized by
  the title prefix `DeskUse · `, whatever follows it, so a translated or
  renamed page name keeps its protection, and by the titles used before the
  rename (`Gemini WinUse · ` and `Gemini WinUse RS `).
- `switch_mode` is rated high risk: with strict approvals every mode change
  asks, without "allow similar".
- Shell and launch tools refuse to start this program as a server or guest
  agent (`serve`, `guest-agent` or no subcommand).
- A new policy list, `input_control_shell_patterns`: shell commands that send
  keyboard or mouse input or drive other windows ask every time in strict
  mode, without "allow similar". `high_risk_shell_patterns` gains deletes
  through the .NET file API, `robocopy /MIR`, Python and Node delete calls,
  `git clean` and similar. Both lists also see backtick, caret and
  `-EncodedCommand` spellings. An existing `policy.yaml` gets the new entries
  on load.
- The Console shows the whole shell command up to 6,000 characters, the
  Windows dialog up to 900; a longer command shows both ends and offers no
  "allow similar". "Allow similar"
  on a shell command covers only commands with the same high-risk commands
  (any arguments), not every high-risk shell command.
- With strict approvals, Enter and Space (in any key combination), a line
  break in typed text and `press_enter` are rated by the control they would
  activate. A hotkey asks when that control cannot be determined; a `type`
  call without a target is refused (`STALE_ELEMENT`). Risk keywords are
  tested against the control's name and automation ID separately as well as
  joined.
- A Yes on the Windows approval dialog given during or within 1.5 seconds of
  the AI's own input counts as No. In the Console, approve buttons ignore
  clicks for 0.8 seconds after a card appears or goes away, and the keyboard
  focus never moves to an approve button.
- An "allow similar" answer that races an emergency stop no longer survives
  the stop.
- `fs_search` skips the server's secret files before opening them, the save
  copy `config.json.tmp` is protected like `config.json`, and the `fs_edit`
  preview is scrubbed. Protected paths are refused through any `\\host\C$\`
  share and through `\\?\` and `\\.\` names that are not a drive or `UNC\`.
- Refusals name the program instead of the title of a sensitive window;
  `target_window` and `wait` no longer match hidden titles; a sensitive Chrome
  tab is listed without its title and cannot be read with
  `browser_dom_snapshot`; `window_control` also checks the top-level and owner
  window and refuses a handle it cannot describe.
- Error messages and the `status` result are scrubbed, `status` is wrapped as
  untrusted content, and every spelling of the untrusted-content tags is
  neutralized.
- `browser_scrape` refuses host names that resolve to a loopback address when
  it connects, and `browser_navigate` rates a name that resolves to a loopback
  address like a loopback address.
- Screenshots mask sensitive windows where they were before and after the
  capture.
- Document readers check file sizes, zip containers, the nesting depth of
  Word XML, the used area of `.xlsx`, `.xlsm` and `.xlsb` sheets and the size
  of a CSV record before or while they parse, and `browser_scrape` reads at
  most 8 MiB of a body. A PDF of up to 256 MiB is still loaded whole by the PDF
  library, and `.xls` and `.ods` workbooks are parsed in full.
- No dependency has an open RustSec advisory: `cargo deny check` passes for
  advisories, licenses, bans and sources with no ignore entry.

### Fixed

- The tunnel no longer blocks the HTTP server and setup page while the
  certificate is being issued.
- The sidecar reports the real Funnel URL instead of a documentation link.
- Same-process foreground windows, stale Set-of-Mark observations,
  `PrintWindow` offsets on DWM-composed windows, UI Automation cancellation,
  drag aborts and double invocation of UI Automation actions.
- Focus is restored to the target window when the browser running the AI client
  takes focus.
- Popups and dropdowns of the target process are included in screenshots.
- Redaction of Chinese, Japanese and Korean text next to ID numbers.
- Shutdown now stops the tunnel sidecar and all shell sessions.
- A custom `--config` file without `data_dir` or `policy_path` now keeps its data
  next to the config file instead of in `%LOCALAPPDATA%\DeskUse`.
- A PDF with deeply nested objects no longer crashes the server when it is read
  (fixed by the `lopdf` upgrade).
- Console: a pending approval is shown as "AI in control"; the stop, pause and
  resume buttons are never disabled; the pairing code is hidden, with a
  warning, when pairing or authentication is switched off in `config.json`,
  and the connection steps no longer ask for it then; one confirmation of
  "Switch Tailscale account" sends exactly one request.
- The Console and the startup banner name the emergency-stop hotkey only when
  Windows registered it, and say so when it is not active or the server runs
  with `--no-guards`. `/api/local/status` reports `guards_enabled` and
  `hotkey_registered` for this.
- Four Console and consent texts that no longer matched the server: what ends
  an "allow similar" grant, where the pairing code is shown (the tray menu
  copies it and never displays it), when password fields are masked, and what
  start at sign-in registers.

[Unreleased]: https://github.com/huuufu/deskuse/compare/v2.2.0...HEAD
[2.2.0]: https://github.com/huuufu/deskuse/compare/v2.1.1...v2.2.0
[2.1.1]: https://github.com/huuufu/deskuse/compare/v2.1.0...v2.1.1
[2.1.0]: https://github.com/huuufu/deskuse/compare/v2.0.0...v2.1.0
[2.0.0]: https://github.com/huuufu/deskuse/releases/tag/v2.0.0
