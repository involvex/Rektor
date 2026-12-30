//! Appearance, accent, font-size, and mono-font presets for the shell kit.

use std::sync::OnceLock;

use rune::Family;
use rune_kit::Kit;

use crate::State;

/// Dark / Light / follow the OS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppearanceMode {
    #[default]
    Dark,
    Light,
    System,
}

impl AppearanceMode {
    pub fn file_id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        match id {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "system" => Some(Self::System),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::System => "System",
        }
    }
}

/// Named accent palettes. Ember keeps the shipping OpenCode kit unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccentPreset {
    #[default]
    Ember,
    Blue,
    Cobalt,
    Lilac,
    Mint,
    Amber,
}

impl AccentPreset {
    pub const ALL: [Self; 6] = [Self::Ember, Self::Blue, Self::Cobalt, Self::Lilac, Self::Mint, Self::Amber];

    pub fn file_id(self) -> &'static str {
        match self {
            Self::Ember => "ember",
            Self::Blue => "blue",
            Self::Cobalt => "cobalt",
            Self::Lilac => "lilac",
            Self::Mint => "mint",
            Self::Amber => "amber",
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        match id {
            "ember" => Some(Self::Ember),
            "blue" => Some(Self::Blue),
            "cobalt" => Some(Self::Cobalt),
            "lilac" => Some(Self::Lilac),
            "mint" => Some(Self::Mint),
            "amber" => Some(Self::Amber),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ember => "Ember",
            Self::Blue => "Blue",
            Self::Cobalt => "Cobalt",
            Self::Lilac => "Lilac",
            Self::Mint => "Mint",
            Self::Amber => "Amber",
        }
    }

    /// Palette scale name passed to `rune_theme_opencode::scale`.
    pub fn scale_name(self) -> &'static str {
        self.file_id()
    }
}

/// Compact / Default / Large text scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontSize {
    Compact,
    #[default]
    Default,
    Large,
}

impl FontSize {
    pub fn file_id(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Default => "default",
            Self::Large => "large",
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        match id {
            "compact" => Some(Self::Compact),
            "default" => Some(Self::Default),
            "large" => Some(Self::Large),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Default => "Default",
            Self::Large => "Large",
        }
    }

    pub fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.9,
            Self::Default => 1.0,
            Self::Large => 1.15,
        }
    }

    /// Scale a layout point that holds or accompanies text.
    pub fn px(self, base: f32) -> f32 {
        base * self.factor()
    }
}

/// Bundled IBM Plex Mono, or the platform mono UI font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MonoFont {
    #[default]
    Bundled,
    System,
}

impl MonoFont {
    pub fn file_id(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::System => "system",
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        match id {
            "bundled" => Some(Self::Bundled),
            "system" => Some(Self::System),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bundled => "IBM Plex Mono",
            Self::System => "System",
        }
    }
}

/// Resolve Dark / Light / System against the host appearance.
pub fn dark_for(mode: AppearanceMode, system_dark: bool) -> bool {
    match mode {
        AppearanceMode::Dark => true,
        AppearanceMode::Light => false,
        AppearanceMode::System => system_dark,
    }
}

const ACCENT_COUNT: usize = 6;
const SIZE_COUNT: usize = 3;
const MONO_COUNT: usize = 2;
/// dark × sRGB blend × accent × font size × mono.
const KIT_SLOTS: usize = 2 * 2 * ACCENT_COUNT * SIZE_COUNT * MONO_COUNT;

fn accent_index(accent: AccentPreset) -> usize {
    match accent {
        AccentPreset::Ember => 0,
        AccentPreset::Blue => 1,
        AccentPreset::Cobalt => 2,
        AccentPreset::Lilac => 3,
        AccentPreset::Mint => 4,
        AccentPreset::Amber => 5,
    }
}

fn size_index(size: FontSize) -> usize {
    match size {
        FontSize::Compact => 0,
        FontSize::Default => 1,
        FontSize::Large => 2,
    }
}

fn mono_index(mono: MonoFont) -> usize {
    match mono {
        MonoFont::Bundled => 0,
        MonoFont::System => 1,
    }
}

fn cache_index(dark: bool, srgb: bool, accent: AccentPreset, size: FontSize, mono: MonoFont) -> usize {
    let mut i = dark as usize;
    i = i * 2 + srgb as usize;
    i = i * ACCENT_COUNT + accent_index(accent);
    i = i * SIZE_COUNT + size_index(size);
    i * MONO_COUNT + mono_index(mono)
}

