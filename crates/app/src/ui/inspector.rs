//! Right-hand process & command inspector.

use rune::{Color, El, ScrollSpec, Spring, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, ScrollBar, ScrollBarStyle};
use telemetry::{
    HISTORY_LEN, ProcessPriority, format_bytes, format_pct, format_rate, history_ago_label, query_process_efficiency_mode,
    query_process_priority,
};

use crate::PageMenu;
use crate::State;
use crate::ui::fonts::UiFonts;
use crate::ui::metrics::sparkline;
use crate::ui::provenance::provenance_badge;

const RADIUS: f32 = 6.0;
const SPRING: Spring = Spring::new(0.18, 0.0);

fn priority_button(k: &Kit, label: &str, key: &str, priority: ProcessPriority, current: Option<ProcessPriority>) -> El {
    Button::new(label)
        .disabled(current == Some(priority))
        .on_press(move |s: &mut State| s.set_selected_priority(priority))
        .build(k)
        .key(key)
        .help(format!("Set priority to {}", priority.as_str()))
}

fn meta_row(k: &Kit, fonts: &UiFonts, label: &str, value: String) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(text(label).font(fonts.label).color(k.c.text_muted).w(88.0))
        .child(text(value).font(fonts.mono_sm_plain).color(k.c.text_base).grow(1.0).min_w(0.0).truncate())
}

#[allow(clippy::too_many_arguments)]
fn sparkline_block(
    k: &Kit,
    fonts: &UiFonts,
    key: &str,
    label: &str,
    value: String,
    history: &[f32; HISTORY_LEN],
    fill: Color,
    scale_max: Option<f32>,
) -> El {
    col()
        .key(key)
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .center_y()
                .child(text(label).font(fonts.label).color(k.c.text_muted).grow(1.0))
                .child(text(value).font(fonts.mono_sm_plain).color(k.c.text_base)),
        )
        .child(sparkline(history, fill, k.c.border_muted, scale_max))
}

fn breakdown(k: &Kit, fonts: &UiFonts, label: &str, value: String, accent: bool) -> El {
    col()
        .grow(1.0)
        .padding(8.0)
        .gap(4.0)
        .radius(RADIUS)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(text(label).font(fonts.label).color(k.c.text_muted))
        .child(text(value).font(fonts.mono).color(if accent { k.c.text_accent } else { k.c.text_base }))
}

