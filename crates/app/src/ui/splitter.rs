//! Vertical drag handle between a main pane and a resizable side panel.

use rune::{Cursor, Drag, El, Phase, Tx, el, row};
use rune_kit::Kit;

use crate::State;
use crate::settings_file::PanelId;

const SPLITTER_W: f32 = 12.0;

/// 12px hit area with a 1px hairline. Drag updates width; double-press restores the default.
pub fn panel_splitter(s: &State, k: &Kit, panel: PanelId) -> El {
    let dragging = s.panel_drag.is_some_and(|drag| drag.panel == panel);
    let fill = if dragging { k.c.bg_accent } else { k.c.border_muted };
    row()
        .key(panel.splitter_key())
        .w(SPLITTER_W)
        .h_full()
        .px(5.0)
        .hit()
        .cursor(Cursor::ResizeEw)
        .role("separator")
        .label(panel.label())
        .help(format!("Drag to resize the {}. Double-click to restore the default width.", panel.label()))
        .range_value(f64::from(s.panel_width(panel)), f64::from(panel.min_width()), f64::from(panel.max_width()))
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| match d.phase {
            Phase::Down => s.begin_panel_drag(panel),
            Phase::Move => s.drag_panel(d.dx, tx),
            Phase::Up => s.end_panel_drag(d.cancelled()),
        })
        .on_double_press(move |s: &mut State| s.reset_panel_width(panel))
        .child(el().w(1.0).h_full().fill(fill))
}
