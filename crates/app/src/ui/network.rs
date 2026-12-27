//! Network workspace: interface cards, throughput chart, top talkers, sockets.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use rune::{Color, El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::Kit;
use telemetry::{HISTORY_LEN, NetIface, SocketRow, SocketSortColumn, capped_visible_sockets, format_bytes, format_rate, history_ago_label};

use crate::State;
use crate::ui::provenance::provenance_footer;

const RADIUS: f32 = 6.0;
const ROW_H: f32 = 34.0;
/// Fixed row + 1px hairline. Virtual rows use this as the height estimate.
const ROW_STRIDE: f32 = ROW_H + 1.0;
const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_UI: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
const FONT_UI_SEMI: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
const FONT_TITLE: TextStyle = TextStyle::new(16.0, 600.0).lh(22.0).tracking(-0.1);
const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).mono().features("'tnum' 1");
const FONT_MONO_SM: TextStyle = TextStyle::new(11.0, 400.0).lh(15.0).mono().features("'tnum' 1");
const FONT_KPI: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0).mono().features("'tnum' 1");

fn history_bars(history: &[f32; HISTORY_LEN], fill: Color, track: Color, height: f32) -> El {
    let max = history.iter().cloned().fold(0.01_f32, f32::max);
    let mut bars = row().key("net-chart-bars").w_full().h(height).gap(3.0).center_y();
    for (i, v) in history.iter().enumerate() {
        let h = ((*v / max) * (height - 4.0)).clamp(2.0, height - 4.0);
        bars = bars.child(el().key(format!("nbar-{i}")).grow(1.0).h(h).radius(1.0).fill(if *v > 0.0 { fill } else { track }));
    }
    bars
}

fn iface_card(k: &Kit, iface: &NetIface, selected: bool, accent: Color) -> El {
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
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text(iface.name.clone()).font(FONT_UI_SEMI).color(title_color))
                .child(el().grow(1.0))
                .child(text(format_rate(iface.total_bps())).font(FONT_KPI).color(if selected { accent } else { k.c.text_base })),
        )
        .child(
            text(format!("↓ {}  ↑ {}", format_rate(iface.received_bps), format_rate(iface.transmitted_bps)))
                .font(FONT_MONO_SM)
                .color(k.c.text_muted),
        )
        .child(text(ip).font(FONT_MONO_SM).color(k.c.text_muted))
}

fn detail_row(k: &Kit, label: &str, value: String, accent: bool) -> El {
    row()
        .w_full()
        .h(28.0)
        .center_y()
        .child(text(label).font(FONT_LABEL).color(k.c.text_muted))
        .child(el().grow(1.0))
        .child(text(value).font(FONT_MONO).color(if accent { k.c.bg_accent } else { k.c.text_base }))
}

fn talker_row(k: &Kit, name: &str, pid: u32, rate: u64, selected: bool) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    row()
        .key(format!("talker-{pid}"))
        .w_full()
        .h(ROW_H)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .fill(bg)
        .on_press(move |s: &mut State| s.selected_pid = Some(pid))
        .child(row().w(140.0).child(text(name.to_string()).font(FONT_UI).color(k.c.text_base).truncate()))
        .child(row().w(72.0).child(text(format!("{pid}")).font(FONT_MONO).color(k.c.text_muted)))
        .child(el().grow(1.0))
        .child(text(format_rate(rate)).font(FONT_MONO).color(k.c.text_base))
}

fn sort_header(k: &Kit, label: &str, key: &str, col: SocketSortColumn, s: &State, width: f32) -> El {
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
    row()
        .key(key)
        .w(width)
        .h(ROW_H)
        .center_y()
        .on_press(move |st: &mut State| st.set_socket_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(FONT_LABEL).color(if active { k.c.text_accent } else { k.c.text_muted }))
}

fn sort_header_grow(k: &Kit, label: &str, key: &str, col: SocketSortColumn, s: &State) -> El {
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
        .h(ROW_H)
        .min_w(0.0)
        .center_y()
        .on_press(move |st: &mut State| st.set_socket_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(FONT_LABEL).color(if active { k.c.text_accent } else { k.c.text_muted }))
}

