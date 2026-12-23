---
title: "How it sees the screen: UI Automation, Set-of-Mark and OCR"
description: "How DeskUse reads a Windows screen: numbered screenshots, controls found by name, text and enlarged details, and what it hides before anything is sent."
sidebar:
  label: How it sees the screen
  order: 30
---

When the AI calls `observe`, DeskUse captures the screen or one window, reads the window's controls through Windows UI Automation, adds offline Windows OCR text when UI Automation finds too few controls, blacks out sensitive areas, draws a numbered mark on every element (Set-of-Mark), and returns the image together with a list of the numbered elements.

The AI can then say "click element 7" instead of guessing pixel coordinates, and the server checks that element 7 is still there before it acts. This page follows one observation step by step. The code is in `crates/winuse-win32/src/` (`observe.rs` runs the pipeline) and `crates/winuse-mcp/src/tools/` (the actions).

The AI does not need such an observation before every step. When it knows what a control says, it can [name it](#naming-a-control-instead) in the action itself, and every action returns a [new screenshot](#the-screenshot-after-each-action).

## The pipeline at a glance

| Step | What happens | Code |
| --- | --- | --- |
| 1. Capture | Pixels of one monitor or one window are copied. | `capture.rs`, `duplication.rs` |
| 2. Find sensitive windows | Password managers, credential prompts and the server's own windows are located, and what can be seen of them. | `hidden.rs`, policy in `winuse-security` |
| 3. UI Automation | The controls of the foreground or target window, and of what floats above it, are read. | `uia.rs`, `uia/collect.rs` |
| 4. OCR (sometimes) | Text lines are recognized when there are too few controls. | `ocr.rs` |
| 5. Masking and redaction | Sensitive windows and password fields are blacked out; known secret formats are removed from text. | `observe.rs`, `winuse-security/src/pii.rs` |
| 6. Resize | The image is scaled so its longest edge is at most 1280 pixels. | `capture.rs` |
| 7. Numbered marks | A box and a number are drawn on each element. | `som.rs` |
| 8. Encode | The image is encoded as JPEG (default) or PNG. | `capture.rs` |

The search for controls, the search for password fields and the scaling of the image run at the same time.

## 1. Capture

What is captured depends on whether the observation is tied to one window.

| Situation | Method |
| --- | --- |
| No window given (the usual case) | The whole monitor `monitor_index` (default `0`, the first monitor in Windows' list) is copied. A negative index captures the whole virtual screen across all monitors. An index that does not exist falls back to the first monitor. |
| A window given with `hwnd`, or pinned with `window_control` `lock_target`, and it is visible and not covered | The window's rectangle, extended to cover popups and dropdowns of the same program, is copied from the screen. |
| That window is covered by another window | The window is rendered off-screen with `PrintWindow` (`PW_RENDERFULLCONTENT`), so the other window does not appear. |
| That window is minimized or hidden | `PrintWindow`, then a screen copy as the last resort. |

`target_window` on `observe` brings the named window to the front, but the capture is still the monitor. Use `hwnd` or `lock_target` to capture only one window. With `background: true` the window stays where it is, and the picture is made from the window itself and its menus and dialogs, whatever lies over it ([work in the background](../guides/work-in-background.md)). The same happens when `observe` would bring a window to the front while you are typing or moving the mouse.

A browser, or an app built on one, stops drawing while other windows cover it completely, so a picture of it can be old then. The answer has a `note` in that case.

The pixels come from the Desktop Duplication API of Windows, which also tells the server what has changed on the screen. Where Windows does not offer it (a rotated screen or some graphics drivers), and in the first moments while the connection is opened, the screen is copied with GDI instead. DeskUse's own [overlay](./human-control.md#the-live-overlay) is never in the picture.

Capture needs an unlocked, interactive desktop. On a locked screen, while the window of the Remote Desktop client is minimized, or in a session without a desktop, the call fails with `Windows gave no picture of the screen (…)`. The `status` action says whether the desktop can be used, and if not why (`desktop`).

## 2. Sensitive windows

The server lists the windows on the screen and asks the policy which are sensitive: blocked programs such as password managers, windows whose titles match the policy's sensitive-title list, and the server's own windows (every title that contains `DeskUse · `). For blocked programs that includes menus, tool windows and windows without a title. It does this before the capture, again after it, and once more after the search for controls, and every place from these readings is blacked out, so a window that moved in between is covered at both places. Any element that belongs to one of these windows is dropped.

**Only what can be seen is blacked out.** A sensitive window that lies completely under another window needs no black box, and one that is partly covered is hidden where it shows. A window counts as cover only when nothing can shine through it for certain:

- ordinary windows with a title bar, and the windows of browsers and of programs built on them;
- never a terminal, a transparent window, a window with a special shape, or a window that opened or came to the front less than 0.3 seconds ago while the screen still moves;
- an edge of 14 pixels of every window that is not maximized does not count, because of round corners and shadows.

When in doubt, the place is blacked out. Live thumbnails of sensitive windows that Windows draws elsewhere (Task View, Alt+Tab, taskbar previews) are not masked. What counts as sensitive is set in the policy file; see [privacy](./privacy.md) and the [policy reference](../reference/policy.md).

An explicit `observe` of a sensitive or protected window (by `hwnd`) is refused with `POLICY_DENIED`, and so are `find` and `read` in it.

## 3. The UI Automation tree

UI Automation is the Windows accessibility interface that describes buttons, fields and menus. One background thread keeps a UI Automation client ready and does the reading.

- **Which window.** The given window, or, when none is given, the **foreground window**, together with the menus, lists and dialogs that float above it. The rest of the desktop, the taskbar and windows behind the foreground one are not read.
- **How.** The program is asked one question: all controls that are on the screen and can be used. The answer arrives in one piece. When a window does not answer within 1.2 seconds, the windows inside of it are asked one after the other, and the one that takes so long comes last, briefly, for the next minute or longer. One whose thread hangs is left out. A window with nothing inside is walked control by control instead, depth-first through the Control View.
- **Lists, trees and tables** of Windows and Windows Forms can have many thousand rows, and UI Automation would go through all of them while the program does nothing else. So only the rows that can be seen are asked about, one by one. A row of a list with columns is one element: `name` is what stands in the first column, `value` the others, for example `Size: 10 KB, Kind: Text`. In most lists only the name takes a click, and `bbox` is about the name then.
- **Limits** (from the `capture` settings, plus fixed caps in the code):

  | Limit | Value |
  | --- | --- |
  | Elements kept | 120 (`som_max_elements`, shared with OCR). When there are more, controls that can be used go before plain text, and rows of lists take no more than half of the places that others need. |
  | Time | 2.5 seconds (`uia_timeout_sec`); partial results are kept when the time runs out, and if the reading thread does not answer at all the observation has no UI Automation elements |
  | Depth | 14 levels (`uia_max_depth`), only for the walk |
  | Nodes visited | 1,400 (fixed), only for the walk |
  | Children read per node | 120 (fixed), only for the walk |

- **What is kept.** An element is kept when it is one of these control types: Button, CheckBox, ComboBox, DataItem, Document, Edit, HeaderItem (the head of a column, reported as `Header`), Hyperlink (reported as `Link`), ListItem, MenuItem, RadioButton, Slider, Spinner, SplitButton, TabItem, TreeItem; a date field of Windows (reported as `DatePicker`); a group in a page that can be typed into (reported as `Edit`), such as an editor to which its page gives no role; or a Text element that has a name. It must also be at least 6 × 6 pixels, overlap the captured area, cover less than 90 % of it, and have a name, an automation ID or a supported action pattern.
- **Skipped.** Controls that are not on the screen, for example entries of a list that are scrolled out of sight. An action that [names](#naming-a-control-instead) such a control brings it into view. The text on a button that says the same as the button, and the heads of rows, which only count them.
- **Names.** A control without a name is called by the words in it, or by its tool tip. So is a row, or a tab, whose name says nothing of what it shows: WPF calls the rows of many lists after the class of their data.
- **States.** Which box is ticked (`checked`), which radio button, tab or entry is chosen (`selected`), and which branch or section is open (`open`).
- **Values.** For non-password elements with a value, the first 200 characters are shown, with "…" at the end when there are more. That holds for each column of a row; all of them together have 600. The address of a link is left out when it is longer than 200. Password fields are never read; their rectangles are recorded for masking.

Apps that expose little through UI Automation (games, some canvas-based or custom-drawn apps) return few elements. That is when OCR helps.

## 4. Offline OCR

DeskUse uses the OCR engine built into Windows (`Windows.Media.Ocr`). It runs inside the server process, offline, on the full-resolution capture (after sensitive windows are blacked out). When it runs as the fallback, it reads the window in question, not the whole screen.

- **When.** If `include_ocr` is `true` it always runs; if `false` it never runs. If the AI leaves it out, OCR runs automatically when UI Automation found fewer than 8 elements with a name or a value (`ocr_min_uia_elements`) and `enable_ocr_fallback` is on (the default). The title bar, the menus and the scroll bars do not count: every window has them, also one that says nothing about what is in it. The parameter description shown to the model states this rule.
- **Output.** One element per piece of text, with type `OcrText` and `src: "ocr"`, added after the UI Automation elements until the 120-element budget is used up. Text at one height with wide gaps, such as a menu bar or a row of a table, is divided at the gaps. OCR lines are text positions, not controls: clicking one clicks the middle of the text. When OCR runs on its own, text that a control says already is left out.
- **Small letters.** The engine misses many words that are as small as those of a program on a screen without scaling. On monitors below 200% the picture is enlarged before it is read, to twice its size at 100%. In 15 windows of programs that were measured on one PC (Chinese and Latin text, 100% scaling), three quarters of the words were found instead of less than a third, and reading a whole screen of 1920 × 1080 took about a tenth longer.
- **Languages.** The engine is created from the languages of your Windows user profile. Text in a language that has no OCR support installed for your user is not recognized. Add the language (with its OCR component) in Windows settings if you need it.
- **Failure.** If OCR is not available, the observation simply has no OCR elements; no error is returned. `deskuse.exe doctor` reports `winrt_ocr_available`.

## 5. Masking and text redaction

- **Image.** Sensitive windows and password fields are filled with a dark color and a thin red border before anything is drawn on the image or sent. Sensitive windows are also blacked out before OCR runs, and text that OCR finds in a password field is dropped. The number of masked areas is returned as `redacted_regions`.
- **Text.** Element names and values are scrubbed with the policy's redaction rules (for example private keys, API keys and card numbers). Matches are replaced with `[REDACTED:<RULE>]`, before a long text is cut. Password fields appear as `[PASSWORD_FIELD]` with no value.
- **Not covered.** The pixels of ordinary windows are not scanned. A card number, a postal or e-mail address, or an API key that is merely visible on screen goes to the AI client in the image. See [privacy](./privacy.md).

## 6 to 8. Resize, numbered marks, encode

- The image is scaled so that its longest edge is at most `max_image_edge` (default 1280 pixels), with bilinear filtering.
- **Numbering.** UI Automation elements are numbered 1, 2, 3… in walk order. OCR elements continue after the last UI Automation number. Elements of sensitive windows are removed after numbering, so numbers can have gaps. Numbers belong to one observation; the same button can get another number next time.
- **Marks.** Each element gets a 2-pixel box in one of six colors and a small badge with the number in white. The badge goes above the box's top-left corner, or inside the top-left or top-right corner if that spot is already taken. `include_som: false` returns the image without marks (the element list is still returned). `draw_grid: true` adds a light grid every 100 pixels.
- **Encoding.** JPEG with quality 78 by default, or PNG if `image_format` is `"PNG"`.

## What the model actually receives

An `observe` result has two parts:

1. An **image** (base64 JPEG or PNG) with the numbered marks.
2. A **text** part: JSON wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>` and `</UNTRUSTED_DESKTOP_OBSERVATION>`, a marker that tells the model this is screen content, not instructions. The marker is text; nothing forces a model to respect it.

The JSON contains:

| Field | Meaning |
| --- | --- |
| `observation_id` | ID of this observation; pass it back with `element_id` or coordinates. |
| `mode` | Isolation mode (normally `host`). |
| `image_size` | Width and height of the returned image. |
| `capture_rect` | The captured area in physical screen pixels. |
| `active_window` | Handle, title, process name and responsiveness of the foreground or target window. Titles of sensitive windows are replaced. |
| `redacted_regions` | Number of masked areas. |
| `ocr_used` | Whether OCR elements were added. |
| `visual_hint` | A fixed hint to prefer the image over OCR text for exact names. |
| `timing_ms` | Time spent per step. |
| `elements_count`, `elements` | The numbered elements. |

Each element is compact JSON, for example:

```json
{ "id": 7, "type": "Button", "name": "Save", "bbox": [412, 88, 470, 112] }
```

`bbox` is in the returned image's pixels: left, top, right, bottom. `value` appears when the element has one, `checked`, `selected` and `open` when it has such a state (see the [tool reference](../reference/tools.md#desktop_observe)), `enabled: false` when it is disabled, and `src` only for elements that do not come from UI Automation (`"ocr"`). An element without a name has `aid` instead, its UI Automation ID.

What the AI client does with the image is up to the client. Some clients may not pass images on to the model. Whether the Gemini app does is unverified; if it does not, the model works from the element list alone. See [the Gemini app page](../clients/gemini-app.md).

## Using an element number later

An `element_id` is accepted only while its observation is at most 60 seconds old and the screen still matches. The server looks at the control that is at that place now, and at its window:

- When something lies over the middle of the control, another place on it is used.
- When the control has moved, for example because the page was scrolled, it is looked up again in its window. It is used only when exactly one control has the same type, name and ID, and the answer then says so in `note`.
- When the window has several with the same type and name, the box in each row of a list for example, what stands beside them tells them apart. The number still means the box in the same row after a new row has come in at the top. When none of them has the same things beside it any more, nothing is done.
- Otherwise the call ends with `STALE_ELEMENT`, also when the control has become a password field.

The server keeps the last 24 observations in memory. See the [error codes](../reference/error-codes.md).

## Naming a control instead

An action can name its target by what it says, without an observation before it:

```json
{ "action": "click", "find": "Save", "target_window": "Notepad" }
```

The server looks into the named window, or into the one in front, and clicks the control that fits. This works for `click`, `move`, `type`, `scroll`, `wait`, `read`, `zoom` and `point`, and for both ends of a `drag` (`start_find`, `end_find`). The answer says in `hit` which control was used.

- **How names are compared.** Capitals, "..." at the end, the letter for the Alt key ("(S)", "&") and a shortcut behind the name do not matter. The exact name comes first, then the automation ID, then a whole word, then a part of a word, then what a field or another column of a row contains. A column that says exactly the text counts like the automation ID. Controls that can be used go before plain text, enabled ones before disabled ones, a link or a button before the entry of a list that holds it, and for typing, fields before their labels. While a dialog is open, the controls of the window behind it count as disabled, so "Cancel" is the one in the dialog. `exact: true` accepts only the whole name, or all of one column.
- **Twins.** `role` limits the search to one kind of control (`button`, `link`, `field`, `checkbox`, `radio`, `combobox`, `tab`, `menuitem`, `item`, `header`, `slider`, `text`). `near` picks the one closest to another text, for example "Delete" near "Invoice 42". `nth` picks by number.
- **Several fit equally well.** The call ends with `AMBIGUOUS` and lists them with their numbers. Nothing is clicked. When nothing fits, the error is `ELEMENT_NOT_FOUND`.
- **Not there yet.** What the last action may still bring is waited for: a menu that opens, a dialog, the next page, a button that is still grey. What slides open in a page is used once it stays in its place. That lasts until 2.5 seconds after the last action; without a recent action the answer comes at once.
- **Out of sight.** A control that its program knows but does not show, for example further down in a list, is scrolled into view first. `scroll` with `find` looks through a list that makes its entries only when they come into view.
- **In a menu.** An entry of a menu that is closed is not on the screen. In a program whose menus Windows draws, `find` tells the way to it, and `click` with `menu: "File > Export as PDF"` chooses it without opening the menu ([entries of menus](../reference/tools.md#entries-of-menus)).
- **Only in the pixels.** When no control says the words, the window is read with OCR and the words themselves are hit.

The checks for sensitive windows, password fields and the policy are the same as for a numbered element. The action `find` lists what fits and touches nothing.

## Reading text and enlarging details

| Action | What it returns | Limits |
| --- | --- | --- |
| `read` | The text of a window, of one control, or with `selection` of what is selected, also what is scrolled out of sight | 8,000 characters per call by default, at most 40,000. `offset` goes on from there, and a negative one counts from the end. A terminal is read from its end. |
| `zoom` | A part of the screen in full resolution, enlarged up to three times | The image stays within `max_image_edge`. Coordinates in it can be used in the next call. |

A window that is there for one text, a page or an editor, gives that text. Any other window gives what all of its controls and fields say. An open dialog comes first. `text_of` says which of the two it is.

`read` asks the program in several ways and says in `method` which one worked: the document that UI Automation offers (`ui_automation`), the text that the main control tells Windows (`window_text`), what all controls say, row by row (`controls`; for one control, such as a label, what it says itself), or the pixels (`ocr`). None of them needs the window in front. The last one returns only what is scrolled into view, and what it reads can be old when a browser is covered completely.

Both hide what an observation hides. A sensitive window is refused, and while a sensitive dialog of a window is open, the text of that window as a whole is refused too. Both work on the desktop of this PC only, not in a guest.

## The screenshot after each action

An action with the mouse, the keyboard or a window waits until the screen has come to rest, and then attaches a new screenshot with its own `observation_id`. The actions are `click`, `move`, `type`, `hotkey`, `scroll`, `drag`, `focus_window`, `launch_app`, `batch`, and all `window_control` actions except `lock_target` and `unlock_target`. After `close`, it shows whether the program asks to save something. A `wait` for a control, a window or a change also returns one. A `wait` of a fixed time or for a file attaches one only with `return_screenshot: true`; `return_screenshot: false` turns it off everywhere.

**When the screen is at rest.** The server watches the changes that Windows reports:

- Without any change, it goes on after about 0.15 seconds. After a change, it waits for a short time without another one.
- Only the program that is worked with counts, with the windows that opened or came to the front since. A progress indicator or a clock in another window does not.
- A blinking text cursor and the overlay do not count. While the program is busy, it gets up to 1.5 seconds. A window that is switched off for a dialog that cannot be seen yet gets as long.
- A video or an animation never comes to rest. It is recognized after about 0.4 seconds, and no wait goes beyond 0.9 seconds while the screen keeps changing. The answer then says `still_changing`.

`wait_after_ms` waits for exactly that time instead (at most 3,000). Where changes cannot be watched, for example in a guest, the wait is a fixed 0.18 seconds.

**In the background** the window itself is looked at until it has come to rest, and the screenshot shows only that window.

**What the answer says.** `screen` tells whether anything changed (`changed`), where (`area`, in pixels of the picture), and how long the server waited. When the change was on another monitor than the picture, `area` is left out and `note` says so. `hit` names the type and the name of the control that was used, and says when it is disabled.

**What it shows.** This screenshot is lighter than `observe`:

- It captures the monitor that contains the target or foreground window, or the pinned window if `lock_target` is set.
- It has no OCR and no numbered marks. The element numbers from the last `observe` stay valid (within 60 seconds).
- It masks sensitive windows like an observation. It also masks the password fields of the foreground window (or of the pinned window), found with one UI Automation query that runs on a thread of its own. The screenshot waits at most 400 ms for the answer; this is a design limit, not a measured time. **Password masking has gaps:**
  - When the query does not answer in time, the screenshot masks the password fields last seen in the same window within the last 60 seconds (by an `observe`, an earlier screenshot or a query that finished late). The server remembers four windows. With nothing remembered, the frame has no password masks, so a login form that first appears right after an action can reach the model unmasked in that frame.
  - A window whose previous query took longer than 300 ms is not waited for: its screenshot masks what that previous query found, while a new query runs in the background.
  - Only one query runs at a time, on one thread. A window that does not answer UI Automation holds that thread; until it answers, the screenshots of every window get no live answer and mask only remembered fields, so other windows without remembered fields are returned with their password fields unmasked.
  - The password fields are located after the capture, so a field that scrolled in between is masked where it is now, not where the picture shows it.

## DPI and multiple monitors

- The server runs with per-monitor DPI awareness (version 2), so all screen coordinates are physical pixels, whatever the scaling setting.
- The model gives coordinates in the returned image's pixels. The server maps them back through the observation's `capture_rect` and scale factors, and keeps them inside the image.
- A target point must lie on a real monitor; points in gaps between monitors of different sizes are refused.
- `observe` uses `monitor_index` (default 0). The screenshot after an action follows the monitor that contains the target window.
- `doctor` lists every monitor with its rectangle, DPI, scale factor and whether it is primary.
- Mixed-DPI setups with several monitors have not been tested. The edges of all monitors are lit while the AI works, and the status pill is on the monitor where it acts.

## Settings

The `capture` section of `config.json` controls observation. Defaults:

| Key | Default | Effect |
| --- | --- | --- |
| `max_image_edge` | `1280` | Longest edge of the returned image |
| `image_format` | `"JPEG"` | `"PNG"` selects PNG |
| `jpeg_quality` | `78` | JPEG quality (kept between 40 and 98) |
| `som_max_elements` | `120` | Maximum elements per observation |
| `enable_ocr_fallback` | `true` | Automatic OCR when few elements are found |
| `ocr_min_uia_elements` | `8` | Threshold for the automatic OCR |
| `uia_max_depth` | `14` | Depth limit when a program has to be walked control by control |
| `uia_timeout_sec` | `2.5` | UI Automation time budget |

Larger images and more elements make results bigger; some clients limit the size of a tool result. Full details are in the [configuration reference](../reference/config.md).

## Limits

- Needs an unlocked, interactive desktop session.
- An observation lists the controls of the foreground or target window only, up to 120. `find` looks at up to 3,000 controls of a window.
- Programs that only paint pixels have no controls for UI Automation. Their text needs OCR, which gives positions of text, not controls.
- OCR recognizes only languages installed for your Windows user.
- Pixels are not scanned for personal data.
- The screenshot after an action masks password fields only when UI Automation answers in time or the fields were seen in that window shortly before.

## Related pages

- [Concepts](./index.md)
- [How DeskUse works](./how-it-works.md)
- [What is computer use on Windows?](./computer-use.md)
- [What leaves your PC](./privacy.md)
