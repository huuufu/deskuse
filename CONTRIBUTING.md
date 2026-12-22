# Contributing to DeskUse

Thanks for your interest in improving DeskUse. This guide explains how to
build, test and run the project, and what we look for in a pull request.

By participating you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
Please report security problems privately as described in
[SECURITY.md](SECURITY.md), not in issues or pull requests.

Contents:

- [Ways to contribute](#ways-to-contribute)
- [Repository layout](#repository-layout)
- [Prerequisites](#prerequisites)
- [Build](#build)
- [Test](#test)
- [Formatting and lints](#formatting-and-lints)
- [Running a development instance safely](#running-a-development-instance-safely)
- [Commit messages](#commit-messages)
- [Pull requests](#pull-requests)
- [Adding or changing a UI translation](#adding-or-changing-a-ui-translation)
- [Adding a tool](#adding-a-tool)
- [Security-sensitive areas](#security-sensitive-areas)
- [License of contributions](#license-of-contributions)

## Ways to contribute

- Report bugs and client compatibility results with the
  [issue forms](https://github.com/huuufu/deskuse/issues/new/choose).
- Improve documentation and translations.
- Add tests, especially for policy rules and fail-closed behavior.
- Fix bugs or implement features that have been discussed in an issue.

For anything larger than a small fix, please open an issue or a
[discussion](https://github.com/huuufu/deskuse/discussions) first so we can
agree on the approach before you spend time on it. Issues labeled
[`good first issue`](https://github.com/huuufu/deskuse/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22good%20first%20issue%22)
are a good place to start.

## Repository layout

| Path | Contents |
| ---- | -------- |
| `crates/winuse-common` | Configuration, runtime state, shared models, UI text, skill bundle builder |
| `crates/winuse-security` | Policy engine, approval broker, OAuth 2.1 server, redaction |
| `crates/winuse-win32` | Screen capture, UI Automation, OCR, input, live overlay, tray, autostart, emergency-stop and human-yield guards |
| `crates/winuse-sys` | Shell sessions, file tools, Office/PDF/CSV readers and writers |
| `crates/winuse-browser` | Chrome DevTools client and HTML scraper |
| `crates/winuse-isolation` | Isolation drivers (`host`, guest agent) |
| `crates/winuse-mcp` | MCP protocol, tool registry and dispatch, HTTP server, the Console and consent pages (`assets/`), tunnels, guest-agent server |
| `crates/winuse-cli` | The `deskuse` binary |
| `sidecars/tsfunnel` | Go sidecar `deskuse-tsfunnel.exe` (embedded Tailscale `tsnet` Funnel) |
| `locales/` | UI message catalogs (`en.json`, `ja.json`, `zh-CN.json`); see [`locales/README.md`](locales/README.md) |
| `config/` | `default_policy.yaml`, the one default policy embedded into every build |
| `scripts/` | Release packaging script, the store package of the Chrome extension, the launchers and readme files shipped in the zip, and the tests of the Chrome extension (`extension-tests/`) |
| `browser-extension/` | The Chrome extension behind the `chrome_*` tools; `deskuse chrome-install` writes these files |
| `packaging/` | Templates and scripts for the MCP Bundle, MCP Registry, winget and Scoop files of a release; see [`packaging/README.md`](packaging/README.md) |
| `skill_template/` | Source of the `deskuse-computer-use.zip` skill bundle |
| `assets/` | Brand files (logo, icons, design tokens) and the README images |
| `website/` | The documentation site (Astro Starlight) in English, Simplified Chinese and Japanese |

## Prerequisites

- **Windows 11 x64.** The server only works on Windows. Other Windows versions
  are untested.
- **Rust, stable toolchain**, installed with [rustup](https://rustup.rs/), with
  the `x86_64-pc-windows-msvc` target, `rustfmt` and `clippy`:

  ```powershell
  rustup toolchain install stable --component rustfmt --component clippy
  ```

  The minimum supported Rust version is 1.89 (`rust-version` in `Cargo.toml`).
  It is the highest version that a dependency in `Cargo.lock` requires; a
  workspace test fails when a dependency update raises it. CI builds with the
  current stable toolchain.
- **Microsoft C++ Build Tools** (the "Desktop development with C++" workload,
  including a Windows SDK), required by the MSVC Rust target.
- **Go**, only to build the tunnel sidecar. Use the version in
  `sidecars/tsfunnel/go.mod` (Go downloads it for you if your installed Go is
  older and `GOTOOLCHAIN` is left at its default).
- Optional: [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) to run the
  dependency checks locally (`cargo deny check`).

## Build

```powershell
# Debug build of the whole workspace
cargo build --workspace

# Release build of the server binary -> target\release\deskuse.exe
cargo build --release --locked -p winuse-cli

# Tunnel sidecar -> target\release\deskuse-tsfunnel.exe, next to the server binary
cd sidecars\tsfunnel
$env:CGO_ENABLED = "0"
go vet ./...
go build -trimpath -o ..\..\target\release\deskuse-tsfunnel.exe .
cd ..\..
```

The server looks for `deskuse-tsfunnel.exe` (falling back to `winuse-tsfunnel.exe`) at `tunnel.tsnet_path` in
`config.json`, next to `deskuse.exe`, in the `bin\` folder of its data
directory, and on `PATH`, in that order. Building it into `target\release\`
puts it next to the release binary; `target\` is git-ignored. You only need the
sidecar to test the `tsnet` and `auto` tunnel modes.

The C runtime is linked statically, so the executables do not need the Visual
C++ Redistributable. `.cargo/config.toml` sets the flag
(`target-feature=+crt-static`) for every plain cargo command. Cargo ignores
that file when `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS` is set in the
environment, so pass the flag yourself in that case; the release script does,
and it checks the import table of both executables.

### UI languages in a build

English is always compiled in. Each translation is a Cargo feature
`locale-<tag>` (currently `locale-ja` and `locale-zh-cn`), and the default
features include all of them: a plain `cargo build` is the universal build that
the release ships. A single-locale binary leaves the other catalogs out:

```powershell
cargo build --release --locked -p winuse-cli --no-default-features --features locale-ja
cargo build --release --locked -p winuse-cli --no-default-features   # English only
```

The language is chosen at run time: `--lang <tag>`, then the environment
variable `DESKUSE_LANG` (or `GEMINI_WINUSE_LANG`), then `"language"` in `config.json`, then the
Windows display language, then English. Details are in
[`locales/README.md`](locales/README.md).

### Release packages

`scripts\build-release.ps1` builds a distributable zip,
`DeskUse-v<version>-win64-universal.zip`. It runs clippy and the
tests (skip them with `-SkipChecks`), builds the server and the sidecar
(or takes a prebuilt one with `-SidecarExe <path>`), checks the binary for
leaked local paths, for text of left-out locales and for imports of a C/C++
runtime DLL that Windows does not ship, and writes everything to
`-OutDir` (default `release-artifacts\<universal|tags>`, git-ignored).
`-Locales all` (the default) is the universal build; `-Locales ja` or
`-Locales en` builds a single-locale package. `-SelfTest` checks the script's
own helper functions and builds nothing. The script never stops a running
process: it refuses an output folder that a running instance uses, refuses
`dist\` and `dist-zh\`, and only empties a folder it created itself. For
day-to-day work, `cargo build` is all you need.

The release workflow (`.github/workflows/release.yml`) runs this script on a
`v*` tag, adds the license notices, renders the files in `packaging/` and
publishes everything with `SHA256SUMS` and build attestations. It submits
nothing to a registry or package manager. A zip you build locally with the
script therefore contains no `LICENSE.txt` and no third-party notice files,
although the readme inside the zip points to them; only the release workflow
adds them.

## Test

Always point `DESKUSE_DATA_DIR` at a scratch folder before running the
tests:

```powershell
$env:DESKUSE_DATA_DIR = Join-Path $env:TEMP "deskuse-test-data"
cargo test --workspace --locked
```

Without it, some tests use the default configuration and write into
`%LOCALAPPDATA%\DeskUse`, the data folder of your real installation.

What the tests do on your machine:

- They open no connections to other machines; HTTP and OAuth tests drive the
  router in process, and a few tests start a small server on `127.0.0.1`.
- They start hidden PowerShell processes and stop them again.
- A few tests ask the server for real mouse or keyboard input and pass because
  the server refuses it (look only, stale observation, missing window). If one
  of them starts failing, the guard it checks may be broken and the test may
  really send input to your desktop. Do not keep re-running it; skip it with
  `cargo test -- --skip <test name>` and investigate.

Tests that need the real desktop are ignored by default. They move the mouse,
show windows and type, so run them only on a desktop nobody is using. If you
change input, capture, the overlay, work in the background or how controls are
found, run them before you open the pull request, and say so there:

```powershell
cargo test -p winuse-win32 --test desktop -- --ignored --test-threads=1 --nocapture
cargo test -p winuse-mcp --test desktop -- --ignored --test-threads=1 --nocapture
```

In `winuse-mcp`, the tests whose name begins with `quietly` neither move the mouse
nor bring a window to the front. They run beside your own work, and they cover
the actions in the background:

```powershell
cargo test -p winuse-mcp --test desktop quietly -- --ignored --test-threads=1
```

CI runs the tests for four language variants, the matrix of the `test` job in
[`.github/workflows/ci.yml`](.github/workflows/ci.yml): `universal`,
`en-only`, `ja-only` and `zh-CN-only`. To run a variant yourself, keep `--workspace` and name the feature through `winuse-common`
(a single-crate run such as `cargo test -p winuse-mcp` sees English only):

```powershell
cargo test --workspace --locked                                            # universal
cargo test --workspace --locked --no-default-features                      # English only
cargo test --workspace --locked --no-default-features --features winuse-common/locale-ja
cargo test --workspace --locked --no-default-features --features winuse-common/locale-zh-cn
```

### The Chrome extension

The tests in `scripts/extension-tests` call the extension's request handlers in
a headless Chromium with a throw-away profile. They need Node 22 or later,
nothing from npm, and a Chromium build such as Playwright's (Google Chrome does
not take `--load-extension` any more):

```powershell
$env:DESKUSE_TEST_CHROMIUM = "C:\path\to\chrome-win64\chrome.exe"
node --test "scripts/extension-tests/*.test.mjs"
```

Without the variable they are skipped. Never load the extension from the
repository into a second browser yourself: its fixed ID lets it start the
installed host, and DeskUse would then talk to that browser instead of your own
Chrome. The tests load a copy without that ID.

A page that is open keeps the scripts it was given, so raise `VERSION` in
`dom.js` or `live.js`, and the number for it in `background.js`, whenever you
change one of the two. A new file goes into `EXTENSION_FILES` in
`crates/winuse-cli/src/chrome_setup.rs`, and a new text into every
`_locales/*/messages.json`; tests compare both.

`scripts\build-extension-package.ps1` writes the package for the Chrome Web
Store to `release-artifacts\`: the files as they are, without the `key` that
fixes the ID of the copy `chrome-install` unpacks. With `-Check` it writes
nothing and only looks for what the store or Chrome would refuse: missing or
leftover files, languages with other texts than the English one, a name or a
description that is too long, code from outside of the package.

## Formatting and lints

A pull request must pass these checks, which CI runs on every push:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --no-default-features -- -D warnings
cargo test --workspace --locked          # with DESKUSE_DATA_DIR set
cd sidecars\tsfunnel; go vet ./...; cd ..\..   # if you changed the sidecar
```

If you touch code behind a `locale-*` feature, also run the single-locale test
variants listed under [Test](#test).

The CI jobs are `rustfmt`, `clippy` (universal and en-only), `test` (the four
variants), `Go sidecar`, `release script self-test`
(`scripts\build-release.ps1 -SelfTest` under PowerShell 7 and Windows
PowerShell 5.1), `Chrome extension` (syntax, the store package and the tests in
a Chromium), `cargo-deny` (advisories; bans, licenses
and sources) and `third-party notices`, which checks that the license notices
can be generated.
`deny.toml` has no ignored advisory; keep it that way. If you add a
dependency, make sure its license is in the `allow` list of
[`deny.toml`](deny.toml) and explain in the pull request why the dependency is
needed.

## Running a development instance safely

You can run a build from source next to an installed copy, but only some state
is separate. Configuration, OAuth tokens and the single-instance lock are
separated by giving the development instance its own `--config` file. The
desktop, the clipboard, the file system and the autostart registry entry are
shared.

```powershell
$dev = Join-Path $env:TEMP "deskuse-dev"
New-Item -ItemType Directory -Force $dev | Out-Null
$env:DESKUSE_PRINT_CONSOLE_KEY = "1"    # print the console key in the banner
cargo run -p winuse-cli -- --config "$dev\config.json" serve `
    --port 18799 --tunnel none --no-tray --no-auto-open-login --strict-approvals
```

Then open `http://127.0.0.1:18799/ui` and enter the console key from the
banner.

- **`--config` is what separates the instances.** It moves the data folder to
  the folder of that file and uses a separate single-instance lock. Setting
  only `DESKUSE_DATA_DIR` does not change the lock: the new process sees
  the running installation, opens its console and exits.
- **Always use `--tunnel none`.** In `auto` mode a development instance can
  reconfigure the Funnel of an installed Tailscale client or register a second
  Tailscale node. Do not press "Switch Tailscale account" in a development
  console; it starts the sidecar regardless of the tunnel mode.
- **Use a different `--port`.** The default is 18765.
- **Do not touch autostart** (console button, tray checkbox or the `autostart`
  subcommand). There is only one `HKCU\...\Run` entry for all copies, so the
  development instance would overwrite the one of your installation.
- **Do not change your AI clients.** `connect`, and Add and Remove in the Connect
  view of the console, write into the configuration of your real AI clients. Run
  from a development build, they make a client start that build instead of your
  installation.
- **Stopping reaches your other servers, too.** Ctrl+Alt+F12, Stop in the console
  and Emergency stop in the tray stop every DeskUse server on the desktop: your
  installation, those that AI apps have started, and your build. So does turning
  on "Look, but do not touch". Resume, and turning look only off, reach only
  servers that run from the same `deskuse.exe` file, so do both in your
  installation and in your build. The servers also take turns on the desktop. A
  build started with `--no-guards` has no hotkeys, no human yield and no live
  overlay, and hears nothing from the others.
- **The desktop is real.** GUI tools move your mouse and type into your
  windows; shell and file tools act on your files. `--strict-approvals` makes
  risky actions wait for your approval, in the console or in a Windows dialog.
- Stop the development instance with Ctrl+C in its terminal. Do not use
  `Stop-Process -Name deskuse`, which also stops your installation.
- Do not start development builds with the `.bat` or `.vbs` launchers or without
  a subcommand; those open the console in your browser automatically.

## Commit messages

We use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/):

```text
<type>(<optional scope>): <summary in the imperative, lower case>

<optional body: what changed and why>
```

- Types: `feat`, `fix`, `security` (hardening or a security fix), `refactor`,
  `perf`, `test`, `docs`, `build`, `ci`, `chore`.
- Scopes are usually a crate or area, for example `mcp`, `win32`, `security`,
  `policy`, `oauth`, `tunnel`, `sidecar`, `cli`, `i18n`, `build`, `deps`.
  Several scopes can be combined: `fix(tunnel,cli): ...`.
- Mark breaking changes with `!` after the type or scope and a
  `BREAKING CHANGE:` footer.
- Do not put tokens, pairing codes, tunnel URLs or personal paths in commit
  messages.

## Pull requests

1. Fork the repository and create a branch from `main`.
2. Keep each pull request focused on one change. Separate pure formatting or
   refactoring from behavior changes.
3. Add or update tests. Security-relevant changes need tests that show the
   unsafe case is refused.
4. Update documentation and add an entry to [CHANGELOG.md](CHANGELOG.md) for
   user-visible changes, under `Unreleased`.
5. Run the checks in [Formatting and lints](#formatting-and-lints).
6. Fill in the pull request template, including the security impact section.

A maintainer reviews every pull request. We may ask for changes or for a
smaller scope; please do not take it personally. Give the pull request a title
that follows the commit message convention, because it may become the commit
message when the pull request is squashed.

## Adding or changing a UI translation

All user-facing text (the Console, its lock screen, the OAuth pages, tray menu,
approval dialog, live overlay, tunnel status and localized CLI lines) lives in
one flat JSON catalog per language in `locales/`: `en.json` (English, the source
of truth and fallback), `ja.json` and `zh-CN.json`, all with the same keys. Text
sent to the AI model (tool names, descriptions, results and errors) is English
only and is not translated.

The format rules and the full steps are in
[`locales/README.md`](locales/README.md). In short:

1. Open a [translation request](https://github.com/huuufu/deskuse/issues/new?template=translation.yml)
   so that nobody else starts the same language.
2. **Fix or complete an existing language:** edit its `locales/<tag>.json`. Only
   translate values; keep every key, `{placeholder}` and `<strong>`/`<code>` tag
   as in `en.json`.
3. **Add a language:** copy `en.json` to `locales/<tag>.json` (a BCP 47 tag such
   as `fr` or `pt-BR`) and translate it. Then add a `locale-<tag in lowercase>`
   feature in `crates/winuse-common/Cargo.toml` and forward it in
   `crates/winuse-cli/Cargo.toml`, listing it in `default` in both. The build
   fails if a catalog has no feature, uses an unknown key or changes a
   placeholder. Add a `<tag>-only` entry to the test matrix in
   `.github/workflows/ci.yml`.
4. Build and run the tests, then check the text in a development instance
   started with `--lang <tag>` (see above). `deskuse doctor` reports
   `ui_locale_untranslated_keys`, the number of keys still shown in English per
   language.

The four window titles `title.console`, `title.auth_bridge`,
`title.oauth_consent` and `title.approval_dialog` are also used by a security
check: the server refuses to automate, and masks in screenshots, any window
whose title contains one of them, in every language compiled into the binary.
They must start with `DeskUse · ` (the name, a space, a middle dot and a
space); the build rejects titles that do not. Changes to them need the review
described in [Security-sensitive areas](#security-sensitive-areas).

The keyword lists that are matched against the desktop (risk keywords,
sensitive window titles, chat and mail programs) are not UI text. They live in
`config/default_policy.yaml`, hold every language at once and never depend on
the UI language.

## Adding a tool

All MCP tools are defined in `crates/winuse-mcp/src/tools/schema.rs` and
dispatched in `crates/winuse-mcp/src/tools.rs`; the work itself is done in the
crate for that area.

1. **Implement the operation** in the right crate: `winuse-win32` for desktop
   work (exposed through the `IsolationDriver` trait in `winuse-isolation` so it
   also works through a guest agent), `winuse-sys` for shell, files and
   documents, `winuse-browser` for browser work.
2. **Define the tool** in `build_tool_definitions` with `tool_def(...)`: a clear
   description for the model, a JSON schema, and correct `read_only` and
   `destructive` hints. Schemas are post-processed for Gemini's validator; check
   the existing schema test still passes.
3. **Dispatch it** in `dispatch_single`. Every tool that does more than read
   must ask the `PolicyEngine` for a decision and pass it through
   `enforce_policy`, so that L4 denials, approvals in strict mode and rate
   limits apply. Do not add a path that skips this. If the tool changes nothing,
   add it to `only_reads`; every other tool is refused while the AI may only
   look. If it works with the desktop, add it to `needs_gui_lock`; if it uses the
   mouse, the keyboard, windows or the clipboard, also to `needs_turn`, so that
   the servers of several apps do not do that at the same time.
4. **Protect the output.** Run text that comes from the screen, files, web pages
   or processes through the policy's redaction, and wrap screen and web content
   with `wrap_untrusted_screen_text` (in `winuse-security`) as the existing tools
   do.
5. **Expose it in the single `deskuse` tool**: add the action name (and any
   aliases) to the action mapping and the advertised action list, and call
   `ensure_enabled` with the `system_tools.enable_*` switch of its group.
6. **Test it**: policy tests in `winuse-security` for new rules, dispatch tests
   in `tools.rs`, and the end-to-end test in `crates/winuse-mcp/tests` when the
   HTTP or OAuth path is involved.
7. **Document it** in the CHANGELOG and, if models need guidance, in
   `skill_template/deskuse-computer-use/SKILL.md`.

## Security-sensitive areas

Changes in these places get a slower, more careful review. Please explain the
security impact in the pull request and include fail-closed tests.

- `crates/winuse-security/`: policy engine, L4 rules, OAuth server, pairing
  code, approvals, redaction.
- `config/default_policy.yaml`: the shipped policy and L4 baseline.
- `crates/winuse-common/src/config.rs`: default values, data folder and secret
  handling. Changing a default (for example `autonomous_mode` or the tunnel
  mode) needs a CHANGELOG entry under "Security" or "Changed".
- `crates/winuse-mcp/src/http_server.rs`: authentication of `/mcp`, the console
  loopback checks, CORS and security headers.
- `crates/winuse-mcp/src/tools.rs` and `src/tools/`: policy enforcement,
  redaction, emergency stop, look-only and human-yield checks, and what is
  really under a point before it is clicked.
- `crates/winuse-mcp/src/tunnel.rs` and `sidecars/tsfunnel/`: anything that
  exposes the server to the internet.
- `crates/winuse-win32/src/guards.rs`, `stop_keys.rs`, `neighbours.rs` and
  `input.rs`, and `crates/winuse-common/src/state.rs`: emergency stop, human
  yield, what the servers of one desktop believe each other, app launching.
- `crates/winuse-win32/src/approval_dialog.rs`, `tray.rs` and `overlay/`, and
  `crates/winuse-mcp/src/console_api/settings.rs`: the places where only a person
  may approve, resume or loosen a setting.
- `crates/winuse-mcp/src/clients.rs`: writes into the configuration files of
  other programs, for `deskuse connect` and the console. Everything else in these
  files has to stay as it is.
- `crates/winuse-win32/src/hidden.rs` and `observe.rs`: what is blacked out
  before a picture is sent.
- UI strings used as protected window titles (see above).
- `scripts/build-release.ps1`, `packaging/` and `.github/workflows/`: what ends
  up in a release.

Never weaken a check to make a test pass, and never commit real tokens, pairing
codes, tunnel host names or data-folder contents, including in test fixtures.

## License of contributions

DeskUse is licensed under the [MIT License](LICENSE). By submitting a
contribution you agree that it is licensed under the same terms.
