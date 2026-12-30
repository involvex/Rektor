//! Sortable process table with 34px rows at the default font size.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Color, El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Kit, ScrollBar, ScrollBarStyle};
use telemetry::{
    GroupedRow, ProcessView, SortColumn, capped_visible_grouped, capped_visible_rows, capped_visible_tree, family_key, format_bytes,
    format_pct, format_rate,
};

use crate::State;
use crate::keymap::HotkeyAction;
use crate::ui::fonts::{UiFonts, chip, control_h, row_h, row_stride};

const RADIUS: f32 = 6.0;
const COL_PID: f32 = 72.0;
const COL_CPU: f32 = 64.0;
const COL_RAM: f32 = 80.0;
const COL_GPU: f32 = 64.0;
const COL_NET: f32 = 88.0;
const COL_DISK: f32 = 88.0;
const COL_NAME: f32 = 176.0;

const CHIP_SCALES: [&str; 6] = ["cobalt", "mint", "lilac", "amber", "coral", "yuzu"];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum TableKey {
    Family(String),
    Process(u32),
}

#[allow(clippy::too_many_arguments)]
fn sort_header(k: &Kit, fonts: &UiFonts, row_h: f32, label: &str, key: &str, col: SortColumn, s: &State, width: f32) -> El {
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
    row()
        .key(key)
        .w(width)
        .h(row_h)
        .px(8.0)
        .center_y()
        .on_press(move |st: &mut State| st.set_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(fonts.label).color(if active { k.c.text_accent } else { k.c.text_muted }))
}

