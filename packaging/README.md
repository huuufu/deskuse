# Packaging and distribution channels

For maintainers. This folder turns a tagged release into the files that MCP directories and
Windows package managers need: an MCP Bundle (`.mcpb`), an MCP Registry `server.json`, winget
manifests and a Scoop manifest. Every hash in them is computed by the release workflow from the
files it publishes. Templates hold `@@TOKEN@@` placeholders, and the scripts fail if a token is
left unreplaced.

## Status: nothing has been submitted anywhere

| Channel | Files prepared here | Submitted | Listed |
|---|---|---|---|
| Official MCP Registry (`registry.modelcontextprotocol.io`) | `server.json` (release asset) | **No** | No |
| MCP Bundle, installed by double-click in Claude Desktop and other MCPB hosts | `deskuse-v<version>-win64.mcpb` (release asset) | Not applicable (download only) | No |
| winget (`microsoft/winget-pkgs`) | `winget-manifests-v<version>.zip` (release asset) | **No** | No |
| Scoop, from a URL or from this repository as a bucket | `deskuse.json` (release asset) | **No** (no `bucket/` folder yet) | No |
| Scoop Extras bucket | the same manifest | **No** (not eligible yet, see below) | No |
| punkpeye/awesome-mcp-servers, Glama, Smithery and other directories | nothing extra | **No** | No |

No release has been tagged yet. Nothing in this folder or in the release workflow publishes to a
registry, opens a pull request or pushes to another repository. Each submission below is a manual
step by a person.

## What the release workflow does

`.github/workflows/release.yml` runs on a `v*` tag:

1. **build** (Windows): runs `scripts/build-release.ps1`, adds `LICENSE.txt` and the third-party
   notices to the zip, then runs `packaging/render-all.ps1`, which writes into the release folder:
   - `deskuse-v<version>-win64.mcpb` (`mcpb/build-mcpb.ps1`)
   - `server.json` for that `.mcpb` (`registry/render-server-json.ps1`)
   - `deskuse.json`, the Scoop manifest for the zip (`scoop/render-scoop.ps1`)
   - `winget-manifests-v<version>.zip`, the winget manifests for the zip (`winget/render-winget.ps1`)
2. **verify-packaging** (Linux, read-only): `validate_packaging.py` checks every file against
   the schemas the channels publish (pinned by URL and SHA-256) and checks that the URLs and hashes
   match the published files. Then the official MCPB CLI (`@anthropic-ai/mcpb@2.1.2`) runs
   `mcpb validate` on the bundle's manifest.
3. **publish**: writes `SHA256SUMS` over all release files, including the four above. It attests
   the release zip, the `.mcpb` and both `.exe` files with `actions/attest`, then creates the GitHub
   release with every file attached.

The repository slug comes from `${{ github.repository }}`, so a release built after a rename or
transfer uses the new owner automatically. The URLs in the files only work once the release
exists, because they point at its assets.

- **Prerelease tags** (`v1.2.3-rc.1`) get the same files. Do not submit them to winget, Scoop or
  the MCP Registry; submit stable releases only. Scoop's `releases/latest` URL skips prereleases.
- **verify-packaging downloads its schemas** from raw.githubusercontent.com and
  static.modelcontextprotocol.io. A failed download (for example HTTP 429) fails the job and
  blocks the release; re-run the job. A changed schema also fails the job, because its SHA-256
  no longer matches the pin in `validate_packaging.py`. In that case a person must review the
  schema change, then update the pin.

## Run it locally

PowerShell 7 or Windows PowerShell 5.1, from the repository root. Use a copy of a build folder,
never `dist\` or `dist-zh\`.

```powershell
./packaging/render-all.ps1 -BuildDir <build-release.ps1 -OutDir> -NoticesDir <folder with LICENSE.txt and THIRD-PARTY-LICENSES-*.txt> `
    -ReleaseDir <folder with the final zip> -WorkDir <scratch folder> -Version 2.0.0 -ValidateWinget
python packaging/validate_packaging.py <ReleaseDir> --version 2.0.0 --repository huuufu/deskuse --schema-cache <folder>
npx --yes @anthropic-ai/mcpb@2.1.2 validate <unpacked .mcpb>/manifest.json
```

