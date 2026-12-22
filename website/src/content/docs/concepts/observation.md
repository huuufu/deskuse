---
title: "How it sees the screen: UI Automation, Set-of-Mark and OCR"
description: "How DeskUse turns a Windows screen into a screenshot with numbered elements using UI Automation, with offline Windows OCR as a fallback."
sidebar:
  label: How it sees the screen
  order: 30
---

When the AI calls `observe`, DeskUse captures the screen or one window, reads the window's controls through Windows UI Automation, adds offline Windows OCR text when UI Automation finds too few controls, blacks out sensitive areas, draws a numbered mark on every element (Set-of-Mark), and returns the image together with a list of the numbered elements.

The AI can then say "click element 7" instead of guessing pixel coordinates, and the server checks that element 7 is still there before it acts. This page follows one observation step by step. The code is in `crates/winuse-win32/src/` (`observe.rs` runs the pipeline) and the `desktop_observe` branch of `crates/winuse-mcp/src/tools.rs`.

## The pipeline at a glance

| Step | What happens | Code |
| --- | --- | --- |
| 1. Capture | Pixels of one monitor or one window are copied. | `capture.rs` |
| 2. Find sensitive windows | Password managers, credential prompts and the server's own windows are located. | `observe.rs`, policy in `winuse-security` |
| 3. UI Automation | The foreground or target window's controls are read. | `uia.rs` |
| 4. OCR (sometimes) | Text lines are recognized when there are too few controls. | `ocr.rs` |
| 5. Masking and redaction | Sensitive windows and password fields are blacked out; known secret formats are removed from text. | `observe.rs`, `winuse-security/src/pii.rs` |
| 6. Resize | The image is scaled so its longest edge is at most 1280 pixels. | `capture.rs` |
| 7. Numbered marks | A box and a number are drawn on each element. | `som.rs` |
| 8. Encode | The image is encoded as JPEG (default) or PNG. | `capture.rs` |

## 1. Capture

What is captured depends on whether the observation is tied to one window.

