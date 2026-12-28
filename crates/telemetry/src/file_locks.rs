//! Read-only "who has this file open" lookup.
//!
//! Windows uses Restart Manager (`RmStartSession` / `RmRegisterResources` /
//! `RmGetList`). The lookup never shuts a process down and never loads a driver.

/// Mock path that returns seeded lockers in headless tests.
pub const MOCK_LOCKED_PATH: &str = "rektor-locked-demo";

/// One process Restart Manager reports as using the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLocker {
    pub pid: u32,
    pub name: String,
}

/// Outcome of one lookup. Read-only: a successful result never ends a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileLockLookup {
    Lockers(Vec<FileLocker>),
    Failed(String),
    Unsupported,
}

/// Trim, reject empty / control characters. The live lookup also requires the path to exist.
pub fn normalize_lock_path(path: &str) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Type a file path.".into());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("The path contains a control character.".into());
    }
    Ok(trimmed.to_string())
}

/// Drop pid 0, empty names, and later duplicates. Stable pid order.
pub fn filter_lockers(lockers: Vec<FileLocker>) -> Vec<FileLocker> {
    let mut out = Vec::new();
    for mut locker in lockers {
        if locker.pid == 0 {
            continue;
        }
        locker.name = locker.name.trim().to_string();
        if locker.name.is_empty() {
            locker.name = format!("PID {}", locker.pid);
        }
        if out.iter().any(|seen: &FileLocker| seen.pid == locker.pid) {
            continue;
        }
        out.push(locker);
    }
    out.sort_by_key(|locker| locker.pid);
    out
}

/// Decode a Restart Manager UTF-16 app name, stopping at the first NUL.
pub fn parse_rm_app_name(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end]).trim().to_string()
}

/// Seeded lockers for [`MOCK_LOCKED_PATH`].
pub fn seed_file_lockers() -> Vec<FileLocker> {
    filter_lockers(vec![
        FileLocker { pid: 48210, name: "cursor".into() },
        FileLocker { pid: 1044, name: "code".into() },
        FileLocker { pid: 0, name: "ignored".into() },
        FileLocker { pid: 48210, name: "cursor-dup".into() },
    ])
}

/// Mock lookup: the seeded path returns lockers; any other non-empty path is empty.
pub fn mock_who_has_file_open(path: &str) -> FileLockLookup {
    match normalize_lock_path(path) {
        Err(err) => FileLockLookup::Failed(err),
        Ok(path) if path == MOCK_LOCKED_PATH || path.ends_with(MOCK_LOCKED_PATH) => FileLockLookup::Lockers(seed_file_lockers()),
        Ok(_) => FileLockLookup::Lockers(Vec::new()),
    }
}

