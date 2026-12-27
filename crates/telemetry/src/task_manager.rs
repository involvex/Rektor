//! Replace or restore the Windows Task Manager via Image File Execution Options.
//!
//! Writes `Debugger` on `taskmgr.exe` so launches (including Ctrl+Shift+Esc) start
//! Rektor. Restore deletes that value only when it still points at this install.
//! The real `taskmgr.exe` on disk is never replaced.

use crate::services::ServiceActionOutcome;

/// Native (64-bit) IFEO subkey for Task Manager.
pub const IFEO_TASKMGR_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";
/// WOW64 IFEO subkey so 32-bit `taskmgr.exe` launches are covered on 64-bit Windows.
pub const IFEO_TASKMGR_WOW_KEY: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";

#[cfg(windows)]
mod windows;

/// Quoted absolute path stored as the IFEO `Debugger` value.
pub fn debugger_command(exe_path: &str) -> String {
    let path = strip_quotes(exe_path.trim());
    format!("\"{path}\"")
}

/// True when `debugger` launches `exe_path` (case-insensitive, quotes and `\\?\` ignored).
pub fn debugger_targets_rektor(debugger: &str, exe_path: &str) -> bool {
    let left = normalize_exe_path(&debugger_exe(debugger));
    let right = normalize_exe_path(exe_path);
    !left.is_empty() && left == right
}

/// Whether restore should delete the current `Debugger` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreAction {
    /// No Debugger is set.
    Nothing,
    /// Debugger points at this Rektor install.
    Delete,
    /// Another tool owns the Debugger; leave it.
    LeaveForeign,
}

/// Decide restore from the current Debugger string.
pub fn restore_action(current: Option<&str>, exe_path: &str) -> RestoreAction {
    match current.map(str::trim).filter(|value| !value.is_empty()) {
        None => RestoreAction::Nothing,
        Some(debugger) if debugger_targets_rektor(debugger, exe_path) => RestoreAction::Delete,
        Some(_) => RestoreAction::LeaveForeign,
    }
}

/// Native and WOW64 Debugger slots. Tests use an in-memory map so HKLM is never written.
#[cfg(any(windows, test))]
pub trait IfeoStore {
    fn read_debugger(&self, wow: bool) -> Result<Option<String>, ServiceActionOutcome>;
    fn write_debugger(&mut self, wow: bool, debugger: &str) -> Result<(), ServiceActionOutcome>;
    fn clear_debugger(&mut self, wow: bool) -> Result<(), ServiceActionOutcome>;
}

/// Point Task Manager launches at `exe_path`. Overwrites a foreign Debugger.
pub fn replace_task_manager(exe_path: &str) -> ServiceActionOutcome {
    if exe_path.trim().is_empty() {
        return ServiceActionOutcome::Failed;
    }
    #[cfg(windows)]
    {
        replace_with_store(&mut windows::RegistryStore, exe_path, windows::wow64_ifeo())
    }
    #[cfg(not(windows))]
    {
        let _ = exe_path;
        ServiceActionOutcome::Unsupported
    }
}

/// Restore stock Task Manager when the Debugger still points at `exe_path`.
///
/// A missing key is success. A foreign Debugger is left in place and still succeeds.
pub fn restore_task_manager(exe_path: &str) -> ServiceActionOutcome {
    if exe_path.trim().is_empty() {
        return ServiceActionOutcome::Failed;
    }
    #[cfg(windows)]
    {
        restore_with_store(&mut windows::RegistryStore, exe_path, windows::wow64_ifeo())
    }
    #[cfg(not(windows))]
    {
        let _ = exe_path;
        ServiceActionOutcome::Unsupported
    }
}

/// True when either IFEO view's Debugger points at `exe_path`.
pub fn task_manager_replaced_by(exe_path: &str) -> bool {
    #[cfg(windows)]
    {
        replaced_by_store(&windows::RegistryStore, exe_path, windows::wow64_ifeo())
    }
    #[cfg(not(windows))]
    {
        let _ = exe_path;
        false
    }
}

