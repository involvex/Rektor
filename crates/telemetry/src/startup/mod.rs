//! Startup application entries (Run keys / Startup folder).

use crate::{Provenance, normalize_cmd};

#[cfg(windows)]
mod windows;

/// Where a startup entry was discovered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupImpact {
    High,
    Medium,
    Low,
    NotMeasured,
}

impl StartupImpact {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
            Self::NotMeasured => "—",
        }
    }

    /// WDI StartupInfo bands are Measured; unread / unmatched entries are Unavailable.
    pub fn provenance(self) -> Provenance {
        match self {
            Self::NotMeasured => Provenance::Unavailable,
            Self::High | Self::Medium | Self::Low => Provenance::Measured,
        }
    }

    fn sort_rank(self) -> u8 {
        match self {
            Self::High => 3,
            Self::Medium => 2,
            Self::Low => 1,
            Self::NotMeasured => 0,
        }
    }
}

/// Where a startup entry lives, and whether Rektor may write its StartupApproved flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupOrigin {
    /// `HKCU\...\Run`, written under the user StartupApproved\Run key.
    UserRun,
    /// The user's Startup folder, written under StartupApproved\StartupFolder.
    UserFolder,
    /// `HKLM\...\Run`. Read-only here; changing it needs elevation.
    MachineRun,
    /// `HKLM\WOW6432Node\...\Run`. Read-only here.
    MachineWowRun,
    /// The common Startup folder. Read-only here.
    MachineFolder,
}

impl StartupOrigin {
    /// HKCU Run and the user Startup folder match what Task Manager changes without elevation.
    pub fn writable(self) -> bool {
        matches!(self, Self::UserRun | Self::UserFolder)
    }

    pub fn approved_subkey(self) -> &'static str {
        match self {
            Self::UserRun | Self::MachineRun => r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            Self::MachineWowRun => r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
            Self::UserFolder | Self::MachineFolder => r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        }
    }
}

/// Task Manager's StartupApproved blob. Missing or any byte other than `0x01` / `0x03` means enabled.
#[cfg(any(windows, test))]
pub fn decode_startup_approved(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    !matches!(bytes[0], 0x01 | 0x03)
}

/// 12-byte StartupApproved value. Disabled entries store `disabled_filetime` at offset 4.
#[cfg(any(windows, test))]
pub fn encode_startup_approved(enabled: bool, disabled_filetime: u64) -> [u8; 12] {
    let mut bytes = [0u8; 12];
    if enabled {
        bytes[0] = 0x02;
    } else {
        bytes[0] = 0x03;
        bytes[4..12].copy_from_slice(&disabled_filetime.to_le_bytes());
    }
    bytes
}

/// Write a user StartupApproved flag. Machine origins return elevation without touching the registry.
pub fn apply_startup_enabled(origin: StartupOrigin, approved_name: &str, enabled: bool) -> crate::ServiceActionOutcome {
    if !origin.writable() {
        return crate::ServiceActionOutcome::ElevationRequired;
    }
    if approved_name.is_empty() {
        return crate::ServiceActionOutcome::Failed;
    }
    #[cfg(windows)]
    {
        windows::write_approved(origin, approved_name, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        crate::ServiceActionOutcome::Unsupported
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupApp {
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub enabled: bool,
    pub publisher: String,
    pub impact: StartupImpact,
    pub origin: StartupOrigin,
    /// Value name under the StartupApproved key (Run value name, or the Startup file name).
    pub approved_name: String,
}

/// One process measurement from a WDI StartupInfo XML file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupMeasure {
    pub command_line: String,
    pub cpu_us: u64,
    pub disk_bytes: u64,
}

/// Whether this host could read WDI StartupInfo measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupImpactAvailability {
    /// A StartupInfo file was readable and at least one process measurement parsed.
    Available,
    /// The StartupInfo folder or file returned access denied.
    Denied,
    /// The folder or file is absent, or a readable file produced no measurements.
    Missing,
}

impl StartupImpactAvailability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "Available",
            Self::Denied => "Denied",
            Self::Missing => "Missing",
        }
    }

    /// Short reason shown when impact cannot be measured on this host.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Available => "Startup impact was measured from WDI StartupInfo.",
            Self::Denied => {
                "Startup impact unavailable on this host — Windows stores it in WDI diagnostics, which this app cannot read without elevation."
            }
            Self::Missing => "Startup impact unavailable on this host — no StartupInfo measurements were found on this host.",
        }
    }
}

