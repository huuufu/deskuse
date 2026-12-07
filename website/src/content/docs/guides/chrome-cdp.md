---
title: "Use Chrome with DeskUse: a separate signed-in profile on the debugging port"
description: "Start Chrome with a remote-debugging port so the AI can list tabs, navigate and read page text. What this exposes and how to do it safely."
sidebar:
  label: Chrome (debugging port)
  order: 50
---

DeskUse can list the tabs of a Chrome window, open or navigate tabs and read a page's text through the Chrome DevTools Protocol (CDP), but only after you start Chrome yourself with a remote-debugging port; the server never does this for you.

Because Chrome 136 and later ignore the debugging port for your normal Chrome profile, in practice this means a separate Chrome profile that you start with its own data folder and sign in to once. This page shows how, and explains why an open debugging port is a risk.

:::caution[Untested with current Chrome]
The browser actions are described here from the server's code. Nobody has yet recorded a test of them against Chrome 136 or later with a separate profile. Report your result through the issue tracker (see [Get help](../help/support.md)).
:::

## What the browser actions do

Four browser actions are part of the single `deskuse` tool (or separate tools with `--full-tools`). Three of them use CDP; one does not.

| Action | Uses Chrome | What it does | Risk level |
| --- | --- | --- | --- |
| `browser_list_tabs` | Yes | Lists the open page tabs: id, title, URL and type. With `filter`, only tabs whose title or URL contains that text (ignoring case) are listed. A tab with a sensitive title is listed as `[REDACTED_SENSITIVE_WINDOW]`, with its URL. The tabs' DevTools WebSocket addresses are not included. | Read-only |
| `browser_navigate` | Yes | Loads an `http://` or `https://` URL in a tab, or opens it in a new tab (`new_tab: true`). | Low (L1) for web addresses; high risk (L3) for a loopback address or a host name that resolves to a loopback address ([see below](#what-the-server-refuses)). Counts toward the action rate limit. |
| `browser_dom_snapshot` | Yes | Reads a tab without a screenshot: title, URL, the page's visible text (up to `max_chars`, default 12,000) and up to 80 links, buttons and form fields with their text. Password fields are shown as `[PASSWORD]`. A tab with a sensitive title is not read. | Read-only |
| `browser_scrape` | **No** | Fetches a public `http(s)` page with a plain HTTP request from the server (no browser, no cookies, no JavaScript) and returns the title, text and links. It reads at most 8 MiB of the response. | Read-only |

Approval prompts are off by default and turn on only with `--strict-approvals`. Even then, the only browser action that asks is `browser_navigate` to a loopback address or a name that resolves to a loopback address; the others are never rated high risk.

Details that matter:

- **Which tab.** When the AI gives no `tab_id`, `browser_navigate` and `browser_dom_snapshot` use the first page tab in Chrome's own target list, not necessarily the tab you are looking at. Ask the AI to call `browser_list_tabs` first and pass a `tab_id`.
- **How the snapshot is read.** The server runs a fixed, built-in script in the page to collect the text. The AI cannot supply its own JavaScript, close tabs or send other CDP commands.
- **No clicking or typing over CDP.** To click a button or fill a form, the AI uses the normal screen actions (`observe`, `click`, `type`) on the Chrome window. See [how it sees the screen](../concepts/observation.md).
- **Your signed-in pages are visible.** The snapshot reads pages as you are signed in to them. Form field values that are not passwords are included.
- **Text handling.** Snapshot and scrape text, and the titles and URLs in the tab list, are scrubbed for the secret formats in the policy and marked as untrusted content for the model.

The parameters are in the [tool reference](../reference/tools.md).

## Before you start

- Google Chrome on the same PC as the server. Other Chromium-based browsers that offer the same DevTools endpoint may work; this is untested.
- The server's `system_tools.chrome_cdp_url` setting, which is `http://127.0.0.1:9222` by default. If you use another port, change it in `config.json` (see the [configuration reference](../reference/config.md)) and restart the server.
- The browser group must be on (`system_tools.enable_browser`, on by default).

## Start Chrome with a debugging port

Since Chrome 136, Chrome no longer accepts `--remote-debugging-port` for its default profile folder. The switch must be combined with `--user-data-dir` that points to a different folder ([Chrome for Developers, "Changes to remote debugging switches to improve security", 2025-03-17](https://developer.chrome.com/blog/remote-debugging-port)). That folder holds a separate profile with its own sign-ins, cookies and extensions.

1. Choose a folder for the separate profile, for example `%LOCALAPPDATA%\chrome-ai-profile`. Do not use Chrome's own `User Data` folder.
2. Start Chrome with both switches. In PowerShell:

   ```powershell
   & "C:\Program Files\Google\Chrome\Application\chrome.exe" `
       --remote-debugging-port=9222 `
       --user-data-dir="$env:LOCALAPPDATA\chrome-ai-profile"
   ```

   Adjust the path to `chrome.exe` if Chrome is installed elsewhere.
3. In the window that opens, sign in only to the sites the AI needs.
4. Check that the server can reach Chrome:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   In the JSON output, `chrome_cdp_reachable` should be `true` and `chrome_cdp_url` should show the address you used.
5. Ask the AI to list the tabs, for example: "List my Chrome tabs. Do not navigate anywhere."

Each time you want to use the browser actions, start Chrome this way again. A Chrome started from the Start menu or taskbar has no debugging port, and the browser actions then fail with a message that contains `launch Chrome with --remote-debugging-port=9222`.

## What an open debugging port exposes

:::danger[Any program on your PC can control that Chrome]
While Chrome runs with a debugging port, any program running on your PC can connect to `127.0.0.1:9222` without a password. It can read every page and cookie of that profile, run JavaScript in any tab and act as you on every site that profile is signed in to. Chrome's blog post linked above gives cookie theft through this port as the reason for the Chrome 136 change.
:::

How to keep the risk small:

- **Use the separate profile only for AI work.** Sign in only to the accounts the task needs. Do not sign in to your bank, your password manager or your main email in it.
- **Start the debugging Chrome only when you need it**, and close every window of it afterwards, so that no Chrome process with the debugging port keeps running.
- **Keep the port on this PC.** Do not add switches that make it listen on other addresses, and do not forward the port.
- **Remember the shell.** The server's own browser actions cannot click or run scripts, but its shell actions run commands as your Windows user, and the policy does not block them from connecting to the debugging port. A plain web request to `127.0.0.1:9222` from the shell is rated medium risk, so it runs without a prompt even with [strict approvals](./strict-approvals.md). "No click over CDP" is a limit of the browser actions, not a security boundary. The dependable protection is what the debugging profile is signed in to.
- **Do not leave it running unattended** with approvals off. See the [security model](../concepts/security-model.md) and the [threat model](../concepts/threat-model.md).

## What the server refuses

- Any URL that is not `http://` or `https://` (`javascript:`, `data:`, `file:`, `chrome:` and similar).
- The server's own console, local API and OAuth pages: URLs on the server's port or under `/ui`, `/api/local/` or `/oauth/` on a loopback address. Tabs that show these pages, by URL or by tab title, are hidden from `browser_list_tabs` and refused by the other CDP actions.
- Other loopback addresses are **not** refused by `browser_navigate`, so the AI can open a local development server such as `http://localhost:3000`, and also the pages of Chrome's own debugging port (`http://127.0.0.1:9222/…`). The policy rates such a navigation high risk (L3), like launching the same address: it runs without asking by default, and with strict approvals it asks you every time, with no "allow similar" option. Before rating, the server looks the host name up for at most 1.5 seconds, so a public name that resolves to a loopback address such as `127.0.0.1` is rated like a loopback address too (a name that resolves to one of this PC's network addresses is not, and `example.com`, `example.net` and `example.org` are not looked up). Chrome then resolves the name again itself, so a name that changes its answer in between is not caught, and a name that does not resolve in time is rated by its text. `browser_scrape` refuses every loopback address, including redirects to one, and any host name that resolves to one when it connects.
- Tabs whose title matches a sensitive-title pattern (password manager, recovery phrase and similar): `browser_dom_snapshot` refuses to read them, and `browser_list_tabs` shows them without their title. Their URL is still listed.

## Troubleshooting

| Symptom | Cause and fix |
| --- | --- |
| Error contains `Chrome CDP unreachable` and `launch Chrome with --remote-debugging-port=9222` | Chrome is not running with a debugging port, or on another port than `chrome_cdp_url`. Start it as shown above and run `doctor`. |
| Chrome starts but `doctor` still shows `chrome_cdp_reachable: false` | Chrome 136 or later ignores the port without `--user-data-dir` pointing to a non-default folder. Add the switch. If Chrome was already running with that profile folder, the new switches may not take effect; close all its windows and start again. |
| `no open Chrome page tabs found` | The debugging Chrome has no normal page tab open. Open one. |
| `POLICY_DENIED` with "Only protected ... tabs are open" | The only open tabs show the server's own console or consent page. Open another tab. |
| `POLICY_DENIED: tool group 'browser' is disabled in config.json` | `system_tools.enable_browser` is `false`. |

More fixes are on the [troubleshooting](../help/troubleshooting.md) page.

## Related pages

- [How-to guides](./index.md)
- [Work with Excel, Word, PDF and CSV files](./office-documents.md)
- [Turn on approval prompts](./strict-approvals.md)
- [Security model](../concepts/security-model.md)
