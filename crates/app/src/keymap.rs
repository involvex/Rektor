//! Window-local hotkeys. Escape stays reserved for clear filter / close dialog.

use rune::{Key, KeyEvent, Mods};

/// Bindable shortcut. Digits are 1-based visible sidebar positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    Section(u8),
    FocusSearch,
    FocusSearchCmd,
    Pause,
    SelectPrev,
    SelectNext,
    OpenInspector,
    EndTask,
}

impl HotkeyAction {
    /// Settings-file id (`section.1`, `pause`, …).
    pub fn file_id(self) -> String {
        match self {
            Self::Section(n) => format!("section.{n}"),
            Self::FocusSearch => "focus_search".into(),
            Self::FocusSearchCmd => "focus_search_cmd".into(),
            Self::Pause => "pause".into(),
            Self::SelectPrev => "select_prev".into(),
            Self::SelectNext => "select_next".into(),
            Self::OpenInspector => "open_inspector".into(),
            Self::EndTask => "end_task".into(),
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        match id {
            "focus_search" => Some(Self::FocusSearch),
            "focus_search_cmd" => Some(Self::FocusSearchCmd),
            "pause" => Some(Self::Pause),
            "select_prev" => Some(Self::SelectPrev),
            "select_next" => Some(Self::SelectNext),
            "open_inspector" => Some(Self::OpenInspector),
            "end_task" => Some(Self::EndTask),
            other => {
                let rest = other.strip_prefix("section.")?;
                let n = rest.parse::<u8>().ok()?;
                (1..=7).contains(&n).then_some(Self::Section(n))
            }
        }
    }

    /// Search chords still work while a text field has focus. Other actions wait.
    pub fn works_while_typing(self) -> bool {
        matches!(self, Self::FocusSearchCmd)
    }

    pub fn settings_label(self, windows: bool) -> String {
        match self {
            Self::Section(n) => crate::visible_nav(windows)
                .nth((n as usize).saturating_sub(1))
                .map(|section| section.label.to_string())
                .unwrap_or_else(|| format!("Section {n}")),
            Self::FocusSearch => "Focus search".into(),
            Self::FocusSearchCmd => "Focus search".into(),
            Self::Pause => "Pause / Resume".into(),
            Self::SelectPrev => "Move selection up".into(),
            Self::SelectNext => "Move selection down".into(),
            Self::OpenInspector => "Open inspector".into(),
            Self::EndTask => "End Task confirm".into(),
        }
    }
}

/// Actions shown in Settings for this host.
pub fn visible_actions(windows: bool) -> Vec<HotkeyAction> {
    let mut actions: Vec<HotkeyAction> = (1..=crate::visible_nav(windows).count() as u8).map(HotkeyAction::Section).collect();
    actions.extend([
        HotkeyAction::FocusSearch,
        HotkeyAction::FocusSearchCmd,
        HotkeyAction::Pause,
        HotkeyAction::SelectPrev,
        HotkeyAction::SelectNext,
        HotkeyAction::OpenInspector,
        HotkeyAction::EndTask,
    ]);
    actions
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordKey {
    Text(String),
    Enter,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Tab,
    Backspace,
    Function(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub key: ChordKey,
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Chord {
    pub fn plain(key: ChordKey) -> Self {
        Self { key, cmd: false, shift: false, alt: false }
    }

    pub fn text(label: &str) -> Self {
        Self::plain(ChordKey::Text(label.into()))
    }

    pub fn cmd_text(label: &str) -> Self {
        Self { key: ChordKey::Text(label.into()), cmd: true, shift: false, alt: false }
    }

    /// File token such as `ctrl+k` or `Space`.
    pub fn to_file(&self) -> String {
        let mut parts = Vec::new();
        if self.cmd {
            parts.push("ctrl".to_string());
        }
        if self.shift {
            parts.push("shift".to_string());
        }
        if self.alt {
            parts.push("alt".to_string());
        }
        parts.push(key_file_token(&self.key));
        parts.join("+")
    }

    pub fn parse(text: &str) -> Option<Self> {
        let raw = text.trim();
        if raw.is_empty() {
            return None;
        }
        let mut cmd = false;
        let mut shift = false;
        let mut alt = false;
        let mut key = None;
        for part in raw.split('+') {
            let token = part.trim();
            if token.is_empty() {
                return None;
            }
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "cmd" | "control" | "command" => {
                    if cmd {
                        return None;
                    }
                    cmd = true;
                }
                "shift" => {
                    if shift {
                        return None;
                    }
                    shift = true;
                }
                "alt" | "option" => {
                    if alt {
                        return None;
                    }
                    alt = true;
                }
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(parse_key_token(token)?);
                }
            }
        }
        let key = key?;
        if matches!(&key, ChordKey::Text(t) if t.eq_ignore_ascii_case("escape") || t == "Esc") {
            return None;
        }
        Some(Self { key, cmd, shift, alt })
    }

    /// Keycap labels for Settings and tooltips.
    pub fn keycaps(&self) -> Vec<String> {
        let mut caps = Vec::new();
        if self.cmd {
            caps.push(if cfg!(target_os = "macos") { "Cmd".into() } else { "Ctrl".into() });
        }
        if self.shift {
            caps.push("Shift".into());
        }
        if self.alt {
            caps.push(if cfg!(target_os = "macos") { "Option".into() } else { "Alt".into() });
        }
        caps.push(key_display(&self.key));
        caps
    }

    pub fn from_event(ev: &KeyEvent) -> Option<Self> {
        if matches!(ev.key, Key::Escape) {
            return None;
        }
        let (key, cmd_from_key) = match &ev.key {
            Key::Command(c) => (ChordKey::Text(c.to_ascii_lowercase().to_string()), true),
            Key::Text(t) if t == " " => (ChordKey::Text(" ".into()), false),
            Key::Text(t) if t.chars().count() == 1 => {
                let ch = t.chars().next()?;
                if ch.is_control() {
                    return None;
                }
                (ChordKey::Text(ch.to_string()), false)
            }
            Key::Enter => (ChordKey::Enter, false),
            Key::Delete => (ChordKey::Delete, false),
            Key::Up => (ChordKey::Up, false),
            Key::Down => (ChordKey::Down, false),
            Key::Left => (ChordKey::Left, false),
            Key::Right => (ChordKey::Right, false),
            Key::Home => (ChordKey::Home, false),
            Key::End => (ChordKey::End, false),
            Key::Tab => (ChordKey::Tab, false),
            Key::Backspace => (ChordKey::Backspace, false),
            Key::Function(n) if (1..=24).contains(n) => (ChordKey::Function(*n), false),
            _ => return None,
        };
        Some(Self { key, cmd: cmd_from_key || ev.mods.cmd, shift: ev.mods.shift, alt: ev.mods.alt })
    }

    pub fn matches(&self, ev: &KeyEvent) -> bool {
        let Some(got) = Self::from_event(ev) else {
            return false;
        };
        keys_equal(&self.key, &got.key) && self.cmd == got.cmd && self.shift == got.shift && self.alt == got.alt
    }
}

fn keys_equal(a: &ChordKey, b: &ChordKey) -> bool {
    match (a, b) {
        (ChordKey::Text(left), ChordKey::Text(right)) => left.eq_ignore_ascii_case(right) || left == right,
        _ => a == b,
    }
}

fn key_file_token(key: &ChordKey) -> String {
    match key {
        ChordKey::Text(t) if t == " " => "Space".into(),
        ChordKey::Text(t) => t.clone(),
        ChordKey::Enter => "Enter".into(),
        ChordKey::Delete => "Delete".into(),
        ChordKey::Up => "Up".into(),
        ChordKey::Down => "Down".into(),
        ChordKey::Left => "Left".into(),
        ChordKey::Right => "Right".into(),
        ChordKey::Home => "Home".into(),
        ChordKey::End => "End".into(),
        ChordKey::Tab => "Tab".into(),
        ChordKey::Backspace => "Backspace".into(),
        ChordKey::Function(n) => format!("F{n}"),
    }
}

fn key_display(key: &ChordKey) -> String {
    match key {
        ChordKey::Text(t) if t == " " => "Space".into(),
        ChordKey::Text(t) => t.clone(),
        ChordKey::Enter => "Enter".into(),
        ChordKey::Delete => "Delete".into(),
        ChordKey::Up => "↑".into(),
        ChordKey::Down => "↓".into(),
        ChordKey::Left => "←".into(),
        ChordKey::Right => "→".into(),
        ChordKey::Home => "Home".into(),
        ChordKey::End => "End".into(),
        ChordKey::Tab => "Tab".into(),
        ChordKey::Backspace => "Backspace".into(),
        ChordKey::Function(n) => format!("F{n}"),
    }
}

fn parse_key_token(token: &str) -> Option<ChordKey> {
    match token {
        "Space" | "space" => Some(ChordKey::Text(" ".into())),
        "Enter" | "enter" => Some(ChordKey::Enter),
        "Delete" | "delete" | "Del" => Some(ChordKey::Delete),
        "Up" | "up" | "↑" => Some(ChordKey::Up),
        "Down" | "down" | "↓" => Some(ChordKey::Down),
        "Left" | "left" => Some(ChordKey::Left),
        "Right" | "right" => Some(ChordKey::Right),
        "Home" | "home" => Some(ChordKey::Home),
        "End" | "end" => Some(ChordKey::End),
        "Tab" | "tab" => Some(ChordKey::Tab),
        "Backspace" | "backspace" => Some(ChordKey::Backspace),
        other => {
            if let Some(rest) = other.strip_prefix('F').or_else(|| other.strip_prefix('f'))
                && let Ok(n) = rest.parse::<u8>()
                && (1..=24).contains(&n)
            {
                return Some(ChordKey::Function(n));
            }
            if other.chars().count() == 1 {
                return Some(ChordKey::Text(other.to_string()));
            }
            None
        }
    }
}

/// Action → chord. Missing actions keep [`Keymap::default`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    binds: Vec<(HotkeyAction, Chord)>,
}

impl Default for Keymap {
    fn default() -> Self {
        let mut binds = Vec::new();
        for n in 1..=7 {
            binds.push((HotkeyAction::Section(n), Chord::text(&n.to_string())));
        }
        binds.extend([
            (HotkeyAction::FocusSearch, Chord::text("/")),
            (HotkeyAction::FocusSearchCmd, Chord::cmd_text("k")),
            (HotkeyAction::Pause, Chord::text(" ")),
            (HotkeyAction::SelectPrev, Chord::plain(ChordKey::Up)),
            (HotkeyAction::SelectNext, Chord::plain(ChordKey::Down)),
            (HotkeyAction::OpenInspector, Chord::plain(ChordKey::Enter)),
            (HotkeyAction::EndTask, Chord::plain(ChordKey::Delete)),
        ]);
        Self { binds }
    }
}

impl Keymap {
    pub fn chord(&self, action: HotkeyAction) -> Chord {
        self.binds.iter().find(|(a, _)| *a == action).map(|(_, c)| c.clone()).unwrap_or_else(|| {
            Keymap::default().binds.into_iter().find(|(a, _)| *a == action).map(|(_, c)| c).unwrap_or_else(|| Chord::text("?"))
        })
    }

