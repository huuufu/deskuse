//! The program that started this one.

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, OpenProcess, WaitForSingleObject,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

/// The parent process, for finding out later whether it still runs.
pub struct ParentProcess(HANDLE);

// SAFETY: a process handle may be used and closed on any thread.
unsafe impl Send for ParentProcess {}
unsafe impl Sync for ParentProcess {}

impl ParentProcess {
    /// `None` when it has ended already or cannot be looked at.
    pub fn find() -> Option<Self> {
        // SAFETY: plain calls with structures of the right size; the snapshot is closed.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let own = GetCurrentProcessId();
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut found = None;
            let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
            while more && found.is_none() {
                if entry.th32ProcessID == own {
                    found = Some(entry.th32ParentProcessID);
                }
                more = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
            let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
            let parent = Self(OpenProcess(access, false, found?).ok()?);
            // Windows gives the number of an ended process to a new one. A parent is older.
            let older = started(parent.0)? <= started(GetCurrentProcess())?;
            older.then_some(parent)
        }
    }

    pub fn has_ended(&self) -> bool {
        // SAFETY: the handle is open; no time is spent waiting.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for ParentProcess {
    fn drop(&mut self) {
        // SAFETY: opened by `find` and closed only here.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// When a process was started, as a number that grows with the time.
unsafe fn started(process: HANDLE) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [created, ended, kernel, user] = &mut times;
    GetProcessTimes(process, created, ended, kernel, user).ok()?;
    Some(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_runs_the_tests_is_still_there() {
        let parent = ParentProcess::find().expect("started by cargo or a shell");
        assert!(!parent.has_ended());
    }
}
