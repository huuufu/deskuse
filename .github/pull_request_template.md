## Summary

<!-- What does this change and why? Link the issue it addresses, e.g. "Fixes #123". -->

## Type of change

- [ ] Bug fix
- [ ] New feature or tool
- [ ] Security hardening or fix
- [ ] Translation or UI text
- [ ] Documentation
- [ ] Build, CI or dependencies
- [ ] Refactoring (no behavior change)

## Security impact

<!--
Does this change what the AI can do, what is reachable through a tunnel, a
default value, the policy or L4 rules, redaction, authentication, the emergency
stop or human yield? If yes, explain the impact and how the tests show that
unsafe cases are refused. Write "None" if it does not.
-->

## How it was tested

<!-- Commands you ran, Windows build, MCP client used for manual checks. -->

## Checklist

- [ ] The PR title follows [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (see CONTRIBUTING.md).
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings` passes.
- [ ] `cargo test --workspace --locked` passes with `DESKUSE_DATA_DIR` set to a scratch folder.
- [ ] `go vet ./...` passes in `sidecars/tsfunnel` (only if the sidecar changed).
- [ ] Tests were added or updated for the change.
- [ ] User-visible changes have an entry under `Unreleased` in CHANGELOG.md, and docs are updated.
- [ ] New UI text has a key in `locales/en.json` and is used through the catalog; other catalogs may leave it out (it falls back to English). See `locales/README.md`. (Only if UI text changed.)
- [ ] A new language has its `locale-<tag>` feature in `crates/winuse-common` and `crates/winuse-cli`, and a `<tag>-only` entry in the CI test matrix. (Only for a new language.)
- [ ] New dependencies have a license allowed by `deny.toml` and are explained above.
- [ ] No tokens, pairing codes, tunnel host names, personal paths or data-folder contents are included, including in test fixtures and screenshots.
