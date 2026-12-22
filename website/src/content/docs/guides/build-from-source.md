---
title: "Build DeskUse from source"
description: "Build the Rust workspace and the Go tunnel sidecar on Windows, run the tests safely, and understand what the release script does."
sidebar:
  order: 100
---

To build DeskUse from source on Windows, install a current stable Rust toolchain with the MSVC target and run `cargo build --release --locked -p winuse-cli`; build the Go tunnel sidecar only if you need the Tailscale tunnel, and always set `DESKUSE_DATA_DIR` to a scratch folder before you run the tests.

The steps below match `CONTRIBUTING.md` in the repository root, which also covers commit messages and pull requests. For the layout of the code, see [how it works](../concepts/how-it-works.md#the-crates).

## Requirements

| Tool | Needed for | Notes |
| --- | --- | --- |
| Windows 11 x64 | Running and testing | All Win32 code is Windows-only. Other Windows versions are untested. |
| Rust, stable, with the `x86_64-pc-windows-msvc` target, `rustfmt` and `clippy` | The server | The minimum supported version is 1.89 (`rust-version` in `Cargo.toml`). CI builds with the current stable toolchain. |
| Microsoft C++ Build Tools ("Desktop development with C++", with a Windows SDK) | The MSVC linker | Required by the MSVC Rust target. |
| Go, the version in `sidecars/tsfunnel/go.mod` | Only the tunnel sidecar `deskuse-tsfunnel.exe` | With the default `GOTOOLCHAIN` setting, an older Go downloads the required version itself. |

Install Rust with [rustup](https://rustup.rs/), then:

```powershell
rustup toolchain install stable --component rustfmt --component clippy
```

No Python, Node.js or .NET is needed to build or run the server.

## Build the server

From the repository root:

1. Debug build of the whole workspace:

   ```powershell
   cargo build --workspace
   ```

2. Release build of the binary:

   ```powershell
   cargo build --release --locked -p winuse-cli
   ```

   The result is `target\release\deskuse.exe`. The release profile uses thin LTO and one codegen unit and strips symbols. `.cargo\config.toml` links the C runtime statically (`-C target-feature=+crt-static`), so the program does not need the Visual C++ Redistributable; cargo ignores that file's flags when `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS` is set in your environment.

3. Check it without changing anything on your PC:

   ```powershell
   .\target\release\deskuse.exe --version
   .\target\release\deskuse.exe doctor
   ```

   `doctor` only reads; it does not create a configuration. Do not start `serve` from a source build next to an installed copy before you read [run a second instance for development](./dev-instance.md).

## Build the tunnel sidecar (optional)

`deskuse-tsfunnel.exe` is a separate Go program: an embedded Tailscale node that makes the local server reachable through Tailscale Funnel. You only need it to test the `tsnet` and `auto` tunnel modes. The server looks for it, in this order, at `tunnel.tsnet_path` in `config.json`, next to `deskuse.exe`, in the `bin\` folder of the data folder, and on `PATH`.

```powershell
cd sidecars\tsfunnel
$env:CGO_ENABLED = "0"
go vet ./...
go build -trimpath -o ..\..\target\release\deskuse-tsfunnel.exe .
cd ..\..
```

Writing the output to `target\release\` puts it next to the release binary, where the server finds it.

The release script builds it with extra flags that leave out unused Tailscale features and strip symbols: `-buildvcs=false -trimpath -tags ts_omit_aws,ts_omit_ssh,ts_omit_webclient,ts_omit_taildrop,ts_omit_drive,ts_omit_bird,ts_omit_capture,ts_omit_kube,ts_omit_systray,ts_omit_tap,ts_omit_wakeonlan,ts_omit_tpm -ldflags="-s -w"`. If the build with these tags fails, it retries without them.

## Language builds

The user-interface language (console, tray, dialogs) is chosen at run time: `--lang <tag>`, then the environment variable `DESKUSE_LANG`, then `"language"` in `config.json` (set it with `deskuse config --language <tag>`), then the Windows display language, then English. English is always compiled in. Each translation is a Cargo feature `locale-<tag>` (today `locale-ja` and `locale-zh-cn`), and both are default features, so a plain `cargo build` is the universal build that the release ships. A single-locale binary leaves the other catalogs out:

```powershell
cargo build --release --locked -p winuse-cli --no-default-features --features locale-ja
cargo build --release --locked -p winuse-cli --no-default-features   # English only
```

Every build embeds the same default policy, `config/default_policy.yaml`, whose risk keywords cover English, Japanese and Chinese. Tool descriptions and error messages sent to the model are English in every build. How to add a UI language is described in `locales/README.md`.

## Run the tests

:::danger[Set DESKUSE_DATA_DIR first]
Some tests use the default configuration. Without `DESKUSE_DATA_DIR`, they write into `%LOCALAPPDATA%\DeskUse`, the data folder of your real installation.
:::

1. Point the data folder at a scratch folder for this PowerShell session:

   ```powershell
   $env:DESKUSE_DATA_DIR = Join-Path $env:TEMP "deskuse-test-data"
   ```

2. Run the tests:

   ```powershell
   cargo test --workspace --locked
   ```

Tests that need the real desktop are ignored by default. They move the mouse, show windows and type, so run them only on a desktop nobody is using. In the second command, the tests whose name begins with `quietly` neither move the mouse nor bring a window to the front; add `quietly` before `--` to run only those:

```powershell
cargo test -p winuse-win32 --test desktop -- --ignored --test-threads=1 --nocapture
cargo test -p winuse-mcp --test desktop -- --ignored --test-threads=1 --nocapture
```

To test the single-locale variants as CI does, keep `--workspace` and name the feature through `winuse-common`; a run with `-p <crate>` builds English only:

```powershell
cargo test --workspace --locked --no-default-features
cargo test --workspace --locked --no-default-features --features winuse-common/locale-ja
cargo test --workspace --locked --no-default-features --features winuse-common/locale-zh-cn
```

What the other tests do on your PC:

- They open no network connections to other machines. The HTTP and OAuth tests drive the router inside the test process; a few tests start a small server on `127.0.0.1`.
- They start hidden PowerShell processes and end them again.
- A few tests ask for mouse or keyboard input and pass because the server refuses it (look only, a stale observation, a missing window). If one of them starts to fail, the guard it checks may be broken and the test may really send input to your desktop. Do not keep re-running it; skip it with `-- --skip <test name>` and investigate.

## Formatting and lints

Run these before you open a pull request:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --no-default-features -- -D warnings
cargo test --workspace --locked          # with DESKUSE_DATA_DIR set
cd sidecars\tsfunnel; go vet ./...; cd ..\..   # only if you changed the sidecar
```

The release script runs clippy with `-D warnings`, so any warning fails a release build.

## Package a release

`scripts\build-release.ps1` builds one distributable folder and zip. Its parameters:

| Parameter | What it does |
| --- | --- |
| `-Locales` | `all` (default) builds the universal binary; a comma-separated list of tags such as `ja` builds English plus those languages; `en` builds English only |
| `-OutDir` | The output folder. Default: `release-artifacts\universal` (or the tags you chose) in the repository, which git ignores |
| `-SkipChecks` | Skips clippy and the tests |
| `-SidecarExe` | Uses a prebuilt `deskuse-tsfunnel.exe` instead of building it |
| `-SelfTest` | Checks the script's own helper functions and exits without building |

A build does this:

1. Prepares the output folder. It never stops a running process: it refuses the output folders that earlier versions of the script used, a folder that a running DeskUse uses, and a non-empty folder that it did not create itself. Only a folder it created earlier is emptied.
2. Runs clippy with `-D warnings` and `cargo test --workspace` for the chosen languages, with `DESKUSE_DATA_DIR` set to a temporary folder of its own.
3. Builds the Go sidecar. Go must be on `PATH` (or at `..\.toolchain\go\bin\go.exe`, next to the repository folder); without Go the script stops unless you pass `-SidecarExe`.
4. Builds the release binary with the static C runtime and `--remap-path-prefix`, so that your user and repository paths are not embedded. It fails if either executable needs a C runtime DLL that is not part of Windows, if it finds such a path in the binaries, if a chosen language is missing, or if it finds text of a language that was left out.
5. Copies the binary, the sidecar, the three launchers, the default policy as `policy.sample.yaml`, `README_EN.txt` (and `README_JA.txt` / `README_ZH.txt` for the languages built in) and the `deskuse-computer-use.zip` skill bundle (made with `build-skill`) into the output folder.
6. Writes `SHA256SUMS.txt` with lowercase checksums, and the zip `DeskUse-v<version>-win64-universal.zip` (the tags instead of `universal` for a single-locale build) with a `.sha256` file.

:::caution[Before you run the release script]
- Unless you pass `-SkipChecks`, it runs clippy and the whole test suite, which starts hidden PowerShell processes ([run the tests](#run-the-tests)).
- Give it an output folder of its own; it refuses to empty a folder with files it did not create.
- For everyday work you do not need the script: `cargo build` is enough.
:::

The script does not sign the binaries, build an installer or bump the version.

## Related pages

- [How-to guides](./index.md)
- [Run a second instance for development](./dev-instance.md)
- [How DeskUse works](../concepts/how-it-works.md)
- [Security model](../concepts/security-model.md)
- [Command-line reference](../reference/cli.md)
