//! Vertical drag handle between a main pane and a resizable side panel.

use rune::{Cursor, Drag, El, Phase, Tx, el, row};
use rune_kit::Kit;

use crate::State;
use crate::settings_file::{ColumnTable, PanelId};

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

/// 12px sibling handle on a table header. Drag updates width; double-press restores the default.
pub fn column_resize_handle(s: &State, k: &Kit, table: ColumnTable, id: &'static str) -> El {
    let dragging = s.column_drag.is_some_and(|drag| drag.table == table && drag.id == id);
    let fill = if dragging { k.c.bg_accent } else { k.c.border_muted };
    let spec = table.spec(id);
    let (min, max, cur) = match spec {
        Some(spec) => (spec.min, spec.max, s.column_width(table, id)),
        None => (0.0, 0.0, 0.0),
    };
    row()
        .key(format!("column-resize-{}-{id}", table.file_id()))
        .w(SPLITTER_W)
        .h_full()
        .px(5.0)
        .hit()
        .cursor(Cursor::ResizeEw)
        .role("separator")
        .label(id)
        .help(format!("Drag to resize the {id} column. Double-click to restore the default width."))
        .range_value(f64::from(cur), f64::from(min), f64::from(max))
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| match d.phase {
            Phase::Down => s.begin_column_drag(table, id),
            Phase::Move => s.drag_column(d.dx, tx),
            Phase::Up => s.end_column_drag(d.cancelled()),
        })
        .on_double_press(move |s: &mut State| s.reset_column_width(table, id))
        .child(el().w(1.0).h_full().fill(fill))
}
