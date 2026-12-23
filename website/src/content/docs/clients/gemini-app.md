---
title: "Use the Gemini app to control your Windows PC (custom MCP app)"
description: Add DeskUse to the Gemini app as a custom app over HTTPS. Who can use it today (US, 18+, personal account), setup steps and known limits.
sidebar:
  label: Gemini app
  order: 60
---

To let the Gemini app control your Windows PC, run DeskUse with a public HTTPS address, add its `/mcp` URL as a custom app in the Gemini web app, and type the 6-digit pairing code shown on your PC.

DeskUse is an MCP server (MCP is the protocol AI clients use to call tools) that gives an AI client the screen, mouse, keyboard, shell and files of a Windows PC. The Gemini app can use it as a "custom app", but only for a narrow group of users today.

:::note[Status]
- **Confidence: derived-untested.** Google documents custom MCP apps in the Gemini app, and the server implements the OAuth and MCP protocol that this needs. Nobody on this project has recorded an end-to-end test with the Gemini app yet.
- **Gemini-side steps:** taken from Google's help page, not from a test run.
- **Last checked:** 2026-12-07.
- **Server-side OAuth + MCP verification:** verified end-to-end on Windows 11 (2026-12-07) using RFC 7591 Dynamic Client Registration, PKCE S256, 6-digit pairing code and Streamable HTTP `/mcp`.
- **Vendor documentation:** [Connect & manage custom apps for Gemini Apps](https://support.google.com/gemini/answer/17209137?hl=en).
- DeskUse is an independent open-source project. It is not affiliated with or endorsed by Google.
:::

## Who can use this today

:::caution[Who can add a custom app in the Gemini app]
Google's help page [Connect & manage custom apps for Gemini Apps](https://support.google.com/gemini/answer/17209137?hl=en) (checked 2026-12-07) still lists these requirements:

- be 18 or over and in the US;
- sign in with a personal Google Account (work and school accounts are not supported);
- have History turned on (custom apps are unavailable when it is off);
- use Gemini in English.

In practice, as of December 2026 some personal accounts outside the US have also started to see **Settings → Connectors → + Custom** in the Gemini web UI, without requiring Gemini Spark. Check your own Gemini Settings menu to see whether the custom connector option is available on your account.

You can add a custom app only in the Gemini web app, on a computer. Google says the app is then available in the Gemini web app and the Gemini mobile app. Whether the Gemini desktop app for Windows can add or use custom apps is unverified.

If you are not eligible, connect a local client such as Claude Code, Cursor or Codex instead: see [Connect your AI client](./index.md).
:::

## What you need

- DeskUse unzipped to a normal folder, for example `C:\Tools\deskuse\`, with `deskuse-tsfunnel.exe` next to `deskuse.exe`. See [Install](../start/install.md).
- A public HTTPS address for your PC. The Gemini app connects from Google's servers, so a `127.0.0.1` address does not work. The bundled path uses Tailscale Funnel and needs a Tailscale account: follow [Remote access](../guides/remote-access.md) first. [Cloudflare Tunnel](../guides/cloudflare-tunnel.md) is the alternative.
- Your PC stays on, unlocked and signed in while Gemini uses it. Screen capture fails on a locked screen.

:::danger[Read this before you connect]
Anyone who completes pairing gets a token that can call every action of the server: screen, mouse, keyboard, shell and files. **Approval prompts are off by default**, so high-risk actions run without asking you. To be asked first, start the server with `--strict-approvals` (see [Turn on approval prompts](../guides/strict-approvals.md)). What runs without asking is listed in the [security model](../concepts/security-model.md).
:::

## Before you start

Check the PC once. `doctor` prints a JSON report and changes nothing:

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

For the Gemini app, look at `tsnet_sidecar_exe` (the sidecar was found), `system_tailscale_running` (whether `auto` mode will use an installed Tailscale client instead), and `winrt_ocr_available`. Windows may warn about the unsigned program the first time; see ["Windows protected your PC"](../help/smartscreen.md).

## Set it up

1. **Start the server with a public address.** Follow [Remote access](../guides/remote-access.md) until the tunnel is ready and you have the MCP URL, for example `https://<name>.<tailnet>.ts.net/mcp`.

   ![Two cards of the view "Connect" in the DeskUse console: the MCP address with a Copy button, and the 6-digit pairing code with the time it is still valid and the buttons Copy and New code](../../../assets/docs/clients/console-connect.webp)

   *Example values: neither the address nor the code is a real one.*

2. **Open the custom app settings in Gemini.** On a computer, go to `gemini.google.com`. At the bottom, click **Settings**, then **Connected Apps**. If you do not see **Connected Apps**, click **Personal Intelligence** first.
3. **Add the app.** Under **Custom apps**, choose **Add a custom app**. Paste the MCP URL into **MCP server URL**. Leave **Advanced features** empty: the server supports Dynamic Client Registration, so Gemini does not need a client ID or secret. Click **Next**.
4. **Pair on the consent page.** Gemini opens the server's consent page, "Let this client control this PC?", in your browser. Under "Who is asking" it shows the client's name, marked "chosen by the client, not verified", and the address your browser returns to. Under "What you allow" it lists the screen, the mouse and keyboard, shell commands and files, with a notice that approval prompts are off unless the PC runs in strict approval mode. Continue only if you started this connection yourself: type the 6-digit pairing code under **Pairing code** and choose **Allow connection**.
   The console shows the code under **Connect an AI client**, with the time it stays valid, and the tray menu item **Copy pairing code** copies it. It is valid for 10 minutes and works once. A wrong or expired code gets "That pairing code is wrong or has expired. Look up the current code in the console on this PC." After five wrong codes the server replaces the code and says "Too many wrong codes, so the pairing code was replaced. Look up the new code in the console on this PC and try again in … seconds." Too many attempts in a short time get "Too many attempts. Try again in … seconds."
5. **Use it in a chat.** Type `@` in a Gemini chat and pick the app you added. Google says the app is then also available in the Gemini mobile app.

Gemini registers itself as a client, opens the consent page, and exchanges the result for tokens on its own. The steps the server performs are described in [Remote authentication](../concepts/remote-auth.md).

## A safe first prompt

Start with something that only looks:

> List my open windows and describe what is on the screen. Do not click or type anything.

Then try a small action you can undo, such as opening Notepad and typing one line.

## What Gemini asks you

Google says Gemini currently asks you to confirm write actions. By default the server exposes one tool, `deskuse`, and marks it with the MCP annotations of a tool that can change things (`readOnlyHint: false`, `destructiveHint: true`). Whether Gemini uses these annotations to decide when to ask, and whether it lets you allow the tool permanently, we have not verified.

This confirmation happens inside Gemini. The server never sees it, and it is not the same as the server's own approval prompts. Approving the tool once in Gemini can cover very different actions, from taking a screenshot to running a shell command, because they are all actions of the same tool.

## Optional: add the skill

The release includes `deskuse-computer-use.zip`, a Gemini skill with instructions for the model: how to observe, act on numbered elements, use one call for several steps, and stop when you take over. It is optional and contains no code. See [Add the DeskUse skill](../guides/gemini-skill.md).

## What to know

- **One tool by default.** Gemini sees a single tool, `deskuse`. Starting with `--full-tools` lists 41 tools instead (`deskuse` plus 40 fine-grained ones). The same list is served to every client.
- **Approvals are off by default.** High-risk actions run without asking. With `--strict-approvals` they wait for you in a dialog on the PC or in the local console, and are denied after 60 seconds without an answer.
- **Emergency stop.** Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> (or use the console or tray) to stop the AI. Every action except a status check is then refused until you press **Resume** in the pill at the top of the screen, in the console or in the tray. While another program owns the hotkey, it stops the AI only while the AI is at work, and for a minute after. See [Staying in control](../concepts/human-control.md).
- **What Gemini receives.** Screenshots and the text of on-screen elements go to Google through the Gemini app. Password-manager windows are blacked out. Password fields are blacked out in full observations, and in the screenshot returned after an action when UI Automation answers in time (a login form that appears right after an action can still be sent unmasked in that frame); anything else visible on screen is sent as an image. See [What leaves your PC](../concepts/privacy.md).
- **If you chat with Gemini in a browser on the same PC**, the server refuses keyboard input aimed at that browser tab when no target window is given, so the AI does not type into its own chat. Give the AI a target window in your prompt ("in Notepad, type …").
- **Google's warnings apply.** Google states that it does not control, monitor or secure third-party MCP servers, and that custom apps may request more data than needed. Its help page recommends connecting only servers you trust and removing apps you no longer use.

## Known limits and open questions

- **Token lifetimes.** After pairing, Gemini gets an access token valid for 12 hours and a refresh token valid for 30 days. Each refresh issues a new pair; the old access token stops working at once. A client that refreshes at least once every 30 days stays connected until you revoke it. The values are `auth.access_token_ttl_sec` and `auth.refresh_token_ttl_sec` in `config.json`.
- **Open question R1: refresh-token rotation.** Google's [OAuth 2.1 implementation guide](https://developers.google.com/connected-apps/mcp/oauth) for Connected Apps partners (last updated 2026-09-14) says a server should not invalidate a refresh token in a way that breaks clients during refresh. DeskUse rotates refresh tokens on every refresh. In December 2026, after a week of daily refreshes that worked, a refresh by the Gemini app about 16 minutes after a rotation was refused with `invalid_grant`, most likely because it carried the previous refresh token after the old 60-second window had closed (the log did not record which token it sent). Gemini then dropped the connection until the person connected it again. Since this change DeskUse answers such a late replay: it returns the new pair it already issued, as long as that pair has not itself been refreshed or revoked. In the six days after this change all nine refreshes were accepted, and Gemini stayed connected; a longer run is not on record yet.
- **Open question R2: images in tool results.** One third-party project's README states that the Gemini app passes only text from MCP results to the model and drops image blocks. We have not verified this, and Google's help page does not say. If it is true, the model would not see screenshots. An observation also returns a text list of on-screen elements (UI Automation names, plus OCR text lines, which the server adds automatically only when it finds few UI Automation elements). The screenshots returned after each click or keystroke carry only metadata, with no element list. Report what you see: see below.
- **Not documented by Google:** which transports and which host names (`*.ts.net`, `*.trycloudflare.com`) custom apps accept, tool-count limits, and how images in results are handled.
- **The address must stay the same.** A Cloudflare quick tunnel gets a new address at every start, so the custom app stops working after a restart. The Tailscale address stays the same across restarts.

## Gemini's own computer use

Google ships a separate "Computer use" feature in the Gemini app for Mac. Google's [release note of 2026-11-19](https://gemini.google/us/release-notes/?hl=en) describes it as rolling out in English for Google AI Plus, Pro and Ultra subscribers aged 18 or over with personal accounts in the US. It is not a Windows feature and has nothing to do with this project. See [Built-in computer use vs an MCP server](../compare/built-in-computer-use.md).

## Disconnect or remove the app

- **In Gemini:** under **Custom apps**, turn the app off, or open **More details** and choose **Disconnect** or **Remove app**. Google says removing the app also unlinks the MCP server from your Google Account. Whether Gemini then revokes the token on the server is not verified.
- **On the server:** stop the server and delete `oauth\store.json` in the data folder. Every client then has to pair again. See [Remote authentication](../concepts/remote-auth.md#revoke-access).
- **Stop remote access entirely:** see [Remote access](../guides/remote-access.md#turn-it-off).

## Problems

See [The Gemini app cannot connect](../help/gemini-app-connection.md) for checks and fixes, including expired codes, lockouts and connections that stop working.

## Report your result

If you tried this, with or without success, please file a [client compatibility report](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml). Include the date, the DeskUse version and what happened, and remove your tailnet name, URLs, tokens and pairing codes first.

Related: [Gemini skill](../guides/gemini-skill.md) · [Remote access](../guides/remote-access.md) · [Security model](../concepts/security-model.md)
