# Getting help

DeskUse is a small project with one maintainer. There is no paid support,
and response times are best effort, but these channels are watched:

| You want to... | Go to |
| -------------- | ----- |
| Ask how to set something up or use a feature | [GitHub Discussions](https://github.com/huuufu/deskuse/discussions) |
| Report a bug | [Bug report form](https://github.com/huuufu/deskuse/issues/new?template=bug_report.yml) |
| Tell us whether a client works | [Client compatibility form](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml) |
| Suggest a feature | [Feature request form](https://github.com/huuufu/deskuse/issues/new?template=feature_request.yml) |
| Request or fix a translation | [Translation form](https://github.com/huuufu/deskuse/issues/new?template=translation.yml) |
| Report a security vulnerability | Privately, as described in [SECURITY.md](SECURITY.md). Never in a public issue. |

## Before you ask

1. Run `deskuse doctor` in the folder that contains `deskuse.exe`.
   It reports the version, the UI language in use, the configuration path,
   Windows OCR availability, the tunnel programs it found and whether Chrome's
   DevTools port is reachable. It changes nothing.
2. Read the output in the terminal window. The startup banner shows the MCP
   address, the tunnel state, whether approval prompts are on and the pairing
   code. The Console (tray icon, "Open console") shows the same and the recent
   activity. A server that your AI client started over stdio has neither: it
   writes its log lines to standard error, which the client receives.
3. Read [known limitations](https://huuufu.github.io/deskuse/help/known-limitations/)
   and [troubleshooting](https://huuufu.github.io/deskuse/help/troubleshooting/),
   then search existing issues and discussions.

## What to include

- Your DeskUse version (or the commit, for a build from source) and
  Windows build.
- The MCP client you use and how it connects (tunnel URL, local HTTP or stdio).
- The `doctor` output and the relevant terminal output.
- The UI language, if the problem is about text on screen.

**Remove secrets before posting:** pairing codes, OAuth and bearer tokens,
console keys, Tailscale auth keys, Cloudflare tunnel tokens, your public
`*.ts.net` or tunnel URL, and personal folder names in paths. Never attach your
data folder (`%LOCALAPPDATA%\DeskUse`) or its `config.json`.