/// Identity shared by every socket on the same protocol and endpoints.
/// UDP listeners (mDNS 5353, WS-Discovery 3702) often open two sockets there.
fn socket_identity(sock: &SocketRow) -> String {
    format!("{}-{}-{}-{}", sock.protocol, sock.pid, sock.local_addr, sock.remote_addr)
}

fn socket_row_key(identity: &str, duplicate: u32) -> String {
    if duplicate == 0 { format!("socket-{identity}") } else { format!("socket-{identity}#{duplicate}") }
}

fn socket_row(k: &Kit, sock: &SocketRow, selected: bool, key: String) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let pid = sock.pid;
    let name = if sock.process_name.is_empty() { "—".to_string() } else { sock.process_name.clone() };
    col()
        .key(key)
        .w_full()
        .role("row")
        .label(name.clone())
        .help(format!("{name}, {pid}, {}", sock.local_addr))
        .child(
            row()
                .w_full()
                .h(ROW_H)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(bg)
                .on_press(move |s: &mut State| {
                    if pid != 0 {
                        s.selected_pid = Some(pid);
                    }
                })
                .child(row().w(120.0).child(text(name).font(FONT_UI).color(k.c.text_base).truncate()))
                .child(
                    row().w(64.0).child(text(if pid == 0 { "—".into() } else { format!("{pid}") }).font(FONT_MONO).color(k.c.text_muted)),
                )
                .child(row().w(48.0).child(text(sock.protocol).font(FONT_MONO_SM).color(k.c.text_muted)))
                .child(row().w(170.0).child(text(sock.local_addr.clone()).font(FONT_MONO_SM).color(k.c.text_base).truncate()))
                .child(row().w(170.0).child(text(sock.remote_addr.clone()).font(FONT_MONO_SM).color(k.c.text_base).truncate()))
                .child(el().grow(1.0).min_w(0.0).child(text(sock.state.clone()).font(FONT_MONO_SM).color(k.c.text_muted).truncate())),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
}

