---
title: "What leaves your PC: screenshots, text and redaction"
description: "What DeskUse sends to your AI client, what it masks or scrubs first, and what it cannot hide: anything visible on screen goes out as an image."
sidebar:
  label: Privacy and redaction
  order: 60
---

Everything the AI observes through DeskUse, including screenshots of your screen, is sent to your AI client and from there to its model provider; the server blacks out password managers, blacks out password fields with the limits described below, and scrubs known secret formats from text, but anything else visible on screen goes out as an image.

## Where the data goes

```text
your screen, files, shell ──► DeskUse (on your PC) ──► your AI client ──► the client's model provider
```

- **The server** runs on your PC. It sends observation results, tool output and screenshots to the AI client that called it, over stdio or over HTTPS.
- **The AI client** (Claude Code, the Gemini app and others) passes them to its model. What the client and the provider store, and for how long, is set by their own terms. The server has no control over it.
- **Through a tunnel** the data also passes through the tunnel provider (Tailscale or Cloudflare) on its way to a hosted client.

The server's own code sends no usage data, crash reports or update checks: a source audit on 2026-12-03 found outbound connections only where the AI client calls a browser tool, where you run `doctor`, and where a tunnel is in use. With the built-in tunnel, the bundled helper `deskuse-tsfunnel.exe` runs a Tailscale node that connects to Tailscale's coordination and relay servers, requests an HTTPS certificate from Let's Encrypt and uploads Tailscale's own client logs to `log.tailscale.com`; Tailscale's library reads an opt-out variable, `TS_NO_LOGS_NO_SUPPORT=true`, which the helper inherits from the server's environment (read in the library code, not tested). Screenshots and text the AI observes go to your AI client and its model provider, and through a tunnel they also pass through Tailscale or Cloudflare.

