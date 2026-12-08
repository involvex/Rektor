//! Startup application entries (Run keys / Startup folder).

use crate::normalize_cmd;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupFilter {
    All,
    Enabled,
    Disabled,
}

pub fn filter_startup<'a>(
    rows: &'a [StartupApp],
    query: &str,
    filter: StartupFilter,
) -> Vec<&'a StartupApp> {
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
            command: normalize_cmd(
                r#""C:\Users\dev\AppData\Local\Microsoft\OneDrive\OneDrive.exe" /background"#,
            ),
            location: r"HKCU\...\Run".into(),
            enabled: true,
            publisher: "Microsoft Corporation".into(),
            impact: StartupImpact::Medium,
        },
        StartupApp {
            id: "hkcu-run:Docker Desktop".into(),
            name: "Docker Desktop".into(),
            command: normalize_cmd(
                r#""C:\Program Files\Docker\Docker\Docker Desktop.exe""#,
            ),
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
            command: normalize_cmd(
                r#"C:\Windows\system32\SecurityHealthSystray.exe"#,
            ),
            location: r"HKLM\...\Run".into(),
            enabled: true,
            publisher: "Microsoft Corporation".into(),
            impact: StartupImpact::Low,
        },
    ]
}

#[cfg(test)]
mod tests {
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
}
