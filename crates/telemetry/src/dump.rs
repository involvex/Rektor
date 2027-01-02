//! User-mode process dump files.
//!
//! Windows writes `%TEMP%\Rektor\<name>-<pid>.dmp` with `MiniDumpWriteDump`.
//! The dump never prompts for elevation: access denied becomes
//! [`ServiceActionOutcome::ElevationRequired`]. No driver.

use std::path::PathBuf;

use crate::services::ServiceActionOutcome;

/// Sanitize a process name for a dump filename. Empty names become `process`.
pub fn dump_file_stem(process_name: &str, pid: u32) -> String {
    let mut stem = String::new();
    for ch in process_name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
            stem.push(ch);
        } else {
            stem.push('_');
        }
        if stem.len() >= 64 {
            break;
        }
    }
    let stem = stem.trim_matches('.').trim_matches('_');
    let name = if stem.is_empty() { "process" } else { stem };
    format!("{name}-{pid}")
}

/// Directory that receives dump files: `%TEMP%\Rektor` on Windows, `$TMPDIR/rektor` elsewhere.
pub fn dump_dir() -> PathBuf {
    let mut dir = std::env::temp_dir();
    #[cfg(windows)]
    {
        dir.push("Rektor");
    }
    #[cfg(not(windows))]
    {
        dir.push("rektor");
    }
    dir
}

/// Would-be dump path for `process_name` / `pid`. Mock returns this without writing.
pub fn dump_path(process_name: &str, pid: u32) -> PathBuf {
    dump_dir().join(format!("{}.dmp", dump_file_stem(process_name, pid)))
}

/// Write a minidump of `pid`. Non-Windows hosts return [`ServiceActionOutcome::Unsupported`].
pub fn create_process_dump(pid: u32, process_name: &str) -> Result<PathBuf, ServiceActionOutcome> {
    #[cfg(windows)]
    {
        windows::write(pid, process_name)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, process_name);
        Err(ServiceActionOutcome::Unsupported)
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::fs::{self, OpenOptions};
    use std::os::windows::io::AsRawHandle;
    use std::path::PathBuf;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::{MiniDumpNormal, MiniDumpWriteDump};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};

    use super::{dump_dir, dump_path};
    use crate::services::{ServiceActionOutcome, map_scm_error_code};

    fn code(err: windows::core::Error) -> u32 {
        (err.code().0 as u32) & 0xFFFF
    }

    pub(super) fn write(pid: u32, process_name: &str) -> Result<PathBuf, ServiceActionOutcome> {
        let dir = dump_dir();
        if fs::create_dir_all(&dir).is_err() {
            return Err(ServiceActionOutcome::Failed);
        }
        let path = dump_path(process_name, pid);
        let file = match OpenOptions::new().write(true).create(true).truncate(true).open(&path) {
            Ok(file) => file,
            Err(_) => return Err(ServiceActionOutcome::Failed),
        };
        // SAFETY: the process handle is opened here and closed before return.
        // The file handle is owned by `file` for the duration of MiniDumpWriteDump.
        unsafe {
            let handle = match OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) {
                Ok(handle) => handle,
                Err(err) => return Err(map_scm_error_code(code(err))),
            };
            let file_handle = HANDLE(file.as_raw_handle());
            let result = MiniDumpWriteDump(handle, pid, file_handle, MiniDumpNormal, None, None, None);
            drop(CloseHandle(handle));
            match result {
                Ok(()) => Ok(path),
                Err(err) => {
                    drop(file);
                    drop(fs::remove_file(&path));
                    Err(map_scm_error_code(code(err)))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dump_stem_sanitizes_and_falls_back() {
        assert_eq!(dump_file_stem("cursor", 48210), "cursor-48210");
        assert_eq!(dump_file_stem("foo bar.exe", 7), "foo_bar.exe-7");
        assert_eq!(dump_file_stem("???", 1), "process-1");
        assert_eq!(dump_file_stem("", 2), "process-2");
        let path = dump_path("cursor", 48210);
        assert!(path.ends_with("cursor-48210.dmp"));
        assert!(path.to_string_lossy().contains("Rektor") || path.to_string_lossy().contains("rektor"));
    }

    #[test]
    fn missing_pid_does_not_claim_success() {
        #[cfg(not(windows))]
        {
            assert_eq!(create_process_dump(1, "init"), Err(ServiceActionOutcome::Unsupported));
        }
        #[cfg(windows)]
        {
            assert_ne!(create_process_dump(u32::MAX, "missing"), Ok(dump_path("missing", u32::MAX)));
        }
    }
}