The server itself keeps the last 24 observations and the last 300 action-log entries in memory only; they are gone when it exits. The action log says what each call was about: a path, a command, an address, a control or a window. Typed and written text is not in it, and for a key that types a character it does not say which. The [live overlay](./human-control.md#the-live-overlay) stores nothing. The server's log goes to standard error, not to a file. In HTTP mode the server also writes one line for each request to the MCP and OAuth endpoints to `logs\mcp-http.log` in the data folder: time, method, path, the JSON-RPC method and the tool action, the first 8 characters of the session ID, status, size, duration and user agent, but no arguments, results or tokens. In stdio mode your AI client receives the standard error stream and may keep it in its own logs.

## Screenshots

An `observe` call returns a JPEG (or PNG) of a monitor or a window, scaled so its longest edge is at most 1280 pixels. The actions `click`, `move`, `type`, `hotkey`, `scroll`, `drag`, `focus_window`, `launch_app` and `batch`, a `wait` for a control, a window or a change, and the `window_control` actions except `lock_target` and `unlock_target` also return a fresh screenshot by default (`return_screenshot: false` turns that off per call). `zoom` returns a small part of the screen in full resolution, so it shows details that a scaled screenshot does not. A `batch` returns one picture of what its last step has led to: the screen, or the page in Chrome. A batch of only files and commands returns none, but its result still names the window in front by program and title. An action [in the background](../guides/work-in-background.md) returns a picture of its window only, and does not name the one in front. A `wait` of a fixed time or for a file returns one only with `return_screenshot: true`. Reading the clipboard returns a picture when one was copied.

**Masked before the image leaves the server:**

| What | How it is recognized | Masked in |
| --- | --- | --- |
| Password managers: 1Password, Bitwarden, KeePass, KeePassXC, Enpass, LastPass, Dashlane | Program name (`blocked_processes`) | Every screenshot |
| Windows credential, UAC and sign-in prompts | Program name (`credentialuibroker.exe`, `consent.exe`, `logonui.exe`) | Every screenshot |
| Windows whose title matches a sensitive pattern (password manager, vault unlocked, recovery key or phrase, seed phrase, private key, and the same kinds of phrases in Japanese and Chinese) | Window title | Every screenshot |
| The server's own windows, its console, sign-in page, OAuth consent and error pages and approval dialog, and the terminal that shows its startup output (HTTP mode) | Process, tray window class, window title | Every screenshot |
| Password fields | UI Automation reports the field as a password field | Full `observe`; the screenshot after an action only when UI Automation answers in time or the fields were seen shortly before; only in the window being read |

Masked areas are filled with a dark rectangle with a red edge before the image is sent. For sensitive windows this happens before OCR runs, and their UI elements are removed from the element list. `zoom`, and text that `find` and `read` take from the pixels, hide the same places. Password fields appear in the list as `[PASSWORD_FIELD]` with no value.

**Not masked:**

- Everything else on screen: e-mail, chat, documents, bank pages, photos, notifications, other people's names.
- Password fields in the screenshot attached after an action when UI Automation does not answer in time and the fields were not seen in that window shortly before, for example a login form that first appears right after the action ([the exact rule](./observation.md#the-screenshot-after-each-action)); and password fields in windows other than the one being read.
- A password manager or vault running in a browser tab, unless its window title matches a sensitive pattern. The program rules see only `chrome.exe` or `msedge.exe`.
- Secrets shown as plain text, such as an API key in an editor or a card number on a web page. **No check looks for personal data in pixels.**
- A picture on the clipboard. It is returned as it is.

A sensitive window is hidden where it shows. A part of it that lies under another window is left as it is, but only when nothing can shine through that window for certain: ordinary windows with a title bar and browser windows count as cover; terminals, transparent windows and windows that have just opened do not. When in doubt, the place is blacked out, together with what covers it ([the exact rule](./observation.md#2-sensitive-windows)).

Recognition of the server's own console, sign-in page, consent and error pages, approval dialog and, in HTTP mode, the terminal that shows the startup output uses the title prefix `DeskUse · ` that all their titles start with, whatever follows it, and the titles of earlier releases; the pages ask the browser not to translate them. A browser tab showing the console is protected only while its title is the browser window's title, and not when the title no longer contains the prefix (a browser's "name window", an extension that renames tabs or rewrites the separator, a translator that ignores the page's request not to be translated). Any other window whose title contains the prefix is masked too. Live thumbnails of masked windows (Task View, Alt+Tab, taskbar previews) are not masked.

## What `find` and `read` may look into

These two actions return more than a screenshot shows, so more can leave your PC with them:

- `read` returns the text of a whole window or control, also what is scrolled out of sight: the rest of a page or a document, earlier output of a terminal. At most 40,000 characters go out per call, and the AI can ask for the next part.
- `find`, and every action that names its target, search all controls of a window. Up to 20 that fit are listed, with their names and what is in their fields.
- Neither needs the window in front. Text from pixels is read from the window itself when others lie over it.

They refuse the same windows as an observation: password managers, credential prompts, windows with sensitive titles and the server's own windows, also when such a dialog belongs to an ordinary window. The content of a password field is never read; the field can be found by its name. Names and text are scrubbed as described below, and a search compares with the scrubbed text, so a hidden secret cannot be guessed by looking for it.

## What the overlay shows

The [live overlay](./human-control.md#the-live-overlay) is for the person at the PC. It can show the names of controls ("Clicking “Save”"), the name of a program that is opened, shortcuts, and messages from the AI of at most 90 characters. It never shows typed text, clipboard text or anything about a password field. Nothing of it is stored or sent to the AI client: screenshots leave it out.

Screen recordings and screen sharing leave it out too, unless you set `control_guard.overlay.show_in_recordings` to `true`. Then everybody who sees the recording sees these names and messages.

## Text redaction (PII and secrets)

Text sent to the model is scrubbed with regular expressions. This covers UI Automation element names and values, text returned by `find` and `read`, window titles, clipboard text and the names of copied files, file, document, Excel and CSV contents, file-search results, shell output, browser page text, Chrome tab titles and addresses, and launch summaries.

| Rule | Replaced text |
| --- | --- |
| `PRIVATE_KEY` | PEM private-key blocks |
| `OPENAI_OR_API_KEY` | Keys starting with `sk-`, `AIza`, `ghp_`, `xox…-` |
| `BANK_CARD` | Visa, Mastercard, UnionPay and American Express number shapes |
| `JP_MY_NUMBER` and `CN_ID_CARD` | Two national ID formats, both in the shipped policy whatever the interface language: Japanese My Number and Chinese resident ID. A `policy.yaml` created by an earlier version may have only one of them. |
| Server secrets | The local bearer token, OAuth client and signing secrets, tunnel keys, guest-agent token, console key, and recent OAuth tokens, wherever they appear literally |

A match becomes `[REDACTED:<RULE>]`; server secrets become `[REDACTED:RUNTIME_SECRET]`.

**Not scrubbed:** e-mail addresses, phone numbers, postal addresses, names, dates of birth, passwords in plain text, other countries' ID numbers, and any secret format not listed above. You can add rules in `policy.yaml` ([how](../guides/customize-policy.md#add-a-redaction-rule)). Setting `enable_pii_redaction: false` turns off the rules in the table except the server secrets.

## Content marked as untrusted

Text that comes from the screen or the web is wrapped in `<UNTRUSTED_DESKTOP_OBSERVATION>` tags: observation results, what `find` and `read` return, the list of controls that comes with an `AMBIGUOUS` error, window lists, clipboard text, post-action screenshot data, the `status` result, Chrome tab lists, and the results of `browser_dom_snapshot` and `browser_scrape`. Anything inside that reads as one of the two tags, in any spelling, is neutralized.

- This is a marker for the model, not a filter. Nothing makes a model obey it, and the server's own startup instructions to the client do not explain the tag. Only the optional [Gemini skill](../guides/gemini-skill.md) tells the model to treat its content as data.
- File contents, document contents, CSV results, shell output, process lists and folder listings are **not** wrapped. Error messages are scrubbed but not wrapped either, so the title of an ordinary window can appear in one.
- The `browser_list_tabs` result, and the tab that `browser_navigate` opens with `new_tab`, contain only each tab's id, type, title and URL; title and URL are scrubbed and the result is wrapped. A tab whose title matches a sensitive pattern is listed with the title `[REDACTED_SENSITIVE_WINDOW]` (its URL is still listed), and `browser_dom_snapshot` refuses to read it. Chrome's DevTools WebSocket address for any tab is not returned. The AI can still open Chrome's own debugging address in a tab with `browser_navigate` (a loopback address: high risk, so it runs without asking by default) and read that page with `browser_dom_snapshot`.

See the [threat model](./threat-model.md) for what this means for prompt injection.

## What is stored on disk

| File in the data folder | Contents | Protection |
| --- | --- | --- |
| `config.json` | All settings and secrets: local bearer token, OAuth client secret, tunnel keys, guest-agent token | Plain text |
| `oauth\store.json` | Authorized OAuth clients, access and refresh tokens | Plain text |
| `policy.yaml` | Your policy | Plain text |
| `recipes\` | One file for each [recipe](../guides/recipes.md) that the AI kept: its name, the window and the steps, with the texts in them | Plain text; steps that contain what looks like a secret are not kept. The AI can read the files with its file tools. You can read and delete them in the console |
| `tsnet_state\` | The Tailscale node identity of the bundled sidecar | Tailscale's own files |
| `logs\mcp-http.log` | In HTTP mode, one line for each request to the MCP and OAuth endpoints: method, path, JSON-RPC method and tool action, status, user agent. No arguments, results or tokens | Plain text; the AI can read it with its file tools |
| `console-address.txt` | In HTTP mode, the address of the local console, so that a second start can open it. It holds no key | Plain text |

The AI cannot read `config.json` (nor the `config.json.tmp` copy written while it is saved), the OAuth store or the Tailscale state through its file tools, and `fs_search` skips them without opening them; `fs_list` still shows their names and sizes. The files are recognized by path, so a hard link or a custom network share that exposes them under another path is not refused. Any other program running as your Windows user can read them. Such a program can also fetch the last 24 screenshots and the action log from the local console API with the bearer token from `config.json`. Screenshots themselves are never written to disk by the server.

Keep the data folder (`%LOCALAPPDATA%\DeskUse` by default) out of cloud sync, backups you share and bug reports.

## Files on the clipboard

The AI can put files on the clipboard (`clipboard` with `paths`) and paste them, for example as attachments in a chat. From there they go wherever the program sends them. Each file is checked like one that the AI reads: the server's own secrets are refused. A folder is copied only when everything in it may be read, when it holds at most 5,000 files, and when it contains no links to other places. This needs the file tools (`system_tools.enable_filesystem`). There is no question before it, also not with `--strict-approvals`; strict approvals ask at the step that sends, a click on "Send" or Enter in a chat app ([what asks you](../guides/strict-approvals.md#what-asks-you)).

## Practical advice

1. Close or minimize what you do not want the model provider to see before you ask the AI to observe the screen.
2. Use a separate browser profile without your saved logins for AI tasks.
3. Ask the AI to capture one window instead of the whole monitor when that is enough. `target_window` alone does not do this: it only brings the window to the front, and the screenshot still shows the whole monitor. An `observe` call with the window's `hwnd` captures that window's area instead of the monitor, and so does one with `target_window` and `background: true`; to keep the screenshots after each action to that window as well, lock it with the `window_control` action `lock_target`.
4. Turn on **Look, but do not touch** when the AI should look but change nothing ([look only](./human-control.md#look-only)). It still sends screenshots, and the AI can still read files.
5. Use takeover, or the AI's `request_human` action, when you type a password or a one-time code: the AI cannot take screenshots during takeover (see [staying in control](./human-control.md)). A takeover holds one server only: the AI of another app with a DeskUse server of its own can still look, unless you use the emergency stop. Do not rely on the password-field rule to keep the AI out of a login form: it covers clicks and typing, but not hotkeys such as <kbd>Ctrl</kbd>+<kbd>V</kbd> pasted into a focused password field, and in `sandbox` and `hyperv` mode the control that has the focus is not checked ([details](./security-model.md#what-the-table-does-not-say)).
6. Read your AI client's and model provider's data policy. Their retention rules apply to every screenshot.

## Related

- [Security model and defaults table](./security-model.md)
- [How it sees the screen](./observation.md)
- [Policy reference: redaction rules](../reference/policy.md#redaction-rules)
- [Concepts overview](./index.md)