| Situation | Method |
| --- | --- |
| No window given (the usual case) | The whole monitor `monitor_index` (default `0`, the first monitor in Windows' list) is copied with GDI `BitBlt`. A negative index captures the whole virtual screen across all monitors. An index that does not exist falls back to the first monitor. |
| A window given with `hwnd`, or pinned with `window_control` `lock_target`, and it is visible and not covered | The window's rectangle, extended to cover popups and dropdowns of the same program, is copied from the screen. |
| That window is covered by another window | The window is rendered off-screen with `PrintWindow` (`PW_RENDERFULLCONTENT`), so the other window does not appear. |
| That window is minimized or hidden | `PrintWindow`, then a screen copy as the last resort. |

`target_window` on `observe` brings the named window to the front, but the capture is still the monitor. Use `hwnd` or `lock_target` to capture only one window.

Capture needs an unlocked, interactive desktop. On a locked screen, a disconnected remote session or a session without a desktop, the call fails with `BitBlt/GetDIBits captured 0 scanlines (screen locked or non-interactive session)`.

## 2. Sensitive windows

The server lists all top-level windows and asks the policy which are sensitive: blocked programs such as password managers, windows whose titles match the policy's sensitive-title list, and the server's own windows (every title that contains `DeskUse · `). It does this before the capture, again after it, and once more after the UI Automation walk, and every rectangle from these readings is blacked out in the raw capture before OCR runs, so a window that moved in between is covered at both places. Any element that belongs to one of these windows is dropped. Live thumbnails of such windows that Windows draws elsewhere (Task View, Alt+Tab, taskbar previews) are not masked. What counts as sensitive is set in the policy file; see [privacy](./privacy.md) and the [policy reference](../reference/policy.md).

An explicit `observe` of a sensitive or protected window (by `hwnd`) is refused with `POLICY_DENIED`.

## 3. The UI Automation tree

UI Automation is the Windows accessibility interface that describes buttons, fields and menus. One background thread keeps a UI Automation client ready and does all the reading.

- **Which window.** The walk starts at the given window, or, when none is given, at the **foreground window**. It does not read the whole desktop, the taskbar or windows behind the foreground one.
- **How.** Depth-first through the Control View, in the order UI Automation reports children.
- **Limits** (from the `capture` settings, plus fixed caps in the code):

  | Limit | Value |
  | --- | --- |
  | Depth | 14 levels (`uia_max_depth`) |
  | Elements kept | 120 (`som_max_elements`, shared with OCR) |
  | Time | 2.5 seconds (`uia_timeout_sec`); partial results are kept when the time runs out, and if the reading thread does not answer at all the observation has no UI Automation elements |
  | Nodes visited | 1,400 (fixed) |
  | Children read per node | 120 (fixed) |

- **What is kept.** An element is kept when it is one of these control types: Button, CheckBox, ComboBox, DataItem, Document, Edit, Hyperlink (reported as `Link`), ListItem, MenuItem, RadioButton, Slider, SplitButton, TabItem, TreeItem; or a Text element that has a name. It must also be at least 6 × 6 pixels, overlap the captured area, cover less than 90 % of it, and have a name, an automation ID or a supported action pattern.
- **Skipped.** Elements marked off-screen and everything below them.
- **Values.** For non-password elements with a value pattern, values up to 200 bytes are read. Password fields are never read; their rectangles are recorded for masking.
- **Patterns.** The element lists which actions UI Automation offers: `Invoke`, `Toggle`, `Select`, `Value`, `Scroll`. The server uses them later to click or type without moving your mouse (see [how it works](./how-it-works.md)).

Apps that expose little through UI Automation (games, some canvas-based or custom-drawn apps) return few elements. That is when OCR helps.

## 4. Offline OCR

DeskUse uses the OCR engine built into Windows (`Windows.Media.Ocr`). It runs inside the server process, offline, on the full-resolution capture (after sensitive windows are blacked out).

- **When.** If `include_ocr` is `true` it always runs; if `false` it never runs. If the AI leaves it out, OCR runs automatically when UI Automation found fewer than 8 elements (`ocr_min_uia_elements`) and `enable_ocr_fallback` is on (the default). The parameter description shown to the model states this rule.
- **Output.** One element per recognized line of text, with type `OcrText` and `src: "ocr"`, added after the UI Automation elements until the 120-element budget is used up. OCR lines are text positions, not controls: clicking one clicks the middle of the text.
- **Languages.** The engine is created from the languages of your Windows user profile. Text in a language that has no OCR support installed for your user is not recognized. Add the language (with its OCR component) in Windows settings if you need it.
- **Failure.** If OCR is not available, the observation simply has no OCR elements; no error is returned. `deskuse.exe doctor` reports `winrt_ocr_available`.

## 5. Masking and text redaction

- **Image.** The rectangles of sensitive windows and of password fields are filled with a dark color and a thin red border before the image is scaled. The number of masked areas is returned as `redacted_regions`.
- **Text.** Element names and values are scrubbed with the policy's redaction rules (for example private keys, API keys and card numbers). Matches are replaced with `[REDACTED:<RULE>]`. Password fields appear as `[PASSWORD_FIELD]` with no value.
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

`bbox` is in the returned image's pixels: left, top, right, bottom. `value` appears when the element has one, `enabled: false` when it is disabled, and `src` only for elements that do not come from UI Automation (`"ocr"`). An element without a name has `aid` instead, its UI Automation ID.

What the AI client does with the image is up to the client. Some clients may not pass images on to the model. Whether the Gemini app does is unverified; if it does not, the model works from the element list alone. See [the Gemini app page](../clients/gemini-app.md).

## Using an element number later

An `element_id` is accepted only while its observation is at most 60 seconds old and the screen still matches: the server checks the window at that point, probes the live UI Automation element, and refuses with `STALE_ELEMENT` if the element's name changed or it became a password field. The server keeps the last 24 observations in memory. See the [error codes](../reference/error-codes.md).

## The screenshot after each action

GUI actions (`click`, `type`, `hotkey`, `scroll`, `drag`, `focus_window`, `batch`, and the `window_control` actions `focus`, `maximize`, `restore` and `move_resize`) wait `wait_after_ms` (default 180 ms) and then attach a new screenshot with its own `observation_id`. `launch_app`, `wait` and the `window_control` actions `minimize` and `close` attach one only with `return_screenshot: true`. This screenshot is lighter than `observe`:

- It captures the monitor that contains the target or foreground window, or the pinned window if `lock_target` is set.
- It masks sensitive windows, read before and after the capture (both places of a window that moved). It also masks the password fields of the foreground window (or of the pinned window), found with one UI Automation query that runs on a thread of its own instead of a walk of the tree. The screenshot waits at most 400 ms for the answer; this is a design limit, not a measured time. **Password masking has gaps:**
  - When the query does not answer in time, the screenshot masks the password fields last seen in the same window within the last 60 seconds (by an `observe`, an earlier screenshot or a query that finished late). The server remembers one window at a time. With nothing remembered, the frame has no password masks, so a login form that first appears right after an action can reach the model unmasked in that frame.
  - A window whose previous query took longer than 300 ms is not waited for: its screenshot masks what that previous query found, while a new query runs in the background.
  - Only one query runs at a time, on one thread. A window that does not answer UI Automation holds that thread; until it answers, the screenshots of every window get no live answer and mask only remembered fields, so other windows without remembered fields are returned with their password fields unmasked.
  - The password fields are located after the capture, so a field that scrolled in between is masked where it is now, not where the picture shows it.
- It has no OCR and no numbered marks. The element numbers from the last `observe` stay valid (within 60 seconds).

`return_screenshot: false` turns it off.

## DPI and multiple monitors

- The server runs with per-monitor DPI awareness (version 2), so all screen coordinates are physical pixels, whatever the scaling setting.
- The model gives coordinates in the returned image's pixels. The server maps them back through the observation's `capture_rect` and scale factors, and keeps them inside the image.
- A target point must lie on a real monitor; points in gaps between monitors of different sizes are refused.
- `observe` uses `monitor_index` (default 0). The screenshot after an action follows the monitor that contains the target window.
- `doctor` lists every monitor with its rectangle, DPI, scale factor and whether it is primary.
- Mixed-DPI setups with several monitors have not been tested. The amber border that shows while the AI acts appears on the primary monitor only.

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
| `uia_max_depth` | `14` | UI Automation depth limit |
| `uia_timeout_sec` | `2.5` | UI Automation time budget |

Larger images and more elements make results bigger; some clients limit the size of a tool result. Full details are in the [configuration reference](../reference/config.md).

## Limits

- Needs an unlocked, interactive desktop session.
- UI Automation reads the foreground or target window only, up to 120 elements.
- Apps without UI Automation support give OCR text lines, not controls.
- OCR recognizes only languages installed for your Windows user.
- Pixels are not scanned for personal data.
- The screenshot after an action masks password fields only when UI Automation answers in time or the fields were seen in that window shortly before.

## Related pages

- [Concepts](./index.md)
- [How DeskUse works](./how-it-works.md)
- [What is computer use on Windows?](./computer-use.md)
- [What leaves your PC](./privacy.md)
