//! Sortable process table with 34px rows at the default font size.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Color, El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Kit, ScrollBar, ScrollBarStyle};
use telemetry::{
    FamilyHeader, GroupedRow, ProcessRow, ProcessView, SortColumn, capped_visible_grouped, capped_visible_rows, capped_visible_tree,
    family_key, format_bytes, format_pct, format_rate,
};

use crate::PageMenu;
use crate::State;
use crate::keymap::HotkeyAction;
use crate::settings_file::{ColumnTable, process_column_id};
use crate::ui::fonts::{UiFonts, chip, control_h, row_h, row_stride};
use crate::ui::splitter::column_resize_handle;

const RADIUS: f32 = 6.0;

fn proc_w(s: &State, col: SortColumn) -> f32 {
    process_column_id(col).map(|id| s.column_width(ColumnTable::Processes, id)).unwrap_or(0.0)
}

const CHIP_SCALES: [&str; 6] = ["cobalt", "mint", "lilac", "amber", "coral", "yuzu"];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum TableKey {
    Family(String),
    Process(u32),
}

struct ColumnSpec {
    key: &'static str,
    width: Option<f32>,
}

fn column_spec(col: SortColumn, s: &State) -> ColumnSpec {
    match col {
        SortColumn::Name => ColumnSpec { key: "sort-name", width: Some(proc_w(s, col)) },
        SortColumn::Pid => ColumnSpec { key: "sort-pid", width: Some(proc_w(s, col)) },
        SortColumn::Cpu => ColumnSpec { key: "sort-cpu", width: Some(proc_w(s, col)) },
        SortColumn::Ram => ColumnSpec { key: "sort-ram", width: Some(proc_w(s, col)) },
        SortColumn::Gpu => ColumnSpec { key: "sort-gpu", width: Some(proc_w(s, col)) },
        SortColumn::Network => ColumnSpec { key: "sort-network", width: Some(proc_w(s, col)) },
        SortColumn::Disk => ColumnSpec { key: "sort-disk", width: Some(proc_w(s, col)) },
        SortColumn::Cmd => ColumnSpec { key: "sort-cmd", width: None },
    }
}

fn visible_columns(s: &State) -> &[SortColumn] {
    s.process_columns.as_slice()
}

fn sort_header(k: &Kit, fonts: &UiFonts, row_h: f32, col: SortColumn, s: &State) -> El {
    let spec = column_spec(col, s);
    let label = col.label();
    let active = s.sort == col;
    let mark = if active {
        match s.sort_dir {
            telemetry::SortDir::Asc => " ↑",
            telemetry::SortDir::Desc => " ↓",
        }
    } else {
        ""
    };
    let title = format!("{label}{mark}");
    let mut press = row()
        .key(spec.key)
        .grow(1.0)
        .h(row_h)
        .px(8.0)
        .min_w(0.0)
        .center_y()
        .on_press(move |st: &mut State| st.set_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(fonts.label).color(if active { k.c.text_accent } else { k.c.text_muted }));
    match (spec.width, process_column_id(col)) {
        (Some(width), Some(id)) => row().w(width).h(row_h).child(press).child(column_resize_handle(s, k, ColumnTable::Processes, id)),
        (None, _) => {
            press = press.grow(1.0);
            press
        }
        (Some(width), None) => press.w(width),
    }
}

fn header_row(s: &State, k: &Kit, fonts: &UiFonts, row_h: f32) -> El {
    let mut headers = row().w_full().h(row_h).fill(k.c.layer_01).on_secondary_press(|s: &mut State, point, _tx| {
        s.open_page_menu(PageMenu::ProcessHeader, point);
    });
    for col in visible_columns(s) {
        headers = headers.child(sort_header(k, fonts, row_h, *col, s));
    }
    col().key("table-header").w_full().child(headers).child(el().w_full().h(1.0).fill(k.c.border_muted))
}

fn family_chip_color(k: &Kit, key: &str) -> Color {
    let mut hash = 2_166_136_261u32;
    for byte in key.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    rune_theme_opencode::scale(CHIP_SCALES[hash as usize % CHIP_SCALES.len()], k.dark, 8)
}