pub fn inspector_panel(s: &State, k: &Kit) -> El {
    let fonts = UiFonts::for_state(s);
    let inspector_w = s.inspector_width();
    let Some(pid) = s.selected_pid else {
        return col()
            .key("inspector")
            .w(inspector_w)
            .h_full()
            .padding(16.0)
            .radius(RADIUS)
            .fill(k.c.bg_deep)
            .border(1.0, k.c.border_muted)
            .motion(SPRING)
            .child(text("Select a process").font(fonts.ui).color(k.c.text_muted));
    };

    let Some(proc) = s.sample.process(pid).cloned() else {
        return col()
            .key("inspector")
            .w(inspector_w)
            .h_full()
            .padding(16.0)
            .radius(RADIUS)
            .fill(k.c.bg_deep)
            .border(1.0, k.c.border_muted)
            .motion(SPRING)
            .child(text("Process ended").font(fonts.ui).color(k.c.text_muted));
    };

    // Mock rows keep a stored class. Live samples leave `priority` empty so the
    // sampler does not OpenProcess every PID; query only the inspected process.
    let priority = proc.priority.or_else(|| query_process_priority(proc.pid));
    let efficiency_mode = proc.efficiency_mode.or_else(|| query_process_efficiency_mode(proc.pid));
    let history = s.sample.process_histories.get(pid).copied();
    let cpu_history = history.map(|entry| entry.cpu).unwrap_or([0.0; HISTORY_LEN]);
    let ram_history = history.map(|entry| entry.ram_bytes).unwrap_or([0.0; HISTORY_LEN]);
    let history_caption = match history {
        Some(entry) if entry.len == 0 => "No history samples yet".to_string(),
        Some(entry) if (entry.len as usize) < HISTORY_LEN => {
            format!("{} samples · CPU 0-100% · RAM window max", entry.len)
        }
        _ => format!("{} to now · CPU 0-100% · RAM window max", history_ago_label(s.sample_secs)),
    };
    let cobalt = rune_theme_opencode::scale("cobalt", k.dark, 8);
    let mint = rune_theme_opencode::scale("mint", k.dark, 8);
    let cmd = proc.cmd.clone();
    let copy = Button::new("Copy Command")
        .variant(ButtonVariant::Outline)
        .on_press(move |_s: &mut State, tx: &mut Tx| {
            tx.copy(cmd.clone());
        })
        .build(k)
        .key("copy-command");

    let open_location = Button::new("Open file location")
        .variant(ButtonVariant::Outline)
        .on_press(|s: &mut State| s.open_selected_file_location())
        .build(k)
        .key("open-file-location");

    let end = Button::new("End Task")
        .variant(ButtonVariant::Danger)
        .on_press(|s: &mut State| s.request_end_selected_task())
        .build(k)
        .key("inspector-end-task");

    let (efficiency_label, efficiency_help) = match efficiency_mode {
        Some(true) => ("Disable Efficiency Mode", "Disable EcoQoS efficiency mode"),
        Some(false) => ("Enable Efficiency Mode", "Enable EcoQoS efficiency mode"),
        None => ("Toggle Efficiency Mode", "Toggle EcoQoS efficiency mode"),
    };
    let efficiency_toggle = Button::new(efficiency_label)
        .variant(ButtonVariant::Outline)
        .on_press(|s: &mut State| s.toggle_selected_efficiency_mode())
        .build(k)
        .key("efficiency-mode-toggle")
        .role("switch")
        .checked(efficiency_mode == Some(true))
        .help(efficiency_help);

    let body = col()
        .key("inspector-body")
        .w_full()
        .gap(12.0)
        .child(col().w_full().gap(4.0).child(text(proc.name.clone()).font(fonts.title_sm).color(k.c.text_base)).child(
            text(format!("PID {pid} · user: {} · {}", proc.user, proc.class.as_str())).font(fonts.mono_sm_plain).color(k.c.text_muted),
        ))
        .child(
            col()
                .key("inspector-cmd")
                .w_full()
                .padding(10.0)
                .gap(8.0)
                .radius(RADIUS)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(text("Command").font(fonts.label).color(k.c.text_muted))
                .child(text(proc.cmd.clone()).font(fonts.mono_sm_plain).color(k.c.text_base).w_full().min_w(0.0).max_lines(0))
                .child(copy),
        )
        .child(
            row()
                .key("inspector-metrics")
                .w_full()
                .gap(8.0)
                .child(breakdown(k, &fonts, "CPU", format_pct(proc.cpu), false))
                .child(breakdown(k, &fonts, "RAM", format_bytes(proc.ram_bytes), false)),
        )
        .child(row().w_full().gap(8.0).child(breakdown(k, &fonts, "GPU", format_pct(proc.gpu), true)).child(breakdown(
            k,
            &fonts,
            "Network",
            format_rate(proc.network_bps),
            true,
        )))
        .child(row().w_full().gap(8.0).child(breakdown(k, &fonts, "Disk", format_rate(proc.disk_bps), true).w_full()))
        .child(
            col()
                .key("inspector-process-history")
                .w_full()
                .padding(10.0)
                .gap(8.0)
                .radius(RADIUS)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(sparkline_block(
                    k,
                    &fonts,
                    "inspector-cpu-history",
                    "CPU history",
                    format_pct(proc.cpu),
                    &cpu_history,
                    cobalt,
                    Some(100.0),
                ))
                .child(sparkline_block(
                    k,
                    &fonts,
                    "inspector-ram-history",
                    "RAM history",
                    format_bytes(proc.ram_bytes),
                    &ram_history,
                    mint,
                    None,
                ))
                .child(text(history_caption).font(fonts.label).color(k.c.text_muted).key("inspector-history-caption")),
        )
        .child(
            col()
                .key("inspector-provenance")
                .w_full()
                .min_w(0.0)
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .gap(8.0)
                        .center_y()
                        .child(text("GPU").font(fonts.label).color(k.c.text_muted))
                        .child(provenance_badge(k, &fonts, s.sample.process_gpu_provenance, "inspector-gpu-provenance")),
                )
                .child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .gap(8.0)
                        .center_y()
                        .child(text("Net").font(fonts.label).color(k.c.text_muted))
                        .child(provenance_badge(k, &fonts, s.sample.process_network_provenance, "inspector-net-provenance")),
                )
                .child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .gap(8.0)
                        .center_y()
                        .child(text("Disk").font(fonts.label).color(k.c.text_muted))
                        .child(provenance_badge(k, &fonts, s.sample.process_disk_provenance, "inspector-disk-provenance")),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(meta_row(k, &fonts, "Executable", if proc.exe.is_empty() { "—".into() } else { proc.exe.clone() }))
                .child(meta_row(k, &fonts, "Working dir", proc.cwd.clone()))
                .child(meta_row(k, &fonts, "Parent PID", format!("{}", proc.parent_pid)))
                .child(meta_row(k, &fonts, "Threads", format!("{}", proc.threads)))
                .child(meta_row(k, &fonts, "FDs", proc.fds.map(|n| n.to_string()).unwrap_or_else(|| "—".into())))
                .child(meta_row(k, &fonts, "Priority", priority.map(|p| p.as_str().to_string()).unwrap_or_else(|| "—".into())))
                .child(meta_row(
                    k,
                    &fonts,
                    "Efficiency",
                    match efficiency_mode {
                        Some(true) => "On (EcoQoS)".into(),
                        Some(false) => "Off".into(),
                        None => "—".into(),
                    },
                )),
        )
        .child(
            col()
                .key("priority-controls")
                .w_full()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(priority_button(k, "Idle", "priority-idle", ProcessPriority::Idle, priority))
                        .child(priority_button(k, "Below", "priority-below", ProcessPriority::BelowNormal, priority))
                        .child(priority_button(k, "Normal", "priority-normal", ProcessPriority::Normal, priority)),
                )
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(priority_button(k, "Above", "priority-above", ProcessPriority::AboveNormal, priority))
                        .child(priority_button(k, "High", "priority-high", ProcessPriority::High, priority)),
                ),
        )
        .child(
            col()
                .key("efficiency-controls")
                .w_full()
                .gap(6.0)
                .child(text("EcoQoS throttles execution speed to save power.").font(fonts.label).color(k.c.text_muted))
                .child(efficiency_toggle),
        );

    col()
        .key("inspector")
        .w(inspector_w)
        .h_full()
        .min_h(0.0)
        .padding(14.0)
        .gap(12.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .motion(SPRING)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::Inspector, point);
        })
        .child(
            col()
                .key("inspector-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body)
                .scroll_bar_styled(ScrollBarStyle::from_kit(k).always_visible()),
        )
        .child(open_location)
        .child(end)
}
