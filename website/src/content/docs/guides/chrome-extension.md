---
title: "Use your own Chrome in the background with the DeskUse extension"
description: "Install the DeskUse browser extension so the AI can open, read and operate tabs of your signed-in Chrome in the background, without moving your mouse or taking the keyboard."
sidebar:
  label: Chrome (extension)
  order: 49
---

With the DeskUse extension, the AI works in your everyday Chrome profile, signed in to your sites, but only in tabs of a tab group named **DeskUse**. It works there in the background: your mouse pointer does not move, the keyboard stays with the window you are using, and the DeskUse tabs do not come to the front. When you look at one of these tabs, the page [shows what the AI is doing](#what-you-see-in-the-page).

This is different from [Chrome through the debugging port](./chrome-cdp.md), which needs a separate Chrome profile and cannot click or type.

The extension and the `chrome-install` command need DeskUse 2.1.0 or later. From 2.1.1 on, the extension shows its texts in the language of Chrome's interface when that is English, Simplified or Traditional Chinese, Japanese, Korean, Spanish, Brazilian Portuguese or German, and in English otherwise.

:::caution[Your signed-in sites]
Every AI client connected to DeskUse can act on the sites your Chrome profile is signed in to, in the DeskUse tabs. That includes clients that connect from outside the PC through a tunnel. The tools are off until you install the extension, and the safeguards below apply, but read them before you turn this on.
:::

## Install

1. Run, once, from the folder that holds `deskuse.exe`:

   ```powershell
   .\deskuse.exe chrome-install
   ```

   It writes the extension to `%LOCALAPPDATA%\DeskUse\chrome-extension`, registers `deskuse.exe` as the extension's native messaging host for Chrome, Edge and Chromium (current user only, no admin rights), and sets `system_tools.enable_chrome_extension` to `true` in `config.json`.
2. In Chrome, open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked** and choose the folder that `chrome-install` printed.
3. Restart DeskUse and the AI clients that start it, so that they list the new tools.

Check the connection with `.\deskuse.exe chrome-status`.

The extension is not in the Chrome Web Store yet. From 2.1.1 on, `chrome-install` also lets the store copy connect (its ID is `hdkfnkgnognedhpofckdaohhoibondph`), so once it is listed, installing it from the store should replace step 2; that is not tested yet, as no store copy is installed anywhere. Use only one of the two copies: both at once were not tested either.

If you move `deskuse.exe` or install a new version, run `chrome-install` again from the new place. When the extension is running, it reloads itself with the new files; otherwise click its reload button in `chrome://extensions`. Two checks make this step necessary:

- The bridge serves only the copy of `deskuse.exe` that ran `chrome-install`. A DeskUse server started from another copy gets an error that names both files and tells you to run `chrome-install` from the copy that should serve. If you rename the running file to make room for a new one, the servers that still run from it go on using the bridge, as long as it stays in the folder under a name that begins with `deskuse`.
- A server refuses an extension that is older than itself, because such an extension lacks checks the server relies on. The error asks for `chrome-install` to be run again.

The AI cannot run `chrome-install`, `chrome-uninstall` or `chrome-status` through the shell or launch tools; setting up the extension is yours to do.

## Uninstall

```powershell
.\deskuse.exe chrome-uninstall
```

It removes the native messaging host registration and the extension folder, and sets `system_tools.enable_chrome_extension` back to `false`. Then remove "DeskUse Browser Bridge" in `chrome://extensions`, and restart DeskUse and the AI clients that start it.

## What the AI can do

| Action | What it does |
| --- | --- |
| `chrome_tabs` | List the tabs of the DeskUse group. |
| `chrome_open` | Open a tab in the group, in the background, and wait for it to load. With `wait` set to `interactive` it returns when the page can be read and used, while pictures and frames still load. |
| `chrome_navigate` | Load a URL, or go back, forward or reload. `wait` works as for `chrome_open`. |
| `chrome_close` | Close a DeskUse tab. |
| `chrome_screenshot` | Screenshot of the tab's visible area. Password fields are blacked out, and so are embedded frames that show a refused page or that DeskUse could not look into; the result says what is hidden. |
| `chrome_read_page` | The page as a list of elements with references such as `[e12] button "Send"`. |
| `chrome_find` | Elements whose label, text or placeholder contains given words. |
| `chrome_get_text` | The main text of the page. |
| `chrome_click` | Click an element (reference) or a point of the screenshot. The answer names what covers the element, if something does. |
| `chrome_type`, `chrome_key` | Type text, press keys and shortcuts. A password field gets neither; while one has the focus, only Tab, Shift+Tab and Escape are pressed. |
| `chrome_scroll` | Scroll the page or an element. The answer says whether anything moved. |
| `chrome_form_input` | Set an input, a select or a checkbox. |
| `chrome_upload` | Choose local files for a file input, without a file dialog. Offered only while the file tools are on (`system_tools.enable_filesystem`). |
| `chrome_javascript` | Run JavaScript in the page and return the result. Off unless you turn it on; see [JavaScript is off by default](#javascript-is-off-by-default). |
| `chrome_console`, `chrome_network` | Console messages and network requests, recorded from the first call on. |
| `chrome_dialog` | Answer an alert, confirm, prompt or "leave page?" dialog of the page (OK is rated like a click on a button with the dialog's text). |

Clicks and keys reach the page as real input through Chrome's debugger. While the debugger is attached, Chrome shows the bar "DeskUse Browser Bridge started debugging this browser". DeskUse detaches 20 seconds after its last action, and the bar goes away.

A click goes to the element DeskUse checked, where that element is at that moment, and so do text and keys. If the page has put another element in its place, or given it another text, nothing is pressed and the AI is told to look again. A button that only shows more text when the mouse arrives, such as its shortcut, is rated once more with that text. When Enter or Space is to be pressed several times, DeskUse stops as soon as another element has the focus.

When a page opens a dialog while text is being typed, the rest of that call (for example the Enter after the text) is dropped, and the result reports the dialog. A tab that a page opens is named in the answer to the click that opened it, or, if it takes longer, in the next answer about the same tab.

With `return_screenshot`, a click, text or a key waits before the picture is taken: until the page has stopped changing, at most 0.4 seconds, or until the page it leads to can be read, at most 3 seconds.

### Several steps in one call

After one `chrome_read_page`, the AI can fill in a whole form with a single [`batch`](../reference/tools.md#batch):

```json
{
  "action": "batch",
  "tab_id": "1042",
  "steps": [
    { "action": "chrome_form_input", "ref": "e4", "value": "Ada" },
    { "action": "chrome_form_input", "ref": "e7", "value": "Osaka" },
    { "action": "chrome_click", "ref": "e12" }
  ]
}
```

- **Which actions can be steps:** those that do something in a page: `chrome_navigate`, `chrome_click`, `chrome_type`, `chrome_key`, `chrome_scroll`, `chrome_form_input`, `chrome_upload` and `chrome_dialog`. Reading a page is a call of its own, because the answer of a batch keeps only 500 characters of each step.
- **`tab_id`** next to `steps` counts for all of them. A step can name another tab.
- **The answer** says what each step did and ends with a picture of the page.
- **When a step fails,** the batch stops there, unless the step says `"on_fail": "continue"`. Every step is checked and rated like a single call, so with strict approvals a "Send" button still asks.

## What you see in the page

While DeskUse works in a tab that is in front, the page shows it, much like the overlay that DeskUse draws over the desktop. This needs version 0.4.0 of the extension; `chrome://extensions` shows the version under **Details**.

![A web shop's order page with a lit amber edge, an orange pointer on the button "Continue to payment", and at the top a dark pill that says what is clicked, with a Stop button](../../../assets/docs/guides/chrome-page.png "frame-ai")

*DeskUse clicks a button. Only you see the light, the pointer and the pill: they are not in the screenshots that the AI gets.*

- **Light along the edges.** DeskUse is working in this tab. The light is weaker while it has only read or looked, and a few seconds after its last action.
- **A pointer of its own.** It flies to where DeskUse acts and says "Controlling the pointer"; while DeskUse types, "Typing"; for a shortcut, the keys. A ring marks a click (two rings: the right button), arrows show which way the wheel turns, and a frame marks the button or the field. It is a picture in the page: your own mouse pointer stays where it is.
- **A pill** at the top, or at the bottom when DeskUse needs that place. It says what is going on, with the name that the button or field has on the page, never with the text that is typed. Its **Stop** button is described below.

Clicks go through all of this, except on Stop. It goes away when DeskUse lets go of the tab, 20 seconds after its last action (12 seconds after it has only read the page), and at once when you stop DeskUse or drag the tab out of the group. A tab behind another one shows nothing, and gets the picture when you bring it to the front.

If animation effects are off in Windows (**Settings > Accessibility > Visual effects**), nothing flies or grows. Windows also turns them off in many remote desktop sessions.

## Stay in control

- **Only the DeskUse group.** Drag a tab into the group to let the AI use it; drag it out to take it back: DeskUse lets go of it at once, also in the middle of an action. A tab that a DeskUse tab opens (a link with `target=_blank`) joins the group and is put behind your tab again.
- **Stop.** Click **Stop** in the page or in the extension's popup, or **Cancel** on Chrome's debugging bar. Nothing is done in Chrome until you press **Resume** in the popup. There is no Resume in the page, so that no web page can press it. DeskUse's own clicks never land on Stop: the pill moves out of the way first. DeskUse's emergency stop, **Pause AI** and turning on **Look, but do not touch** also stop the Chrome actions and detach the debugger. Each of these also ends an action that is already running.
- **The popup.** Click the DeskUse icon in Chrome's toolbar (pin it with the puzzle-piece button) to see whether DeskUse is ready, working or stopped, which tabs it has and when it last did something. A click on a tab in the list goes there. The icon carries an amber "AI" while DeskUse works, a red square after a stop, and "!" when it is not connected.
- **Pages the AI may not use.** DeskUse's own console and sign-in pages, banking, payment and crypto-exchange sites (`system_tools.chrome_blocked_sites` in `config.json`: `paypal.com` covers that host and its subdomains, `*bank*` any host that contains "bank"; edit the list to change it), and tabs whose title marks them as sensitive (the `sensitive_window_title_patterns` of the policy) are refused. AI chat pages (Gemini, AI Studio, Claude, ChatGPT, Copilot) can be read but not operated, so the AI cannot answer its own approval prompts there.
- **Embedded frames.** A page can embed a frame from another site (a payment form, a sign-in box). The rules above apply to such a frame as well: before a click or a key, DeskUse finds the frames at the click point or around the keyboard focus, refuses when one of them shows a page the AI may not use, and the extension refuses to act if the point or the focus is in other frames by the time it acts. Where DeskUse cannot look into a frame, it does not type or press keys there (except Tab, Shift+Tab and Escape), and a click there asks first with strict approvals.
- **Policy.** Opening a URL is rated like `browser_navigate`. Clicks, typing and keys are rated like the desktop actions, by the element's name: with strict approvals, a "Send" or "Delete" button asks first, also when Enter or Space would press it, in whatever key combination. The question names the button or field, the mouse button and the number of clicks, the keys that are held, how often a key is pressed, and the address of an embedded page that DeskUse cannot look into. If the page has put something else there while you were asked, nothing is done (`STALE_ELEMENT`). Password fields get no text and no keys. With strict approvals, `chrome_upload` and `chrome_javascript` ask every time, with the files or the script in the prompt and without "allow similar". A file the AI may not read cannot be uploaded.
- **What reaches the model.** Page text, titles and URLs are scrubbed and marked as untrusted content, like screen text.
- **DeskUse's own files.** The AI cannot change the extension's files in `%LOCALAPPDATA%\DeskUse` (`chrome-extension`, `chrome-host`, `chrome-bridge`) with the file tools, or read the bridge's tokens in `chrome-bridge`, and shell commands that name these folders are denied.
- **Isolation modes.** In `sandbox` and `hyperv` mode the Chrome actions are refused: they would act in the Chrome of this PC, not in the guest.

Physical input does not pause these actions: they do not use your mouse or keyboard. The desktop actions yield to you, unless they [work in the background](./work-in-background.md) too.

## JavaScript is off by default

`chrome_javascript` is not offered, and calls to it are refused, unless `config.json` says:

```json
{
  "system_tools": { "chrome_allow_javascript": true }
}
```

A script in a signed-in page can read password fields (also what Chrome filled in), tokens in the page's storage and the cookies scripts may read, and do whatever you can do on that site. The rules about password fields, button names and embedded frames mean nothing for it. Turn it on only for a model and a client you trust with that, and consider [strict approvals](./strict-approvals.md): by default the script runs without asking. Restart DeskUse after changing the setting.

## Privacy

The extension sends nothing to the DeskUse project or to any other server: it has no analytics and makes no network requests of its own. It talks only to `deskuse.exe` on the same PC, through Chrome's native messaging. What it reads from a page (text, element lists, screenshots, console and network records) goes to the DeskUse server on this PC when an AI client asks for it, and from there to that client, which may send it on to its provider. The only thing the extension stores on disk is whether you pressed **Stop**; when it last did something, which the popup shows, stays in memory until Chrome closes. What it draws in a page is made in that page and sent nowhere. See also [what leaves your PC](../concepts/privacy.md).

## Limits

- Chrome draws a tab behind another tab or window only now and then. DeskUse makes it draw for a screenshot, which still takes longer than one of a tab in front. If such a tab shows frames from other sites, DeskUse captures it twice and returns the second picture: in the first one those frames can still look as they did before the last input. A minimized window is not drawn at all: screenshots fail there, while reading and clicking still work.
- The pointer and the pill are drawn in the page, so they are missing where that is not possible: while the page shows an alert or confirm dialog, and in documents that are not HTML, such as an SVG picture. Over a frame from another site the pointer shows, but no frame around the button or the field.
- For a screenshot of a tab in front, Chrome first draws the page once without the pointer and the pill. You see them disappear for a moment (0.1 to 0.2 seconds on the test PC), and the screenshot takes a frame or two longer. If the page cannot hide them, there is no screenshot. Scrolling right after another action also takes a frame or two longer, because the pointer is still moving then.
- A page can notice that something was added to it, though not what, and it could cover the pill or draw one that looks the same. When in doubt, look at the popup.
- A page that opens a popup window (`window.open` with a size) shows it on the screen. DeskUse gives the keyboard focus back, but the popup stays visible, and the AI cannot work in popup windows, only in tabs of the DeskUse group.
- By default DeskUse does not ask before high-risk actions, in Chrome either: a click on "Pay", an upload, or `chrome_javascript` once you turned it on runs at once. See [strict approvals](./strict-approvals.md).
- `chrome_read_page`, `chrome_find` and `chrome_get_text` do not read frames from other sites, and element references, `chrome_form_input` and `chrome_upload` do not reach into them. The AI works in such frames with a screenshot and x/y. A frame that DeskUse cannot look into (rotated or scaled, still loading, nested more than four deep) is blacked out in screenshots when it shows a web page.
- The list of blocked sites holds host names: a bank or payment provider that is not on it is not refused. Add the ones you use to `system_tools.chrome_blocked_sites`.
- With the shell tools on, these rules do not contain a model that works around them on purpose, for example with a script that starts a second DeskUse server with its own configuration. [SECURITY.md](https://github.com/huuufu/deskuse/blob/main/SECURITY.md#known-limitations) lists what the checks do not cover.
- `chrome_upload` works for file inputs of the page itself, not inside frames or shadow roots. If Chrome refuses, turn on **Allow access to file URLs** for the extension.
- On a page that embeds frames from other sites, DeskUse attaches the debugger for more of its calls (also to find out what is at a point or where the focus is), so Chrome's debugging bar shows more often, and a click waits a moment longer. A screenshot looks into at most 32 such frames within 4 seconds and blacks out the rest; a page with more than 200 frames cannot be captured. Looking into a frame means reading its whole document for password fields: on the test PC that took about 0.03 seconds per 1,000 elements, so ten frames of 3,000 elements added about a second to a screenshot, and beyond roughly 100,000 elements in such frames the time ran out and the remaining frames were blacked out.
- While another extension shows a frame of its own inside a page, Chrome lets no other extension use the debugger in that tab, and it ends a debugger session that is open. The usual case is a password manager. Its autofill menu appears when a sign-in field gets the focus and goes away again: a call that is running then fails with `STALE_ELEMENT` (the AI has to look at the page again), a screenshot is taken again by itself, and the next call waits about a second for the menu to close. Its "save this login?" bar, which appears after the AI filled in a sign-in form and clicked the button, stays: from then on screenshots, clicks, typing, keys and scrolling in that tab are refused with `NOT_SUPPORTED` (`chrome_read_page`, `chrome_find`, `chrome_get_text` and `chrome_navigate` still work) until you close the bar in Chrome; reloading the page usually brings it back. Seen with a password manager extension on Chrome 158.
- An alert or confirm dialog that a frame from another site opens may not be reported to DeskUse. Calls on that tab then wait and time out until you answer the dialog in Chrome.
- Fenced frames and embedded PDF documents were not tested.
- Chrome 125 or later is needed.
- The extension is loaded unpacked; Chrome keeps Developer mode on for it.