The scripts never overwrite an existing output. `-AllowMissingNotices` builds a `.mcpb` without the
third-party notices, for local tests only; such a bundle must not be published. Windows
PowerShell 5.1 and PowerShell 7 compress differently, so the `.mcpb` hash depends on which one
built it. Only the bytes the workflow publishes count.

## The repository slug

`project.psd1` sets `Repository = 'huuufu/deskuse'`. It is the only place the packaging
scripts read it from, and the templates contain no slug. Everything is derived from it: release
URLs, the registry name `io.github.<owner>/<name>`, and the docs URL
`https://<owner>.github.io/<name>/` (`DocsUrl` overrides it for a custom domain).

Other files in the repository write the slug out in full, and a rename must update them by hand.
The list below was made on 2026-12-03 with a search for `huuufu` and checked again on 2026-12-04.
Search again before renaming.

- This folder: `packaging/project.psd1`, and the example commands in `packaging/README.md`.
- Release readmes (plain text, copied as they are into the zip): `scripts/README_EN.txt`,
  `scripts/README_ZH.txt`, `scripts/README_JA.txt`.
- `README.md` and its translations `README.de.md`, `README.es.md`, `README.ja.md`, `README.ko.md`,
  `README.pt-BR.md`, `README.zh-CN.md`, `README.zh-TW.md`; `CHANGELOG.md`, `CONTRIBUTING.md`,
  `SECURITY.md`, `SUPPORT.md`.
- `.github/ISSUE_TEMPLATE/bug_report.yml`, `config.yml`, `feature_request.yml`, `translation.yml`.
- `crates/winuse-mcp/src/web.rs`.
- `website/site.config.mjs` (`origin`, `repo`) and `website/CONTENT_GUIDE.md`.
- Docs pages, in each of `website/src/content/docs/`, `.../ja/` and `.../zh-cn/`:
  `start/install.md`, `start/quickstart.md`, `clients/index.md`, `clients/gemini-app.md`,
  `concepts/security-model.md`, `concepts/threat-model.md`, `help/support.md`,
  `help/gemini-app-connection.md`.

The release workflow contains no slug.

## Channels

### Official MCP Registry

- **Format:** `server.json`, schema `2025-12-11`
  (https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json). It is the
  `CurrentSchemaVersion` in `pkg/model/constants.go` of modelcontextprotocol/registry (checked
  2026-12-03). The registry is still marked as a preview.
- **Package type:** `mcpb`, the GitHub release URL of the `.mcpb` with `fileSha256`. The rules
  come from `docs/modelcontextprotocol-io/package-types.mdx` and
  `internal/validators/registries/mcpb.go`. The URL must be https on `github.com` and contain
  "mcp". `fileSha256` is required. `registryBaseUrl` must be absent. At publish time the registry
  sends a request to check that the URL is reachable. The description may be at most 100
  characters (ours is 90).
- **Name:** `io.github.huuufu/deskuse`. GitHub login proves ownership of `io.github.<owner>/`.
- **Not used:** `mcp-publisher validate`, because it sends the file to the registry's API. The same
  checks run offline in `render-server-json.ps1` and `validate_packaging.py`.

Manual steps after a release:

1. Download `server.json` from the release and check that its `fileSha256` matches the `.mcpb`
   in `SHA256SUMS`.
