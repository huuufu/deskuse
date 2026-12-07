//! Windows display-language detection for runtime locale resolution.

/// Preferred Windows display (UI) languages of the current user, most preferred first, as
/// BCP 47 tags such as `["ja-JP", "en-US"]`. Returns an empty list if the query fails.
#[cfg(windows)]
pub fn system_ui_languages() -> Vec<String> {
    use windows::core::PWSTR;
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

    unsafe {
        let mut count: u32 = 0;
        let mut len: u32 = 0;
        // First call reports the required buffer size in UTF-16 units (double-NUL terminated).
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, PWSTR::null(), &mut len)
            .is_err()
            || len == 0
        {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_err()
        {
            return Vec::new();
        }
        buf.split(|unit| *unit == 0)
            .filter(|part| !part.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

/// Non-Windows hosts (development only): derive the language from the POSIX locale variables.
#[cfg(not(windows))]
pub fn system_ui_languages() -> Vec<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .filter(|value| !value.trim().is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_ui_languages_are_well_formed_tags() {
        // Read-only query; the result depends on the machine but must always be usable input
        // for `Locale::negotiate` (never panics, no empty entries).
        for tag in system_ui_languages() {
            assert!(!tag.trim().is_empty());
            let _ = winuse_common::Locale::negotiate(&tag);
        }
    }
}
