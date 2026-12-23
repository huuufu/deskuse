---
title: "Policy reference (policy.yaml)"
description: The policy.yaml schema, the shipped defaults, the L0 to L4 decision for every action, the launch allow-list and the built-in deny rules.
sidebar:
  label: Policy (policy.yaml)
  order: 40
---

`policy.yaml` is the rule file that the server's policy engine reads to rate every action from L0 (read-only) to L4 (always denied); this page lists its keys, the values shipped with version 2.2.0, the deny lists and the decision rules in the code.

Approval prompts for L3 actions are off by default (`autonomous_mode: true` in `config.json`). L3 actions then run without asking; only `--strict-approvals` makes them wait for a person. What this means in practice is summarized in the [defaults table](../concepts/security-model.md#what-runs-without-asking). The engine is `crates/winuse-security/src/policy.rs`; this page documents it as of version 2.2.0 and was checked against that code.

Tool names on this page (`desktop_click`, `fs_write`, `shell_start` …) are the actions of the single `deskuse` tool that clients see by default, and separate tools with `--full-tools` (41 in total). The policy is the same in both modes.

## File location and reload

- **Path:** `policy_path` in `config.json`. Default: `policy.yaml` in the data folder (`%LOCALAPPDATA%\DeskUse\policy.yaml`, or the folder of the file given with `--config`).
- **First start:** if the file is missing when `serve` starts, the server writes the default policy embedded in the program.
- **Reload:** there is no file watcher. Before most policy checks the engine compares the file's modification time with the last one it loaded. If it changed and the YAML parses, the new rules apply to that check and the ones after it. For masking windows and text it looks at the file at most four times a second. No restart is needed.
- **Broken file while running:** if the changed file does not parse, it is ignored without any message and the previous rules stay active.
- **Broken file at start:** `serve` stops with the error `failed parsing policy YAML at <path>`.
- **Invalid regular expressions** are skipped with a warning in the log; the rest of the list still applies.
- **Unknown or misspelled keys** are ignored. A list whose key is missing is empty, unless it is one of the five re-added lists below.

Every build embeds the same default, `config/default_policy.yaml` in the source tree; the release folder contains a copy of it named `policy.sample.yaml`. The default does not depend on the UI language: its window-title, button-label, messaging-program and ID-number lists cover English, Japanese and Chinese together (see [Languages](#languages)).

An existing `policy.yaml` is never rewritten, also not by an update of the program. On every load the engine adds the shipped entries that are missing from five lists only: `blocked_processes`, `deny_text_patterns`, `high_risk_shell_patterns`, `input_control_shell_patterns` and `protected_path_prefixes` (marked "Re-added" below). The other lists stay as they are in the file. So a file written by an earlier version does not get the entries that this version added to `sensitive_window_title_patterns`, `messaging_processes`, `high_risk_element_patterns` and `pii_regex_rules`, and it keeps entries that the current default no longer has (the earlier Chinese default listed WPS Office as `wps`, `et` and `wpp` in `allowed_launch_apps`). To use the current lists, copy them from this page into your file, or delete `policy.yaml` and restart the server, which then writes the current default.

## Schema

All keys are optional. "If absent" is the value the program uses when the key is missing. "Re-added" marks the lists whose shipped entries are put back on every load.

| Key | Type | If absent | Shipped | Used for | Re-added |
| --- | --- | --- | --- | --- | --- |
| `version` | integer | `2` | `2` | Informational; not checked | |
| `default_approval_timeout_sec` | integer | `60` | `60` | Seconds an approval prompt waits before the action is denied (strict mode) | |
| `session_grant_ttl_sec` | integer | `600` | `600` | Lifetime of an "allow similar" grant (strict mode) | |
| `max_actions_per_minute` | integer | `300` | `300` | [Rate limit](#rate-limit); `0` turns it off | |
| `restore_cursor_after_fallback` | bool | `true` | `true` | Put your pointer back after a click or a turn of the wheel that had to use the real mouse | |
| `enable_pii_redaction` | bool | `true` | `true` | Turns the `pii_regex_rules` on or off. The server's own secrets are scrubbed either way. | |
| `enable_human_yield` | bool | `true` | `true` | Parsed but not used. The setting that works is `control_guard.enable_human_yield` in `config.json`. | |
| `enable_amber_border` | bool | `true` | `true` | Parsed but not used. The setting that works is `control_guard.enable_amber_border` in `config.json`. | |
| `blocked_processes` | list of names | empty | 10 names | Sensitive windows by program; launching them is denied | yes |
| `sensitive_window_title_patterns` | list of regex | empty | 11 patterns (5 English, 3 Japanese, 3 Chinese) | Sensitive windows by title | no |
| `high_risk_processes` | list of names | empty | 9 names | Click, type or drag inside → L3 | no |
| `messaging_processes` | list of names | empty | 16 names | Enter or a send key inside → L3 | no |
| `high_risk_element_patterns` | list of regex | empty | 12 patterns (6 English, 3 Japanese, 3 Chinese) | Click on a matching control, or Enter or Space on it → L3 | no |
| `deny_text_patterns` | list of regex | empty | 13 patterns | Typed text, clipboard writes, shell commands and launch command lines → L4 | yes |
| `high_risk_shell_patterns` | list of regex | empty | 11 patterns | Shell commands → L3 | yes |
| `input_control_shell_patterns` | list of regex | empty | 10 patterns | Shell commands that send input or drive other windows → L3, asked every time | yes |
| `protected_path_prefixes` | list of paths | empty | 6 folders | File-tool writes under them → L4 | yes |
| `high_risk_hotkeys` | list of chords | empty | 6 chords | Hotkey in any window → L3 | no |
| `messaging_send_hotkeys` | list of chords | empty | 3 chords | Hotkey in a messaging app → L3 | no |
| `allowed_launch_apps` | list of names | empty | 22 names | Launch allow-list | no |
| `pii_regex_rules` | list of `{name, pattern}` | empty | 5 rules | Text redaction | no (see below) |

Re-added entries are merged in memory only; the file on disk is not rewritten. For `pii_regex_rules` nothing is re-added, but a rule named `OPENAI_OR_API_KEY`, `BANK_CARD`, `JP_MY_NUMBER` or `CN_ID_CARD` whose pattern looks like an older shipped version is replaced with the current pattern. A rule that is missing from the file is not added.

Name lists (`blocked_processes`, `high_risk_processes`, `messaging_processes`, `allowed_launch_apps`) are compared after trimming and lower-casing, as whole strings. Chord lists are compared key by key: every name of a key counts as the same key, and the order of the modifiers does not matter. Regex lists use the Rust `regex` syntax: no look-around and no back-references.

## Shipped values

### Program and window lists

| Key | Shipped entries |
| --- | --- |
| `blocked_processes` | `1password.exe`, `bitwarden.exe`, `keepass.exe`, `keepassxc.exe`, `enpass.exe`, `lastpass.exe`, `dashlane.exe`, `credentialuibroker.exe`, `consent.exe`, `logonui.exe` |
| `high_risk_processes` | `cmd.exe`, `powershell.exe`, `pwsh.exe`, `windowsterminal.exe`, `wt.exe`, `regedit.exe`, `mmc.exe`, `diskmgmt.msc`, `taskmgr.exe` |
| `messaging_processes` | `line.exe`, `teams.exe`, `ms-teams.exe`, `slack.exe`, `discord.exe`, `telegram.exe`, `wechat.exe`, `weixin.exe`, `wxwork.exe`, `dingtalk.exe`, `feishu.exe`, `lark.exe`, `qq.exe`, `outlook.exe`, `olk.exe`, `thunderbird.exe` |
| `high_risk_hotkeys` | `alt+f4`, `shift+delete`, `win+r`, `win+x`, `ctrl+alt+delete`, `ctrl+shift+escape` |
| `messaging_send_hotkeys` | `enter`, `ctrl+enter`, `alt+s` |
| `allowed_launch_apps` | `notepad`, `calc`, `mspaint`, `explorer`, `chrome`, `msedge`, `code`, `firefox`, `winword`, `excel`, `powerpnt`, each also with `.exe` |
| `protected_path_prefixes` | `C:\Windows`, `C:\Program Files`, `C:\Program Files (x86)`, `C:\ProgramData\Microsoft\Windows`, `C:\Boot`, `C:\Recovery` |

How the title, button and messaging lists combine the three languages: [Languages](#languages).

### Window title and button patterns

```yaml
sensitive_window_title_patterns:
  - "(?i)password\\s*manager"
  - "(?i)vault\\s*unlocked"
  - "(?i)recovery\\s*(key|phrase|seed)"
  - "(?i)seed\\s*phrase"
  - "(?i)private\\s*key"
  - "パスワードマネージャー"
  - "シークレットリカバリーフレーズ"
  - "秘密鍵"
  - "助记词"
  - "私钥"
  - "密码管理器"

high_risk_element_patterns:
  - "(?i)\\b(pay|checkout|purchase|buy\\s*now|confirm\\s*order|place\\s*order|transfer|wire|withdraw|submit\\s*payment)\\b"
  - "(?i)\\b(delete|remove\\s*permanently|erase|format|uninstall|reset\\s*all|empty\\s*trash|destroy|terminate)\\b"
  - "(?i)\\b(send|publish|post\\s*now|broadcast|reply\\s*all|approve|authorize|grant\\s*access)\\b"
  - "(?i)^\\s*(buy|donate|submit|post|remove|discard|install)\\b\\S*(\\s+\\S+){0,3}\\s*$"
  - "(?i)\\b((make|confirm|submit|complete)\\s*(a\\s*)?payment|(complete|submit)\\s*order|order\\s*now|top\\s*up|add\\s*funds|place\\s*bid|confirm\\s*(deletion|removal|booking|subscription))\\b"
  - "(?i)\\b(close\\s*account|deactivate|cancel\\s*(subscription|membership)|factory\\s*reset|wipe|clear\\s*(history|data|browsing\\s*data)|empty\\s*recycle\\s*bin|allow\\s*access)\\b"
  - "(今すぐ)?(支払う|決済|振込|出金|購入を確定|注文を確定|チャージ|送金)"
  - "(完全に)?(削除|消去|初期化|フォーマット|アンインストール|退会|すべてリセット)"
  - "(送信|一斉送信|投稿|公開|全員に返信|承認|アクセスを許可)"
  - "(立即)?(支付|付款|结算|转账|提现|下单|确认付款|确认转账|充值)"
  - "(永久)?(删除|清空|格式化|卸载|注销|销毁|重置全部)"
  - "(发送|群发|发布|提交订单|确认提交|授权登录|允许访问)"
```

The shipped file has comments between these entries; they are left out here. The fourth button pattern matches only a short name that starts with one of its words ("Submit", "Buy tickets", "Install now"); the same words inside a longer sentence do not match. "OK", "Confirm", "Yes", "Next" and "Continue" are deliberately not in the list, so strict mode does not ask on every dialog.

### Shell and text patterns

```yaml
deny_text_patterns:
  - "(?i)rm\\s+-[a-z]*r[a-z]*f\\s+/"
  - "(?i)rm\\s+-[a-z]*f[a-z]*r\\s+/"
  - "(?i)format\\s+[a-z]:"
  - "(?i)\\b(Format-Volume|Clear-Disk|Initialize-Disk|Remove-Partition|Set-Disk)\\b"
  - "(?i)\\b(Remove-Item|ri)\\b.*-(Recurse|r)\\b.*-(Force|fo)\\b.*(C:\\\\|Users|Windows)"
  - "(?i)\\b(Remove-Item|ri)\\b.*-(Force|fo)\\b.*-(Recurse|r)\\b.*(C:\\\\|Users|Windows)"
  - "(?i)\\b(rd|rmdir)\\b.*/s\\b.*(C:\\\\|Users|Windows)"
  - "(?i)reg\\s+delete\\s+(HKLM|HKEY_LOCAL_MACHINE|HKCR)"
  - "(?i)bcdedit\\s+/delete"
  - "(?i)cipher\\s+/w:"
  - "(?i)net\\s+user\\s+.*\\s+/add"
  - "(?i)diskpart"
  - "(?i)(shutdown\\s+.*[/-](s|r|p|h|f)|Stop-Computer|Restart-Computer)"

high_risk_shell_patterns:
  - "(?i)\\b(rm|del|erase|rmdir|rd|Remove-Item|Move-Item|Set-ItemProperty|Set-Content|Add-Content|Out-File|WriteAllText|WriteAllLines|WriteAllBytes|reg(?:\\.exe)?\\s+add|reg(?:\\.exe)?\\s+delete|sc(?:\\.exe)?\\s+delete|sc(?:\\.exe)?\\s+config|Stop-Process|taskkill|netsh|icacls|takeown|winget\\s+uninstall|choco\\s+uninstall)\\b"
  - "(?i)\\b(git\\s+push\\s+--force|git\\s+reset\\s+--hard|curl.*\\|\\s*(sh|bash|iex)|Invoke-Expression|\\biex\\b)\\b"
  - "(?i)\\[(System\\.)?IO\\.(Directory|File)\\]::(Delete|Move)\\b"
  - "(?i)\\.Delete\\(\\s*(\\$true|\\$false)?\\s*\\)"
  - "(?i)\\brobocopy(\\.exe)?\\b[^\\r\\n;|&]*\\s/(MIR|PURGE|MOVE|MOV)\\b"
  - "(?i)\\b(shutil\\.rmtree|os\\.remove|os\\.unlink|os\\.rmdir|os\\.removedirs|rmtree\\(|unlink\\()"
  - "(?i)\\bfs\\.(rm|rmdir|unlink)(Sync)?\\(|\\b(rmSync|rmdirSync|unlinkSync)\\(|\\brimraf\\b"
  - "(?i)\\bgit\\s+(clean\\b|stash\\s+(drop|clear)\\b|branch\\s+-D\\b)"
  - "(?i)\\b(Clear-Content|Clear-Item|Clear-RecycleBin|Remove-ItemProperty|Clear-EventLog|Remove-EventLog|sdelete(64)?)\\b"
  - "(?i)\\bwevtutil(\\.exe)?\\s+(cl|clear-log)\\b"
  - "(?i)(?:^|[\\s;|&({])ri\\s"

input_control_shell_patterns:
  - "(?i)\\b(SendKeys|SendWait|AppActivate)\\b"
  - "(?i)\\b(SendInput|keybd_event|mouse_event|SetCursorPos|SetForegroundWindow|FindWindow(Ex)?[AW]?|GetDlgItem|EnumWindows)\\b"
  - "(?i)\\b(PostMessage|SendMessage|SendNotifyMessage|SendMessageTimeout|PostThreadMessage)[AW]?\\b"
  - "(?i)\\buser32(\\.dll)?\\b"
  - "(?i)\\bWScript\\.Shell\\b"
  - "(?i)\\b(UIAutomationClient|UIAutomationTypes|UIAutomationCore|System\\.Windows\\.Automation|AutomationElement|InvokePattern)\\b"
  - "(?i)\\b(pyautogui|pywinauto|pynput|pydirectinput|robotjs|nircmd|autohotkey\\w*|autoit\\w*)\\b"
  - "(?i)\\bctypes\\b[\\s\\S]*\\b(windll|WinDLL|oledll)\\b"
  - "(?i)\\bDllImport\\b"
  - "(?i)(?:^|[\\s;|&(\"'\\\\/])(wscript|cscript|mshta)(\\.exe)?(?:$|[\\s;|&)\"'])"
```

The second group of `high_risk_shell_patterns` catches deletes and overwrites that the cmdlet names do not: the .NET file API, the `Delete()` method of a file or folder object, `robocopy` with `/MIR`, `/PURGE`, `/MOVE` or `/MOV`, the delete calls of Python and Node, `git clean`, `git stash drop|clear`, `git branch -D`, a few cmdlets and tools that clear things, and `ri`, the PowerShell alias of `Remove-Item`. `input_control_shell_patterns` lists commands that send keyboard or mouse input, post window messages or drive the windows of other programs: such a command can operate anything on the desktop, including the server's own approval prompt and windows that the GUI tools refuse to touch. Both lists are text patterns: a command that builds the same call from pieces at run time, or a script file that contains it, is not matched.

The deny patterns are matched anywhere in the text, so they also apply to text the AI types into an ordinary window: typing the word `diskpart` into Notepad is denied. Several of them fix the order of the parts: switches before the path for `Remove-Item` and `rd`, the drive right after `format`, the hive right after `reg delete`, `/w:` right after `cipher`, `/add` after the account name, switches before the target for `rm`. The built-in [argument-order rule](#built-in-rules) denies the same commands with their parts in any other order, with the same switches and the same targets. For example `Remove-Item C:\projects\old -Recurse -Force` is denied like `Remove-Item -Recurse -Force C:\projects\old`, because the path contains `C:\`; the same command for `D:\projects\old` is not denied in either order.

### Redaction rules

| Name | Matches |
| --- | --- |
| `PRIVATE_KEY` | PEM private-key blocks |
| `OPENAI_OR_API_KEY` | Tokens starting with `sk-`, `AIza`, `ghp_` or `xoxb-`/`xoxa-`/`xoxp-`/`xoxr-`/`xoxs-` |
| `BANK_CARD` | Visa, Mastercard, UnionPay and American Express number shapes (no checksum test) |
| `JP_MY_NUMBER` | Japanese My Number: 12 digits, half- or full-width, with optional separators |
| `CN_ID_CARD` | Chinese 18-character resident ID number |

A match is replaced with `[REDACTED:<NAME>]`. If the pattern has a named group `(?P<mask>…)`, only that group is replaced. Separately from these rules, the server always replaces its own secrets (local bearer token, OAuth client secret, signing secret, tunnel keys, guest-agent token, console key, and up to 512 recent OAuth tokens and client secrets) with `[REDACTED:RUNTIME_SECRET]`. `enable_pii_redaction: false` does not turn that off.

## Levels

| Level | Serialized as | Decision | Default mode | Strict mode |
| --- | --- | --- | --- | --- |
| L0 read-only | `L0_READ_ONLY` | allow | runs | runs |
| L1 low risk | `L1_LOW` | allow | runs | runs |
| L2 medium risk | `L2_MEDIUM` | allow | runs | runs |
| L3 high risk | `L3_HIGH_APPROVAL` | approve | **runs without asking** | waits for a person; denied after `default_approval_timeout_sec` |
| L4 always denied | `L4_DENY` | deny | `POLICY_DENIED` | `POLICY_DENIED` |

In strict mode, a prompt that is still waiting when you press the emergency stop or take over control is denied at once (`APPROVAL_DENIED`) and stays denied after you resume. When you turn on look only, it ends with `LOOK_ONLY`.

## Decisions by action

| Action | L0–L2 (runs) | L3 (asks only in strict mode) | L4 (always denied) |
| --- | --- | --- | --- |
| Observe, find, read, zoom, point, list windows, status, notify, wait, read clipboard | L0 | | Observing, or looking into, a sensitive or own window; the text of a window as a whole while a sensitive dialog of it is open; `wait` for a file that must not be read |
| Click | L1 | Inside a `high_risk_processes` window; on a control whose name, automation ID, or both joined match `high_risk_element_patterns` | Sensitive or own window, console or consent window, password field, rate limit |
| Type | L1 | Into a `high_risk_processes` window; `press_enter` in a `messaging_processes` window; Enter (`press_enter` or a line break in the text) in a control whose name or ID matches `high_risk_element_patterns`; a target, or with no target the focused control, that is not a text field and matches them | Text matching a deny pattern or built-in rule, password field (targeted, or holding the keyboard focus when the call has no target), sensitive or own window, rate limit |
| Hotkey | L1 | Chord in `high_risk_hotkeys` (any window); `messaging_send_hotkeys` in a messaging app; in strict mode on the host desktop, a chord with Enter or Space while a control matching `high_risk_element_patterns` has the focus (Space not in a text field), or while the focused control cannot be determined, as for every window in the background | Sensitive or own window, rate limit |
| Scroll, move the pointer | L1 | | Sensitive or own window |
| Drag | L2 | Start or end window is a `high_risk_processes` window | Start or end window sensitive or own, rate limit |
| Window control (focus, minimize, maximize, restore, move, put into a half or quarter, lock) | L1 | `close` (always) | Own or console windows; sensitive windows (every operation except `unlock_target`) |
| Launch an app or address | L1: `http`/`https` address that is not loopback; allow-listed app without risky arguments | Loopback address; script interpreter or script file; allow-listed app with risky arguments; a command line that changes the MCP servers of an AI client, see below (no grant); any other app | Deny pattern or built-in rule in the command line, bare interactive interpreter, `blocked_processes`, reference to the server's own files or console, starting this program as a server or guest agent or with `connect` |
| Write clipboard | L1 | | Text matching a deny pattern or built-in rule, rate limit (text); a file that must not be read, or a folder that holds one or a link |
| Shell command (`shell_start`, `shell_input`) | L2 | Matches `input_control_shell_patterns` (no grant) or `high_risk_shell_patterns`; changes the MCP servers of an AI client, see below (no grant) | Deny pattern or built-in rule, bare interactive interpreter, reference to the server's own files or console, starting this program as a server or guest agent or with `connect`, working folder inside the data folder, rate limit |
| End a shell session | L2 | | |
| File write (`fs_write`, `fs_edit`, `doc_excel_write`, `doc_word_write`) | L2 | The configuration of an AI client, see below (no grant) | Under `protected_path_prefixes` or the built-in copy of the six folders; the server's `policy.yaml`, `config.json`, `oauth\`, `oauth_store.json`, `tsnet_state\` or active `--config` file and its `.json.tmp` save copy; the Chrome extension's `chrome-bridge\`, `chrome-extension\` and `chrome-host\` in `%LOCALAPPDATA%\DeskUse`; device paths; outside `allowed_roots` when set; rate limit |
| File read (`fs_read`, `fs_search`, `doc_*_read`, `doc_csv_query`) | L0 | | The server's `config.json`, `oauth\`, `oauth_store.json`, `tsnet_state\` or active `--config` file and its `.json.tmp` save copy, and the Chrome bridge's `chrome-bridge\` (pipe tokens) in `%LOCALAPPDATA%\DeskUse` (`fs_search` skips them inside a folder before opening them); device paths |
| List a folder (`fs_list`) | L0, no policy check | | |
| Browser tools | L0 (list tabs, read a tab, scrape); L1 (navigate to a web address) | Navigate to a loopback address, or a host name that resolves to a loopback address, that is not the server's own | Non-`http(s)` addresses; the console, API and OAuth addresses; for `browser_scrape`, any loopback address and any host name that resolves to one; reading a tab with a sensitive title; rate limit (navigate) |
| Switch isolation mode, request a human | L0 when the mode does not change / L0 | Every switch to another mode (no grant) | Switch to `sandbox` or `hyperv` when no guest agent is configured (checked before the policy); rate limit |

Notes on this table:

- When a click has both a live control under the pointer and the control that the call named (by number or with `find`), both are checked and the stricter decision wins.
- **The configuration of an AI client** says which programs that client starts, also by itself at certain moments (hooks), so a write to it is like one to autostart. The rule `client_config_write` knows these files by name, in any folder: `.claude.json`, `.mcp.json`, `mcp.json`, `mcp-config.json`, `mcp_config.json`, `claude_desktop_config.json`, `cline_mcp_settings.json`, `hooks.json`, `.claude\settings.json`, `.claude\settings.local.json`, `.codex\config.toml` and `.gemini\settings.json`, and those that `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `CLINE_MCP_SETTINGS_PATH` name. The prompt shows the text that is to be written. Dots and spaces at the end of a name do not count, as for Windows itself. Shell commands and the command line of `launch_app` fall under it when they run `mcp add`, `mcp remove` or the like of a client's own command, also under the name of its package or behind `npx`, `cmd /c` and the like, or `--add-mcp`; and when they write one of these files: after `>`, with a command such as `Set-Content`, as the target of `copy`, a download or `sed -i`, or with the usual calls of .NET, Node and Python. These are patterns in the text: a name that is put together while the command runs or held in a variable, a folder that was changed before, and what stands in a script are not seen. Neither are other programs that write files, such as git, tar, robocopy or a formatter, nor a file of such a name that is copied into a folder which does not say that a client looks there (`cp template/.mcp.json D:\proj`).
- After an approval in strict mode the target is looked at again. If another window or control is there now, nothing is done and the call fails with `STALE_ELEMENT`.
- The password-field rule needs a control: the one the call names by number or with `find`, the control found at the given position, or, for a `type` call without a target, the control that has the keyboard focus. When `type` has to click its target first, the control that has the focus after the click is checked too, so a label does not lead text into a password field. The check of the focus runs on the host desktop only; if the focused control cannot be determined (no answer within 400 ms, no UI Automation, an error for the focused control, or a password flag that cannot be read), the call fails with `STALE_ELEMENT` and types nothing. If UI Automation answers that no control has the focus, the text is typed unchecked. Hotkeys and clipboard writes are not checked against password fields, so pasting into a focused password field with Ctrl+V is not stopped.
- For the Enter and Space rating of strict mode, one of the two keys anywhere in the chord is enough: `shift+enter` and `a+space` count like `enter` and `space`. This holds for `chrome_key` too, with the element that has the focus in the page.
- A chord from `high_risk_hotkeys` is pressed once per call, with or without strict approvals: a call with `repeat` above 1 fails with `INVALID_PARAMS`.
- On the host desktop, hotkeys, scrolling, moving the pointer, the `focus_window` action and `window_control` refuse sensitive windows before the policy is asked. `window_control` refuses them for every operation that takes a window, including `lock_target`, with `window_control '<operation>' on blocked/sensitive window '[REDACTED_SENSITIVE_WINDOW]' (<program>) is forbidden.` `window_control` checks the window, its top-level window and the window that owns it, and refuses a handle it cannot describe (`WINDOW_NOT_FOUND`). The policy's own refusals of a click, typing or a hotkey in such a window name the program, not the title: `Clicking a blocked/sensitive window (<program>) is forbidden.`, `Typing into a blocked/sensitive window (<program>) is forbidden.`, `Sending a hotkey to a blocked/sensitive window (<program>) is forbidden.`
- `browser_navigate` is rated like opening the same address with `launch_app`, and the "allow similar" grant is never offered for a loopback address. A host name is first looked up (at most 1.5 seconds); one that resolves to a loopback address is rated like a loopback address. `launch_app` rates an address by its text only.
- Paths are resolved before they are compared: relative paths, `..`, symbolic links and junctions, `\\?\` and `\\.\` prefixes (with `UNC\`), `\\localhost\C$` shares and NTFS stream suffixes. For the refusing checks (the server's own files, protected system folders, the shell working folder), a drive share `\\<any host>\C$\…` is also checked as `C:\…`. Raw device paths such as `\\.\PhysicalDrive0`, and every `\\?\` or `\\.\` name that is not a drive letter or `UNC\`, are denied (rule `device_path_blocked`). Hard links and other shares that expose a protected file under another path are not recognized.
- In the `sandbox` and `hyperv` isolation modes the host sees no window information for GUI actions, so the window and program rules do not fire (see [isolation modes](../concepts/isolation-modes.md)).

## Launch allow-list rules

- A **bare name** (no `\` or `/`) is allow-listed when it is in `allowed_launch_apps`.
- A **path** is allow-listed only if it ends in `.exe`, its file name or full path is in the list, and it lies directly in `%SystemRoot%`, `%SystemRoot%\System32` or `%SystemRoot%\SysWOW64`, or anywhere under `%ProgramFiles%` or `%ProgramFiles(x86)%`. Network paths never qualify.
- **Risky arguments** for an allow-listed app: any argument that names an executable, script, installer or shortcut file, or a loopback address. Explorer with any argument counts as risky.
- **Script interpreters** are never allow-listed: `cmd`, `powershell`, `powershell_ise`, `pwsh`, `wt`, `windowsterminal`, `conhost`, `wscript`, `cscript`, `mshta`, `python`, `python3`, `pythonw`, `py`, `node`, `deno`, `bun`, `bash`, `sh`, `zsh`, `wsl`, `msiexec`, `regsvr32`, `rundll32`, `certutil`, `bitsadmin`, `cmdkey`, `msbuild`, `installutil`, `forfiles`, `pcalua`, `reg`, `sc`, `net`, `schtasks`, `diskpart`, `bcdedit`, `vssadmin`, `wbadmin`, `wmic`, `format`, `cipher`, `shutdown`.
- **Script files** are targets ending in `.bat`, `.cmd`, `.ps1`, `.psm1`, `.psd1`, `.vbs`, `.vbe`, `.js`, `.jse`, `.wsf`, `.wsh`, `.hta`, `.msi`, `.msp`, `.scr`, `.pif`, `.cpl`, `.reg`, `.msc`, `.jar`, `.inf`, `.py`, `.pyw`, `.lnk`, `.url`, `.appref-ms`, `.settingcontent-ms`, `.chm` or `.gadget`, and targets starting with `shell:`, `ms-msdt:`, `search-ms:`, `search:`, `javascript:` or `vbscript:`.
- Launched programs start in `%SystemRoot%\System32` as their working folder.
- Interpreters, script files, non-allow-listed apps and allow-listed apps with risky arguments are placed in a Job Object and killed on an emergency stop or takeover. Allow-listed apps and opened web addresses are not tracked and stay open.

## Built-in rules

These are compiled into the program and apply in every mode whatever `policy.yaml` says. They are checked on shell commands, launch command lines, typed text and clipboard writes, each in three forms: as written, with PowerShell backticks removed, and with cmd carets removed. PowerShell `-EncodedCommand` payloads (including the short forms of the switch) are decoded and checked the same way; a payload that is not valid base64, or that contains another encoded command, is denied. A denial is reported with the rule `shell_forbidden_command` (`shell_forbidden_encoded_command` for a decoded payload).

How far into a command a rule looks differs per rule, so the last column says where the command must be written for the rule to see it.

| Rule | Denies | Where it is recognized |
| --- | --- | --- |
| Disk and volume | `Format-Volume`, `Clear-Disk`, `Initialize-Disk`, `Remove-Partition`, `Set-Disk`; `format <drive>:`; `diskpart`; `cipher /w:` | Anywhere in the text, also inside `cmd /c …`, `powershell -Command …` and quotes |
| Registry | `reg delete` on `HKLM`, `HKEY_LOCAL_MACHINE`, `HKCR`, `HKEY_CLASSES_ROOT` | Anywhere in the text |
| Accounts | `net user … /add`; `net localgroup administrators … /add` | Anywhere in the text |
| Shutdown | `Stop-Computer`, `Restart-Computer`; `shutdown` with `/s`, `/r`, `/p`, `/h`, `/g`, `/sg` or `/f` | Anywhere in the text |
| Argument order | The commands of the deny patterns above whose parts the patterns expect in a fixed order, in any other order: `Remove-Item` or `ri` with `-Recurse` (`-r`) and `-Force` (`-fo`) and an argument containing `C:\`, `Users` or `Windows`; `rd` or `rmdir` with `/s` and such an argument; `format` with switches before the drive; `net user … /add`, `net localgroup … administrators … /add` with `/add` anywhere; `reg delete` with switches before an `HKLM` or `HKCR` hive; `cipher` with switches before `/w:`; `rm` with `-r` and `-f` (separate or combined, for example `-rfv`) on `/`, `/*`, `~`, `$HOME`, a drive root, or the `Windows`, `Users` or `Program Files` folder of a drive | The command name anywhere among the words of a command segment, including words inside a script block; a quoted argument that contains spaces is read as a command line of its own (`cmd /c "…"`, `powershell -Command "…"`). So a command that only prints or searches for such text, such as `echo rd /s C:\Users`, is denied too |
| Boot and recovery | `bcdedit /delete`, `/deletevalue`, `/set`; `vssadmin delete shadows`; `wbadmin delete`; `wmic shadowcopy delete` | Only as the first word of a command segment (after an optional `&`, `.` or `call`). Wrapped in `cmd /c …` or `powershell -Command …`, or quoted, they are not recognized: `cmd /c vssadmin delete shadows /all` runs as an ordinary L2 command. (`bcdedit /delete` is also in the shipped `deny_text_patterns`, which match anywhere.) |
| Defender | `Set-MpPreference` with a `-Disable…` switch whose name contains `Realtime`, `Behavior` or `IOAV` | Only as the first word of a command segment, as for boot and recovery: `powershell -Command Set-MpPreference -DisableRealtimeMonitoring $true` is not recognized |
| Catastrophic deletes | Recursive `rm`, `Remove-Item` or `ri` (`-Recurse` or a prefix of it, `--recursive`, `-rf`), `rd` or `rmdir` with `/s`, `del` or `erase` with `/s` and `/q` or `/f`, in any argument order, whose target as written is a drive root, `~`, `$HOME`, the user profile or system drive variables, or a path under `C:\Windows`, `C:\Program Files`, `C:\Program Files (x86)`, `C:\Users`, `C:\Boot`, `C:\Recovery` | As the first word of a command segment, or after an unquoted `cmd /c` (`/r`, `/k`) or `powershell -Command` (`pwsh`). Relative paths are not resolved against the working folder |
| Bare interpreters | `cmd`, `cmd /k`, `powershell` or `pwsh` without a command or with `-NoExit`, `python`, `node`, `bash`, `sh`, `zsh` or `wsl` without a command, or with an interactive switch (shell commands and launches) | Each command segment |
| Console and API | Any `/api/local/…` path; any loopback address pointing at `/ui`, `/api/local/` or `/oauth`; in shell commands and launches, also any loopback address on the server's own port | Anywhere in the text |
| Own files | In shell commands and launches: a command line that mentions the data folder or `DeskUse\` together with `config.json`, `policy.yaml`, `oauth_store.json`, `oauth\` or `tsnet_state`, or the active `--config` file | Anywhere in the command line |
| Chrome extension files | In shell commands and launches: a command line that names `chrome-bridge`, `chrome-extension` or `chrome-host` as a folder of `%LOCALAPPDATA%\DeskUse` (`DeskUse\chrome-bridge\…`, or the folder name in a command that also names `%LOCALAPPDATA%\DeskUse`), and any command line that contains the native messaging host's name `com.deskuse.chrome_bridge` (its registry key and manifest), rule `protected_self_secret_access`. A folder of the same name elsewhere, the address `chrome-extension://…` and a branch name such as `feat/chrome-extension-bridge` are not affected; a search for the host's name is denied like any other command that contains it | Anywhere in the command line |
| Own server | In shell commands and launches: starting this program with `serve`, with `guest-agent`, or with no subcommand (which serves too), rule `own_server_start_blocked`. The program is recognized by the shipped file name `deskuse`, by the file name of the running executable, by a local path that resolves to it, and by the name of another `deskuse…exe` in its folder. `doctor`, `tools`, `config`, `autostart`, `build-skill`, `benchmark`, `--help` and `--version` are not affected. The Chrome bridge commands `chrome-install`, `chrome-uninstall` and `chrome-status`, and a start as Chrome's native messaging host (a first argument that begins with `chrome-extension:`), are denied the same way under the rule `own_chrome_bridge_command_blocked`, and so is `connect`, which changes what the AI clients on the PC start, under `own_connect_command_blocked`; `help chrome-install` and `help connect` are not | Only in command position: per command of a list or pipeline, after `&`, `.` or `call`, inside `cmd /c`, `powershell -Command`, `Invoke-Expression`, `start`, `Start-Process`, `explorer`, `conhost`, `sudo` and script blocks. A command that only mentions it (`echo`, a search, a commit message) is not denied |
| Shell working folder | A shell started in the data folder, the policy folder, the config folder, `%LOCALAPPDATA%\DeskUse` or a Chrome bridge folder moved with `DESKUSE_CHROME_BRIDGE_DIR`. If no folder is given and the server's own folder is protected, the shell starts in `%USERPROFILE%` (or the temp folder) and the result reports `relocated_cwd`. | The `cwd` of `shell_start` |

All of these are text checks. A command assembled at run time, a script file, a program the patterns do not know, a renamed copy of this program, or a command wrapped where a rule does not look is not recognized. See [why this is not a sandbox](../concepts/security-model.md#always-denied-is-a-pattern-filter-not-a-sandbox).

## Languages

There is one default policy for every build and every UI language. Its lists that are matched against what is on the screen are the union of the English, Japanese and Chinese entries:

| Item | English | Japanese | Chinese |
| --- | --- | --- | --- |
| `sensitive_window_title_patterns` | 5 patterns (`password manager`, `vault unlocked`, `recovery key`, `seed phrase`, `private key` and variants) | `パスワードマネージャー`, `シークレットリカバリーフレーズ`, `秘密鍵` | `助记词`, `私钥`, `密码管理器` |
| `high_risk_element_patterns` | 6 patterns | 3 patterns | 3 patterns |
| `messaging_processes` | `slack.exe`, `discord.exe`, `telegram.exe`, `outlook.exe`, `olk.exe`, `thunderbird.exe` | `line.exe`, `teams.exe`, `ms-teams.exe` | `wechat.exe`, `weixin.exe`, `wxwork.exe`, `dingtalk.exe`, `feishu.exe`, `lark.exe`, `qq.exe` |
| `pii_regex_rules` | `PRIVATE_KEY`, `OPENAI_OR_API_KEY`, `BANK_CARD` | `JP_MY_NUMBER` | `CN_ID_CARD` |

The full lists are under [Shipped values](#shipped-values). The language columns say where an entry comes from, not when it applies: every entry applies whatever language the console or Windows uses. WPS Office (`wps`, `et`, `wpp`) is not in the default `allowed_launch_apps`; add it yourself if you use it ([how](../guides/customize-policy.md)).

These lists reach an existing `policy.yaml` only if you add them; see [File location and reload](#file-location-and-reload).

The server's own windows are recognized the same way in every language. A window is treated as one of the server's own (console, sign-in page, OAuth consent or error page, approval dialog, the terminal the server prints to) when its title contains the brand prefix `DeskUse · ` (with the middle dot and the space after it), whatever follows it. Every title the program sets starts with it, in every language: `DeskUse · Console`, `DeskUse · Approval needed`, `DeskUse · Server`. A window of any other program whose title happens to contain that text, a document named that way for example, is treated the same way. The markers `Gemini WinUse · `, `Gemini WinUse RS `, `Gemini WinUse RS OAuth` and `Gemini WinUse OAuth` cover the windows of copies from before the product was renamed to DeskUse. The comparison ignores ASCII letter case. These titles are built into the program, not read from `policy.yaml`. A title in which the prefix itself is gone (a browser window the user named, an extension that rewrites titles) is not recognized; the pages ask browsers not to translate them, which browsers may ignore.

## How matching works

- **Element keywords:** each `high_risk_element_patterns` regex is tested against the control's UI Automation name, its automation ID, and both joined by a space; one match is enough. The English patterns use word boundaries, so `Sending` does not match `send`. The pattern for short labels matches a name of at most four words that starts with the keyword, whether or not the control has an automation ID. The Japanese and Chinese patterns have no boundaries and match inside longer text. An entry chosen with [`menu`](./tools.md#entries-of-menus) is tested by its own name, and so is every other entry on the way to it: "Tools > Remove account" matches the pattern for short labels, because "Remove account" starts with the keyword. In a menu that Windows draws, the whole way is tested as one name, too.
- **Window titles:** each `sensitive_window_title_patterns` regex is tested against the full window title.
- **Programs:** exact match after lower-casing (`chrome.exe`).
- **Chords:** the same keys, whatever names they have in the call and in the list, and in whatever order the modifiers stand (`del+shift` is `shift+delete`).
- **Commands and typed text:** each `deny_text_patterns`, `high_risk_shell_patterns` and `input_control_shell_patterns` regex is searched anywhere in the text. The two shell lists are also tested against the command with PowerShell backticks and cmd carets removed and with `-EncodedCommand` payloads decoded, like the built-in rules. A command that matches both lists is rated by `input_control_shell_patterns`.

## Session grants (strict approvals)

In strict mode the console offers "Allow similar for 10 min" next to "Allow once" and "Deny" (the minutes follow `session_grant_ttl_sec`); the Windows approval dialog offers only allow once or deny. A server that an app started over stdio has no console, so it asks with the dialog only. Accepting "allow similar" stores a grant under a scope key for `session_grant_ttl_sec`. Later L3 decisions with the same key run without a prompt until it expires.

| Decision | Scope key | Covers |
| --- | --- | --- |
| Click in a high-risk program | `click_proc:<program>` | All clicks in that program |
| Click on a keyword control, or Enter or Space on it (also through `type`) | `click_el:<control name>` | Clicks, Enter and Space on controls with that name, in any program, whichever keyword matched. The key uses the name only: controls without a name all share one key. |
| Type into a high-risk program | `type_proc:<program>` | All typing in that program |
| Enter or send key in a messaging app | `msg_send:<program>` | All sends in that program |
| High-risk hotkey | `hotkey:<chord>` | That chord in any window |
| Launch a non-allow-listed app without arguments | `launch:<file name>` | Launching that file name |
| Close a window | `close:<program>` | Closing any window of that program |
| High-risk shell command | `shell:<high-risk words>`, for example `shell:remove-item` | Shell commands that contain the same high-risk words (what the patterns matched, lower-cased and sorted), **with any arguments**: allowing similar `Remove-Item` calls allows them on other paths too |

Launches of interpreters and script files, launches with risky arguments, non-allow-listed launches with arguments, loopback addresses (opened with `launch_app` or `browser_navigate`) and host names that resolve to a loopback address (opened with `browser_navigate`), shell commands that match `input_control_shell_patterns`, shell commands longer than 6,000 characters, changes of the configuration of an AI client, isolation mode switches, and Enter or Space when the focused control cannot be determined never get a grant.

Grants live in memory. They end when they expire, when the server exits, at every emergency stop or human takeover, whichever way it was started (hotkey, tray, console, or the model calling `request_human`), and when look only is turned on. Resuming does not bring them back; a grant given after the stop is a new decision. Each grant belongs to the stop state of the prompt it answered: an "allow similar" answer that arrives at the same moment as a stop is void. A pause caused by your own mouse or keyboard input (human yield) does not end them.

## Rate limit

`max_actions_per_minute` (300) counts actions in a sliding 60-second window: clicks, typing, hotkeys, drags, launches, browser navigation, text written to the clipboard, shell commands, file writes and isolation mode switches. Looking and reading, scrolling, moving the pointer, window control and files put on the clipboard are not counted. An action counts once, whatever is checked for it, and a step of a batch counts like a single call. When the limit is reached, the next counted action is denied with `rate_limit_exceeded`, and the message says to wait a minute. The limit stops a model that runs in circles; versions up to 2.1.1 allowed 120 and counted a click on a numbered element twice. A `policy.yaml` that already exists keeps its own number.

## Related

- [Defaults table and security model](../concepts/security-model.md)
- [Customize the policy file](../guides/customize-policy.md)
- [Turn on approval prompts](../guides/strict-approvals.md)
- [Configuration reference](./config.md) for `autonomous_mode`, `allowed_roots` and `control_guard`
- [Reference overview](./index.md)
