//! Provenance badge chip for Measured / Estimated / Unavailable metrics.

use rune::{El, TextStyle, el, row, text};
use rune_kit::Kit;
use telemetry::Provenance;

const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_MONO_SM: TextStyle = TextStyle::new(11.0, 400.0).lh(15.0).mono();

/// Compact chip naming the provenance class.
pub fn provenance_badge(k: &Kit, provenance: Provenance, key: &str) -> El {
    let (fg, fill) = match provenance {
        Provenance::Measured => (rune_theme_opencode::scale("mint", true, 8), k.c.layer_01),
        Provenance::Estimated => (k.c.text_accent, k.c.layer_01),
        Provenance::Unavailable => (k.c.text_muted, k.c.layer_01),
    };
    row()
        .key(key)
        .px(8.0)
        .py(2.0)
        .gap(6.0)
        .center_y()
        .radius(999.0)
        .fill(fill)
        .border(1.0, k.c.border_muted)
        .child(el().size(6.0, 6.0).radius(3.0).fill(fg))
        .child(text(provenance.as_str()).font(FONT_LABEL).color(fg))
}

/// Marks a list that was kept after the collector returned nothing.
pub fn stale_badge(k: &Kit, key: &str) -> El {
    row()
        .key(key)
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(999.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .help("The last non-empty list is still showing.")
        .child(el().size(6.0, 6.0).radius(3.0).fill(k.c.text_accent))
        .child(text("Stale").font(FONT_LABEL).color(k.c.text_accent))
        .child(text("Last sample kept").font(FONT_MONO_SM).color(k.c.text_muted))
}

/// Footer row: badge + short detail caption.
pub fn provenance_footer(k: &Kit, provenance: Provenance, detail: &str, key: &str) -> El {
    row()
        .key(key)
        .w_full()
        .padding(8.0)
        .gap(8.0)
        .center_y()
        .child(provenance_badge(k, provenance, &format!("{key}-badge")))
        .child(text(detail).font(FONT_MONO_SM).color(k.c.text_muted).grow(1.0).min_w(0.0).truncate())
}
