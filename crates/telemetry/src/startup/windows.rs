//! Windows startup entries from Run keys and Startup folders.

use std::fs;
use std::path::{Path, PathBuf};

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY};

use super::{
    StartupApp, StartupImpact, StartupImpactAvailability, StartupOrigin, apply_startup_impact, classify_startup_impact_availability,
    decode_startup_approved, encode_startup_approved, newest_startup_info_name, parse_startup_info_xml,
};
use crate::normalize_cmd;
use crate::services::{ERROR_ACCESS_DENIED, ERROR_PRIVILEGE_NOT_HELD, ServiceActionOutcome};

pub fn collect() -> (Vec<StartupApp>, StartupImpactAvailability) {
    let mut out = Vec::new();
    out.extend(collect_run_key(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run", r"HKCU\...\Run", "hkcu-run"));
    out.extend(collect_run_key(HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Run", r"HKLM\...\Run", "hklm-run"));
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
        out.extend(collect_startup_folder(&dir, "Startup folder (common)", "startup-common"));
    }
    out.sort_by_key(|a| a.name.to_ascii_lowercase());
    let availability = match read_newest_startup_info_xml() {
        StartupInfoRead::Xml(xml) => {
            let measures = parse_startup_info_xml(&xml);
            let availability = classify_startup_impact_availability(false, true, measures.len());
            if availability == StartupImpactAvailability::Available {
                apply_startup_impact(&mut out, &measures);
            }
            availability
        }
        StartupInfoRead::Denied => classify_startup_impact_availability(true, false, 0),
        StartupInfoRead::Missing => classify_startup_impact_availability(false, false, 0),
    };
    (out, availability)
}

fn collect_run_key(hive: winreg::HKEY, path: &str, location: &str, id_prefix: &str) -> Vec<StartupApp> {
    let mut out = Vec::new();
    let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(path, KEY_READ) else {
        return out;
    };
    let names: Vec<String> = root.enum_values().filter_map(|entry| entry.ok().map(|(name, _)| name)).collect();
    for name in names {
        let Ok(command) = root.get_value::<String, _>(&name) else {
            continue;
        };
        let command = normalize_cmd(&command);
        if name.is_empty() || command.is_empty() {
            continue;
        }
        let origin = match id_prefix {
            "hkcu-run" => StartupOrigin::UserRun,
            "hklm-wow-run" => StartupOrigin::MachineWowRun,
            _ => StartupOrigin::MachineRun,
        };
        out.push(StartupApp {
            id: format!("{id_prefix}:{name}"),
            name: name.clone(),
            command,
            location: location.into(),
            enabled: approved_enabled(hive, origin, &name),
            publisher: guess_publisher(&name),
            impact: StartupImpact::NotMeasured,
            origin,
            approved_name: name,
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
        let approved_name = path.file_name().map(|file| file.to_string_lossy().into_owned()).unwrap_or_else(|| name.clone());
        let origin = if id_prefix == "startup-user" { StartupOrigin::UserFolder } else { StartupOrigin::MachineFolder };
        let hive = if origin == StartupOrigin::UserFolder { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE };
        out.push(StartupApp {
            id: format!("{id_prefix}:{name}"),
            name,
            command,
            location: location.into(),
            enabled: approved_enabled(hive, origin, &approved_name),
            publisher: String::new(),
            impact: StartupImpact::NotMeasured,
            origin,
            approved_name,
        });
    }
    out
}

fn startup_folder_user() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup"))
}

fn startup_folder_common() -> Option<PathBuf> {
    let program_data = std::env::var_os("PROGRAMDATA")?;
    Some(PathBuf::from(program_data).join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup"))
}

fn approved_enabled(hive: winreg::HKEY, origin: StartupOrigin, name: &str) -> bool {
    let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(origin.approved_subkey(), KEY_READ) else {
        return true;
    };
    match key.get_raw_value(name) {
        Ok(raw) => decode_startup_approved(&raw.bytes),
        Err(_) => true,
    }
}

pub fn write_approved(origin: StartupOrigin, name: &str, enabled: bool) -> ServiceActionOutcome {
    if !origin.writable() {
        return ServiceActionOutcome::ElevationRequired;
    }
    let filetime = if enabled { 0 } else { filetime_now() };
    let bytes = encode_startup_approved(enabled, filetime);
    let key = match RegKey::predef(HKEY_CURRENT_USER).create_subkey(origin.approved_subkey()) {
        Ok((key, _)) => key,
        Err(err) => return map_reg_error(&err),
    };
    match key.set_raw_value(name, &winreg::RegValue { vtype: REG_BINARY, bytes: bytes.to_vec() }) {
        Ok(()) => ServiceActionOutcome::Ok,
        Err(err) => map_reg_error(&err),
    }
}

fn map_reg_error(err: &std::io::Error) -> ServiceActionOutcome {
    match err.raw_os_error().map(|code| code as u32) {
        Some(ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD) => ServiceActionOutcome::ElevationRequired,
        _ => ServiceActionOutcome::Failed,
    }
}

fn filetime_now() -> u64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let ticks = unix.as_secs().saturating_mul(10_000_000).saturating_add(11_644_473_600_000_000);
    ticks.saturating_add(u64::from(unix.subsec_nanos()) / 100)
}

fn guess_publisher(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("microsoft") || lower.contains("windows") || lower.contains("onedrive") { "Microsoft".into() } else { String::new() }
}

enum StartupInfoRead {
    Xml(String),
    Denied,
    Missing,
}

/// Read the newest WDI StartupInfo XML. Access denied is reported, not swallowed.
fn read_newest_startup_info_xml() -> StartupInfoRead {
    let Some(windir) = std::env::var_os("WINDIR") else {
        return StartupInfoRead::Missing;
    };
    let dir = PathBuf::from(windir).join("System32").join("WDI").join("LogFiles").join("StartupInfo");
    let path = match newest_startup_info(&dir) {
        Ok(Some(path)) => path,
        Ok(None) => return StartupInfoRead::Missing,
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => return StartupInfoRead::Denied,
        Err(_) => return StartupInfoRead::Missing,
    };
    match fs::read(&path) {
        Ok(bytes) => match decode_startup_info_bytes(&bytes) {
            Some(xml) => StartupInfoRead::Xml(xml),
            None => StartupInfoRead::Missing,
        },
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => StartupInfoRead::Denied,
        Err(_) => StartupInfoRead::Missing,
    }
}

fn newest_startup_info(dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let entries = fs::read_dir(dir)?;
    let mut candidates = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let Some(name) = path.file_name().map(|name| name.to_string_lossy().into_owned()) else {
            continue;
        };
        let modified = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok().map(|duration| duration.as_millis() as u64));
        candidates.push((name, modified, path));
    }
    let best = {
        let names: Vec<(&str, Option<u64>)> = candidates.iter().map(|(name, modified, _)| (name.as_str(), *modified)).collect();
        newest_startup_info_name(names).map(str::to_string)
    };
    let Some(best) = best else {
        return Ok(None);
    };
    Ok(candidates.into_iter().find(|(name, _, _)| name == &best).map(|(_, _, path)| path))
}

fn decode_startup_info_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16(&u16s).ok();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
        return String::from_utf16(&u16s).ok();
    }
    String::from_utf8(bytes.to_vec()).ok()
}