    pub fn keycaps(&self, action: HotkeyAction) -> Vec<String> {
        self.chord(action).keycaps()
    }

    pub fn action_for(&self, ev: &KeyEvent) -> Option<HotkeyAction> {
        self.binds.iter().find(|(_, chord)| chord.matches(ev)).map(|(action, _)| *action)
    }

    pub fn conflicts(&self, action: HotkeyAction, chord: &Chord) -> Option<HotkeyAction> {
        self.binds.iter().find(|(other, bound)| *other != action && bound == chord).map(|(other, _)| *other)
    }

    /// `Err` names the action that already owns `chord`.
    pub fn bind(&mut self, action: HotkeyAction, chord: Chord) -> Result<(), HotkeyAction> {
        if let Some(other) = self.conflicts(action, &chord) {
            return Err(other);
        }
        if let Some((_, slot)) = self.binds.iter_mut().find(|(a, _)| *a == action) {
            *slot = chord;
        } else {
            self.binds.push((action, chord));
        }
        Ok(())
    }

    pub fn apply_file_binding(&mut self, action: HotkeyAction, chord: Chord) {
        // A conflicting line keeps the previous bind so a hand-edited file still loads.
        match self.bind(action, chord) {
            Ok(()) | Err(_) => {}
        }
    }

    pub fn overrides(&self) -> Vec<(HotkeyAction, Chord)> {
        let defaults = Self::default();
        self.binds.iter().filter(|(action, chord)| defaults.chord(*action) != *chord).cloned().collect()
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// `ctrl+k` on the default search chord, matching Rune's Command('k') event.
pub fn default_search_cmd_event() -> KeyEvent {
    KeyEvent { key: Key::Command('k'), mods: Mods { cmd: true, ..Mods::default() } }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn default_pause_is_space() {
        let map = Keymap::default();
        let ev = KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() };
        assert_eq!(map.action_for(&ev), Some(HotkeyAction::Pause));
        assert_eq!(map.keycaps(HotkeyAction::Pause), vec!["Space".to_string()]);
    }

    #[test]
    fn cmd_k_matches_default_search() {
        let map = Keymap::default();
        assert_eq!(map.action_for(&default_search_cmd_event()), Some(HotkeyAction::FocusSearchCmd));
        let parsed = Chord::parse("ctrl+k").expect("parse");
        assert!(parsed.matches(&default_search_cmd_event()));
    }

    #[test]
    fn bind_rejects_conflict_and_escape() {
        let mut map = Keymap::default();
        let pause = Chord::text("p");
        map.bind(HotkeyAction::Pause, pause.clone()).expect("bind p");
        assert_eq!(map.bind(HotkeyAction::EndTask, pause), Err(HotkeyAction::Pause));
        assert!(Chord::parse("Escape").is_none());
        assert!(Chord::from_event(&KeyEvent { key: Key::Escape, mods: Mods::default() }).is_none());
    }

    #[test]
    fn file_round_trip_tokens() {
        let chord = Chord::parse("ctrl+shift+p").expect("parse");
        assert_eq!(chord.to_file(), "ctrl+shift+p");
        assert_eq!(Chord::parse("Space").expect("space").to_file(), "Space");
        assert_eq!(Chord::parse("/").expect("slash").to_file(), "/");
    }
}
