//! App text styles. Roles keep today's Default metrics and scale with Settings.

use rune::{Family, TextStyle};

use crate::State;
use crate::appearance::{FontSize, MonoFont};

/// Scaled UI / mono roles used across the shell. Extra KPI and title variants keep
/// inspector, metric-strip, and summary-card sizes pixel-identical at Default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiFonts {
    pub label: TextStyle,
    pub ui: TextStyle,
    pub ui_nav: TextStyle,
    pub ui_semi: TextStyle,
    pub title: TextStyle,
    pub title_sm: TextStyle,
    pub mono: TextStyle,
    pub mono_sm: TextStyle,
    pub mono_sm_plain: TextStyle,
    pub kpi: TextStyle,
    pub kpi_lg: TextStyle,
    pub kpi_strip: TextStyle,
    pub chip: TextStyle,
}

impl UiFonts {
    pub fn for_state(s: &State) -> Self {
        Self::new(s.font_size, s.mono_font)
    }

    pub fn new(size: FontSize, mono: MonoFont) -> Self {
        let factor = size.factor();
        Self {
            label: scale(TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2), factor),
            ui: scale(TextStyle::new(12.0, 400.0).lh(16.0), factor),
            ui_nav: scale(TextStyle::new(12.0, 440.0).lh(16.0), factor),
            ui_semi: scale(TextStyle::new(12.0, 600.0).lh(16.0), factor),
            title: scale(TextStyle::new(16.0, 600.0).lh(22.0).tracking(-0.1), factor),
            title_sm: scale(TextStyle::new(14.0, 600.0).lh(20.0), factor),
            mono: mono_style(TextStyle::new(12.0, 500.0).lh(16.0).features("'tnum' 1"), factor, mono),
            mono_sm: mono_style(TextStyle::new(11.0, 400.0).lh(15.0).features("'tnum' 1"), factor, mono),
            mono_sm_plain: mono_style(TextStyle::new(11.0, 400.0).lh(15.0), factor, mono),
            kpi: mono_style(TextStyle::new(14.0, 600.0).lh(20.0).features("'tnum' 1"), factor, mono),
            kpi_lg: mono_style(TextStyle::new(20.0, 600.0).lh(26.0).features("'tnum' 1"), factor, mono),
            kpi_strip: mono_style(TextStyle::new(20.0, 600.0).lh(26.0).tracking(-0.25).features("'tnum' 1"), factor, mono),
            chip: scale(TextStyle::new(10.0, 600.0).lh(12.0), factor),
        }
    }
}

fn scale(style: TextStyle, factor: f32) -> TextStyle {
    if (factor - 1.0).abs() < f32::EPSILON {
        return style;
    }
    TextStyle { size: style.size * factor, line_height: style.line_height * factor, ..style }
}

fn mono_style(style: TextStyle, factor: f32, mono: MonoFont) -> TextStyle {
    let style = scale(style, factor);
    match mono {
        MonoFont::Bundled => style.mono(),
        MonoFont::System => style.family(Family::SystemMono),
    }
}

/// Table row and chip geometry derived from the font-size factor.
pub fn row_h(size: FontSize) -> f32 {
    size.px(34.0)
}

pub fn row_stride(size: FontSize) -> f32 {
    row_h(size) + 1.0
}

pub fn chip(size: FontSize) -> f32 {
    size.px(18.0)
}

pub fn control_h(size: FontSize, base: f32) -> f32 {
    size.px(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::{FontSize, MonoFont};

    #[test]
    fn default_roles_match_shipping_styles() {
        let fonts = UiFonts::new(FontSize::Default, MonoFont::Bundled);
        assert_eq!(fonts.label, TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2));
        assert_eq!(fonts.ui, TextStyle::new(12.0, 400.0).lh(16.0));
        assert_eq!(fonts.ui_nav, TextStyle::new(12.0, 440.0).lh(16.0));
        assert_eq!(fonts.ui_semi, TextStyle::new(12.0, 600.0).lh(16.0));
        assert_eq!(fonts.title, TextStyle::new(16.0, 600.0).lh(22.0).tracking(-0.1));
        assert_eq!(fonts.title_sm, TextStyle::new(14.0, 600.0).lh(20.0));
        assert_eq!(fonts.mono, TextStyle::new(12.0, 500.0).lh(16.0).mono().features("'tnum' 1"));
        assert_eq!(fonts.mono_sm, TextStyle::new(11.0, 400.0).lh(15.0).mono().features("'tnum' 1"));
        assert_eq!(fonts.mono_sm_plain, TextStyle::new(11.0, 400.0).lh(15.0).mono());
        assert_eq!(fonts.kpi, TextStyle::new(14.0, 600.0).lh(20.0).mono().features("'tnum' 1"));
        assert_eq!(fonts.kpi_lg, TextStyle::new(20.0, 600.0).lh(26.0).mono().features("'tnum' 1"));
        assert_eq!(fonts.kpi_strip, TextStyle::new(20.0, 600.0).lh(26.0).tracking(-0.25).mono().features("'tnum' 1"));
        assert_eq!(fonts.chip, TextStyle::new(10.0, 600.0).lh(12.0));
        assert!((row_h(FontSize::Default) - 34.0).abs() < f32::EPSILON);
        assert!((chip(FontSize::Default) - 18.0).abs() < f32::EPSILON);
    }

    #[test]
    fn large_scales_size_and_line_height() {
        let fonts = UiFonts::new(FontSize::Large, MonoFont::Bundled);
        assert!((fonts.ui.size - 13.8).abs() < 0.001);
        assert!((fonts.ui.line_height - 18.4).abs() < 0.001);
        assert!((row_h(FontSize::Large) - 39.1).abs() < 0.001);
    }

    #[test]
    fn system_mono_uses_system_family() {
        let fonts = UiFonts::new(FontSize::Default, MonoFont::System);
        assert_eq!(fonts.mono.family, Family::SystemMono);
        assert_eq!(fonts.mono_sm.family, Family::SystemMono);
        assert_eq!(fonts.kpi.family, Family::SystemMono);
        assert_eq!(fonts.ui.family, Family::Sans);
    }
}