#[cfg(any(windows, test))]
pub fn replace_with_store(store: &mut impl IfeoStore, exe_path: &str, wow: bool) -> ServiceActionOutcome {
    let debugger = debugger_command(exe_path);
    if let Err(outcome) = store.write_debugger(false, &debugger) {
        return outcome;
    }
    if wow && let Err(outcome) = store.write_debugger(true, &debugger) {
        return outcome;
    }
    ServiceActionOutcome::Ok
}

#[cfg(any(windows, test))]
pub fn restore_with_store(store: &mut impl IfeoStore, exe_path: &str, wow: bool) -> ServiceActionOutcome {
    if let Err(outcome) = restore_view(store, exe_path, false) {
        return outcome;
    }
    if wow && let Err(outcome) = restore_view(store, exe_path, true) {
        return outcome;
    }
    ServiceActionOutcome::Ok
}

#[cfg(any(windows, test))]
pub fn replaced_by_store(store: &impl IfeoStore, exe_path: &str, wow: bool) -> bool {
    let native = store.read_debugger(false).ok().flatten().is_some_and(|debugger| debugger_targets_rektor(&debugger, exe_path));
    let wow_hit = wow && store.read_debugger(true).ok().flatten().is_some_and(|debugger| debugger_targets_rektor(&debugger, exe_path));
    native || wow_hit
}

#[cfg(any(windows, test))]
fn restore_view(store: &mut impl IfeoStore, exe_path: &str, wow: bool) -> Result<(), ServiceActionOutcome> {
    let current = store.read_debugger(wow)?;
    match restore_action(current.as_deref(), exe_path) {
        RestoreAction::Nothing | RestoreAction::LeaveForeign => Ok(()),
        RestoreAction::Delete => store.clear_debugger(wow),
    }
}

/// Apply `--replace-task-manager` / `--restore-task-manager` for this process binary.
///
/// Returns a process exit code. Access denied triggers one UAC relaunch on Windows.
pub fn run_task_manager_cli(replace: bool) -> i32 {
    let exe = match std::env::current_exe() {
        Ok(path) => path,
        Err(_) => return 1,
    };
    let path = exe.to_string_lossy();
    let outcome = if replace { replace_task_manager(&path) } else { restore_task_manager(&path) };
    match outcome {
        ServiceActionOutcome::Ok => 0,
        ServiceActionOutcome::ElevationRequired => {
            #[cfg(windows)]
            {
                windows::relaunch_elevated(replace)
            }
            #[cfg(not(windows))]
            {
                1
            }
        }
        ServiceActionOutcome::Unsupported | ServiceActionOutcome::Failed | ServiceActionOutcome::Pending => 1,
    }
}

fn debugger_exe(debugger: &str) -> String {
    let trimmed = debugger.trim();
    if let Some(rest) = trimmed.strip_prefix('"') { rest.split('"').next().unwrap_or("").to_string() } else { trimmed.to_string() }
}

fn strip_quotes(path: &str) -> &str {
    path.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).unwrap_or(path)
}

