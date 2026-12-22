//! What Windows knows about `deskuse.exe` from the file itself.
#![cfg(windows)]

/// The program had no resources at all: Task Manager and the list of startup apps showed a file
/// name and an empty icon, and dialogs looked like those of Windows 2000.
#[test]
fn the_program_has_a_name_an_icon_and_a_manifest() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_deskuse")).unwrap();
    let contains = |what: &[u8]| program.windows(what.len()).any(|part| part == what);
    let wide = |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };

    assert!(contains(&wide("FileDescription")));
    assert!(contains(&wide(env!("CARGO_PKG_VERSION"))));
    let icon = include_bytes!("../../../assets/brand/icon.ico");
    // The largest picture comes last in the file.
    assert!(contains(&icon[icon.len() - 2_000..]), "the brand icon");
    // Dialogs in the look of the Windows version, pixels on every monitor, no more rights.
    for part in [
        "Microsoft.Windows.Common-Controls",
        "PerMonitorV2",
        r#"level="asInvoker""#,
    ] {
        assert!(contains(part.as_bytes()), "{part}");
    }
}