pub fn network_workspace(s: &State, k: &Kit) -> El {
    let sample = &s.sample;
    let mint = rune_theme_opencode::scale("mint", true, 8);
    let cobalt = rune_theme_opencode::scale("cobalt", true, 8);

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
                .child(text("No interfaces").font(FONT_UI_SEMI).color(k.c.text_base))
                .child(text("sysinfo returned an empty network list.").font(FONT_UI).color(k.c.text_muted)),
        );
    } else {
        for iface in sample.interfaces.iter().take(4) {
            let is_sel = selected_name.as_deref() == Some(iface.name.as_str());
            cards = cards.child(iface_card(k, iface, is_sel, mint));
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
        .child(text("Host throughput").font(FONT_TITLE).color(k.c.text_base))
        .child(text(subtitle).font(FONT_MONO_SM).color(k.c.text_muted))
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    row().gap(6.0).center_y().child(el().size(8.0, 8.0).radius(4.0).fill(mint)).child(
                        text(format!("↓ Rx {}", format_rate(selected.map(|i| i.received_bps).unwrap_or(sample.network_down_bps))))
                            .font(FONT_MONO_SM)
                            .color(k.c.text_muted),
                    ),
                )
                .child(
                    row().gap(6.0).center_y().child(el().size(8.0, 8.0).radius(4.0).fill(cobalt)).child(
                        text(format!("↑ Tx {}", format_rate(selected.map(|i| i.transmitted_bps).unwrap_or(sample.network_up_bps))))
                            .font(FONT_MONO_SM)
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
                        .child(text(history_ago_label(s.sample_secs)).font(FONT_MONO_SM).color(k.c.text_muted))
                        .child(el().grow(1.0))
                        .child(text("Now").font(FONT_MONO_SM).color(k.c.text_muted)),
                ),
        );

    let summary = col()
        .key("net-summary")
        .w(280.0)
        .padding(14.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(
            row()
                .w_full()
                .child(text("Link summary").font(FONT_UI_SEMI).color(k.c.text_base))
                .child(el().grow(1.0))
                .child(text(format!("{} ifaces", sample.interfaces.len())).font(FONT_MONO_SM).color(mint)),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(detail_row(k, "Host down", format_rate(sample.network_down_bps), true))
        .child(detail_row(k, "Host up", format_rate(sample.network_up_bps), false))
        .child(detail_row(k, "Selected rx total", selected.map(|i| format_bytes(i.total_received)).unwrap_or_else(|| "—".into()), false))
        .child(detail_row(k, "Selected tx total", selected.map(|i| format_bytes(i.total_transmitted)).unwrap_or_else(|| "—".into()), false))
        .child(detail_row(k, "Hostname", sample.hostname.clone(), false));

    let mut talkers: Vec<_> = sample.processes.iter().collect();
    talkers.sort_by_key(|a| std::cmp::Reverse(a.network_bps));
    talkers.truncate(12);

    let mut talker_list = col().key("talker-list").w_full();
    for p in talkers {
        talker_list = talker_list.child(talker_row(k, &p.name, p.pid, p.network_bps, s.selected_pid == Some(p.pid)));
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
                .h(ROW_H)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(row().w(140.0).child(text("Process").font(FONT_LABEL).color(k.c.text_muted)))
                .child(row().w(72.0).child(text("PID").font(FONT_LABEL).color(k.c.text_muted)))
                .child(el().grow(1.0))
                .child(text("Network").font(FONT_LABEL).color(k.c.text_muted)),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(col().key("talker-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(talker_list))
        .child(provenance_footer(
            k,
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
            .child(row().key("socket-empty").w_full().h(48.0).px(12.0).center_y().child(text(empty).font(FONT_UI).color(k.c.text_muted)))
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
                ROW_STRIDE,
                move |_s: &State, i| Cow::Owned(key_at.get(i).map(|(key, _)| key.clone()).unwrap_or_else(|| format!("socket-missing-{i}"))),
                move |s: &State, i| {
                    let Some((key, sock)) = row_at.get(i) else {
                        return el();
                    };
                    socket_row(&kit, sock, s.selected_pid == Some(sock.pid), key.clone())
                },
            )
            .virtual_rows_version(keyed.as_slice())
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
        .child(
            col().key("socket-header").w_full().role("row").help("Socket columns").child(
                row()
                    .w_full()
                    .h(ROW_H)
                    .px(10.0)
                    .gap(8.0)
                    .center_y()
                    .fill(k.c.layer_01)
                    .child(sort_header(k, "Process", "socket-sort-process", SocketSortColumn::Process, s, 120.0))
                    .child(sort_header(k, "PID", "socket-sort-pid", SocketSortColumn::Pid, s, 64.0))
                    .child(sort_header(k, "Proto", "socket-sort-protocol", SocketSortColumn::Protocol, s, 48.0))
                    .child(sort_header(k, "Local", "socket-sort-local", SocketSortColumn::Local, s, 170.0))
                    .child(sort_header(k, "Remote", "socket-sort-remote", SocketSortColumn::Remote, s, 170.0))
                    .child(sort_header_grow(k, "State", "socket-sort-state", SocketSortColumn::State, s)),
            ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(col().key("socket-scroll").w_full().grow(1.0).min_h(0.0).min_w(0.0).scroll(ScrollSpec::default()).child(socket_body));

    if total > shown {
        sockets_panel = sockets_panel.child(el().w_full().h(1.0).fill(k.c.border_muted)).child(
            row()
                .key("socket-cap-footer")
                .w_full()
                .h(28.0)
                .px(12.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(text(format!("Showing {shown} of {total}")).font(FONT_LABEL).color(k.c.text_muted)),
        );
    }

    let mut page = col().key("content").grow(1.0).h_full().min_h(0.0).padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01);
    if s.sample.sockets_stale {
        page = page.child(super::provenance::stale_badge(k, "stale-sockets"));
    }
    page.child(cards)
        .child(row().key("net-body").w_full().min_w(0.0).gap(12.0).child(chart).child(summary))
        .child(talkers_panel)
        .child(sockets_panel)
}
