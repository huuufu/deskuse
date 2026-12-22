//! Which program Windows opens something with.

use std::path::Path;

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::UI::Shell::{
    AssocQueryStringW, ASSOCF, ASSOCF_IS_PROTOCOL, ASSOCF_NONE, ASSOCSTR_EXECUTABLE,
};

/// The program that opens a file, a folder or an address, without its folder and `.exe` and in
/// small letters: "excel" for a workbook, "explorer" for a folder. `None` for a program, and
/// where Windows does not say, for example because it is an app from the Store.
pub fn program_that_opens(target: &str) -> Option<String> {
    let target = target.trim().trim_matches('"');
    let path = Path::new(target);
    let scheme = target.split_once(':').map(|(scheme, _)| scheme);
    let scheme = scheme.filter(|scheme| {
        let of_a_scheme = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
        scheme.len() > 1 && scheme.chars().all(of_a_scheme)
    });
    let ending = path.extension().and_then(|ending| ending.to_str());
    let (what, how) = match (scheme, ending) {
        (Some(scheme), _) => (scheme.to_string(), ASSOCF_IS_PROTOCOL),
        (None, Some(ending)) if !path.is_dir() => (format!(".{ending}"), ASSOCF_NONE),
        // A program is called by its name alone.
        (None, None) if !target.contains(['\\', '/']) => return None,
        _ => ("Folder".to_string(), ASSOCF_NONE),
    };
    let program = executable_for(&what, how)?;
    let program = Path::new(&program);
    let is_program = program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    let name = program.file_stem()?.to_str()?.to_lowercase();
    // The one that asks what to open it with.
    (is_program && name != "openwith").then_some(name)
}

fn executable_for(what: &str, how: ASSOCF) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut length = text.len() as u32;
    // SAFETY: the place is as long as it says, and the name ends with a zero.
    unsafe {
        let place = PWSTR(text.as_mut_ptr());
        let what = HSTRING::from(what);
        AssocQueryStringW(
            how,
            ASSOCSTR_EXECUTABLE,
            &what,
            PCWSTR::null(),
            place,
            &mut length,
        )
        .ok()
        .ok()?;
    }
    let end = text.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&text[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_knows_what_opens_a_folder_and_a_program_opens_itself() {
        let folder = std::env::temp_dir();
        let folder = folder.to_string_lossy();
        assert_eq!(program_that_opens(&folder).as_deref(), Some("explorer"));
        for program in ["notepad", "wt", r"C:\Windows\notepad.exe", ""] {
            assert_eq!(program_that_opens(program), None, "{program}");
        }
        assert_eq!(program_that_opens("nosuchscheme-x:1"), None);
        // Whatever this PC has for it.
        for target in [
            "https://example.com/a.html",
            r"D:\none\report.html",
            "mailto:x",
        ] {
            println!("{target}: {:?}", program_that_opens(target));
        }
    }
}
