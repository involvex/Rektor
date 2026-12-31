//! Provenance badge chip for Measured / Estimated / Unavailable metrics.

use rune::{El, el, row, text};
use rune_kit::Kit;
use telemetry::Provenance;

use crate::ui::fonts::UiFonts;

/// Compact chip naming the provenance class.
pub fn provenance_badge(k: &Kit, fonts: &UiFonts, provenance: Provenance, key: &str) -> El {
    let (fg, fill) = match provenance {
        Provenance::Measured => (rune_theme_opencode::scale("mint", k.dark, 8), k.c.layer_01),
        Provenance::Estimated => (k.c.text_accent, k.c.layer_01),
        Provenance::Unavailable => (k.c.text_muted, k.c.layer_01),
    };
    row()
        .key(key)
        .px(8.0)
        .py(2.0)
        .gap(6.0)
        .center_y()
        .radius(9999.0)
        .fill(fill)
        .border(1.0, k.c.border_muted)
        .child(el().size(6.0, 6.0).radius(3.0).fill(fg))
        .child(text(provenance.as_str()).font(fonts.label).color(fg))
}

/// Marks a list that was kept after the collector returned nothing.
pub fn stale_badge(k: &Kit, fonts: &UiFonts, key: &str) -> El {
    row()
        .key(key)
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(9999.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .help("The last non-empty list is still showing.")
        .child(el().size(6.0, 6.0).radius(3.0).fill(k.c.text_accent))
        .child(text("Stale").font(fonts.label).color(k.c.text_accent))
        .child(text("Last sample kept").font(fonts.mono_sm_plain).color(k.c.text_muted))
}

/// Footer row: badge + short detail caption.
pub fn provenance_footer(k: &Kit, fonts: &UiFonts, provenance: Provenance, detail: &str, key: &str) -> El {
    row()
        .key(key)
        .w_full()
        .padding(8.0)
        .gap(8.0)
        .center_y()
        .child(provenance_badge(k, fonts, provenance, &format!("{key}-badge")))
        .child(text(detail).font(fonts.mono_sm_plain).color(k.c.text_muted).grow(1.0).min_w(0.0).truncate())
}