fn header_row(s: &State, k: &Kit, fonts: &UiFonts, row_h: f32) -> El {
    col()
        .key("table-header")
        .w_full()
        .child(
            row()
                .w_full()
                .h(row_h)
                .fill(k.c.bg_deep)
                .child(sort_header(k, fonts, row_h, "Process", "sort-name", SortColumn::Name, s, COL_NAME))
                .child(sort_header(k, fonts, row_h, "PID", "sort-pid", SortColumn::Pid, s, COL_PID))
                .child(sort_header(k, fonts, row_h, "CPU", "sort-cpu", SortColumn::Cpu, s, COL_CPU))
                .child(sort_header(k, fonts, row_h, "RAM", "sort-ram", SortColumn::Ram, s, COL_RAM))
                .child(sort_header(k, fonts, row_h, "GPU", "sort-gpu", SortColumn::Gpu, s, COL_GPU))
                .child(sort_header(k, fonts, row_h, "Network", "sort-network", SortColumn::Network, s, COL_NET))
                .child(sort_header(k, fonts, row_h, "Disk", "sort-disk", SortColumn::Disk, s, COL_DISK))
                .child(
                    row()
                        .key("sort-cmd")
                        .grow(1.0)
                        .h(row_h)
                        .px(8.0)
                        .center_y()
                        .min_w(0.0)
                        .on_press(|st: &mut State| st.set_sort(SortColumn::Cmd))
                        .role("columnheader")
                        .help("Sort by Command")
                        .child(
                            text(if s.sort == SortColumn::Cmd {
                                match s.sort_dir {
                                    telemetry::SortDir::Asc => "Command ↑",
                                    telemetry::SortDir::Desc => "Command ↓",
                                }
                            } else {
                                "Command"
                            })
                            .font(fonts.label)
                            .color(if s.sort == SortColumn::Cmd { k.c.text_accent } else { k.c.text_muted }),
                        ),
                ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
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
    const WARM: u64 = 512 * 1024 * 1024;
    const HOT: u64 = 2 * 1024 * 1024 * 1024;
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
            .w(COL_NAME)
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
        .w(COL_NAME)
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
fn process_row(
    k: &Kit,
    fonts: &UiFonts,
    row_h: f32,
    chip: f32,
    s: &State,
    pid: u32,
    name: &str,
    family: &str,
    cpu: f32,
    ram: u64,
    gpu: f32,
    net: u64,
    disk: u64,
    cmd: &str,
    depth: u16,
    has_children: bool,
) -> El {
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
    row_el
        .child(
            row()
                .w_full()
                .h(row_h)
                .fill(bg)
                .on_press(move |st: &mut State| {
                    st.selected_pid = Some(pid);
                    st.inspector_open = true;
                })
                .on_secondary_press(move |st: &mut State, point, _tx| {
                    st.open_process_menu(pid, point);
                })
                .child(el().w(3.0).h_full().fill(if selected { k.c.bg_accent } else { k.c.bg_deep.alpha(0.0) }))
                .child(name_cell(k, fonts, chip, s, pid, name, family, depth, has_children))
                .child(metric_cell(COL_PID, format!("{pid}"), k.c.text_muted, fonts.mono))
                .child(metric_cell(COL_CPU, format_pct(cpu), heat_cpu_gpu(k, cpu), fonts.mono))
                .child(metric_cell(COL_RAM, format_bytes(ram), heat_ram(k, ram), fonts.mono))
                .child(metric_cell(COL_GPU, format_pct(gpu), heat_cpu_gpu(k, gpu), fonts.mono))
                .child(metric_cell(COL_NET, format_rate(net), k.c.text_muted, fonts.mono_sm))
                .child(metric_cell(COL_DISK, format_rate(disk), k.c.text_muted, fonts.mono_sm))
                .child(
                    row()
                        .grow(1.0)
                        .h_full()
                        .px(8.0)
                        .center_y()
                        .min_w(0.0)
                        .clip_rounded(0.0)
                        .child(text(cmd).font(fonts.mono_sm).color(k.c.text_muted).w_full().max_lines(1).truncate_fade()),
                ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
}

fn family_header_row(k: &Kit, fonts: &UiFonts, row_h: f32, chip: f32, s: &State, key: &str) -> El {
    let grouped =
        capped_visible_grouped(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir, &s.collapsed_families).0;
    let Some(header) = grouped.headers().iter().find(|header| header.key == key).cloned() else {
        return el();
    };
    let expanded = !s.collapsed_families.iter().any(|collapsed| collapsed == key);
    let toggle_key = key.to_string();
    col()
        .key(format!("family-{key}"))
        .w_full()
        .role("row")
        .label(format!("{} ×{} CPU {}", header.name, header.count, format_pct(header.cpu)))
        .help(format!("{} family, {} processes", header.name, header.count))
        .child(
            row()
                .w_full()
                .h(row_h)
                .fill(k.c.layer_01)
                .child(el().w(3.0).h_full().fill(k.c.bg_deep.alpha(0.0)))
                .child(
                    row()
                        .w(COL_NAME)
                        .h_full()
                        .px(8.0)
                        .gap(6.0)
                        .center_y()
                        .child(
                            row()
                                .key(format!("family-toggle-{key}"))
                                .w(14.0)
                                .h_full()
                                .center_y()
                                .on_press(move |st: &mut State| st.toggle_collapsed_family(toggle_key.clone()))
                                .help(if expanded { "Collapse family" } else { "Expand family" })
                                .child(text(if expanded { "▾" } else { "▸" }).font(fonts.label).color(k.c.text_muted)),
                        )
                        .child(letter_chip(k, fonts, chip, &header.name, &header.key, true))
                        .child(text(format!("{} ×{}", header.name, header.count)).font(fonts.ui_semi).color(k.c.text_base).truncate()),
                )
                .child(metric_cell(COL_PID, String::new(), k.c.text_muted, fonts.mono))
                .child(metric_cell(COL_CPU, format_pct(header.cpu), heat_cpu_gpu(k, header.cpu), fonts.mono))
                .child(metric_cell(COL_RAM, format_bytes(header.ram_bytes), heat_ram(k, header.ram_bytes), fonts.mono))
                .child(metric_cell(COL_GPU, format_pct(header.gpu), heat_cpu_gpu(k, header.gpu), fonts.mono))
                .child(metric_cell(COL_NET, format_rate(header.network_bps), k.c.text_muted, fonts.mono_sm))
                .child(metric_cell(COL_DISK, format_rate(header.disk_bps), k.c.text_muted, fonts.mono_sm))
                .child(row().grow(1.0).h_full()),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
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
                        process_row(
                            &kit,
                            &fonts,
                            row_h,
                            chip,
                            s,
                            p.pid,
                            &p.name,
                            &family_key(p),
                            p.cpu,
                            p.ram_bytes,
                            p.gpu,
                            p.network_bps,
                            p.disk_bps,
                            &p.cmd,
                            depth,
                            has_children,
                        )
                    }
                    None => el(),
                },
            )
            .virtual_rows_version(order.as_slice())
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