fn normalize_exe_path(path: &str) -> String {
    let mut value = strip_quotes(path.trim()).replace('/', "\\");
    if let Some(stripped) = value.strip_prefix(r"\\?\") {
        value = stripped.to_string();
    }
    value.trim_end_matches('\\').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::services::{ERROR_ACCESS_DENIED, ERROR_PRIVILEGE_NOT_HELD, map_scm_error_code};

    #[test]
    fn debugger_command_quotes_the_exe_path() {
        assert_eq!(debugger_command(r"C:\Program Files\Rektor\rektor.exe"), r#""C:\Program Files\Rektor\rektor.exe""#);
        assert_eq!(debugger_command(r#""C:\Program Files\Rektor\rektor.exe""#), r#""C:\Program Files\Rektor\rektor.exe""#);
    }

    #[test]
    fn debugger_targets_rektor_ignores_quotes_case_and_prefix() {
        let exe = r"C:\Program Files\Rektor\rektor.exe";
        assert!(debugger_targets_rektor(r#""C:\Program Files\Rektor\rektor.exe""#, exe));
        assert!(debugger_targets_rektor(r"c:\program files\rektor\REKTOR.EXE", exe));
        assert!(debugger_targets_rektor(r"\\?\C:\Program Files\Rektor\rektor.exe", exe));
        assert!(debugger_targets_rektor(r#""C:/Program Files/Rektor/rektor.exe""#, exe));
        assert!(!debugger_targets_rektor(r#""C:\Program Files\Process Explorer\procexp64.exe""#, exe));
        assert!(!debugger_targets_rektor("", exe));
    }

    #[test]
    fn restore_leaves_a_foreign_debugger_alone() {
        let exe = r"C:\Rektor\rektor.exe";
        assert_eq!(restore_action(None, exe), RestoreAction::Nothing);
        assert_eq!(restore_action(Some(""), exe), RestoreAction::Nothing);
        assert_eq!(restore_action(Some(r#""C:\Rektor\rektor.exe""#), exe), RestoreAction::Delete);
        assert_eq!(restore_action(Some(r#""C:\Tools\procexp64.exe""#), exe), RestoreAction::LeaveForeign);
    }

    #[test]
    fn restore_of_a_missing_debugger_is_success() {
        let mut store = MemoryStore::default();
        assert_eq!(restore_with_store(&mut store, r"C:\Rektor\rektor.exe", true), ServiceActionOutcome::Ok);
        assert!(store.native.is_none());
        assert!(store.wow.is_none());
        assert_eq!(restore_task_manager(""), ServiceActionOutcome::Failed);
    }

    #[test]
    fn replace_and_restore_round_trip_on_a_memory_store() {
        let exe = r"C:\Program Files\Rektor\rektor.exe";
        let mut store = MemoryStore::default();
        assert_eq!(replace_with_store(&mut store, exe, true), ServiceActionOutcome::Ok);
        assert_eq!(store.native.as_deref(), Some(r#""C:\Program Files\Rektor\rektor.exe""#));
        assert_eq!(store.wow.as_deref(), Some(r#""C:\Program Files\Rektor\rektor.exe""#));
        assert!(replaced_by_store(&store, exe, true));
        assert_eq!(restore_with_store(&mut store, exe, true), ServiceActionOutcome::Ok);
        assert!(store.native.is_none());
        assert!(store.wow.is_none());
    }

    #[test]
    fn restore_with_store_leaves_a_foreign_debugger() {
        let mut store = MemoryStore { native: Some(r#""C:\Tools\procexp64.exe""#.into()), wow: None };
        assert_eq!(restore_with_store(&mut store, r"C:\Rektor\rektor.exe", true), ServiceActionOutcome::Ok);
        assert_eq!(store.native.as_deref(), Some(r#""C:\Tools\procexp64.exe""#));
    }

    #[derive(Default)]
    struct MemoryStore {
        native: Option<String>,
        wow: Option<String>,
    }

    impl IfeoStore for MemoryStore {
        fn read_debugger(&self, wow: bool) -> Result<Option<String>, ServiceActionOutcome> {
            Ok(if wow { self.wow.clone() } else { self.native.clone() })
        }

        fn write_debugger(&mut self, wow: bool, debugger: &str) -> Result<(), ServiceActionOutcome> {
            if wow {
                self.wow = Some(debugger.to_string());
            } else {
                self.native = Some(debugger.to_string());
            }
            Ok(())
        }

        fn clear_debugger(&mut self, wow: bool) -> Result<(), ServiceActionOutcome> {
            if wow {
                self.wow = None;
            } else {
                self.native = None;
            }
            Ok(())
        }
    }

    #[test]
    fn registry_access_denied_maps_to_elevation() {
        assert_eq!(map_scm_error_code(ERROR_ACCESS_DENIED), ServiceActionOutcome::ElevationRequired);
        assert_eq!(map_scm_error_code(ERROR_PRIVILEGE_NOT_HELD), ServiceActionOutcome::ElevationRequired);
    }

    #[cfg(not(windows))]
    #[test]
    fn replace_and_restore_are_unsupported_off_windows() {
        assert_eq!(replace_task_manager(r"/opt/rektor"), ServiceActionOutcome::Unsupported);
        assert_eq!(restore_task_manager(r"/opt/rektor"), ServiceActionOutcome::Unsupported);
        assert!(!task_manager_replaced_by(r"/opt/rektor"));
    }
}