fn apply_accent(kit: &mut Kit, dark: bool, accent: AccentPreset) {
    if accent == AccentPreset::Ember {
        return;
    }
    let name = accent.scale_name();
    kit.c.bg_accent = rune_theme_opencode::scale(name, dark, 9);
    kit.c.text_accent = rune_theme_opencode::scale(name, dark, 11);
    kit.c.icon_accent = rune_theme_opencode::scale(name, dark, 11);
    kit.c.border_focus = rune_theme_opencode::scale(name, dark, 8);
}

fn apply_mono(kit: &mut Kit, mono: MonoFont) {
    if mono == MonoFont::System {
        kit.ty.mono = kit.ty.mono.family(Family::SystemMono);
    }
}

fn build_kit(dark: bool, accent: AccentPreset, size: FontSize, mono: MonoFont) -> Kit {
    let mut kit = rune_theme_opencode::kit(dark).clone();
    apply_accent(&mut kit, dark, accent);
    kit = kit.with_text_scale(size.factor());
    apply_mono(&mut kit, mono);
    kit
}

/// Resolved kit for the current window blend mode. Built lazily during `view`.
pub fn resolve(state: &State, system_dark: bool) -> &'static Kit {
    let dark = dark_for(state.appearance, system_dark);
    let srgb = rune::theme::blends_srgb();
    let idx = cache_index(dark, srgb, state.accent, state.font_size, state.mono_font);
    static KITS: [OnceLock<Kit>; KIT_SLOTS] = [const { OnceLock::new() }; KIT_SLOTS];
    KITS[idx].get_or_init(|| rune::theme::with_blend(srgb, || build_kit(dark, state.accent, state.font_size, state.mono_font)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_for_follows_mode_and_system() {
        assert!(dark_for(AppearanceMode::Dark, false));
        assert!(!dark_for(AppearanceMode::Light, true));
        assert!(dark_for(AppearanceMode::System, true));
        assert!(!dark_for(AppearanceMode::System, false));
    }

    #[test]
    fn file_ids_round_trip_and_reject_unknown() {
        for mode in [AppearanceMode::Dark, AppearanceMode::Light, AppearanceMode::System] {
            assert_eq!(AppearanceMode::from_file_id(mode.file_id()), Some(mode));
        }
        assert_eq!(AppearanceMode::from_file_id("night"), None);
        for accent in AccentPreset::ALL {
            assert_eq!(AccentPreset::from_file_id(accent.file_id()), Some(accent));
        }
        assert_eq!(AccentPreset::from_file_id("purple"), None);
        for size in [FontSize::Compact, FontSize::Default, FontSize::Large] {
            assert_eq!(FontSize::from_file_id(size.file_id()), Some(size));
        }
        assert_eq!(FontSize::from_file_id("huge"), None);
        for mono in [MonoFont::Bundled, MonoFont::System] {
            assert_eq!(MonoFont::from_file_id(mono.file_id()), Some(mono));
        }
        assert_eq!(MonoFont::from_file_id("cascadia"), None);
    }

    #[test]
    fn ember_preset_keeps_shipping_kit_accents() {
        for dark in [false, true] {
            let shipping = rune_theme_opencode::kit(dark);
            let mut resolved = shipping.clone();
            apply_accent(&mut resolved, dark, AccentPreset::Ember);
            assert_eq!(resolved.c.bg_accent, shipping.c.bg_accent);
            assert_eq!(resolved.c.text_accent, shipping.c.text_accent);
            assert_eq!(resolved.c.icon_accent, shipping.c.icon_accent);
            assert_eq!(resolved.c.border_focus, shipping.c.border_focus);
        }
    }

    #[test]
    fn non_ember_accent_overrides_the_four_accent_tokens() {
        let dark = true;
        let mut kit = rune_theme_opencode::kit(dark).clone();
        apply_accent(&mut kit, dark, AccentPreset::Blue);
        assert_eq!(kit.c.bg_accent, rune_theme_opencode::scale("blue", dark, 9));
        assert_eq!(kit.c.text_accent, rune_theme_opencode::scale("blue", dark, 11));
        assert_eq!(kit.c.icon_accent, rune_theme_opencode::scale("blue", dark, 11));
        assert_eq!(kit.c.border_focus, rune_theme_opencode::scale("blue", dark, 8));
        assert_ne!(kit.c.bg_accent, rune_theme_opencode::kit(dark).c.bg_accent);
    }

    #[test]
    fn font_size_factors_match_presets() {
        assert!((FontSize::Compact.factor() - 0.9).abs() < f32::EPSILON);
        assert!((FontSize::Default.factor() - 1.0).abs() < f32::EPSILON);
        assert!((FontSize::Large.factor() - 1.15).abs() < f32::EPSILON);
        assert!((FontSize::Large.px(34.0) - 39.1).abs() < 0.001);
    }
}
