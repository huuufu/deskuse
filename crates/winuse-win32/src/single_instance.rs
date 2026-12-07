use winuse_common::WinUseResult;

#[cfg(windows)]
use winuse_common::WinUseError;

/// RAII single-instance mutex guard (`Local\DeskUse...`) that prevents
/// duplicate tray / HTTP / tsnet sidecar instances from colliding on `tsnet_state`
/// or registering duplicate system tray icons.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle_raw: isize,
    mutex_name: String,
}

// SAFETY: We create the named mutex with `bInitialOwner = false`, so the handle
// has no thread affinity and can be safely closed from any thread when dropped.
unsafe impl Send for SingleInstanceGuard {}
unsafe impl Sync for SingleInstanceGuard {}

impl SingleInstanceGuard {
    pub fn mutex_name(&self) -> &str {
        &self.mutex_name
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.handle_raw != 0 {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(
                    windows::Win32::Foundation::HANDLE(self.handle_raw as *mut core::ffi::c_void),
                );
            }
            self.handle_raw = 0;
        }
    }
}

/// Format the canonical Windows Local session mutex name.
/// - Default instance (`scope_key == None` or empty): `Local\DeskUse`
/// - Custom config scope (`Some(key)`): `Local\DeskUse_<sanitized_key>`
pub fn format_single_instance_mutex_name(scope_key: Option<&str>) -> String {
    let suffix = scope_key
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .take(48)
                .collect::<String>()
        })
        .unwrap_or_default();
    if suffix.is_empty() {
        r"Local\DeskUse".to_string()
    } else {
        format!(r"Local\DeskUse_{suffix}")
    }
}

/// Attempt to acquire the named single-instance mutex.
/// Returns:
/// - `Ok(Some(guard))` if this process is the sole active instance for `scope_key`.
/// - `Ok(None)` if another active instance already holds the mutex.
#[cfg(windows)]
pub fn try_acquire_single_instance(
    scope_key: Option<&str>,
) -> WinUseResult<Option<SingleInstanceGuard>> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS,
    };
    use windows::Win32::System::Threading::CreateMutexW;

    let mutex_name = format_single_instance_mutex_name(scope_key);
    let wide: Vec<u16> = OsStr::new(&mutex_name)
        .encode_wide()
        .chain(Some(0))
        .collect();

    unsafe {
        let handle = match CreateMutexW(None, false, PCWSTR(wide.as_ptr())) {
            Ok(h) => h,
            Err(e) => {
                // If an elevated instance already holds the named mutex, a standard-privilege
                // caller receives ERROR_ACCESS_DENIED; treat that as "already running".
                if e.code() == ERROR_ACCESS_DENIED.to_hresult()
                    || GetLastError() == ERROR_ACCESS_DENIED
                {
                    return Ok(None);
                }
                return Err(WinUseError::Internal(format!(
                    "failed creating single-instance mutex '{mutex_name}': {e}"
                )));
            }
        };
        let last_err = GetLastError();
        if last_err == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return Ok(None);
        }
        Ok(Some(SingleInstanceGuard {
            handle_raw: handle.0 as isize,
            mutex_name,
        }))
    }
}

#[cfg(not(windows))]
pub fn try_acquire_single_instance(
    scope_key: Option<&str>,
) -> WinUseResult<Option<SingleInstanceGuard>> {
    Ok(Some(SingleInstanceGuard {
        mutex_name: format_single_instance_mutex_name(scope_key),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_mutex_blocks_duplicate_and_releases_on_drop() {
        let scope = format!("unit_test_{}", uuid::Uuid::new_v4().simple());
        let first = try_acquire_single_instance(Some(&scope))
            .expect("first acquire should succeed")
            .expect("first instance should acquire mutex");
        assert!(first.mutex_name().starts_with(r"Local\DeskUse_"));

        let second = try_acquire_single_instance(Some(&scope))
            .expect("second acquire call should not error");
        assert!(
            second.is_none(),
            "duplicate instance with same scope must be rejected"
        );

        drop(first);

        let third = try_acquire_single_instance(Some(&scope))
            .expect("re-acquire after drop should succeed");
        assert!(
            third.is_some(),
            "mutex should be acquirable again once previous guard drops"
        );
    }
}
