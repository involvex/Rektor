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

/// Sortable Services table columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceSortColumn {
    DisplayName,
    Name,
    Status,
    StartType,
    Pid,
}

impl ServiceStatus {
    fn sort_rank(self) -> u8 {
        match self {
            Self::Running => 7,
            Self::StartPending => 6,
            Self::ContinuePending => 5,
            Self::PausePending => 4,
            Self::Paused => 3,
            Self::StopPending => 2,
            Self::Stopped => 1,
            Self::Unknown => 0,
        }
    }
}

impl ServiceStartType {
    fn sort_rank(self) -> u8 {
        match self {
            Self::Automatic => 5,
            Self::Boot => 4,
            Self::System => 3,
            Self::Manual => 2,
            Self::Disabled => 1,
            Self::Unknown => 0,
        }
    }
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

/// Filter + sort for the Services table. Pure; does not mutate `rows`.
pub fn visible_services<'a>(
    rows: &'a [ServiceRow],
    query: &str,
    filter: ServiceFilter,
    sort: ServiceSortColumn,
    dir: crate::SortDir,
) -> Vec<&'a ServiceRow> {
    let mut out = filter_services(rows, query, filter);
    out.sort_by(|a, b| {
        let ord = match sort {
            ServiceSortColumn::DisplayName => a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()),
            ServiceSortColumn::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
            ServiceSortColumn::Status => a.status.sort_rank().cmp(&b.status.sort_rank()),
            ServiceSortColumn::StartType => a.start_type.sort_rank().cmp(&b.start_type.sort_rank()),
            ServiceSortColumn::Pid => a.pid.cmp(&b.pid),
        };
        match dir {
            crate::SortDir::Asc => ord,
            crate::SortDir::Desc => ord.reverse(),
        }
        .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Decode a UTF-16LE service description from a `QueryServiceConfig2W`
/// (`SERVICE_CONFIG_DESCRIPTION`) buffer.
///
/// `offset` is the byte offset of the null-terminated UTF-16 string inside
/// `buf` (Windows lays the string after `SERVICE_DESCRIPTIONW`; the wrapper
/// converts the absolute `lpDescription` pointer into this relative offset).
/// Odd trailing bytes are ignored; whitespace-only / missing → empty string.
pub fn parse_service_description_config(buf: &[u8], offset: usize) -> String {
    if offset >= buf.len() {
        return String::new();
    }
    let bytes = &buf[offset..];
    let mut wide = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let unit = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        if unit == 0 {
            break;
        }
        wide.push(unit);
        i += 2;
    }
    String::from_utf16_lossy(&wide).trim().to_string()
}

/// Result of a Start / Stop / Restart / Enable service action.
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
    /// Stop was accepted. Start runs on a later poll once the service is stopped.
    /// The caller must not sleep while this is outstanding.
    Pending,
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

/// Stop then start a Win32 service.
///
/// A running service is asked to stop and this returns [`ServiceActionOutcome::Pending`].
/// [`poll_restart_service`] starts it once SCM reports `SERVICE_STOPPED`. Already-stopped
/// services start immediately. Neither call sleeps.
pub fn restart_service(name: &str) -> ServiceActionOutcome {
    #[cfg(windows)]
    {
        windows::restart(name)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        ServiceActionOutcome::Unsupported
    }
}

/// One non-blocking check of a restart that returned [`ServiceActionOutcome::Pending`].
pub fn poll_restart_service(name: &str) -> ServiceActionOutcome {
    #[cfg(windows)]
    {
        windows::continue_restart(name)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        ServiceActionOutcome::Unsupported
    }
}

/// Set Manual, Automatic, or Disabled. Boot and System return [`ServiceActionOutcome::Failed`].
pub fn set_service_start_type(name: &str, kind: ServiceStartType) -> ServiceActionOutcome {
    #[cfg(windows)]
    {
        windows::set_start_type(name, kind)
    }
    #[cfg(not(windows))]
    {
        let _ = (name, kind);
        ServiceActionOutcome::Unsupported
    }
}

/// Enable (Automatic) or disable. Thin wrapper over [`set_service_start_type`].
pub fn set_service_enabled(name: &str, enabled: bool) -> ServiceActionOutcome {
    let kind = if enabled { ServiceStartType::Automatic } else { ServiceStartType::Disabled };
    set_service_start_type(name, kind)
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
    fn filter_query_matches_description() {
        let rows = seed_services();
        let hits = filter_services(&rows, "faxes", ServiceFilter::All);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Fax");
    }

    #[test]
    fn sort_status_desc_puts_running_before_stopped() {
        use crate::SortDir;
        let rows = seed_services();
        let sorted = visible_services(&rows, "", ServiceFilter::All, ServiceSortColumn::Status, SortDir::Desc);
        assert_eq!(sorted[0].status, ServiceStatus::Running);
        assert_eq!(sorted.last().unwrap().status, ServiceStatus::Stopped);
    }

    #[test]
    fn sort_display_name_asc_is_alphabetical() {
        use crate::SortDir;
        let rows = seed_services();
        let sorted = visible_services(&rows, "", ServiceFilter::All, ServiceSortColumn::DisplayName, SortDir::Asc);
        let names: Vec<_> = sorted.iter().map(|r| r.display_name.as_str()).collect();
        assert_eq!(names, ["Fax", "Print Spooler", "Remote Registry", "SysMain", "Windows Update"]);
    }

    #[test]
    fn sort_pid_desc_puts_spooler_first() {
        use crate::SortDir;
        let rows = seed_services();
        let sorted = visible_services(&rows, "", ServiceFilter::All, ServiceSortColumn::Pid, SortDir::Desc);
        assert_eq!(sorted[0].name, "Spooler");
        assert_eq!(sorted[0].pid, Some(3188));
        assert!(sorted.last().unwrap().pid.is_none());
    }

    #[test]
    fn parse_service_description_config_reads_utf16() {
        assert_eq!(parse_service_description_config(&[], 0), "");
        assert_eq!(parse_service_description_config(&[0, 0], 0), "");

        // 8-byte SERVICE_DESCRIPTIONW placeholder + "Hello spooler.\0"
        let mut buf = vec![0u8; 8];
        let offset = buf.len();
        for unit in "Hello spooler.".encode_utf16().chain(std::iter::once(0)) {
            buf.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(parse_service_description_config(&buf, offset), "Hello spooler.");
        // Offset past end / into the pointer field with no string → empty.
        assert_eq!(parse_service_description_config(&buf, buf.len()), "");
        assert_eq!(parse_service_description_config(&buf, 0), "");
    }

    #[test]
    fn parse_service_description_config_trims_and_skips_odd_tail() {
        let mut buf = Vec::new();
        for unit in "  trimmed  ".encode_utf16().chain(std::iter::once(0)) {
            buf.extend_from_slice(&unit.to_le_bytes());
        }
        buf.push(0xFF); // odd trailing byte ignored
        assert_eq!(parse_service_description_config(&buf, 0), "trimmed");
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
            assert_eq!(restart_service("Fax"), ServiceActionOutcome::Unsupported);
            assert_eq!(poll_restart_service("Fax"), ServiceActionOutcome::Unsupported);
            assert_eq!(set_service_enabled("Fax", true), ServiceActionOutcome::Unsupported);
            assert_eq!(set_service_start_type("Fax", ServiceStartType::Manual), ServiceActionOutcome::Unsupported);
        }
    }
}
