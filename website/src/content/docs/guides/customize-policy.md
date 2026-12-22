---
title: "Customize the policy file"
description: "Edit policy.yaml to block apps, add risk keywords in your language, protect folders and limit where the AI may write. Changes apply without a restart."
sidebar:
  label: Customize the policy
  order: 30
---

To change what DeskUse allows, asks about or denies, edit `policy.yaml` in the data folder and save it; the server picks up the change at its next policy check, without a restart.

Remember that L3 rules only ask you when approvals are on (`--strict-approvals`); by default L3 actions run without asking. Adding a pattern to an L3 list changes nothing in the default mode. To stop something in every mode, add it to an L4 list. Every key is described in the [policy reference](../reference/policy.md).

## Where the file is

- Default: `%LOCALAPPDATA%\DeskUse\policy.yaml`.
- With `--config <path>`: `policy.yaml` in the same folder as that `config.json`.
- `policy_path` in `config.json` overrides both.

The server writes the file from its built-in default the first time `serve` starts. To go back to the default, stop the server, delete the file and start the server again.

## How changes are picked up

- Before most policy checks the server compares the file's modification time with the last version it loaded. Save the file, and the next action uses the new rules.
- **A file that does not parse is ignored without any message**, and the previous rules stay active. A regular expression that does not compile is dropped with a warning in the server's log; the rest of the list still works.
- **A misspelled or missing key is not an error.** That list is simply empty. Only five lists get their shipped entries back automatically (see [what you cannot remove](#what-you-cannot-remove)).
- The only check that reports a broken file is a restart: `serve` stops with `failed parsing policy YAML at <path>`.

So after an edit, restart the server once if you want to be sure the file is valid.

## Writing patterns

- Regex lists use the Rust `regex` syntax. Look-around (`(?=…)`, `(?<!…)`) and back-references are not supported.
- Start a pattern with `(?i)` to ignore case.
- In YAML double quotes, write every backslash twice: `"(?i)\\bpayroll\\b"`. In single quotes, write it once: `'(?i)\bpayroll\b'`.
- `\b` (word boundary) works for English and other space-separated languages. Do not use it around Japanese or Chinese words; the shipped patterns for those languages have none.
- Program names are matched as whole, lower-cased names, including `.exe`. Find the name in Task Manager's **Details** tab.
- When you add to a list, keep its existing entries. The snippets below show only the lines to add; a list you replace with only your entry loses the others, except in the five lists that are re-added.

## Recipes

### Block an app

Add the program to `blocked_processes`. Its windows are then blacked out in every screenshot, the AI cannot click, type, scroll, drag or send hotkeys into them, and launching it by name is denied. Focusing, minimizing, moving or closing its windows with `window_control` is denied as well.

```yaml
blocked_processes:
  # … keep the shipped entries …
  - "examplevault.exe"
```

### Hide windows by title

Add a pattern to `sensitive_window_title_patterns`. Useful for apps that run in a browser, which the program-name rules cannot see.

```yaml
sensitive_window_title_patterns:
  # … keep the shipped entries …
  - "(?i)online\\s*banking"
  - "(?i)\\bpayroll\\b"
```

The pattern is tested against the whole window title. For a browser that is the title of the active tab only.

### Add risk keywords in your language

The shipped `high_risk_element_patterns` cover English, Japanese and Chinese in every build. With strict approvals, clicks on controls whose name matches ask you first. To cover another language, add its words:

```yaml
high_risk_element_patterns:
  # … keep the shipped entries …
  - "(?i)\\b(bezahlen|kaufen|jetzt\\s*kaufen|überweisen|löschen|senden|veröffentlichen)\\b"
  - "(?i)\\b(payer|acheter|supprimer|envoyer|publier)\\b"
```

A `policy.yaml` written by an older version keeps the keyword list it was created with: English plus the language of that build, without the newer English entries such as Submit, Buy, Remove and Install. This list is not re-added when the file loads. Copy the current entries from `policy.sample.yaml` in the release folder, or delete `policy.yaml` so that the server writes the new default at its next start (your own changes are lost then).

### Add a chat or mail app

`messaging_processes` makes Enter and the send shortcuts in that program an L3 action:

```yaml
messaging_processes:
  # … keep the shipped entries …
  - "examplechat.exe"
```

### Add an app to the launch allow-list

Launching an app on `allowed_launch_apps` is L1. Launching any other app is L3, which asks only with strict approvals:

```yaml
allowed_launch_apps:
  # … keep the shipped entries …
  - "examplewriter"
  - "examplewriter.exe"
```

Add both spellings, because the name is compared exactly. A target given as a full path counts only if it ends in `.exe` and lies under `%ProgramFiles%`, `%ProgramFiles(x86)%` or directly in the Windows system folders. The list also decides what a stop ends: an app outside the list that the AI starts, like a script or interpreter it starts, is tracked and ended on an emergency stop or a pause (**Pause AI**), together with the AI's shell sessions. An allow-listed app it starts keeps running, unless it was started with executable, script or loopback-URL arguments (or is `explorer` with any argument). Tracking follows the process the server started, so a program that hands its window to another process (for example one that was already open) can keep running. Script interpreters such as `cmd`, `powershell` or `python` are never treated as allow-listed, whatever the list says.

### Deny a command everywhere

Add a pattern to `deny_text_patterns` to make it L4 in every mode:

```yaml
deny_text_patterns:
  # … the shipped entries are re-added anyway …
  - "(?i)\\bgit\\s+push\\b"
```

These patterns are also checked against text the AI types into any window and against clipboard writes. A broad pattern such as `(?i)push` would stop the AI from typing the word "push" into a document.

### Ask before more shell commands (strict approvals)

`high_risk_shell_patterns` makes matching shell commands L3. For example, to be asked before copies, downloads and program starts:

```yaml
high_risk_shell_patterns:
  # … the shipped entries are re-added anyway …
  - "(?i)\\b(Copy-Item|copy|xcopy|robocopy|Invoke-WebRequest|iwr|Start-Process)\\b"
```

This has an effect only with `--strict-approvals`. "Allow similar" given on such a command covers later commands that contain the same matched words, with any arguments.

`input_control_shell_patterns` is the second L3 list for shell commands: commands that send keyboard or mouse input or drive other windows. A match is asked every time and never gets "allow similar". Add a pattern there for an automation tool you use that the shipped list does not name:

```yaml
input_control_shell_patterns:
  # … the shipped entries are re-added anyway …
  - "(?i)\\bmy-automation-tool\\b"
```

Both lists are matched against the command as written, with PowerShell backticks and cmd carets removed, and with `-EncodedCommand` decoded. A command that builds the call at run time, or a script file that contains it, is not matched.

### Protect a folder from the file tools

Add the folder to `protected_path_prefixes`. Writes through `fs_write`, `fs_edit` and the Excel and Word writers anywhere under it are then denied:

```yaml
protected_path_prefixes:
  # … the shipped entries are re-added anyway …
  - "D:\\Photos"
```

Shell commands are not checked against this list. To keep a folder away from the shell as well, use Windows permissions or a separate account ([run it in a VM](./run-in-a-vm.md)).

### Limit where the file tools may write

`allowed_roots` is a key of `config.json`, not of `policy.yaml`. When it is set, file-tool writes outside these folders are denied:

```json
{
  "system_tools": {
    "allowed_roots": ["C:\\Users\\<you>\\Documents\\ai-work"]
  }
}
```

Merge this into your existing `config.json` instead of replacing the file, and restart the server: `config.json` is read only at start. `allowed_roots` does not limit reads, folder listings, shell commands or GUI actions.

### Change the rate limit

Change the value of the existing key:

```yaml
max_actions_per_minute: 60
```

The default is 300. It is there to stop a model that runs in circles; a batch of 50 steps counts every step that the policy rates. A `policy.yaml` that was created by version 2.1.1 or older keeps its value of 120, which such batches can reach in normal work: raise it if actions fail with `Exceeded action rate limit`.

`0` turns the limit off. It counts the actions that the policy rates, not every tool call ([details](../reference/policy.md#rate-limit)).

### Change approval timing (strict approvals)

Change the values of the existing keys:

```yaml
default_approval_timeout_sec: 120
session_grant_ttl_sec: 300
```

The first is how long a prompt waits before the action is denied, the second how long an "allow similar" grant lasts.

### Add a redaction rule

Add an entry with a `name` and a `pattern` to `pii_regex_rules`. A match in text sent to the model becomes `[REDACTED:<name>]`. If the pattern has a group named `mask`, only that group is replaced.

```yaml
pii_regex_rules:
  # … keep the shipped entries …
  - name: "EMAIL"
    pattern: "[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\\.[A-Za-z]{2,}"
```

Redaction applies to text only. It does not change screenshots.

## What you cannot remove

Every time the file is loaded, the shipped entries of these five lists are added back in memory, even if you deleted them from the file:

- `blocked_processes`
- `deny_text_patterns`
- `high_risk_shell_patterns`
- `input_control_shell_patterns`
- `protected_path_prefixes`

The built-in rules compiled into the program (disk and boot commands, catastrophic deletes, bare interactive shells, starting this program as a server or guest agent, the server's own files and console) cannot be turned off from the file at all. They are listed in the [policy reference](../reference/policy.md#built-in-rules).

Everything else can be removed, on purpose or by mistake: the sensitive title patterns, the risk keywords, the messaging apps, the hotkey lists, the launch allow-list and the redaction rules. `enable_pii_redaction: false` turns off the redaction rules; the server's own secrets are still scrubbed. The keys `enable_human_yield` and `enable_amber_border` in `policy.yaml` have no effect; use the `control_guard` keys in `config.json`.

## What the AI cannot do to the policy

- Write `policy.yaml` or `config.json` with its file tools: denied in every mode.
- Run a shell command or launch a program whose command line mentions the data folder together with `policy.yaml`, `config.json`, the OAuth store or the Tailscale state: denied.
- Start a shell inside the data folder: denied.
- Open the local console or its API: denied.
- Start another copy of this program as a server or guest agent from the shell or launch tools: denied.

The AI can read `policy.yaml` with `fs_read`, which lets it see your rules. The shell checks match text, so they are not a guarantee; the [security model](../concepts/security-model.md#always-denied-is-a-pattern-filter-not-a-sandbox) explains the limits.

## Related

- [Policy reference](../reference/policy.md)
- [Turn on approval prompts](./strict-approvals.md)
- [Security model and defaults table](../concepts/security-model.md)
- [How-to guides](./index.md)
