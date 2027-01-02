//! Network workspace: interface cards, throughput chart, top talkers, sockets.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use rune::{Color, El, GrowthSpec, ScrollSpec, col, el, row, text};
use rune_kit::{Kit, ScrollBar, ScrollBarStyle};
use telemetry::{HISTORY_LEN, NetIface, SocketRow, SocketSortColumn, capped_visible_sockets, format_bytes, format_rate, history_ago_label};

use crate::PageMenu;
use crate::State;
use crate::settings_file::{ColumnTable, PanelId};
use crate::ui::context_menu::{SOCKET_ROW_MENU, table_with_menu};
use crate::ui::fonts::{UiFonts, control_h, row_h, row_stride};
use crate::ui::panel_splitter;
use crate::ui::provenance::provenance_footer;
use crate::ui::splitter::column_resize_handle;

const RADIUS: f32 = 6.0;

fn history_bars(history: &[f32; HISTORY_LEN], fill: Color, track: Color, height: f32) -> El {
    let max = history.iter().cloned().fold(0.01_f32, f32::max);
    let mut bars = row().key("net-chart-bars").w_full().h(height).gap(3.0).center_y();
    for (i, v) in history.iter().enumerate() {
        let h = ((*v / max) * (height - 4.0)).clamp(2.0, height - 4.0);
        bars = bars.child(el().key(format!("nbar-{i}")).grow(1.0).h(h).radius(1.0).fill(if *v > 0.0 { fill } else { track }));
    }
    bars
}

fn iface_card(k: &Kit, fonts: &UiFonts, iface: &NetIface, selected: bool, accent: Color) -> El {
    let name = iface.name.clone();
    let border = if selected { k.c.bg_accent } else { k.c.border_muted };
    let title_color = if selected { k.c.bg_accent } else { k.c.text_muted };
    let ip = iface.ips.first().cloned().unwrap_or_else(|| "no address".into());
    col()
        .key(format!("iface-{}", iface.name))
        .grow(1.0)
        .min_w(0.0)
        .padding(12.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, border)
        .on_press(move |s: &mut State| s.selected_iface = Some(name.clone()))
        .on_secondary_press({
            let iface = iface.name.clone();
            move |s: &mut State, point, _tx| {
                s.selected_iface = Some(iface.clone());
                s.open_page_menu(PageMenu::NetIface(iface.clone()), point);
            }
        })
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text(iface.name.clone()).font(fonts.ui_semi).color(title_color))
                .child(el().grow(1.0))
                .child(text(format_rate(iface.total_bps())).font(fonts.kpi).color(if selected { accent } else { k.c.text_base })),
        )
        .child(
            text(format!("↓ {}  ↑ {}", format_rate(iface.received_bps), format_rate(iface.transmitted_bps)))
                .font(fonts.mono_sm)
                .color(k.c.text_muted),
        )
        .child(text(ip).font(fonts.mono_sm).color(k.c.text_muted))
}

fn detail_row(k: &Kit, fonts: &UiFonts, row_h: f32, label: &str, value: String, accent: bool) -> El {
    row()
        .w_full()
        .h(row_h)
        .center_y()
        .child(text(label).font(fonts.label).color(k.c.text_muted))
        .child(el().grow(1.0))
        .child(text(value).font(fonts.mono).color(if accent { k.c.bg_accent } else { k.c.text_base }))
}