/// Map a WDI StartupInfo read onto availability. Pure: tests do not touch `C:\Windows`.
pub fn classify_startup_impact_availability(denied: bool, readable: bool, measures: usize) -> StartupImpactAvailability {
    if denied {
        StartupImpactAvailability::Denied
    } else if readable && measures > 0 {
        StartupImpactAvailability::Available
    } else {
        StartupImpactAvailability::Missing
    }
}

/// Newest `*_StartupInfo*.xml` name. Entries whose timestamp is missing are skipped.
pub fn newest_startup_info_name<'a, I>(entries: I) -> Option<&'a str>
where
    I: IntoIterator<Item = (&'a str, Option<u64>)>,
{
    let mut best: Option<(u64, &'a str)> = None;
    for (name, modified) in entries {
        if !name.contains("_StartupInfo") || !name.ends_with(".xml") {
            continue;
        }
        let Some(modified) = modified else {
            continue;
        };
        match best {
            Some((best_time, _)) if best_time >= modified => {}
            _ => best = Some((modified, name)),
        }
    }
    best.map(|(_, name)| name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupFilter {
    All,
    Enabled,
    Disabled,
}

/// Sortable Startup Apps table columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupSortColumn {
    Name,
    State,
    Impact,
    Provenance,
    Location,
    Command,
}

fn provenance_sort_rank(p: Provenance) -> u8 {
    match p {
        Provenance::Measured => 2,
        Provenance::Estimated => 1,
        Provenance::Unavailable => 0,
    }
}

/// Microsoft Task Manager bands: CPU microseconds, disk bytes.
///
/// High: more than 1s CPU or more than 3 MB disk.
/// Medium: 300 ms–1 s CPU or 300 KB–3 MB disk.
/// Low: under 300 ms CPU and under 300 KB disk.
pub fn classify_startup_impact(cpu_us: u64, disk_bytes: u64) -> StartupImpact {
    const HIGH_CPU_US: u64 = 1_000_000;
    const MED_CPU_US: u64 = 300_000;
    const HIGH_DISK: u64 = 3 * 1024 * 1024;
    const MED_DISK: u64 = 300 * 1024;

    if cpu_us > HIGH_CPU_US || disk_bytes > HIGH_DISK {
        StartupImpact::High
    } else if cpu_us >= MED_CPU_US || disk_bytes >= MED_DISK {
        StartupImpact::Medium
    } else {
        StartupImpact::Low
    }
}

/// Lightweight scanner for WDI StartupInfo XML (no XML crate).
pub fn parse_startup_info_xml(xml: &str) -> Vec<StartupMeasure> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<Process") {
        rest = &rest[start..];
        let Some(end_rel) = rest.find("</Process>") else {
            break;
        };
        let block = &rest[..end_rel + "</Process>".len()];
        rest = &rest[end_rel + "</Process>".len()..];

        let Some(command_line) = xml_tag_text(block, "CommandLine") else {
            continue;
        };
        let cpu_us = xml_tag_u64(block, "CpuUsage").unwrap_or(0);
        let disk_bytes = xml_tag_u64(block, "DiskUsage").unwrap_or(0);
        out.push(StartupMeasure { command_line: normalize_cmd(&command_line), cpu_us, disk_bytes });
    }
    out
}

fn xml_tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = block.find(&open)?;
    let after_open = &block[start + open.len()..];
    let gt = after_open.find('>')?;
    let content = &after_open[gt + 1..];
    let end = content.find(&close)?;
    let raw = content[..end].trim();
    let text = raw.strip_prefix("<![CDATA[").and_then(|s| s.strip_suffix("]]>")).unwrap_or(raw).trim();
    if text.is_empty() { None } else { Some(text.to_string()) }
}

fn xml_tag_u64(block: &str, tag: &str) -> Option<u64> {
    let text = xml_tag_text(block, tag)?;
    text.parse().ok()
}

/// Apply StartupInfo measurements onto collected startup rows.
pub fn apply_startup_impact(rows: &mut [StartupApp], measures: &[StartupMeasure]) {
    for row in rows.iter_mut() {
        if let Some(m) = match_measure(&row.command, measures) {
            row.impact = classify_startup_impact(m.cpu_us, m.disk_bytes);
        }
    }
}