/// Live lookup. Windows uses Restart Manager. Other hosts return [`FileLockLookup::Unsupported`].
pub fn who_has_file_open(path: &str) -> FileLockLookup {
    let path = match normalize_lock_path(path) {
        Ok(path) => path,
        Err(err) => return FileLockLookup::Failed(err),
    };
    if !std::path::Path::new(&path).exists() {
        return FileLockLookup::Failed("That path does not exist.".into());
    }
    #[cfg(windows)]
    {
        windows::query(&path)
    }
    #[cfg(not(windows))]
    {
        FileLockLookup::Unsupported
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_MORE_DATA};
    use windows::Win32::System::RestartManager::{
        CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources, RmStartSession,
    };
    use windows::core::{PCWSTR, PWSTR};

    use super::{FileLockLookup, FileLocker, filter_lockers, parse_rm_app_name};

    pub(super) fn query(path: &str) -> FileLockLookup {
        match query_inner(path) {
            Ok(lockers) => FileLockLookup::Lockers(filter_lockers(lockers)),
            Err(err) => FileLockLookup::Failed(err),
        }
    }

    fn query_inner(path: &str) -> Result<Vec<FileLocker>, String> {
        let mut session = 0u32;
        let mut key = [0u16; (CCH_RM_SESSION_KEY as usize) + 1];
        // SAFETY: Restart Manager writes a session handle and a NUL-terminated key into these buffers.
        let start = unsafe { RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) };
        if start.is_err() {
            return Err(map_rm_error(start.0));
        }
        let result = register_and_list(session, path);
        // SAFETY: `session` came from a successful RmStartSession.
        let ended = unsafe { RmEndSession(session) };
        match result {
            Ok(lockers) if ended.is_ok() => Ok(lockers),
            Ok(_) => Err(map_rm_error(ended.0)),
            Err(err) => Err(err),
        }
    }

    fn register_and_list(session: u32, path: &str) -> Result<Vec<FileLocker>, String> {
        let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
        let files = [PCWSTR(wide.as_ptr())];
        // SAFETY: `files` holds one NUL-terminated path that lives for this call.
        let registered = unsafe { RmRegisterResources(session, Some(&files), None, None) };
        if registered.is_err() {
            return Err(map_rm_error(registered.0));
        }

        let mut needed = 0u32;
        let mut count = 0u32;
        let mut reboot = 0u32;
        // SAFETY: the first RmGetList asks for the required process count and writes no process rows.
        let probe = unsafe { RmGetList(session, &mut needed, &mut count, None, &mut reboot) };
        if probe.is_ok() && needed == 0 {
            return Ok(Vec::new());
        }
        if probe != ERROR_MORE_DATA && probe.is_err() {
            return Err(map_rm_error(probe.0));
        }
        if needed == 0 {
            return Ok(Vec::new());
        }

        let mut infos = vec![RM_PROCESS_INFO::default(); needed as usize];
        count = needed;
        // SAFETY: `infos` is `needed` rows long, matching the probe.
        let listed = unsafe { RmGetList(session, &mut needed, &mut count, Some(infos.as_mut_ptr()), &mut reboot) };
        if listed.is_err() {
            return Err(map_rm_error(listed.0));
        }
        infos.truncate(count as usize);
        Ok(infos.into_iter().map(|info| FileLocker { pid: info.Process.dwProcessId, name: parse_rm_app_name(&info.strAppName) }).collect())
    }

    fn map_rm_error(code: u32) -> String {
        if code == ERROR_ACCESS_DENIED.0 {
            "Needs elevation to inspect that path.".into()
        } else {
            format!("Restart Manager could not inspect that path (error {code}).")
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn normalize_rejects_empty_and_control_chars() {
        assert!(normalize_lock_path("").is_err());
        assert!(normalize_lock_path("   ").is_err());
        assert!(normalize_lock_path("a\nb").is_err());
        assert_eq!(normalize_lock_path("  C:\\tmp\\a.txt  ").expect("path"), "C:\\tmp\\a.txt");
    }

    #[test]
    fn filter_drops_pid_zero_and_duplicate_pids() {
        let filtered = filter_lockers(vec![
            FileLocker { pid: 20, name: "b".into() },
            FileLocker { pid: 0, name: "zero".into() },
            FileLocker { pid: 10, name: "a".into() },
            FileLocker { pid: 20, name: "b-again".into() },
            FileLocker { pid: 11, name: "  ".into() },
        ]);
        assert_eq!(
            filtered,
            vec![
                FileLocker { pid: 10, name: "a".into() },
                FileLocker { pid: 11, name: "PID 11".into() },
                FileLocker { pid: 20, name: "b".into() },
            ]
        );
    }

    #[test]
    fn parse_rm_app_name_stops_at_nul() {
        let mut wide = [0u16; 8];
        wide[0] = b'c' as u16;
        wide[1] = b'o' as u16;
        wide[2] = b'd' as u16;
        wide[3] = b'e' as u16;
        assert_eq!(parse_rm_app_name(&wide), "code");
        assert_eq!(parse_rm_app_name(&[0, b'x' as u16]), "");
    }

    #[test]
    fn mock_lookup_returns_seeded_lockers_for_the_demo_path() {
        assert_eq!(mock_who_has_file_open(""), FileLockLookup::Failed("Type a file path.".into()));
        match mock_who_has_file_open(MOCK_LOCKED_PATH) {
            FileLockLookup::Lockers(lockers) => {
                assert_eq!(lockers.len(), 2);
                assert_eq!(lockers[0].pid, 1044);
                assert_eq!(lockers[1].name, "cursor");
            }
            other => panic!("expected lockers, got {other:?}"),
        }
        assert_eq!(mock_who_has_file_open("other.txt"), FileLockLookup::Lockers(Vec::new()));
    }

    #[test]
    fn live_lookup_is_unsupported_off_windows_and_missing_paths_fail() {
        assert!(matches!(who_has_file_open(""), FileLockLookup::Failed(_)));
        assert!(matches!(who_has_file_open("rektor-missing-lock-path"), FileLockLookup::Failed(_)));
        #[cfg(not(windows))]
        {
            let path = std::env::temp_dir().join(format!("rektor-lock-{}", std::process::id()));
            std::fs::write(&path, b"x").expect("temp file");
            assert_eq!(who_has_file_open(&path.to_string_lossy()), FileLockLookup::Unsupported);
            drop(std::fs::remove_file(&path));
        }
    }

    #[cfg(windows)]
    #[test]
    fn restart_manager_sees_this_process_holding_a_temp_file() {
        let path = std::env::temp_dir().join(format!("rektor-lock-{}.txt", std::process::id()));
        let file = std::fs::File::create(&path).expect("create");
        let lookup = who_has_file_open(&path.to_string_lossy());
        drop(file);
        drop(std::fs::remove_file(&path));
        match lookup {
            FileLockLookup::Lockers(lockers) => {
                let pid = std::process::id();
                assert!(lockers.iter().any(|locker| locker.pid == pid), "Restart Manager should list pid {pid}, got {lockers:?}");
            }
            FileLockLookup::Failed(err) => panic!("lookup failed: {err}"),
            FileLockLookup::Unsupported => panic!("Windows should support Restart Manager"),
        }
    }
}
