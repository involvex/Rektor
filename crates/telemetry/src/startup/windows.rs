//! Windows startup entries from Run keys and Startup folders.

use std::path::PathBuf;

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};

use super::{StartupApp, StartupImpact};
use crate::normalize_cmd;

pub fn collect() -> Vec<StartupApp> {
    let mut out = Vec::new();
    out.extend(collect_run_key(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        r"HKCU\...\Run",
        "hkcu-run",
    ));
    out.extend(collect_run_key(
        HKEY_LOCAL_MACHINE,
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        r"HKLM\...\Run",
        "hklm-run",
    ));
    out.extend(collect_run_key(
        HKEY_LOCAL_MACHINE,
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
        r"HKLM\WOW6432Node\...\Run",
        "hklm-wow-run",
    ));
    if let Some(dir) = startup_folder_user() {
        out.extend(collect_startup_folder(&dir, "Startup folder (user)", "startup-user"));
    }
    if let Some(dir) = startup_folder_common() {
        out.extend(collect_startup_folder(
            &dir,
            "Startup folder (common)",
            "startup-common",
        ));
    }
    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    out
}

fn collect_run_key(
    hive: winreg::HKEY,
    path: &str,
    location: &str,
    id_prefix: &str,
) -> Vec<StartupApp> {
    let mut out = Vec::new();
    let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(path, KEY_READ) else {
        return out;
    };
    let names: Vec<String> = root
        .enum_values()
        .filter_map(|entry| entry.ok().map(|(name, _)| name))
        .collect();
    for name in names {
        let Ok(command) = root.get_value::<String, _>(&name) else {
            continue;
        };
        let command = normalize_cmd(&command);
        if name.is_empty() || command.is_empty() {
            continue;
        }
        out.push(StartupApp {
            id: format!("{id_prefix}:{name}"),
            name: name.clone(),
            command,
            location: location.into(),
            enabled: true,
            publisher: guess_publisher(&name),
            impact: StartupImpact::NotMeasured,
        });
    }
    out
}

fn collect_startup_folder(dir: &PathBuf, location: &str, id_prefix: &str) -> Vec<StartupApp> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        if name.eq_ignore_ascii_case("desktop") {
            continue;
        }
        let command = normalize_cmd(&path.to_string_lossy());
        out.push(StartupApp {
            id: format!("{id_prefix}:{name}"),
            name,
            command,
            location: location.into(),
            enabled: true,
            publisher: String::new(),
            impact: StartupImpact::NotMeasured,
        });
    }
    out
}

fn startup_folder_user() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup"),
    )
}

fn startup_folder_common() -> Option<PathBuf> {
    let program_data = std::env::var_os("PROGRAMDATA")?;
    Some(
        PathBuf::from(program_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup"),
    )
}

fn guess_publisher(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("microsoft") || lower.contains("windows") || lower.contains("onedrive") {
        "Microsoft".into()
    } else {
        String::new()
    }
}