fn chip_letter(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase().to_string()).unwrap_or_else(|| "?".into())
}

fn letter_chip(k: &Kit, fonts: &UiFonts, chip: f32, name: &str, key: &str, strong: bool) -> El {
    let fill = family_chip_color(k, key);
    row()
        .w(chip)
        .h(chip)
        .radius(4.0)
        .center()
        .fill(if strong { fill } else { fill.alpha(0.72) })
        .child(text(chip_letter(name)).font(fonts.chip).color(k.c.text_inverse))
}

fn heat_cpu_gpu(k: &Kit, value: f32) -> Color {
    if value >= 50.0 {
        rune_theme_opencode::scale("coral", k.dark, 8)
    } else if value >= 25.0 {
        rune_theme_opencode::scale("ember", k.dark, 8)
    } else if value < 1.0 {
        k.c.text_muted
    } else {
        k.c.text_base
    }
}

fn heat_ram(k: &Kit, bytes: u64) -> Color {
    // A 512 MB process is ordinary on a 32 GB host. Warm starts at 1 GB, hot at 4 GB.
    const WARM: u64 = 1024 * 1024 * 1024;
    const HOT: u64 = 4 * 1024 * 1024 * 1024;
    if bytes >= HOT {
        rune_theme_opencode::scale("coral", k.dark, 8)
    } else if bytes >= WARM {
        rune_theme_opencode::scale("ember", k.dark, 8)
    } else if bytes == 0 {
        k.c.text_muted
    } else {
        k.c.text_base
    }
}

fn metric_cell(width: f32, value: String, color: Color, mono: TextStyle) -> El {
    row().w(width).h_full().px(8.0).center_y().child(text(value).font(mono).color(color))
}

#[allow(clippy::too_many_arguments)]
fn name_cell(k: &Kit, fonts: &UiFonts, chip: f32, s: &State, pid: u32, name: &str, family: &str, depth: u16, has_children: bool) -> El {
    let selected = s.selected_pid == Some(pid);
    let name_font = if selected { fonts.ui_semi } else { fonts.ui };
    let chip_el = letter_chip(k, fonts, chip, name, family, false);
    if s.process_view != ProcessView::Tree {
        let indent = if s.process_view == ProcessView::Grouped { 12.0 } else { 0.0 };
        return row()
            .w(proc_w(s, SortColumn::Name))
            .h_full()
            .px(8.0)
            .gap(6.0)
            .center_y()
            .child(el().w(indent))
            .child(chip_el)
            .child(text(name).font(name_font).color(k.c.text_base).truncate());
    }
    let indent = (depth.min(6) as f32) * 10.0;
    let expanded = !s.collapsed_pids.contains(&pid);
    let marker = if !has_children {
        el().w(14.0)
    } else {
        row()
            .key(format!("tree-toggle-{pid}"))
            .w(14.0)
            .h_full()
            .center_y()
            .on_press(move |st: &mut State| st.toggle_collapsed(pid))
            .help(if expanded { "Collapse child processes" } else { "Expand child processes" })
            .child(text(if expanded { "▾" } else { "▸" }).font(fonts.label).color(k.c.text_muted))
    };
    row()
        .w(proc_w(s, SortColumn::Name))
        .h_full()
        .px(8.0)
        .gap(4.0)
        .center_y()
        .child(el().w(indent))
        .child(marker)
        .child(chip_el)
        .child(text(name).font(name_font).color(k.c.text_base).truncate())
}

