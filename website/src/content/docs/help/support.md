---
title: "Get help and report problems"
description: Where to ask questions about DeskUse, how to file a useful bug report, and how to report a security problem privately.
sidebar:
  label: Get help
  order: 60
---

Ask questions in GitHub Discussions, report bugs and client results with the issue forms, and report security problems only through the repository's private "Report a vulnerability" form, never in a public issue.

DeskUse is a small project with one maintainer. There is no paid support, and response times are best effort.

## Where to go

| You want to | Go to |
| --- | --- |
| Ask how to set something up or use a feature | [GitHub Discussions](https://github.com/huuufu/deskuse/discussions) |
| Report a bug | [Bug report form](https://github.com/huuufu/deskuse/issues/new?template=bug_report.yml) |
| Say whether an AI client works, or does not | [Client compatibility form](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml) |
| Suggest a feature | [Feature request form](https://github.com/huuufu/deskuse/issues/new?template=feature_request.yml) |
| Ask for a language, or fix a translation | [Translation form](https://github.com/huuufu/deskuse/issues/new?template=translation.yml) |
| Report a security vulnerability | [Report a vulnerability](https://github.com/huuufu/deskuse/security/advisories/new), privately. See [below](#report-a-security-problem-privately). |

Blank issues are turned off: every issue starts from one of the forms.

## Before you ask

1. Run `doctor` and keep its output:

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   It prints one JSON report and changes nothing.
2. Look up the exact message in [Troubleshooting](./troubleshooting.md) and the [error code reference](../reference/error-codes.md).
3. Check [Known limitations](./known-limitations.md) and the [FAQ](./faq.md). Some behavior is a documented gap, not a fault.
4. Search the existing issues and discussions.

## File a useful bug report

The [bug report form](https://github.com/huuufu/deskuse/issues/new?template=bug_report.yml) asks for these. Have them ready:

| Field | Where to get it |
| --- | --- |
| DeskUse version | `deskuse.exe --version` |
| Windows version and build | Run `winver` |
| MCP client | The client's name and version, for example Claude Code or the Gemini app |
| Transport | stdio, local HTTP, or HTTP through a tunnel |
| Tunnel mode | `auto` (default), `tsnet`, `tailscale`, `quick`, `named` or `none` |
| Approval mode | Default (no prompts) or `--strict-approvals` |
| What happened | The exact error text, including its code, for example `FOCUS_FAILED: …` |
| Steps to reproduce | What you asked the AI and what it called, from your client's tool log |
| `doctor` output | The JSON from the step above, cleaned (see the next section) |
| Console output or logs | See below |

**Where the logs are.** The server's own log is not written to a file. In HTTP mode, `logs\mcp-http.log` in the data folder has one line for each request a client sent to the MCP and OAuth endpoints and the status it got (no arguments, results or tokens), which helps when a client reports a lost connection. To see the server's log lines, start it with `start-deskuse.bat` or from a terminal to see the startup banner and log lines. In stdio mode the log goes to standard error, which your AI client collects; each [client page](../clients/index.md) says where to read it.

## Remove private data first

A public issue is public forever. Before you post, remove:

- pairing codes;
- OAuth tokens (`wuat_…`, `wurt_…`), the local bearer token (`wu_…`) and console keys;
- Tailscale auth keys and Cloudflare tunnel tokens;
- your public MCP URL and tailnet name, including the `tailscale_permanent_mcp_url` line of `doctor`;
- your user name in paths, for example `C:\Users\<you>\…`;
- screenshots that show private windows, messages or documents.

Never attach the data folder (`%LOCALAPPDATA%\DeskUse` by default), `config.json`, `oauth\store.json` or anything from `tsnet_state`. They hold your secrets and tokens in plain text. If you posted a token or a pairing code by mistake, delete the post, then stop the server and delete `oauth\store.json` so that every remote client has to pair again ([revoke access](../concepts/remote-auth.md#revoke-access)).

## Report whether a client works

Every client page is marked untested until someone records a run. A [client compatibility report](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml) with the client name and version, the DeskUse version, the transport, the tool mode and the result is how a page moves to tested. Reports that say "it works" are as useful as failures. See [what "untested" means](../clients/index.md#what-untested-means).

For the Gemini app, also say which step failed (adding the app, the consent page, the first chat, or later) and when. See [what to include for the Gemini app](./gemini-app-connection.md#what-to-include-in-a-report).

## Suggest a feature or a translation

Use the [feature request form](https://github.com/huuufu/deskuse/issues/new?template=feature_request.yml). Describe the problem you want to solve before the change you propose, and say what it would mean for safety: anything that lets the AI do more without asking will be weighed against the [security model](../concepts/security-model.md).

For interface languages and translation fixes, use the [translation form](https://github.com/huuufu/deskuse/issues/new?template=translation.yml). To contribute code, read [CONTRIBUTING.md](https://github.com/huuufu/deskuse/blob/main/CONTRIBUTING.md) and [build from source](../guides/build-from-source.md).

## Report a security problem privately

Do not open a public issue, discussion or pull request for a security problem. Report it through the repository's private form:

1. Open the repository's **Security** tab.
2. Choose **Report a vulnerability** ([direct link](https://github.com/huuufu/deskuse/security/advisories/new)).
3. Describe the problem, the affected version, your Windows build, the tunnel mode and client you used, and the steps to reproduce. Remove real tokens, pairing codes and public URLs.

This form is the only channel for security reports; the project does not take them by email. GitHub explains the form in [Privately reporting a security vulnerability](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability).

**What counts.** Getting a token without the pairing code, reaching the local console through a tunnel, the AI changing the server's own policy or secrets, or a stop that does not stop are in scope. Actions the software takes by design, such as running a high-risk action without asking while approvals are off, are not. The full scope is in [SECURITY.md](https://github.com/huuufu/deskuse/blob/main/SECURITY.md#scope); the [threat model](../concepts/threat-model.md) explains the same boundaries.

**What to expect.** The project aims to acknowledge a report within 7 days and to say within 30 days whether it is treated as a vulnerability. It asks for 90 days from the report, or until a fix is released if that is sooner, before public disclosure. Fixes are made for the latest release line only (2.1.x).

Related: [Troubleshooting](./troubleshooting.md) · [FAQ](./faq.md) · [Known limitations](./known-limitations.md) · [Help overview](./index.md)
