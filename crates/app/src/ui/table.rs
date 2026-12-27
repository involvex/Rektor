//! Sortable process table with 34px rows.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::Kit;
use telemetry::{ProcessView, SortColumn, capped_visible_rows, capped_visible_tree, format_bytes, format_pct, format_rate};

use crate::State;
use crate::keymap::HotkeyAction;

const ROW_H: f32 = 34.0;
/// Fixed row + 1px hairline. Virtual rows use this as the height estimate.
const ROW_STRIDE: f32 = ROW_H + 1.0;
const RADIUS: f32 = 6.0;
const COL_PID: f32 = 72.0;
const COL_CPU: f32 = 64.0;
const COL_RAM: f32 = 80.0;
const COL_GPU: f32 = 64.0;
const COL_NET: f32 = 88.0;
const COL_DISK: f32 = 88.0;
const COL_NAME: f32 = 140.0;

const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_UI: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).mono().features("'tnum' 1");
const FONT_MONO_SM: TextStyle = TextStyle::new(11.0, 400.0).lh(15.0).mono().features("'tnum' 1");

fn sort_header(k: &Kit, label: &str, key: &str, col: SortColumn, s: &State, width: f32) -> El {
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
        .h(ROW_H)
        .px(8.0)
        .center_y()
        .on_press(move |st: &mut State| st.set_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(FONT_LABEL).color(if active { k.c.text_accent } else { k.c.text_muted }))
}

