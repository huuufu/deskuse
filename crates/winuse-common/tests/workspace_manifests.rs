//! Workspace-level manifest invariants that the release tooling relies on
//! (`cargo deny check licenses`, the third-party notice generator).

use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn cargo_metadata(extra: &[&str]) -> serde_json::Value {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let out = Command::new(cargo)
        .current_dir(workspace_root())
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(extra)
        .output()
        .expect("failed to run `cargo metadata`");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("cargo metadata must print JSON")
}

/// Every member crate inherits the workspace license and is marked `publish = false`.
/// Without the license field cargo-deny reports the crate as unlicensed; without
/// `publish = false` the `[licenses.private]` exemption in `deny.toml` does not apply.
#[test]
fn every_workspace_crate_declares_the_workspace_license_and_is_not_published() {
    let meta = cargo_metadata(&["--no-deps"]);
    let members = meta["workspace_members"]
        .as_array()
        .expect("workspace_members");
    let packages = meta["packages"].as_array().expect("packages");
    assert_eq!(packages.len(), members.len());
    assert!(
        packages.len() >= 8,
        "expected the 8 winuse-* crates, found {}",
        packages.len()
    );

    let mut licenses = std::collections::BTreeSet::new();
    for pkg in packages {
        let name = pkg["name"].as_str().unwrap_or("?");
        let license = pkg["license"].as_str().unwrap_or("");
        assert!(
            !license.trim().is_empty(),
            "{name}: missing `license.workspace = true`"
        );
        licenses.insert(license.to_string());
        // `publish = false` is reported by cargo as an empty registry list.
        assert_eq!(
            pkg["publish"].as_array().map(Vec::len),
            Some(0),
            "{name}: missing `publish = false`"
        );
    }
    assert_eq!(
        licenses.len(),
        1,
        "all workspace crates must share the workspace license, found {licenses:?}"
    );
}

/// `1.89` / `1.89.0` -> comparable tuple.
fn parse_rust_version(text: &str) -> (u32, u32, u32) {
    let mut parts = text
        .trim()
        .split('.')
        .map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// The `rust-version` of the workspace is the real minimum toolchain: every member crate
/// inherits it, and no crate in the locked dependency graph of the shipped target asks for a
/// newer compiler. A dependency update that raises the requirement fails here instead of
/// leaving a stale number in `Cargo.toml`.
#[test]
fn workspace_rust_version_covers_every_locked_dependency() {
    let meta = cargo_metadata(&["--filter-platform", "x86_64-pc-windows-msvc"]);
    let packages = meta["packages"].as_array().expect("packages");
    let members: Vec<&str> = meta["workspace_members"]
        .as_array()
        .expect("workspace_members")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();

    let mut declared = std::collections::BTreeSet::new();
    for pkg in packages {
        if members.contains(&pkg["id"].as_str().unwrap_or("")) {
            let name = pkg["name"].as_str().unwrap_or("?");
            let rv = pkg["rust_version"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: missing `rust-version.workspace = true`"));
            declared.insert(rv.to_string());
        }
    }
    assert_eq!(
        declared.len(),
        1,
        "all workspace crates must inherit one rust-version, found {declared:?}"
    );
    let workspace_msrv = parse_rust_version(declared.iter().next().unwrap());

    // Only crates that are really part of the build for the shipped target count.
    let resolved: std::collections::BTreeSet<&str> = meta["resolve"]["nodes"]
        .as_array()
        .expect("resolve.nodes")
        .iter()
        .filter_map(|n| n["id"].as_str())
        .collect();
    assert!(resolved.len() > 100, "dependency graph looks truncated");
    let mut too_new = Vec::new();
    for pkg in packages {
        if !resolved.contains(pkg["id"].as_str().unwrap_or("")) {
            continue;
        }
        if let Some(rv) = pkg["rust_version"].as_str() {
            if parse_rust_version(rv) > workspace_msrv {
                too_new.push(format!(
                    "{} {} needs Rust {rv}",
                    pkg["name"].as_str().unwrap_or("?"),
                    pkg["version"].as_str().unwrap_or("?")
                ));
            }
        }
    }
    assert!(
        too_new.is_empty(),
        "workspace rust-version {workspace_msrv:?} is lower than its dependencies require: {too_new:?}"
    );
}

/// The executables must not need the Visual C++ Redistributable (VCRUNTIME140.dll is not part
/// of Windows), so the C runtime is linked statically. Two places have to say so, because
/// cargo takes its rustflags from one source only:
/// * `.cargo/config.toml` for every plain `cargo build` / `cargo test` and for CI;
/// * `scripts/build-release.ps1`, which sets `CARGO_ENCODED_RUSTFLAGS` for path remapping and
///   thereby switches the config file's flags off. It also checks the import table of the
///   finished executables, which is the real proof; this test only keeps the two settings
///   from being dropped unnoticed.
#[test]
fn the_c_runtime_is_linked_statically_in_plain_and_release_builds() {
    let root = workspace_root();

    let config = std::fs::read_to_string(root.join(".cargo").join("config.toml"))
        .expect(".cargo/config.toml must exist");
    let table = config
        .split("[target.x86_64-pc-windows-msvc]")
        .nth(1)
        .expect(".cargo/config.toml needs a [target.x86_64-pc-windows-msvc] table");
    let table = table.split("\n[").next().unwrap_or(table);
    let rustflags = table
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("rustflags"))
        .expect("[target.x86_64-pc-windows-msvc] needs a rustflags key");
    assert!(
        rustflags.contains("target-feature=+crt-static"),
        "rustflags of the MSVC target must contain target-feature=+crt-static: {rustflags}"
    );

    let script = std::fs::read_to_string(root.join("scripts").join("build-release.ps1"))
        .expect("scripts/build-release.ps1 must exist");
    let flags_block = script
        .split("$releaseRustFlags = @(")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .expect("build-release.ps1 must define $releaseRustFlags");
    assert!(
        flags_block.contains("\"-Ctarget-feature=+crt-static\""),
        "build-release.ps1 must pass -Ctarget-feature=+crt-static itself: {flags_block}"
    );
    assert!(
        script.contains("$env:CARGO_ENCODED_RUSTFLAGS = ($releaseRustFlags -join $unitSep)"),
        "the release build must be given $releaseRustFlags"
    );
    assert!(
        script.contains("Assert-NoNonSystemRuntimeImport $exeDst")
            && script.contains("Assert-NoNonSystemRuntimeImport $tsDst"),
        "the release script must check the import table of both executables"
    );
}

/// With the setting above, the test binaries themselves are built with a static C runtime,
/// unless the environment overrides the rustflags (coverage tools do; `cargo test` hands its
/// environment on to the test process, so the override is visible here).
#[test]
#[cfg(all(windows, target_env = "msvc"))]
fn this_build_uses_the_static_c_runtime_unless_rustflags_are_overridden() {
    let overridden = std::env::var_os("RUSTFLAGS").is_some()
        || std::env::var_os("CARGO_ENCODED_RUSTFLAGS").is_some();
    if overridden {
        return;
    }
    let static_runtime = cfg!(target_feature = "crt-static");
    assert!(
        static_runtime,
        ".cargo/config.toml asks for +crt-static, but this test binary was built without it"
    );
}
