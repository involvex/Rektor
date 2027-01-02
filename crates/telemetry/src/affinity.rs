//! Process CPU affinity.
//!
//! Windows reads and writes a 64-bit mask with `Get/SetProcessAffinityMask`.
//! The mask is capped at 64 logical CPUs (the Win32 affinity mask width).
//! Access denied maps to [`ServiceActionOutcome::ElevationRequired`]. No driver.

use crate::services::ServiceActionOutcome;

/// Mask covering the first `logical_cpus` bits, capped at 64.
pub fn all_cpus_mask(logical_cpus: usize) -> u64 {
    let n = logical_cpus.clamp(1, 64);
    if n == 64 { u64::MAX } else { (1u64 << n) - 1 }
}

/// Whether CPU index `cpu` is set in `mask`. Indices above 63 are always false.
pub fn affinity_has_cpu(mask: u64, cpu: usize) -> bool {
    cpu < 64 && (mask & (1u64 << cpu)) != 0
}

/// Toggle `cpu` in `mask`. The last remaining CPU cannot be cleared.
pub fn toggle_affinity_cpu(mask: u64, cpu: usize) -> u64 {
    if cpu >= 64 {
        return mask;
    }
    let bit = 1u64 << cpu;
    let next = mask ^ bit;
    if next == 0 { mask } else { next }
}

/// Read the current affinity mask. `None` when the platform has no query or the
/// process refuses it. Callers query only the menu / inspector pid.
pub fn query_process_affinity(pid: u32) -> Option<u64> {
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

/// Apply `mask` to `pid`. A zero mask is refused. Non-Windows returns
/// [`ServiceActionOutcome::Unsupported`].
pub fn set_process_affinity(pid: u32, mask: u64) -> ServiceActionOutcome {
    if mask == 0 {
        return ServiceActionOutcome::Failed;
    }
    #[cfg(windows)]
    {
        windows::apply(pid, mask)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, mask);
        ServiceActionOutcome::Unsupported
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetProcessAffinityMask, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, SetProcessAffinityMask,
    };

    use crate::services::{ServiceActionOutcome, map_scm_error_code};

    fn code(err: windows::core::Error) -> u32 {
        (err.code().0 as u32) & 0xFFFF
    }

    pub(super) fn query(pid: u32) -> Option<u64> {
        // SAFETY: the handle is opened here and closed before return. Both
        // out-params are locals that outlive the call.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut process_mask = 0usize;
            let mut system_mask = 0usize;
            let result = GetProcessAffinityMask(handle, &mut process_mask, &mut system_mask);
            drop(CloseHandle(handle));
            result.ok()?;
            Some(process_mask as u64)
        }
    }

    pub(super) fn apply(pid: u32, mask: u64) -> ServiceActionOutcome {
        // SAFETY: the handle is opened here and closed before return.
        unsafe {
            let handle = match OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                Ok(handle) => handle,
                Err(err) => return map_scm_error_code(code(err)),
            };
            let result = SetProcessAffinityMask(handle, mask as usize);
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
    fn all_cpus_mask_covers_the_first_n_bits_and_caps_at_64() {
        assert_eq!(all_cpus_mask(0), 1);
        assert_eq!(all_cpus_mask(1), 1);
        assert_eq!(all_cpus_mask(8), 0xFF);
        assert_eq!(all_cpus_mask(12), 0xFFF);
        assert_eq!(all_cpus_mask(64), u64::MAX);
        assert_eq!(all_cpus_mask(128), u64::MAX);
    }

    #[test]
    fn toggle_cpu_never_clears_the_last_bit() {
        assert_eq!(toggle_affinity_cpu(0b11, 0), 0b10);
        assert_eq!(toggle_affinity_cpu(0b10, 0), 0b11);
        assert_eq!(toggle_affinity_cpu(0b1, 0), 0b1);
        assert!(!affinity_has_cpu(0b10, 0));
        assert!(affinity_has_cpu(0b10, 1));
        assert!(!affinity_has_cpu(u64::MAX, 64));
    }

    #[test]
    fn zero_mask_is_refused_and_missing_pid_is_not_ok() {
        assert_eq!(set_process_affinity(1, 0), ServiceActionOutcome::Failed);
        #[cfg(not(windows))]
        {
            assert_eq!(set_process_affinity(1, 1), ServiceActionOutcome::Unsupported);
            assert_eq!(query_process_affinity(1), None);
        }
        #[cfg(windows)]
        {
            assert_ne!(set_process_affinity(u32::MAX, 1), ServiceActionOutcome::Ok);
            assert_eq!(query_process_affinity(u32::MAX), None);
        }
    }

    #[test]
    fn windows_self_process_round_trips_when_queryable() {
        #[cfg(windows)]
        {
            let pid = std::process::id();
            if let Some(initial) = query_process_affinity(pid) {
                assert_ne!(initial, 0);
                assert_eq!(set_process_affinity(pid, initial), ServiceActionOutcome::Ok);
                assert_eq!(query_process_affinity(pid), Some(initial));
            }
        }
    }
}
