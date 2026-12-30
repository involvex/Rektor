//! Desktop user settings: sample interval, pause, always-on-top, session history, appearance, and hotkeys.
//!
//! Headless `State::default()` never calls this. A missing or malformed file
//! keeps the defaults (`1.0` seconds, not paused, not always on top, session
//! history off, Dark / Ember / Default / bundled mono, default hotkeys) and is
//! not created until a setting changes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::appearance::{AccentPreset, AppearanceMode, FontSize, MonoFont};
use crate::keymap::{Chord, HotkeyAction, Keymap};

#[derive(Clone, Debug, PartialEq)]
pub struct UserSettings {
    pub sample_secs: f64,
    pub paused: bool,
    pub always_on_top: bool,
    pub session_history: bool,
    pub appearance: AppearanceMode,
    pub accent: AccentPreset,
    pub font_size: FontSize,
    pub mono_font: MonoFont,
    pub keymap: Keymap,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            sample_secs: 1.0,
            paused: false,
            always_on_top: false,
            session_history: false,
            appearance: AppearanceMode::default(),
            accent: AccentPreset::default(),
            font_size: FontSize::default(),
            mono_font: MonoFont::default(),
            keymap: Keymap::default(),
        }
    }
}

/// `%APPDATA%\Rektor\settings.txt` on Windows, else the XDG config dir.
pub fn user_settings_path() -> PathBuf {
    if cfg!(windows)
        && let Some(appdata) = std::env::var_os("APPDATA")
    {
        return PathBuf::from(appdata).join("Rektor").join("settings.txt");
    }
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|home| PathBuf::from(home).join(".config")));
    match config_home {
        Some(dir) => dir.join("rektor").join("settings.txt"),
        None => PathBuf::from("rektor-settings.txt"),
    }
}

/// Sibling of [`user_settings_path`]: `session-history.txt` in the same directory.
pub fn user_session_history_path() -> PathBuf {
    user_settings_path().with_file_name("session-history.txt")
}

/// `Some` only for the Settings chips `0.5`, `1.0`, and `2.0`.
pub fn canonical_sample_secs(secs: f64) -> Option<f64> {
    const CHOICES: [f64; 3] = [0.5, 1.0, 2.0];
    CHOICES.into_iter().find(|choice| (secs - choice).abs() < 0.01)
}

pub fn format_user_settings(settings: &UserSettings) -> String {
    let secs = match canonical_sample_secs(settings.sample_secs) {
        Some(secs) if (secs - 0.5).abs() < 0.01 => "0.5",
        Some(secs) if (secs - 2.0).abs() < 0.01 => "2.0",
        _ => "1.0",
    };
    let paused = if settings.paused { "true" } else { "false" };
    let always_on_top = if settings.always_on_top { "true" } else { "false" };
    let session_history = if settings.session_history { "true" } else { "false" };
    let mut out = format!(
        "sample_secs={secs}\npaused={paused}\nalways_on_top={always_on_top}\nsession_history={session_history}\nappearance={}\naccent={}\nfont_size={}\nmono_font={}\n",
        settings.appearance.file_id(),
        settings.accent.file_id(),
        settings.font_size.file_id(),
        settings.mono_font.file_id(),
    );
    for (action, chord) in settings.keymap.overrides() {
        out.push_str("hotkey.");
        out.push_str(&action.file_id());
        out.push('=');
        out.push_str(&chord.to_file());
        out.push('\n');
    }
    out
}

/// `None` when a required key is missing, duplicated, unknown, or has a value outside the chip set.
/// `always_on_top` is optional so pre-v0.1.4 files still load (`false`).
/// `session_history` is optional so older files keep the default (`false`).
/// Appearance keys are optional so older files keep Dark / Ember / Default / bundled mono.
/// `hotkey.*` keys are optional; missing binds keep [`Keymap::default`].
pub fn parse_user_settings(text: &str) -> Option<UserSettings> {
    let mut sample_secs = None;
    let mut paused = None;
    let mut always_on_top = None;
    let mut session_history = None;
    let mut appearance = None;
    let mut accent = None;
    let mut font_size = None;
    let mut mono_font = None;
    let mut keymap = Keymap::default();
    let mut seen_hotkeys: Vec<HotkeyAction> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=')?;
        let value = value.trim();
        match key.trim() {
            "sample_secs" if sample_secs.is_none() => {
                let parsed = value.parse::<f64>().ok()?;
                sample_secs = Some(canonical_sample_secs(parsed)?);
            }
            "paused" if paused.is_none() => {
                paused = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "always_on_top" if always_on_top.is_none() => {
                always_on_top = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "session_history" if session_history.is_none() => {
                session_history = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "appearance" if appearance.is_none() => {
                appearance = Some(AppearanceMode::from_file_id(value)?);
            }
            "accent" if accent.is_none() => {
                accent = Some(AccentPreset::from_file_id(value)?);
            }
            "font_size" if font_size.is_none() => {
                font_size = Some(FontSize::from_file_id(value)?);
            }
            "mono_font" if mono_font.is_none() => {
                mono_font = Some(MonoFont::from_file_id(value)?);
            }
            other if other.starts_with("hotkey.") => {
                let action = HotkeyAction::from_file_id(other.strip_prefix("hotkey.")?)?;
                if seen_hotkeys.contains(&action) {
                    return None;
                }
                let chord = Chord::parse(value)?;
                keymap.apply_file_binding(action, chord);
                seen_hotkeys.push(action);
            }
            _ => return None,
        }
    }
    Some(UserSettings {
        sample_secs: sample_secs?,
        paused: paused?,
        always_on_top: always_on_top.unwrap_or(false),
        session_history: session_history.unwrap_or(false),
        appearance: appearance.unwrap_or_default(),
        accent: accent.unwrap_or_default(),
        font_size: font_size.unwrap_or_default(),
        mono_font: mono_font.unwrap_or_default(),
        keymap,
    })
}

/// Missing, unreadable, or malformed files return [`UserSettings::default`].
pub fn load_user_settings(path: &Path) -> UserSettings {
    match fs::read_to_string(path) {
        Ok(text) => parse_user_settings(&text).unwrap_or_default(),
        Err(_) => UserSettings::default(),
    }
}

/// Creates the parent directory. Writes a sibling temp file, then replaces `path`.
pub fn save_user_settings(path: &Path, settings: &UserSettings) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, format_user_settings(settings))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            if fs::remove_file(path).is_ok() && fs::rename(&tmp, path).is_ok() {
                Ok(())
            } else {
                // The temp file is left beside the config when this cleanup fails. The next save overwrites it.
                drop(fs::remove_file(&tmp));
                Err(err)
            }
        }
    }
}