#[allow(clippy::too_many_arguments)]
fn process_column_cell(
    k: &Kit,
    fonts: &UiFonts,
    chip: f32,
    s: &State,
    process: &ProcessRow,
    family: &str,
    depth: u16,
    has_children: bool,
    col: SortColumn,
) -> El {
    match col {
        SortColumn::Name => name_cell(k, fonts, chip, s, process.pid, &process.name, family, depth, has_children),
        SortColumn::Pid => metric_cell(proc_w(s, SortColumn::Pid), format!("{}", process.pid), k.c.text_muted, fonts.mono),
        SortColumn::Cpu => metric_cell(proc_w(s, SortColumn::Cpu), format_pct(process.cpu), heat_cpu_gpu(k, process.cpu), fonts.mono),
        SortColumn::Ram => {
            metric_cell(proc_w(s, SortColumn::Ram), format_bytes(process.ram_bytes), heat_ram(k, process.ram_bytes), fonts.mono)
        }
        SortColumn::Gpu => metric_cell(proc_w(s, SortColumn::Gpu), format_pct(process.gpu), heat_cpu_gpu(k, process.gpu), fonts.mono),
        SortColumn::Network => metric_cell(proc_w(s, SortColumn::Network), format_rate(process.network_bps), k.c.text_muted, fonts.mono_sm),
        SortColumn::Disk => metric_cell(proc_w(s, SortColumn::Disk), format_rate(process.disk_bps), k.c.text_muted, fonts.mono_sm),
        SortColumn::Cmd => row()
            .grow(1.0)
            .h_full()
            .px(8.0)
            .center_y()
            .min_w(0.0)
            .clip_rounded(0.0)
            .child(text(process.cmd.clone()).font(fonts.mono_sm).color(k.c.text_muted).w_full().max_lines(1).truncate_fade()),
    }
}

#[allow(clippy::too_many_arguments)]
fn process_row(
    k: &Kit,
    fonts: &UiFonts,
    row_h: f32,
    chip: f32,
    s: &State,
    process: &ProcessRow,
    family: &str,
    depth: u16,
    has_children: bool,
) -> El {
    let pid = process.pid;
    let name = process.name.as_str();
    let selected = s.selected_pid == Some(pid);
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let tree = s.process_view == ProcessView::Tree;
    let mut row_el =
        col().key(format!("row-{pid}")).w_full().role(if tree { "treeitem" } else { "row" }).label(name).help(format!("{name}, PID {pid}"));
    if tree {
        row_el = row_el.level(u32::from(depth) + 1);
        if has_children {
            row_el = row_el.expanded(!s.collapsed_pids.contains(&pid));
        }
    }
    let mut cells = row()
        .w_full()
        .h(row_h)
        .fill(bg)
        .on_press(move |st: &mut State| {
            st.selected_pid = Some(pid);
            st.set_inspector_open(true);
        })
        .on_secondary_press(move |st: &mut State, point, _tx| {
            st.open_process_menu(pid, point);
        })
        .child(el().w(3.0).h_full().fill(if selected { k.c.bg_accent } else { k.c.bg_deep.alpha(0.0) }));
    for col in visible_columns(s) {
        cells = cells.child(process_column_cell(k, fonts, chip, s, process, family, depth, has_children, *col));
    }
    row_el.child(cells).child(el().w_full().h(1.0).fill(k.c.border_muted))
}

fn family_header_row(k: &Kit, fonts: &UiFonts, row_h: f32, chip: f32, s: &State, key: &str) -> El {
    let grouped =
        capped_visible_grouped(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir, &s.collapsed_families).0;
    let Some(header) = grouped.headers().iter().find(|header| header.key == key).cloned() else {
        return el();
    };
    let expanded = !s.collapsed_families.iter().any(|collapsed| collapsed == key);
    let family_key = key.to_string();
    let mut cells = row()
        .w_full()
        .h(row_h)
        .fill(k.c.layer_01)
        .on_secondary_press(move |s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::Family(family_key.clone()), point);
        })
        .child(el().w(3.0).h_full().fill(k.c.bg_deep.alpha(0.0)));
    for col in visible_columns(s) {
        cells = cells.child(family_column_cell(k, fonts, chip, s, &header, expanded, key.to_string(), *col));
    }
    col()
        .key(format!("family-{key}"))
        .w_full()
        .role("row")
        .label(format!("{} ×{} CPU {}", header.name, header.count, format_pct(header.cpu)))
        .help(format!("{} family, {} processes", header.name, header.count))
        .child(cells)
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
}