fn match_measure<'a>(command: &str, measures: &'a [StartupMeasure]) -> Option<&'a StartupMeasure> {
    let cmd = normalize_cmd(command);
    let cmd_lower = cmd.to_ascii_lowercase();
    if let Some(m) = measures.iter().find(|m| m.command_line.to_ascii_lowercase() == cmd_lower) {
        return Some(m);
    }
    let exe = exe_basename(&cmd_lower);
    if !exe.is_empty()
        && let Some(m) = measures.iter().find(|m| {
            let m_exe = exe_basename(&m.command_line.to_ascii_lowercase());
            !m_exe.is_empty() && m_exe == exe
        })
    {
        return Some(m);
    }
    // Startup-folder commands are often the `.lnk` path. Match the file stem so
    // `ExplorerTabUtility.lnk` still pairs with a measured `ExplorerTabUtility.exe`.
    let stem = file_stem(&cmd_lower);
    if stem.is_empty() {
        return None;
    }
    measures.iter().find(|m| {
        let m_stem = file_stem(&m.command_line.to_ascii_lowercase());
        !m_stem.is_empty() && m_stem == stem
    })
}

fn exe_basename(command: &str) -> String {
    command_file_name(command)
}

fn file_stem(command: &str) -> String {
    let name = command_file_name(command);
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name.as_str());
    stem.to_string()
}

fn command_file_name(command: &str) -> String {
    let path = executable_path(command);
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_ascii_lowercase()
}

/// Executable path inside a command line. Quoted paths and unquoted paths with
/// spaces keep the file name after the last separator; arguments follow that name.
fn executable_path(command: &str) -> &str {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"')
        && let Some(end) = rest.find('"')
    {
        return &rest[..end];
    }
    if let Some(sep) = command.rfind(['\\', '/']) {
        let file = &command[sep + 1..];
        let file_end = file.find(char::is_whitespace).unwrap_or(file.len());
        return &command[..sep + 1 + file_end];
    }
    command.split_whitespace().next().unwrap_or(command)
}

pub fn filter_startup<'a>(rows: &'a [StartupApp], query: &str, filter: StartupFilter) -> Vec<&'a StartupApp> {
    let q = query.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|r| match filter {
            StartupFilter::All => true,
            StartupFilter::Enabled => r.enabled,
            StartupFilter::Disabled => !r.enabled,
        })
        .filter(|r| {
            if q.is_empty() {
                return true;
            }
            r.name.to_ascii_lowercase().contains(&q)
                || r.command.to_ascii_lowercase().contains(&q)
                || r.location.to_ascii_lowercase().contains(&q)
                || r.publisher.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Filter + sort for the Startup Apps table. Pure; does not mutate `rows`.
pub fn visible_startup<'a>(
    rows: &'a [StartupApp],
    query: &str,
    filter: StartupFilter,
    sort: StartupSortColumn,
    dir: crate::SortDir,
) -> Vec<&'a StartupApp> {
    let mut out = filter_startup(rows, query, filter);
    out.sort_by(|a, b| {
        let ord = match sort {
            StartupSortColumn::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
            StartupSortColumn::State => a.enabled.cmp(&b.enabled),
            StartupSortColumn::Impact => a.impact.sort_rank().cmp(&b.impact.sort_rank()),
            StartupSortColumn::Provenance => provenance_sort_rank(a.impact.provenance()).cmp(&provenance_sort_rank(b.impact.provenance())),
            StartupSortColumn::Location => a.location.to_ascii_lowercase().cmp(&b.location.to_ascii_lowercase()),
            StartupSortColumn::Command => a.command.to_ascii_lowercase().cmp(&b.command.to_ascii_lowercase()),
        };
        match dir {
            crate::SortDir::Asc => ord,
            crate::SortDir::Desc => ord.reverse(),
        }
        .then_with(|| a.id.cmp(&b.id))
    });
    out
}

pub fn collect_startup_apps() -> (Vec<StartupApp>, StartupImpactAvailability) {
    #[cfg(windows)]
    {
        windows::collect()
    }
    #[cfg(not(windows))]
    {
        (Vec::new(), StartupImpactAvailability::Missing)
    }
}

