//! Facts about this Windows that help to understand a problem report.

/// The build of Windows with its update revision, for example `26200.7462`. Empty when it
/// cannot be read.
#[cfg(windows)]
pub fn windows_build() -> String {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };

    /// Read a value into `buf` and return how many bytes of it were filled.
    fn read(name: PCWSTR, kind: REG_ROUTINE_FLAGS, buf: &mut [u16]) -> Option<usize> {
        let mut len = std::mem::size_of_val(buf) as u32;
        // SAFETY: `buf` is writable for `len` bytes, and the call reports how many it wrote.
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
                name,
                kind,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut len),
            )
        };
        result.is_ok().then_some(len as usize)
    }

    let mut text = [0u16; 32];
    let Some(len) = read(w!("CurrentBuildNumber"), RRF_RT_REG_SZ, &mut text) else {
        return String::new();
    };
    let build = String::from_utf16_lossy(&text[..len / 2]);
    let build = build.trim_end_matches('\0');
    let mut number = [0u16; 2];
    match read(w!("UBR"), RRF_RT_REG_DWORD, &mut number) {
        Some(4) => format!(
            "{build}.{}",
            u32::from(number[0]) | u32::from(number[1]) << 16
        ),
        _ => build.to_string(),
    }
}

#[cfg(not(windows))]
pub fn windows_build() -> String {
    String::new()
}

/// Whether this desktop is shown through Remote Desktop.
#[cfg(windows)]
pub fn is_remote_session() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
    // SAFETY: reads a system metric.
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

#[cfg(not(windows))]
pub fn is_remote_session() -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_build_is_two_numbers() {
        let build = windows_build();
        let parts: Vec<u32> = build.split('.').map(|p| p.parse().unwrap()).collect();
        assert_eq!(parts.len(), 2, "{build}");
        // Windows 10 1507 was 10240.
        assert!(parts[0] >= 10240, "{build}");
    }
}