fn talker_row(k: &Kit, fonts: &UiFonts, row_h: f32, name: &str, pid: u32, rate: u64, selected: bool) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let name_font = if selected { fonts.ui_semi } else { fonts.ui };
    col()
        .key(format!("talker-{pid}"))
        .w_full()
        .role("row")
        .label(name.to_string())
        .help(format!("{name}, PID {pid}, {} — open in Processes", format_rate(rate)))
        .child(
            row()
                .w_full()
                .h(row_h)
                .fill(bg)
                .on_press(move |s: &mut State| {
                    s.selected_pid = Some(pid);
                    s.set_section(crate::SECTION_PROCESSES);
                    s.set_inspector_open(true);
                })
                .on_secondary_press(move |s: &mut State, point, _tx| {
                    s.open_process_menu(pid, point);
                })
                .child(el().w(3.0).h_full().fill(if selected { k.c.bg_accent } else { k.c.bg_deep.alpha(0.0) }))
                .child(
                    row()
                        .grow(1.0)
                        .h_full()
                        .px(10.0)
                        .gap(8.0)
                        .center_y()
                        .child(row().w(140.0).child(text(name.to_string()).font(name_font).color(k.c.text_base).truncate()))
                        .child(row().w(72.0).child(text(format!("{pid}")).font(fonts.mono).color(k.c.text_muted)))
                        .child(el().grow(1.0))
                        .child(text(format_rate(rate)).font(fonts.mono).color(k.c.text_base)),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn sort_header(k: &Kit, fonts: &UiFonts, row_h: f32, label: &str, key: &str, col: SocketSortColumn, s: &State, id: &'static str) -> El {
    let active = s.socket_sort == col;
    let mark = if active {
        match s.socket_sort_dir {
            telemetry::SortDir::Asc => " ↑",
            telemetry::SortDir::Desc => " ↓",
        }
    } else {
        ""
    };
    let title = format!("{label}{mark}");
    let width = s.column_width(ColumnTable::Sockets, id);
    row()
        .w(width)
        .h(row_h)
        .child(
            row()
                .key(key)
                .grow(1.0)
                .h(row_h)
                .min_w(0.0)
                .center_y()
                .on_press(move |st: &mut State| st.set_socket_sort(col))
                .role("columnheader")
                .help(format!("Sort by {label}"))
                .child(text(title).font(fonts.label).color(if active { k.c.text_accent } else { k.c.text_muted })),
        )
        .child(column_resize_handle(s, k, ColumnTable::Sockets, id))
}

fn sort_header_grow(k: &Kit, fonts: &UiFonts, row_h: f32, label: &str, key: &str, col: SocketSortColumn, s: &State) -> El {
    let active = s.socket_sort == col;
    let title = if active {
        match s.socket_sort_dir {
            telemetry::SortDir::Asc => format!("{label} ↑"),
            telemetry::SortDir::Desc => format!("{label} ↓"),
        }
    } else {
        label.to_string()
    };
    row()
        .key(key)
        .grow(1.0)
        .h(row_h)
        .min_w(0.0)
        .center_y()
        .on_press(move |st: &mut State| st.set_socket_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(fonts.label).color(if active { k.c.text_accent } else { k.c.text_muted }))
}

/// Identity shared by every socket on the same protocol and endpoints.
/// UDP listeners (mDNS 5353, WS-Discovery 3702) often open two sockets there.
fn socket_identity(sock: &SocketRow) -> String {
    crate::ui::socket_identity(sock)
}

fn socket_row_key(identity: &str, duplicate: u32) -> String {
    if duplicate == 0 { format!("socket-{identity}") } else { format!("socket-{identity}#{duplicate}") }
}

fn socket_row(k: &Kit, fonts: &UiFonts, row_h: f32, s: &State, sock: &SocketRow, selected: bool, key: String) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let pid = sock.pid;
    let name = if sock.process_name.is_empty() { "—".to_string() } else { sock.process_name.clone() };
    let name_font = if selected { fonts.ui_semi } else { fonts.ui };
    col()
        .key(key)
        .w_full()
        .role("row")
        .label(name.clone())
        .help(format!("{name}, {pid}, {}", sock.local_addr))
        .child(
            row()
                .w_full()
                .h(row_h)
                .fill(bg)
                .on_press(move |s: &mut State| {
                    if pid != 0 {
                        s.selected_pid = Some(pid);
                    }
                })
                .on_secondary_press({
                    let identity = socket_identity(sock);
                    move |s: &mut State, point, _tx| {
                        s.open_socket_menu(identity.clone(), point);
                    }
                })
                .child(el().w(3.0).h_full().fill(if selected { k.c.bg_accent } else { k.c.bg_deep.alpha(0.0) }))
                .child(
                    row()
                        .grow(1.0)
                        .h_full()
                        .px(10.0)
                        .gap(8.0)
                        .center_y()
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Sockets, "process"))
                                .child(text(name).font(name_font).color(k.c.text_base).truncate()),
                        )
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Sockets, "pid"))
                                .child(text(if pid == 0 { "—".into() } else { format!("{pid}") }).font(fonts.mono).color(k.c.text_muted)),
                        )
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Sockets, "protocol"))
                                .child(text(sock.protocol).font(fonts.mono_sm).color(k.c.text_muted)),
                        )
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Sockets, "local"))
                                .child(text(sock.local_addr.clone()).font(fonts.mono_sm).color(k.c.text_base).truncate()),
                        )
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Sockets, "remote"))
                                .child(text(sock.remote_addr.clone()).font(fonts.mono_sm).color(k.c.text_base).truncate()),
                        )
                        .child(
                            el().grow(1.0).min_w(0.0).child(text(sock.state.clone()).font(fonts.mono_sm).color(k.c.text_muted).truncate()),
                        ),
                ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
}