pub fn seed_startup_apps() -> Vec<StartupApp> {
    vec![
        StartupApp {
            id: "hkcu-run:OneDrive".into(),
            name: "OneDrive".into(),
            command: normalize_cmd(r#""C:\Users\dev\AppData\Local\Microsoft\OneDrive\OneDrive.exe" /background"#),
            location: r"HKCU\...\Run".into(),
            enabled: true,
            publisher: "Microsoft Corporation".into(),
            impact: StartupImpact::Medium,
            origin: StartupOrigin::UserRun,
            approved_name: "OneDrive".into(),
        },
        StartupApp {
            id: "hkcu-run:Docker Desktop".into(),
            name: "Docker Desktop".into(),
            command: normalize_cmd(r#""C:\Program Files\Docker\Docker\Docker Desktop.exe""#),
            location: r"HKCU\...\Run".into(),
            enabled: true,
            publisher: "Docker Inc.".into(),
            impact: StartupImpact::High,
            origin: StartupOrigin::UserRun,
            approved_name: "Docker Desktop".into(),
        },
        StartupApp {
            id: "startup-folder:Notion".into(),
            name: "Notion".into(),
            command: normalize_cmd(r#"C:\Users\dev\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\Notion.lnk"#),
            location: "Startup folder".into(),
            enabled: false,
            publisher: "Notion Labs".into(),
            impact: StartupImpact::Low,
            origin: StartupOrigin::UserFolder,
            approved_name: "Notion.lnk".into(),
        },
        StartupApp {
            id: "hklm-run:SecurityHealth".into(),
            name: "Windows Security notification".into(),
            command: normalize_cmd(r#"C:\Windows\system32\SecurityHealthSystray.exe"#),
            location: r"HKLM\...\Run".into(),
            enabled: true,
            publisher: "Microsoft Corporation".into(),
            impact: StartupImpact::Low,
            origin: StartupOrigin::MachineRun,
            approved_name: "SecurityHealth".into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn startup_approved_round_trip_and_disabled_bytes() {
        assert!(decode_startup_approved(&[]));
        assert!(decode_startup_approved(&[0x02, 0, 0, 0]));
        assert!(decode_startup_approved(&[0x06]));
        assert!(!decode_startup_approved(&[0x03, 0, 0, 0]));
        assert!(!decode_startup_approved(&[0x01]));
        let disabled = encode_startup_approved(false, 0x1122_3344_5566_7788);
        assert!(!decode_startup_approved(&disabled));
        assert_eq!(disabled[0], 0x03);
        assert_eq!(u64::from_le_bytes(disabled[4..12].try_into().unwrap()), 0x1122_3344_5566_7788);
        let enabled = encode_startup_approved(true, 99);
        assert!(decode_startup_approved(&enabled));
        assert_eq!(enabled[0], 0x02);
        assert!(enabled[4..].iter().all(|b| *b == 0));
        assert!(StartupOrigin::UserRun.writable());
        assert!(StartupOrigin::UserFolder.writable());
        assert!(!StartupOrigin::MachineRun.writable());
        assert!(!StartupOrigin::MachineFolder.writable());
        assert_eq!(
            apply_startup_enabled(StartupOrigin::MachineRun, "SecurityHealth", false),
            crate::ServiceActionOutcome::ElevationRequired
        );
    }

    #[test]
    fn filter_enabled_only() {
        let rows = seed_startup_apps();
        let enabled = filter_startup(&rows, "", StartupFilter::Enabled);
        assert!(enabled.iter().all(|r| r.enabled));
        assert_eq!(enabled.len(), 3);
    }

    #[test]
    fn filter_by_query() {
        let rows = seed_startup_apps();
        let hits = filter_startup(&rows, "docker", StartupFilter::All);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Docker Desktop");
    }

    #[test]
    fn sort_impact_desc_puts_docker_first() {
        use crate::SortDir;
        let rows = seed_startup_apps();
        let sorted = visible_startup(&rows, "", StartupFilter::All, StartupSortColumn::Impact, SortDir::Desc);
        assert_eq!(sorted[0].name, "Docker Desktop");
        assert_eq!(sorted[0].impact, StartupImpact::High);
    }

    #[test]
    fn sort_name_asc_is_alphabetical() {
        use crate::SortDir;
        let rows = seed_startup_apps();
        let sorted = visible_startup(&rows, "", StartupFilter::All, StartupSortColumn::Name, SortDir::Asc);
        let names: Vec<_> = sorted.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Docker Desktop", "Notion", "OneDrive", "Windows Security notification"]);
    }

    #[test]
    fn sort_state_desc_puts_enabled_first() {
        use crate::SortDir;
        let rows = seed_startup_apps();
        let sorted = visible_startup(&rows, "", StartupFilter::All, StartupSortColumn::State, SortDir::Desc);
        assert!(sorted[0].enabled);
        assert!(!sorted.last().unwrap().enabled);
    }

    #[test]
    fn classify_bands_and_boundaries() {
        // Low: under both thresholds.
        assert_eq!(classify_startup_impact(299_999, 300 * 1024 - 1), StartupImpact::Low);
        // Medium at lower bound (300 ms / 300 KB).
        assert_eq!(classify_startup_impact(300_000, 0), StartupImpact::Medium);
        assert_eq!(classify_startup_impact(0, 300 * 1024), StartupImpact::Medium);
        // Medium at upper inclusive CPU/disk before High.
        assert_eq!(classify_startup_impact(1_000_000, 0), StartupImpact::Medium);
        assert_eq!(classify_startup_impact(0, 3 * 1024 * 1024), StartupImpact::Medium);
        // High above 1s / 3 MB.
        assert_eq!(classify_startup_impact(1_000_001, 0), StartupImpact::High);
        assert_eq!(classify_startup_impact(0, 3 * 1024 * 1024 + 1), StartupImpact::High);
    }

    #[test]
    fn parse_and_apply_docker_high_fixture() {
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?>
<StartupData>
  <Process Name="Docker" PID="100">
    <CommandLine><![CDATA["C:\Program Files\Docker\Docker\Docker Desktop.exe"]]></CommandLine>
    <DiskUsage Units="bytes">4194304</DiskUsage>
    <CpuUsage Units="us">1500000</CpuUsage>
  </Process>
  <Process Name="Tiny" PID="101">
    <CommandLine>C:\Windows\system32\SecurityHealthSystray.exe</CommandLine>
    <DiskUsage Units="bytes">1024</DiskUsage>
    <CpuUsage Units="us">1000</CpuUsage>
  </Process>
</StartupData>"#;

        let measures = parse_startup_info_xml(xml);
        assert_eq!(measures.len(), 2);
        assert_eq!(classify_startup_impact(measures[0].cpu_us, measures[0].disk_bytes), StartupImpact::High);

        let mut rows = seed_startup_apps();
        for row in rows.iter_mut() {
            row.impact = StartupImpact::NotMeasured;
        }
        apply_startup_impact(&mut rows, &measures);
        let docker = rows.iter().find(|r| r.name == "Docker Desktop").unwrap();
        assert_eq!(docker.impact, StartupImpact::High);
        let security = rows.iter().find(|r| r.name == "Windows Security notification").unwrap();
        assert_eq!(security.impact, StartupImpact::Low);
        let notion = rows.iter().find(|r| r.name == "Notion").unwrap();
        assert_eq!(notion.impact, StartupImpact::NotMeasured);
        assert_eq!(docker.impact.provenance(), Provenance::Measured);
        assert_eq!(notion.impact.provenance(), Provenance::Unavailable);
    }

    #[test]
    fn startup_folder_lnk_matches_measured_exe_stem() {
        let mut rows = seed_startup_apps();
        for row in rows.iter_mut() {
            row.impact = StartupImpact::NotMeasured;
        }
        let measures =
            vec![StartupMeasure { command_line: normalize_cmd(r#""C:\Program Files\Notion\Notion.exe""#), cpu_us: 1000, disk_bytes: 1024 }];
        apply_startup_impact(&mut rows, &measures);
        let notion = rows.iter().find(|r| r.name == "Notion").unwrap();
        assert_eq!(notion.impact, StartupImpact::Low);
        assert_eq!(notion.impact.provenance(), Provenance::Measured);
    }

    #[test]
    fn availability_maps_denied_readable_and_empty() {
        assert_eq!(classify_startup_impact_availability(true, false, 0), StartupImpactAvailability::Denied);
        assert_eq!(classify_startup_impact_availability(false, true, 2), StartupImpactAvailability::Available);
        assert_eq!(classify_startup_impact_availability(false, true, 0), StartupImpactAvailability::Missing);
        assert_eq!(classify_startup_impact_availability(false, false, 0), StartupImpactAvailability::Missing);
        assert!(StartupImpactAvailability::Denied.reason().contains("elevation"));
        assert!(StartupImpactAvailability::Missing.reason().contains("no StartupInfo"));
    }

    #[test]
    fn newest_startup_info_skips_bad_timestamps_and_other_names() {
        let entries = [
            ("notes.txt", Some(9)),
            ("boot_StartupInfo.xml", None),
            ("old_StartupInfo.xml", Some(10)),
            ("new_StartupInfo.xml", Some(20)),
            ("tie_StartupInfo.xml", Some(20)),
        ];
        assert_eq!(newest_startup_info_name(entries), Some("new_StartupInfo.xml"));
        assert_eq!(newest_startup_info_name([("only_StartupInfo.xml", None)]), None);
    }

    #[test]
    fn impact_provenance_maps_bands() {
        assert_eq!(StartupImpact::High.provenance(), Provenance::Measured);
        assert_eq!(StartupImpact::Medium.provenance(), Provenance::Measured);
        assert_eq!(StartupImpact::Low.provenance(), Provenance::Measured);
        assert_eq!(StartupImpact::NotMeasured.provenance(), Provenance::Unavailable);
    }
}