fn header_row(s: &State, k: &Kit) -> El {
    col()
        .key("table-header")
        .w_full()
        .child(
            row()
                .w_full()
                .h(ROW_H)
                .fill(k.c.bg_deep)
                .child(sort_header(k, "Process", "sort-name", SortColumn::Name, s, COL_NAME))
                .child(sort_header(k, "PID", "sort-pid", SortColumn::Pid, s, COL_PID))
                .child(sort_header(k, "CPU", "sort-cpu", SortColumn::Cpu, s, COL_CPU))
                .child(sort_header(k, "RAM", "sort-ram", SortColumn::Ram, s, COL_RAM))
                .child(sort_header(k, "GPU", "sort-gpu", SortColumn::Gpu, s, COL_GPU))
                .child(sort_header(k, "Network", "sort-network", SortColumn::Network, s, COL_NET))
                .child(sort_header(k, "Disk", "sort-disk", SortColumn::Disk, s, COL_DISK))
                .child(
                    row()
                        .key("sort-cmd")
                        .grow(1.0)
                        .h(ROW_H)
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
                            .font(FONT_LABEL)
                            .color(if s.sort == SortColumn::Cmd { k.c.text_accent } else { k.c.text_muted }),
                        ),
                ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
}

fn name_cell(k: &Kit, s: &State, pid: u32, name: &str, depth: u16, has_children: bool) -> El {
    if s.process_view != ProcessView::Tree {
        return row().w(COL_NAME).h_full().px(8.0).center_y().child(text(name).font(FONT_UI).color(k.c.text_base).truncate());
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
            .child(text(if expanded { "▾" } else { "▸" }).font(FONT_LABEL).color(k.c.text_muted))
    };
    row()
        .w(COL_NAME)
        .h_full()
        .px(8.0)
        .gap(2.0)
        .center_y()
        .child(el().w(indent))
        .child(marker)
        .child(text(name).font(FONT_UI).color(k.c.text_base).truncate())
}

#[allow(clippy::too_many_arguments)]
fn process_row(
    k: &Kit,
    s: &State,
    pid: u32,
    name: &str,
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
                .h(ROW_H)
                .fill(bg)
                .on_press(move |st: &mut State| {
                    st.selected_pid = Some(pid);
                    st.inspector_open = true;
                })
                .child(name_cell(k, s, pid, name, depth, has_children))
                .child(row().w(COL_PID).h_full().px(8.0).center_y().child(text(format!("{pid}")).font(FONT_MONO).color(k.c.text_muted)))
                .child(row().w(COL_CPU).h_full().px(8.0).center_y().child(text(format_pct(cpu)).font(FONT_MONO).color(k.c.text_base)))
                .child(row().w(COL_RAM).h_full().px(8.0).center_y().child(text(format_bytes(ram)).font(FONT_MONO).color(k.c.text_base)))
                .child(row().w(COL_GPU).h_full().px(8.0).center_y().child(text(format_pct(gpu)).font(FONT_MONO).color(k.c.text_base)))
                .child(row().w(COL_NET).h_full().px(8.0).center_y().child(text(format_rate(net)).font(FONT_MONO_SM).color(k.c.text_muted)))
                .child(
                    row().w(COL_DISK).h_full().px(8.0).center_y().child(text(format_rate(disk)).font(FONT_MONO_SM).color(k.c.text_muted)),
                )
                .child(
                    row()
                        .grow(1.0)
                        .h_full()
                        .px(8.0)
                        .center_y()
                        .min_w(0.0)
                        .clip_rounded(0.0)
                        .child(text(cmd).font(FONT_MONO_SM).color(k.c.text_muted).w_full().max_lines(1).truncate_fade()),
                ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
}

pub fn process_table(s: &State, k: &Kit) -> El {
    let (rows, total) = match s.process_view {
        ProcessView::List => {
            let (flat, total) = capped_visible_rows(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir);
            let rows = flat.into_iter().map(|p| (p, 0u16, false)).collect::<Vec<_>>();
            (rows, total)
        }
        ProcessView::Tree => {
            let (tree, total) =
                capped_visible_tree(&s.sample.processes, &s.process_query.text, s.class_filter, s.sort, s.sort_dir, &s.collapsed_pids);
            let rows = tree.into_iter().map(|row| (row.process, row.depth, row.has_children)).collect::<Vec<_>>();
            (rows, total)
        }
    };
    let shown = rows.len();
    // Paint order for virtual key/build (handlers capture pid, never index).
    let order: Rc<Vec<(u32, u16, bool)>> = Rc::new(rows.iter().map(|(p, depth, has_children)| (p.pid, *depth, *has_children)).collect());
    let order_keys = Rc::clone(&order);
    let order_build = Rc::clone(&order);
    let kit = k.clone();
    let selected_key = s.selected_pid.map(|pid| format!("row-{pid}"));

    let body = if s.sample.processes.is_empty() {
        col().key("table-body").w_full().child(
            row().key("table-empty").w_full().h(48.0).px(12.0).center_y().child(text("No processes").font(FONT_UI).color(k.c.text_muted)),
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
                shown,
                ROW_STRIDE,
                move |_s: &State, i| {
                    let pid = order_keys.get(i).map(|(pid, _, _)| *pid).unwrap_or(0);
                    Cow::Owned(format!("row-{pid}"))
                },
                move |s: &State, i| {
                    let Some(&(pid, depth, has_children)) = order_build.get(i) else {
                        return el();
                    };
                    let Some(p) = s.sample.process(pid) else {
                        return el();
                    };
                    process_row(&kit, s, p.pid, &p.name, p.cpu, p.ram_bytes, p.gpu, p.network_bps, p.disk_bps, &p.cmd, depth, has_children)
                },
            )
            .virtual_rows_version(order.as_slice())
            .virtual_overscan(0.5, 0.25)
    };

    let mut table = col()
        .key("process-table")
        .role(if s.process_view == ProcessView::Tree { "tree" } else { "table" })
        .label("Processes")
        .help("Sortable process list; use arrow keys to move the selection")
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
        .child(header_row(s, k))
        .child(col().key("table-scroll").w_full().grow(1.0).min_h(0.0).min_w(0.0).scroll(ScrollSpec::default()).child(body));

    if total > shown {
        table = table.child(el().w_full().h(1.0).fill(k.c.border_muted)).child(
            row()
                .key("table-cap-footer")
                .w_full()
                .h(28.0)
                .px(12.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(text(format!("Showing {shown} of {total}")).font(FONT_LABEL).color(k.c.text_muted)),
        );
    }

    table
}