2. Install `mcp-publisher` (Windows: `mcp-publisher_windows_amd64.tar.gz` from
   https://github.com/modelcontextprotocol/registry/releases; v1.8.21 on 2026-12-03).
3. `mcp-publisher login github`, as the account or an organization member that owns the
   namespace.
4. `mcp-publisher publish server.json`.

PulseMCP and the GitHub MCP registry are reported to pick up entries from the official registry.
The registry's handling of the `icons` entry (a raw.githubusercontent.com URL of the tagged icon)
has not been tested. The Anthropic directory no longer accepts MCPB listings; a local server
needs a Claude plugin instead (https://claude.com/docs/directory/publish.md). Users can still
install the `.mcpb` by double-clicking it.

### MCP Bundle (`.mcpb`)

- **Format:** `manifest.json` with `manifest_version` `0.3`, which MANIFEST.md of
  modelcontextprotocol/mcpb calls the current version (last updated 2025-12-02). Schema:
  `schemas/mcpb-manifest-v0.3.schema.json`. Version 0.4 adds only the `uv` server type and is not
  needed for a binary.
- **Contents:** `server.type` is `binary`, with `compatibility.platforms` `["win32"]`. The entry
  point is `server/deskuse.exe` and the bundle starts `serve --stdio`. The sidecar sits in
  `server/` next to the exe. The icon is `assets/brand/icon-512.png` at 512×512. The bundle also
  carries `LICENSE.txt` and both `THIRD-PARTY-LICENSES-*.txt`.
- **Tools:** `tools` lists `deskuse`, the one tool the server exposes in its default mode, with
  `tools_generated: false`. With `--full-tools` the server lists 35 tools, but the bundle does not
  start it that way.
- **`privacy_policies`** is left out. The spec requires it when the extension connects to
  external services that process user data. In stdio mode the server opens no network port and
  starts no tunnel, and observations go only to the host client. Telemetry has not been audited,
  so check again before submitting to a directory that asks for a policy.
- **Not signed.** `mcpb sign` exists, but this project has no certificate.

### winget

- **Format:** manifest schema **1.28.0**, multi-file (version, installer, defaultLocale en-US,
  locale zh-CN and ja-JP). The winget-pkgs pull request template says "Manifest conforms to the
  1.28 schema" (checked 2026-12-03). winget-cli already publishes 1.31.0 as `latest`, but the
  community repository asks for 1.28.
- **Installer:** `InstallerType: zip` with a nested portable `deskuse.exe`.
  `ArchiveBinariesDependOnPath: true` puts the install folder on PATH, because the exe looks for
  `deskuse-tsfunnel.exe` next to itself. No package dependencies: the C runtime is linked
  statically (`.cargo/config.toml`), and `scripts/build-release.ps1` fails a release whose
  executables import a DLL that is not part of Windows.
- **Identifier:** `DeskUse.DeskUse` (`project.psd1`). Changing it after the first merge
  means a new package.
- **Validation (2026-12-03, repeated 2026-12-04):** `winget validate --manifest` (winget v1.29.380)
  passed on the manifests rendered from the final build. The schema version comes from the winget-pkgs pull
  request template and `doc/manifest/schema/1.28.0/installer.md`.

Manual steps after a release (none performed):

1. Fork `microsoft/winget-pkgs`, then unzip `winget-manifests-v<version>.zip` at the root of the
   fork. It creates `manifests/d/DeskUse/DeskUse/<version>/`.
2. `winget validate --manifest manifests/d/DeskUse/DeskUse/<version>`.
3. In a VM or Windows Sandbox, not on a daily PC, run
   `winget install --manifest manifests/d/DeskUse/DeskUse/<version>`. Then check that
   `deskuse doctor` runs from a new terminal.
4. Open one pull request for one version, titled
   `New package: DeskUse.DeskUse version <version>`, and sign the Microsoft CLA.

Prerequisites, from https://github.com/microsoft/winget-pkgs/blob/master/doc/Validation.md
and `doc/Policies.md`:

- Validation scans the installer with several antivirus engines and Defender.
- It checks the URL against SmartScreen reputation.
- A package flagged by any scan "cannot be accepted".

An unsigned tool that captures the screen, injects input and can open a tunnel has a higher risk
of a false positive. Get a clean VirusTotal and Defender result first, and preferably signed
binaries (see below).

### Scoop

- **Format:** Scoop's `schema.json` (ScoopInstaller/Scoop at commit `79669717`).
- **Download:** `architecture.64bit.url` and `hash` point at the release zip, and `bin` is
  `deskuse.exe`.
- **Updates:** `checkver` uses GitHub releases. `autoupdate` rebuilds the zip URL from `$version`
  and reads the hash from the release's `SHA256SUMS`. There is no `depends` or `suggest`: the
  program needs nothing else installed.
- **Bucket location:** a bucket keeps its manifests in a `bucket/` folder at the repository root,
  or at the root itself (`Find-BucketDirectory` in Scoop's `lib/buckets.ps1`). A folder under
  `packaging/` is not read, so the bucket file has to be committed by hand.
- **Validation (2026-12-03):** schema validation with `validate_packaging.py`. Scoop was not
  installed on the machine that prepared these files, so no `scoop install` was run.

What a user types:

- **Without a bucket, available after the first release.** Scoop takes the app name from the file
  name. For an app installed from a URL, `scoop update` downloads the manifest again from that
  URL (`lib/manifest.ps1`). Not tested.

  ```powershell
  scoop install https://github.com/huuufu/deskuse/releases/latest/download/deskuse.json
  ```

- **This repository as a bucket**, after a maintainer commits `bucket/deskuse.json`. Scoop
  clones the whole repository, website included.

  ```powershell
  scoop bucket add deskuse https://github.com/huuufu/deskuse
  scoop install deskuse/deskuse
  ```

Manual steps for the bucket:

1. After each release, copy the release asset `deskuse.json` to `bucket/deskuse.json`
   and commit it.
2. Alternatively, run Scoop's own updater against it:
   `& "$(scoop prefix scoop)\bin\checkver.ps1" -App deskuse -Dir bucket -Update`.
3. The workflow never does either step, because it must not push.

Extras bucket: first open a "Package Request" issue. The criteria are at least 100 stars and/or
50 forks, an English interface or documentation, and the latest stable version
(https://github.com/ScoopInstaller/Extras/blob/master/.github/ISSUE_TEMPLATE/package-request.yml).
The Main bucket requires 500 stars, 150 forks and a non-GUI tool, so it does not fit
(https://github.com/ScoopInstaller/Scoop/wiki/Criteria-for-including-apps-in-the-main-bucket).

### Directories without a file format of their own

Requirements as read on 2026-12-03:

- **punkpeye/awesome-mcp-servers:** one line in "OS Automation" in the form
  `- [owner/repo](url) [Glama badge] 🦀 🏠 🪟 - Description.` The pull request must link back to
  the project's Glama listing.
- **Glama:** add `glama.json` at the repository root, outside this folder (not created here), then
  claim the listing. Claiming through a GitHub account does not work for repositories owned by an
  organization.
- **Smithery:** `smithery mcp publish ./<file>.mcpb -n <org>/<name>`. Whether it accepts a
  Windows-only binary bundle is unverified.
- **PulseMCP:** submissions are paused. It says it will take entries from the official registry.
- **mcp.so** charges a fee for fast listing. **mcpservers.org** asks for a contact email, so a
  person must submit it.

## What the project cannot satisfy yet

- **Code signing.** `deskuse.exe` and `deskuse-tsfunnel.exe` are unsigned. Microsoft
  documents the following
  (https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation):
  - Unsigned files start with zero SmartScreen reputation for every new version.
  - Smart App Control "will block execution of unsigned files unless the file has a positive
    reputation".
  - EV certificates no longer bypass SmartScreen.

  The options are:
  - SignPath Foundation: free for open source, needs a verifiable CI build and a manual approval
    per release (https://signpath.org/terms). Eligibility for a desktop-control tool is
    unverified.
  - Microsoft Artifact Signing: $9.99/month. Individual developers must be in the US or Canada
    (https://learn.microsoft.com/en-us/azure/artifact-signing/faq).

  winget does not formally require signing. In practice, its antivirus and SmartScreen checks make
  unsigned submissions of this kind of tool a risk.
- **crates.io.** Not published, and the workspace crates are marked `publish = false`. So the
  registry's `cargo` package type and `cargo install` from crates.io are not available. `mcpb` is
  the only registry package.
- **Scoop Extras and Main** need stars and forks the project does not have yet.
- **The Anthropic directory** no longer lists MCPB bundles. A listing there needs a Claude
  plugin and a paid Claude plan to submit.
- **Naming.** The project was renamed to **DeskUse** (`DeskUse.DeskUse`, `io.github.huuufu/deskuse`,
  Scoop `deskuse`) to avoid putting Google's "Gemini" trademark in the product name.

## Files

| File | Purpose |
|---|---|
| `project.psd1` | Repository slug and channel identifiers. |
| `common.ps1` | Shared helpers: config, template expansion with leftover-token check, hashes, UTF-8 output. |
| `render-all.ps1` | Runs the four steps below in workflow order. |
| `mcpb/manifest.template.json`, `mcpb/build-mcpb.ps1` | MCP Bundle. |
| `registry/server.template.json`, `registry/render-server-json.ps1` | MCP Registry `server.json` and the registry's MCPB rules. |
| `winget/templates/*.yaml`, `winget/render-winget.ps1` | winget manifests 1.28.0 and their zip. |
| `scoop/deskuse.template.json`, `scoop/render-scoop.ps1` | Scoop manifest. |
| `validate_packaging.py` | Schema and consistency checks, used by the workflow (needs `jsonschema`, `PyYAML`). |
