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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupApp {
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub enabled: bool,
    pub publisher: String,
    pub impact: StartupImpact,
}

/// One process measurement from a WDI StartupInfo XML file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupMeasure {
    pub command_line: String,
    pub cpu_us: u64,
    pub disk_bytes: u64,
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
    if exe.is_empty() {
        return None;
    }
    measures.iter().find(|m| {
        let m_exe = exe_basename(&m.command_line.to_ascii_lowercase());
        !m_exe.is_empty() && m_exe == exe
    })
}

fn exe_basename(command: &str) -> String {
    let trimmed = command.trim().trim_matches('"');
    let path = trimmed.split_whitespace().next().unwrap_or(trimmed);
    let path = path.trim_matches('"');
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_ascii_lowercase()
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

pub fn collect_startup_apps() -> Vec<StartupApp> {
    #[cfg(windows)]
    {
        windows::collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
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
        },
        StartupApp {
            id: "hkcu-run:Docker Desktop".into(),
            name: "Docker Desktop".into(),
            command: normalize_cmd(r#""C:\Program Files\Docker\Docker\Docker Desktop.exe""#),
            location: r"HKCU\...\Run".into(),
            enabled: true,
            publisher: "Docker Inc.".into(),
            impact: StartupImpact::High,
        },
        StartupApp {
            id: "startup-folder:Notion".into(),
            name: "Notion".into(),
            command: normalize_cmd(r#"C:\Users\dev\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\Notion.lnk"#),
            location: "Startup folder".into(),
            enabled: false,
            publisher: "Notion Labs".into(),
            impact: StartupImpact::Low,
        },
        StartupApp {
            id: "hklm-run:SecurityHealth".into(),
            name: "Windows Security notification".into(),
            command: normalize_cmd(r#"C:\Windows\system32\SecurityHealthSystray.exe"#),
            location: r"HKLM\...\Run".into(),
            enabled: true,
            publisher: "Microsoft Corporation".into(),
            impact: StartupImpact::Low,
        },
    ]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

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
    fn impact_provenance_maps_bands() {
        assert_eq!(StartupImpact::High.provenance(), Provenance::Measured);
        assert_eq!(StartupImpact::Medium.provenance(), Provenance::Measured);
        assert_eq!(StartupImpact::Low.provenance(), Provenance::Measured);
        assert_eq!(StartupImpact::NotMeasured.provenance(), Provenance::Unavailable);
    }
}