#[allow(clippy::too_many_arguments)]
fn family_column_cell(
    k: &Kit,
    fonts: &UiFonts,
    chip: f32,
    s: &State,
    header: &FamilyHeader,
    expanded: bool,
    toggle_key: String,
    col: SortColumn,
) -> El {
    match col {
        SortColumn::Name => row()
            .w(proc_w(s, SortColumn::Name))
            .h_full()
            .px(8.0)
            .gap(6.0)
            .center_y()
            .child(
                row()
                    .key(format!("family-toggle-{}", header.key))
                    .w(14.0)
                    .h_full()
                    .center_y()
                    .on_press(move |st: &mut State| st.toggle_collapsed_family(toggle_key.clone()))
                    .help(if expanded { "Collapse family" } else { "Expand family" })
                    .child(text(if expanded { "▾" } else { "▸" }).font(fonts.label).color(k.c.text_muted)),
            )
            .child(letter_chip(k, fonts, chip, &header.name, &header.key, true))
            .child(text(format!("{} ×{}", header.name, header.count)).font(fonts.ui_semi).color(k.c.text_base).truncate()),
        SortColumn::Pid => metric_cell(proc_w(s, SortColumn::Pid), String::new(), k.c.text_muted, fonts.mono),
        SortColumn::Cpu => metric_cell(proc_w(s, SortColumn::Cpu), format_pct(header.cpu), heat_cpu_gpu(k, header.cpu), fonts.mono),
        SortColumn::Ram => {
            metric_cell(proc_w(s, SortColumn::Ram), format_bytes(header.ram_bytes), heat_ram(k, header.ram_bytes), fonts.mono)
        }
        SortColumn::Gpu => metric_cell(proc_w(s, SortColumn::Gpu), format_pct(header.gpu), heat_cpu_gpu(k, header.gpu), fonts.mono),
        SortColumn::Network => metric_cell(proc_w(s, SortColumn::Network), format_rate(header.network_bps), k.c.text_muted, fonts.mono_sm),
        SortColumn::Disk => metric_cell(proc_w(s, SortColumn::Disk), format_rate(header.disk_bps), k.c.text_muted, fonts.mono_sm),
        SortColumn::Cmd => row().grow(1.0).h_full(),
    }
}

fn table_keys(s: &State) -> Vec<TableKey> {
    match s.process_view {
        ProcessView::List => capped_visible_rows(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir)
            .0
            .into_iter()
            .map(|p| TableKey::Process(p.pid))
            .collect(),
        ProcessView::Tree => {
            capped_visible_tree(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir, &s.collapsed_pids)
                .0
                .into_iter()
                .map(|row| TableKey::Process(row.process.pid))
                .collect()
        }
        ProcessView::Grouped => {
            capped_visible_grouped(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir, &s.collapsed_families)
                .0
                .rows()
                .into_iter()
                .map(|row| match row {
                    GroupedRow::Family(header) => TableKey::Family(header.key.clone()),
                    GroupedRow::Process(process) => TableKey::Process(process.pid),
                })
                .collect()
        }
    }
}

fn paint_counts(s: &State) -> (usize, usize, usize) {
    match s.process_view {
        ProcessView::List => {
            let (rows, total) = capped_visible_rows(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir);
            (rows.len(), rows.len(), total)
        }
        ProcessView::Tree => {
            let (rows, total) =
                capped_visible_tree(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir, &s.collapsed_pids);
            (rows.len(), rows.len(), total)
        }
        ProcessView::Grouped => {
            let (grouped, shown, total) = capped_visible_grouped(
                &s.sample.processes,
                &s.process_query.text,
                s.class_filter,
                s.sort,
                s.sort_dir,
                &s.collapsed_families,
            );
            (grouped.rows().len(), shown, total)
        }
    }
}

