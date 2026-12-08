//! Host services / daemons.

#[cfg(windows)]
mod windows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStatus {
    Running,
    Stopped,
    StartPending,
    StopPending,
    Paused,
    ContinuePending,
    PausePending,
    Unknown,
}

impl ServiceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Stopped => "Stopped",
            Self::StartPending => "Starting",
            Self::StopPending => "Stopping",
            Self::Paused => "Paused",
            Self::ContinuePending => "Continuing",
            Self::PausePending => "Pausing",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStartType {
    Automatic,
    Manual,
    Disabled,
    Boot,
    System,
    Unknown,
}

impl ServiceStartType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Manual => "Manual",
            Self::Disabled => "Disabled",
            Self::Boot => "Boot",
            Self::System => "System",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceRow {
    pub name: String,
    pub display_name: String,
    pub status: ServiceStatus,
    pub start_type: ServiceStartType,
    pub pid: Option<u32>,
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceFilter {
    All,
    Running,
    Stopped,
    Automatic,
    Manual,
}

pub fn filter_services<'a>(rows: &'a [ServiceRow], query: &str, filter: ServiceFilter) -> Vec<&'a ServiceRow> {
    let q = query.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|r| match filter {
            ServiceFilter::All => true,
            ServiceFilter::Running => r.status == ServiceStatus::Running,
            ServiceFilter::Stopped => r.status == ServiceStatus::Stopped,
            ServiceFilter::Automatic => r.start_type == ServiceStartType::Automatic,
            ServiceFilter::Manual => r.start_type == ServiceStartType::Manual,
        })
        .filter(|r| {
            if q.is_empty() {
                return true;
            }
            r.name.to_ascii_lowercase().contains(&q)
                || r.display_name.to_ascii_lowercase().contains(&q)
                || r.description.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Result of a Start / Stop / Enable service action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceActionOutcome {
    /// SCM (or mock) applied the change.
    Ok,
    /// Win32 access denied / privilege missing — re-run elevated.
    ElevationRequired,
    /// Service control is Windows-only.
    Unsupported,
    /// Open/control failed for another reason, or mock could not apply.
    Failed,
}

/// Win32 `ERROR_ACCESS_DENIED`.
pub const ERROR_ACCESS_DENIED: u32 = 5;
/// Win32 `ERROR_PRIVILEGE_NOT_HELD`.
pub const ERROR_PRIVILEGE_NOT_HELD: u32 = 1314;

/// Maps a Win32 error code from SCM open/control failures.
pub fn map_scm_error_code(code: u32) -> ServiceActionOutcome {
    match code {
        ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD => ServiceActionOutcome::ElevationRequired,
        _ => ServiceActionOutcome::Failed,
    }
}

pub fn collect_services() -> Vec<ServiceRow> {
    #[cfg(windows)]
    {
        windows::collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Ask SCM to start a Win32 service.
pub fn start_service(name: &str) -> ServiceActionOutcome {
    #[cfg(windows)]
    {
        windows::start(name)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        ServiceActionOutcome::Unsupported
    }
}

/// Ask SCM to stop a Win32 service.
pub fn stop_service(name: &str) -> ServiceActionOutcome {
    #[cfg(windows)]
    {
        windows::stop(name)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        ServiceActionOutcome::Unsupported
    }
}

/// Enable (Automatic) or disable a Win32 service startup type.
pub fn set_service_enabled(name: &str, enabled: bool) -> ServiceActionOutcome {
    #[cfg(windows)]
    {
        windows::set_enabled(name, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = (name, enabled);
        ServiceActionOutcome::Unsupported
    }
}

pub fn seed_services() -> Vec<ServiceRow> {
    vec![
        ServiceRow {
            name: "wuauserv".into(),
            display_name: "Windows Update".into(),
            status: ServiceStatus::Running,
            start_type: ServiceStartType::Manual,
            pid: Some(2104),
            description: "Enables the detection, download, and installation of updates.".into(),
        },
        ServiceRow {
            name: "Spooler".into(),
            display_name: "Print Spooler".into(),
            status: ServiceStatus::Running,
            start_type: ServiceStartType::Automatic,
            pid: Some(3188),
            description: "Loads files to memory for later printing.".into(),
        },
        ServiceRow {
            name: "SysMain".into(),
            display_name: "SysMain".into(),
            status: ServiceStatus::Running,
            start_type: ServiceStartType::Automatic,
            pid: Some(2456),
            description: "Maintains and improves system performance over time.".into(),
        },
        ServiceRow {
            name: "Fax".into(),
            display_name: "Fax".into(),
            status: ServiceStatus::Stopped,
            start_type: ServiceStartType::Manual,
            pid: None,
            description: "Enables you to send and receive faxes.".into(),
        },
        ServiceRow {
            name: "RemoteRegistry".into(),
            display_name: "Remote Registry".into(),
            status: ServiceStatus::Stopped,
            start_type: ServiceStartType::Disabled,
            pid: None,
            description: "Enables remote users to modify registry settings.".into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn filter_running() {
        let rows = seed_services();
        let running = filter_services(&rows, "", ServiceFilter::Running);
        assert!(running.iter().all(|r| r.status == ServiceStatus::Running));
        assert_eq!(running.len(), 3);
    }

    #[test]
    fn filter_query_display_name() {
        let rows = seed_services();
        let hits = filter_services(&rows, "print", ServiceFilter::All);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Spooler");
    }

    #[test]
    fn map_scm_error_code_elevation_and_failed() {
        assert_eq!(map_scm_error_code(ERROR_ACCESS_DENIED), ServiceActionOutcome::ElevationRequired);
        assert_eq!(map_scm_error_code(ERROR_PRIVILEGE_NOT_HELD), ServiceActionOutcome::ElevationRequired);
        assert_eq!(map_scm_error_code(2), ServiceActionOutcome::Failed);
        assert_eq!(map_scm_error_code(0), ServiceActionOutcome::Failed);
    }

    #[test]
    fn non_windows_service_actions_are_unsupported() {
        #[cfg(not(windows))]
        {
            assert_eq!(start_service("Fax"), ServiceActionOutcome::Unsupported);
            assert_eq!(stop_service("Fax"), ServiceActionOutcome::Unsupported);
            assert_eq!(set_service_enabled("Fax", true), ServiceActionOutcome::Unsupported);
        }
    }
}
