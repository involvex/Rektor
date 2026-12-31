//! Windows EcoQoS (Efficiency mode) via `PROCESS_POWER_THROTTLING_STATE`.
//!
//! User-mode only: `Get/SetProcessInformation` with `ProcessPowerThrottling`.
//! The execution-speed mask throttles the process to save power. Access
//! denied maps to [`ServiceActionOutcome::ElevationRequired`] so the UI can
//! toast "Needs elevation" instead of failing. No driver, no admin force.

use crate::services::ServiceActionOutcome;

/// Read whether EcoQoS execution-speed throttling is on for `pid`.
///
/// `None` on non-Windows hosts, or when the process refuses the query
/// (gone, protected, or insufficient rights). Callers query only the
/// inspected process, mirroring the priority query.
pub fn query_process_efficiency_mode(pid: u32) -> Option<bool> {
    #[cfg(windows)]
    {
        windows::query(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// Enable or disable EcoQoS execution-speed throttling for `pid`.
///
/// Non-Windows hosts return [`ServiceActionOutcome::Unsupported`]. Win32
/// access-denied returns [`ServiceActionOutcome::ElevationRequired`].
pub fn set_process_efficiency_mode(pid: u32, enabled: bool) -> ServiceActionOutcome {
    #[cfg(windows)]
    {
        windows::apply(pid, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, enabled);
        ServiceActionOutcome::Unsupported
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::ffi::c_void;

    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetProcessInformation, OpenProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_INFORMATION, PROCESS_SET_INFORMATION, ProcessPowerThrottling, SetProcessInformation,
    };

    use crate::services::{ServiceActionOutcome, map_scm_error_code};

    const CURRENT_VERSION: u32 = PROCESS_POWER_THROTTLING_CURRENT_VERSION;
    const EXECUTION_SPEED: u32 = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;

    fn code(err: windows::core::Error) -> u32 {
        (err.code().0 as u32) & 0xFFFF
    }

    fn state_for(enabled: bool) -> PROCESS_POWER_THROTTLING_STATE {
        PROCESS_POWER_THROTTLING_STATE {
            Version: CURRENT_VERSION,
            ControlMask: EXECUTION_SPEED,
            StateMask: if enabled { EXECUTION_SPEED } else { 0 },
        }
    }

    pub(super) fn query(pid: u32) -> Option<bool> {
        // SAFETY: the handle is opened here and closed before return. The
        // state struct outlives the call and matches the requested size.
        unsafe {
            // PROCESS_QUERY_LIMITED_INFORMATION is not enough for
            // GetProcessInformation(ProcessPowerThrottling); QUERY_INFORMATION is.
            let handle = OpenProcess(PROCESS_QUERY_INFORMATION, false, pid).ok()?;
            let mut state = state_for(false);
            let result = GetProcessInformation(
                handle,
                ProcessPowerThrottling,
                std::ptr::addr_of_mut!(state).cast::<c_void>(),
                size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
            let mask = state.StateMask;
            drop(CloseHandle(handle));
            result.ok()?;
            Some(mask & EXECUTION_SPEED != 0)
        }
    }

    pub(super) fn apply(pid: u32, enabled: bool) -> ServiceActionOutcome {
        // SAFETY: the handle is opened here and closed before return. The
        // state struct outlives the call and matches the requested size.
        unsafe {
            let handle = match OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                Ok(handle) => handle,
                Err(err) => return map_scm_error_code(code(err)),
            };
            let state = state_for(enabled);
            let result = SetProcessInformation(
                handle,
                ProcessPowerThrottling,
                std::ptr::addr_of!(state).cast::<c_void>(),
                size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
            drop(CloseHandle(handle));
            match result {
                Ok(()) => ServiceActionOutcome::Ok,
                Err(err) => map_scm_error_code(code(err)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_windows_set_is_unsupported_and_query_is_none() {
        #[cfg(not(windows))]
        {
            assert_eq!(set_process_efficiency_mode(1, true), ServiceActionOutcome::Unsupported);
            assert_eq!(set_process_efficiency_mode(1, false), ServiceActionOutcome::Unsupported);
            assert_eq!(query_process_efficiency_mode(1), None);
        }
        #[cfg(windows)]
        {
            // A missing pid must never panic or claim success.
            assert_ne!(set_process_efficiency_mode(u32::MAX, true), ServiceActionOutcome::Ok);
            assert_eq!(query_process_efficiency_mode(u32::MAX), None);
        }
    }

    #[test]
    fn windows_self_process_round_trips_when_queryable() {
        #[cfg(windows)]
        {
            // When the host answers the query for our own process, setting and
            // re-reading the flag must round-trip, and we restore the start state.
            let pid = std::process::id();
            if let Some(initial) = query_process_efficiency_mode(pid) {
                assert_eq!(set_process_efficiency_mode(pid, true), ServiceActionOutcome::Ok);
                assert_eq!(query_process_efficiency_mode(pid), Some(true));
                assert_eq!(set_process_efficiency_mode(pid, initial), ServiceActionOutcome::Ok);
                assert_eq!(query_process_efficiency_mode(pid), Some(initial));
            }
        }
    }
}