pub fn process_table(s: &State, k: &Kit) -> El {
    let fonts = UiFonts::for_state(s);
    let row_h = row_h(s.font_size);
    let row_stride = row_stride(s.font_size);
    let chip = chip(s.font_size);
    let keys = table_keys(s);
    let (paint_len, shown, total) = paint_counts(s);
    let order: Rc<Vec<TableKey>> = Rc::new(keys);
    let order_keys = Rc::clone(&order);
    let order_build = Rc::clone(&order);
    let kit = k.clone();
    let selected_key = s.selected_pid.map(|pid| format!("row-{pid}"));
    let tree_meta: Rc<Vec<(u16, bool)>> = Rc::new(match s.process_view {
        ProcessView::Tree => {
            capped_visible_tree(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir, &s.collapsed_pids)
                .0
                .into_iter()
                .map(|row| (row.depth, row.has_children))
                .collect()
        }
        ProcessView::List | ProcessView::Grouped => Vec::new(),
    });
    let tree_build = Rc::clone(&tree_meta);

    let body = if s.sample.processes.is_empty() {
        col().key("table-body").w_full().child(
            row().key("table-empty").w_full().h(48.0).px(12.0).center_y().child(text("No processes").font(fonts.ui).color(k.c.text_muted)),
        )
    } else if paint_len == 0 {
        col().key("table-body").w_full().child(
            row()
                .key("table-filter-empty")
                .w_full()
                .h(48.0)
                .px(12.0)
                .center_y()
                .child(text("No processes match this filter.").font(fonts.ui).color(k.c.text_muted)),
        )
    } else {
        // El::virtual_rows (same backend as rune-kit sortable::virtual_rows) mounts only the
        // scroll window inside the existing PROCESS_TABLE_CAP list.
        col()
            .key("table-body")
            .w_full()
            .growth(GrowthSpec::default())
            .reveal_selected(true)
            .virtual_selected_row(selected_key.as_deref())
            .virtual_rows(
                paint_len,
                row_stride,
                move |_s: &State, i| match order_keys.get(i) {
                    Some(TableKey::Family(key)) => Cow::Owned(format!("family-{key}")),
                    Some(TableKey::Process(pid)) => Cow::Owned(format!("row-{pid}")),
                    None => Cow::Borrowed("row-missing"),
                },
                move |s: &State, i| match order_build.get(i) {
                    Some(TableKey::Family(key)) => family_header_row(&kit, &fonts, row_h, chip, s, key),
                    Some(TableKey::Process(pid)) => {
                        let Some(p) = s.sample.process(*pid) else {
                            return el();
                        };
                        let (depth, has_children) = tree_build.get(i).copied().unwrap_or((0, false));
                        process_row(&kit, &fonts, row_h, chip, s, p, &family_key(p), depth, has_children)
                    }
                    None => el(),
                },
            )
            .virtual_rows_version((order.as_slice(), s.column_widths.process_bits()))
            .virtual_overscan(0.5, 0.25)
    };

    let grouped = s.process_view == ProcessView::Grouped;
    let tree = s.process_view == ProcessView::Tree;
    let mut table = col()
        .key("process-table")
        .role(if tree || grouped { "tree" } else { "table" })
        .label("Processes")
        .help("Sortable process list; use arrow keys to move the selection, a letter key to jump by name, or right-click a row for actions")
        .help_keys({
            let mut keys = s.keymap.keycaps(HotkeyAction::SelectPrev);
            keys.extend(s.keymap.keycaps(HotkeyAction::SelectNext));
            keys
        })
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(header_row(s, k, &fonts, row_h))
        .child(
            col()
                .key("table-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .min_w(0.0)
                .scroll(ScrollSpec::default())
                .child(body)
                .scroll_bar_styled(ScrollBarStyle::from_kit(k).always_visible()),
        );

    if total > shown {
        let footer = if grouped {
            format!(
                "Showing {shown} of {total} in {} families",
                table_keys(s).iter().filter(|key| matches!(key, TableKey::Family(_))).count()
            )
        } else {
            format!("Showing {shown} of {total}")
        };
        table = table.child(el().w_full().h(1.0).fill(k.c.border_muted)).child(
            row()
                .key("table-cap-footer")
                .w_full()
                .h(control_h(s.font_size, 28.0))
                .px(12.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(text(footer).font(fonts.label).color(k.c.text_muted)),
        );
    }

    table
}
