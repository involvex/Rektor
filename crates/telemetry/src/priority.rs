//! Process priority class.
//!
//! Windows applies it with `SetPriorityClass`. Realtime is reported when the OS
//! already uses it, and setting it is refused here so the app does not ask for
//! Administrator.

use crate::services::ServiceActionOutcome;

/// Scheduling class for one process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ProcessPriority {
    Idle,
    BelowNormal,
    #[default]
    Normal,
    AboveNormal,
    High,
    /// Present only when the OS reports it. Not offered as a set target.
    Realtime,
}

impl ProcessPriority {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::BelowNormal => "Below normal",
            Self::Normal => "Normal",
            Self::AboveNormal => "Above normal",
            Self::High => "High",
            Self::Realtime => "Realtime",
        }
    }

    /// Classes the inspector can apply. Realtime is omitted.
    pub const SETTABLE: [ProcessPriority; 5] = [Self::Idle, Self::BelowNormal, Self::Normal, Self::AboveNormal, Self::High];

    /// Decode a Win32 priority-class value. Unknown values are `None`.
    pub fn from_class(raw: u32) -> Option<Self> {
        match raw {
            0x40 => Some(Self::Idle),
            0x4000 => Some(Self::BelowNormal),
            0x20 => Some(Self::Normal),
            0x8000 => Some(Self::AboveNormal),
            0x80 => Some(Self::High),
            0x100 => Some(Self::Realtime),
            _ => None,
        }
    }
}

/// Apply `priority` to `pid`. Realtime returns [`ServiceActionOutcome::ElevationRequired`]
/// without calling the OS. Other platforms return [`ServiceActionOutcome::Unsupported`].
pub fn set_process_priority(pid: u32, priority: ProcessPriority) -> ServiceActionOutcome {
    if priority == ProcessPriority::Realtime {
        return ServiceActionOutcome::ElevationRequired;
    }
    #[cfg(windows)]
    {
        windows::apply(pid, priority)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        ServiceActionOutcome::Unsupported
    }
}

/// Read the current class. `None` when the platform has no query or the process refuses it.
pub fn query_process_priority(pid: u32) -> Option<ProcessPriority> {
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

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, SetPriorityClass,
    };

    use super::ProcessPriority;
    use crate::services::{ServiceActionOutcome, map_scm_error_code};

    fn code(err: windows::core::Error) -> u32 {
        (err.code().0 as u32) & 0xFFFF
    }

    pub(super) fn query(pid: u32) -> Option<ProcessPriority> {
        // SAFETY: the handle is opened here and closed before return.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let raw = GetPriorityClass(handle);
            let _ = CloseHandle(handle);
            if raw == 0 { None } else { ProcessPriority::from_class(raw) }
        }
    }

    pub(super) fn apply(pid: u32, priority: ProcessPriority) -> ServiceActionOutcome {
        let class = match priority {
            ProcessPriority::Idle => IDLE_PRIORITY_CLASS,
            ProcessPriority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            ProcessPriority::Normal => NORMAL_PRIORITY_CLASS,
            ProcessPriority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            ProcessPriority::High => HIGH_PRIORITY_CLASS,
            ProcessPriority::Realtime => return ServiceActionOutcome::ElevationRequired,
        };
        // SAFETY: the handle is opened here and closed before return.
        unsafe {
            let handle = match OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                Ok(handle) => handle,
                Err(err) => return map_scm_error_code(code(err)),
            };
            let result = SetPriorityClass(handle, class);
            let _ = CloseHandle(handle);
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
    fn from_class_maps_the_win32_constants() {
        assert_eq!(ProcessPriority::from_class(0x40), Some(ProcessPriority::Idle));
        assert_eq!(ProcessPriority::from_class(0x4000), Some(ProcessPriority::BelowNormal));
        assert_eq!(ProcessPriority::from_class(0x20), Some(ProcessPriority::Normal));
        assert_eq!(ProcessPriority::from_class(0x8000), Some(ProcessPriority::AboveNormal));
        assert_eq!(ProcessPriority::from_class(0x80), Some(ProcessPriority::High));
        assert_eq!(ProcessPriority::from_class(0x100), Some(ProcessPriority::Realtime));
        assert_eq!(ProcessPriority::from_class(0), None);
    }

    #[test]
    fn realtime_is_refused_without_calling_the_os() {
        assert_eq!(set_process_priority(1, ProcessPriority::Realtime), ServiceActionOutcome::ElevationRequired);
        assert!(!ProcessPriority::SETTABLE.contains(&ProcessPriority::Realtime));
    }
}