pub fn network_workspace(s: &State, k: &Kit) -> El {
    let sample = &s.sample;
    let fonts = UiFonts::for_state(s);
    let row_h = row_h(s.font_size);
    let row_stride = row_stride(s.font_size);
    let detail_h = control_h(s.font_size, 28.0);
    let mint = rune_theme_opencode::scale("mint", k.dark, 8);

    let selected_name = s.selected_iface.clone().or_else(|| sample.interfaces.first().map(|i| i.name.clone()));
    let selected = selected_name.as_deref().and_then(|n| sample.iface(n)).or_else(|| sample.interfaces.first());

    let mut cards = row().key("iface-cards").w_full().gap(10.0);
    if sample.interfaces.is_empty() {
        cards = cards.child(
            col()
                .key("iface-empty")
                .grow(1.0)
                .padding(12.0)
                .radius(RADIUS)
                .fill(k.c.bg_deep)
                .border(1.0, k.c.border_muted)
                .child(text("No interfaces").font(fonts.ui_semi).color(k.c.text_base))
                .child(text("sysinfo returned an empty network list.").font(fonts.ui).color(k.c.text_muted)),
        );
    } else {
        for iface in sample.interfaces.iter().take(4) {
            let is_sel = selected_name.as_deref() == Some(iface.name.as_str());
            cards = cards.child(iface_card(k, &fonts, iface, is_sel, mint));
        }
    }

    let subtitle = selected
        .map(|i| {
            let ip = i.ips.first().map(String::as_str).unwrap_or("—");
            format!("{} · rx {} · tx {}", ip, format_bytes(i.total_received), format_bytes(i.total_transmitted))
        })
        .unwrap_or_else(|| sample.hostname.clone());

    let chart = col()
        .key("net-chart")
        .grow(1.0)
        .min_w(0.0)
        .padding(14.0)
        .gap(10.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::NetChart, point);
        })
        .child(text("Host throughput").font(fonts.title).color(k.c.text_base))
        .child(text(subtitle).font(fonts.mono_sm).color(k.c.text_muted))
        .child(
            row().w_full().gap(12.0).child(
                row().gap(6.0).center_y().child(el().size(8.0, 8.0).radius(4.0).fill(mint)).child(
                    text(format!(
                        "Host throughput · ↓ {}  ↑ {}",
                        format_rate(selected.map(|i| i.received_bps).unwrap_or(sample.network_down_bps)),
                        format_rate(selected.map(|i| i.transmitted_bps).unwrap_or(sample.network_up_bps))
                    ))
                    .font(fonts.mono_sm)
                    .color(k.c.text_muted),
                ),
            ),
        )
        .child(
            col()
                .w_full()
                .padding(10.0)
                .gap(8.0)
                .radius(4.0)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(history_bars(&sample.network_history, mint, k.c.border_muted, 88.0))
                .child(
                    row()
                        .w_full()
                        .child(text(history_ago_label(s.sample_secs)).font(fonts.mono_sm).color(k.c.text_muted))
                        .child(el().grow(1.0))
                        .child(text("Now").font(fonts.mono_sm).color(k.c.text_muted)),
                ),
        );

    let summary = col()
        .key("net-summary")
        .w(s.panel_width(PanelId::NetSummary))
        .padding(14.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::NetSummary, point);
        })
        .child(
            row()
                .w_full()
                .child(text("Link summary").font(fonts.ui_semi).color(k.c.text_base))
                .child(el().grow(1.0))
                .child(text(format!("{} ifaces", sample.interfaces.len())).font(fonts.mono_sm).color(mint)),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(detail_row(k, &fonts, detail_h, "Host down", format_rate(sample.network_down_bps), true))
        .child(detail_row(k, &fonts, detail_h, "Host up", format_rate(sample.network_up_bps), false))
        .child(detail_row(
            k,
            &fonts,
            detail_h,
            "Selected rx total",
            selected.map(|i| format_bytes(i.total_received)).unwrap_or_else(|| "—".into()),
            false,
        ))
        .child(detail_row(
            k,
            &fonts,
            detail_h,
            "Selected tx total",
            selected.map(|i| format_bytes(i.total_transmitted)).unwrap_or_else(|| "—".into()),
            false,
        ))
        .child(detail_row(k, &fonts, detail_h, "Hostname", sample.hostname.clone(), false));

    let mut talkers: Vec<_> = sample.processes.iter().filter(|p| p.network_bps > 0).collect();
    talkers.sort_by_key(|a| std::cmp::Reverse(a.network_bps));
    talkers.truncate(12);

    let mut talker_list = col().key("talker-list").w_full();
    if talkers.is_empty() {
        talker_list = talker_list.child(
            row()
                .key("talker-empty")
                .w_full()
                .h(48.0)
                .px(12.0)
                .center_y()
                .child(text("No network activity this sample.").font(fonts.ui).color(k.c.text_muted)),
        );
    } else {
        for p in talkers {
            talker_list = talker_list.child(talker_row(k, &fonts, row_h, &p.name, p.pid, p.network_bps, s.selected_pid == Some(p.pid)));
        }
    }

    let talkers_panel = col()
        .key("net-talkers")
        .w_full()
        .h(140.0)
        .min_w(0.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(
            row()
                .key("talker-header")
                .w_full()
                .h(row_h)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(el().w(3.0))
                .child(row().w(140.0).child(text("Process").font(fonts.label).color(k.c.text_muted)))
                .child(row().w(72.0).child(text("PID").font(fonts.label).color(k.c.text_muted)))
                .child(el().grow(1.0))
                .child(text("Network").font(fonts.label).color(k.c.text_muted)),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(col().key("talker-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(talker_list))
        .child(provenance_footer(
            k,
            &fonts,
            sample.process_network_provenance,
            sample.process_network_provenance.network_detail(),
            "net-provenance",
        ));

    let (sockets, total) = capped_visible_sockets(&sample.sockets, &s.socket_query.text, s.socket_sort, s.socket_sort_dir);
    let shown = sockets.len();
    let keyed: Rc<Vec<(String, SocketRow)>> = {
        let mut seen: HashMap<String, u32> = HashMap::new();
        Rc::new(
            sockets
                .into_iter()
                .map(|sock| {
                    let identity = socket_identity(sock);
                    let duplicate = seen.entry(identity.clone()).or_insert(0);
                    let key = socket_row_key(&identity, *duplicate);
                    *duplicate += 1;
                    (key, sock.clone())
                })
                .collect(),
        )
    };
    let key_at = Rc::clone(&keyed);
    let row_at = Rc::clone(&keyed);
    let kit = k.clone();
    let selected_key = s.selected_pid.and_then(|pid| keyed.iter().find(|(_, sock)| sock.pid == pid).map(|(key, _)| key.clone()));

    let socket_body = if shown == 0 {
        let empty =
            if sample.sockets.is_empty() { "No sockets (collection unavailable or empty)." } else { "No sockets match this filter." };
        col()
            .key("socket-list")
            .w_full()
            .child(row().key("socket-empty").w_full().h(48.0).px(12.0).center_y().child(text(empty).font(fonts.ui).color(k.c.text_muted)))
    } else {
        // El::virtual_rows (same backend as the Processes table) mounts only the scroll window
        // inside the SOCKET_TABLE_CAP list. Keys stay unique when two UDP sockets share a pid.
        col()
            .key("socket-list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .growth(GrowthSpec::default())
            .reveal_selected(true)
            .virtual_selected_row(selected_key.as_deref())
            .virtual_rows(
                shown,
                row_stride,
                move |_s: &State, i| Cow::Owned(key_at.get(i).map(|(key, _)| key.clone()).unwrap_or_else(|| format!("socket-missing-{i}"))),
                move |s: &State, i| {
                    let Some((key, sock)) = row_at.get(i) else {
                        return el();
                    };
                    socket_row(&kit, &fonts, row_h, s, sock, s.selected_pid == Some(sock.pid), key.clone())
                },
            )
            .virtual_rows_version((keyed.as_slice(), s.column_widths.socket_bits()))
            .virtual_overscan(0.5, 0.25)
    };

    let mut sockets_panel = col()
        .key("net-sockets")
        .role("table")
        .label("Sockets")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(160.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child({
            let mut header = row()
                .w_full()
                .h(row_h)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(el().w(3.0))
                .child(sort_header(k, &fonts, row_h, "Process", "socket-sort-process", SocketSortColumn::Process, s, "process"))
                .child(sort_header(k, &fonts, row_h, "PID", "socket-sort-pid", SocketSortColumn::Pid, s, "pid"))
                .child(sort_header(k, &fonts, row_h, "Proto", "socket-sort-protocol", SocketSortColumn::Protocol, s, "protocol"))
                .child(sort_header(k, &fonts, row_h, "Local", "socket-sort-local", SocketSortColumn::Local, s, "local"))
                .child(sort_header(k, &fonts, row_h, "Remote", "socket-sort-remote", SocketSortColumn::Remote, s, "remote"))
                .child(sort_header_grow(k, &fonts, row_h, "State", "socket-sort-state", SocketSortColumn::State, s));
            if s.sample.sockets_stale {
                header = header.child(super::provenance::stale_badge(k, &fonts, "stale-sockets"));
            }
            col()
                .key("socket-header")
                .w_full()
                .role("row")
                .help("Socket columns")
                .on_secondary_press(|s: &mut State, point, _tx| {
                    s.open_page_menu(PageMenu::SocketHeader, point);
                })
                .child(header)
        })
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(
            col()
                .key("socket-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .min_w(0.0)
                .scroll(ScrollSpec::default())
                .child(socket_body)
                .scroll_bar_styled(ScrollBarStyle::from_kit(k).always_visible()),
        );

    if total > shown {
        sockets_panel = sockets_panel.child(el().w_full().h(1.0).fill(k.c.border_muted)).child(
            row()
                .key("socket-cap-footer")
                .w_full()
                .h(detail_h)
                .px(12.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(text(format!("Showing {shown} of {total}")).font(fonts.label).color(k.c.text_muted)),
        );
    }

    let page = col().key("content").grow(1.0).h_full().min_h(0.0).padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01);
    let sockets = table_with_menu(SOCKET_ROW_MENU, sockets_panel, s.socket_menu.as_ref().map(|(_, point)| *point), k);
    page.child(cards)
        .child(row().key("net-body").w_full().min_w(0.0).child(chart).child(panel_splitter(s, k, PanelId::NetSummary)).child(summary))
        .child(talkers_panel)
        .child(sockets)
}
