//! Performance workspace: subsystem cards, history chart, hardware details.

use rune::{Color, El, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::Kit;
use telemetry::{HISTORY_LEN, HostSample, format_bytes, format_pct, format_rate};

use crate::{PerfFocus, State};

const RADIUS: f32 = 6.0;
const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_UI_SEMI: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
const FONT_TITLE: TextStyle = TextStyle::new(16.0, 600.0).lh(22.0).tracking(-0.1);
const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).mono().features("'tnum' 1");
const FONT_MONO_SM: TextStyle = TextStyle::new(11.0, 400.0).lh(15.0).mono().features("'tnum' 1");
const FONT_KPI: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0).mono().features("'tnum' 1");

fn history_bars(history: &[f32; HISTORY_LEN], fill: Color, track: Color, height: f32) -> El {
    let max = history.iter().cloned().fold(0.01_f32, f32::max);
    let mut bars = row().key("chart-bars").w_full().h(height).gap(3.0).center_y();
    for (i, v) in history.iter().enumerate() {
        let h = ((*v / max) * (height - 4.0)).clamp(2.0, height - 4.0);
        bars = bars.child(
            el()
                .key(format!("cbar-{i}"))
                .grow(1.0)
                .h(h)
                .radius(1.0)
                .fill(if *v > 0.0 { fill } else { track }),
        );
    }
    bars
}

fn subsystem_card(
    k: &Kit,
    key: &str,
    label: &str,
    value: String,
    sub: String,
    history: &[f32; HISTORY_LEN],
    focus: PerfFocus,
    selected: bool,
    accent: Color,
) -> El {
    let border = if selected {
        k.c.bg_accent
    } else {
        k.c.border_muted
    };
    let title_color = if selected {
        k.c.bg_accent
    } else {
        k.c.text_muted
    };
    col()
        .key(key)
        .grow(1.0)
        .padding(12.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, border)
        .on_press(move |s: &mut State| s.perf_focus = focus)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text(label).font(FONT_UI_SEMI).color(title_color))
                .child(el().grow(1.0))
                .child(text(value).font(FONT_KPI).color(if selected {
                    k.c.bg_accent
                } else {
                    k.c.text_base
                })),
        )
        .child(history_bars(history, accent, k.c.border_muted, 28.0))
        .child(text(sub).font(FONT_MONO_SM).color(k.c.text_muted))
}

fn detail_row(k: &Kit, label: &str, value: String, accent: bool) -> El {
    row()
        .w_full()
        .h(28.0)
        .px(2.0)
        .center_y()
        .child(text(label).font(FONT_LABEL).color(k.c.text_muted))
        .child(el().grow(1.0))
        .child(text(value).font(FONT_MONO).color(if accent {
            k.c.bg_accent
        } else {
            k.c.text_base
        }))
}

fn focus_history(sample: &HostSample, focus: PerfFocus) -> &[f32; HISTORY_LEN] {
    match focus {
        PerfFocus::Cpu => &sample.cpu_history,
        PerfFocus::Memory => &sample.memory_history,
        PerfFocus::Gpu => &sample.gpu_history,
        PerfFocus::Network => &sample.network_history,
    }
}

fn focus_title(focus: PerfFocus) -> &'static str {
    match focus {
        PerfFocus::Cpu => "CPU Utilization",
        PerfFocus::Memory => "Memory Utilization",
        PerfFocus::Gpu => "GPU Utilization",
        PerfFocus::Network => "Network Throughput",
    }
}

fn focus_subtitle(sample: &HostSample, focus: PerfFocus) -> String {
    match focus {
        PerfFocus::Cpu => format!(
            "{} · {} logical · {:.2} GHz",
            sample.cpu_brand,
            sample.cpu_cores,
            sample.cpu_freq_mhz as f32 / 1000.0
        ),
        PerfFocus::Memory => format!(
            "{} used of {} · swap {}",
            format_bytes(sample.memory_used),
            format_bytes(sample.memory_total),
            format_bytes(sample.swap_total)
        ),
        PerfFocus::Gpu => {
            if sample.gpu_memory_total > 0 {
                format!(
                    "{} · {} / {} VRAM",
                    sample.gpu_name,
                    format_bytes(sample.gpu_memory_used),
                    format_bytes(sample.gpu_memory_total)
                )
            } else {
                sample.gpu_name.clone()
            }
        }
        PerfFocus::Network => format!(
            "{} · ↓ {}  ↑ {}",
            sample.hostname,
            format_rate(sample.network_down_bps),
            format_rate(sample.network_up_bps)
        ),
    }
}

fn memory_composition(k: &Kit, sample: &HostSample) -> El {
    let total = sample.memory_total.max(1) as f32;
    let used_w = (sample.memory_used as f32 / total).clamp(0.0, 1.0);
    let swap_ratio = if sample.swap_total == 0 {
        0.0
    } else {
        (sample.swap_used as f32 / sample.swap_total as f32).clamp(0.0, 1.0)
    };
    col()
        .key("memory-composition")
        .w_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(format!(
                        "Memory allocation ({})",
                        format_bytes(sample.memory_total)
                    ))
                    .font(FONT_LABEL)
                    .color(k.c.text_muted),
                )
                .child(el().grow(1.0))
                .child(
                    text(format!(
                        "{} active · {} swap",
                        format_bytes(sample.memory_used),
                        format_bytes(sample.swap_used)
                    ))
                    .font(FONT_MONO_SM)
                    .color(k.c.text_base),
                ),
        )
        .child(
            row()
                .w_full()
                .h(10.0)
                .radius(9999.0)
                .fill(k.c.layer_01)
                .child(
                    el()
                        .grow(used_w.max(0.01))
                        .h_full()
                        .fill(k.c.bg_accent),
                )
                .child(
                    el()
                        .grow(((1.0 - used_w) * swap_ratio.min(0.35)).max(0.001))
                        .h_full()
                        .fill(rune_theme_opencode::scale("mint", true, 8)),
                )
                .child(el().grow((1.0 - used_w).max(0.01)).h_full()),
        )
}

fn per_core_grid(k: &Kit, sample: &HostSample) -> El {
    let mut grid = row().key("per-core").w_full().gap(6.0);
    for (i, usage) in sample.per_core.iter().enumerate().take(16) {
        let h = ((*usage / 100.0) * 36.0).clamp(2.0, 36.0);
        grid = grid.child(
            col()
                .key(format!("core-{i}"))
                .grow(1.0)
                .gap(4.0)
                .child(
                    el()
                        .w_full()
                        .h(40.0)
                        .radius(3.0)
                        .fill(k.c.layer_01)
                        .child(
                            col()
                                .w_full()
                                .h_full()
                                .padding(2.0)
                                .child(el().grow(1.0))
                                .child(
                                    el()
                                        .w_full()
                                        .h(h)
                                        .radius(2.0)
                                        .fill(k.c.bg_accent),
                                ),
                        ),
                )
                .child(
                    text(format!("{:.0}", usage))
                        .font(FONT_MONO_SM)
                        .color(k.c.text_muted),
                ),
        );
    }
    col()
        .key("per-core-panel")
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text("Per-core CPU").font(FONT_UI_SEMI).color(k.c.text_base))
        .child(grid)
}

pub fn performance_workspace(s: &State, k: &Kit) -> El {
    let sample = &s.sample;
    let cobalt = rune_theme_opencode::scale("cobalt", true, 8);
    let mint = rune_theme_opencode::scale("mint", true, 8);
    let focus = s.perf_focus;
    let accent = match focus {
        PerfFocus::Gpu | PerfFocus::Network => mint,
        _ => cobalt,
    };

    let cards = row()
        .key("perf-cards")
        .w_full()
        .gap(10.0)
        .child(subsystem_card(
            k,
            "perf-card-cpu",
            "CPU",
            format_pct(sample.cpu),
            format!("{} cores · {:.2} GHz", sample.cpu_cores, sample.cpu_freq_mhz as f32 / 1000.0),
            &sample.cpu_history,
            PerfFocus::Cpu,
            focus == PerfFocus::Cpu,
            cobalt,
        ))
        .child(subsystem_card(
            k,
            "perf-card-memory",
            "Memory",
            format!(
                "{} / {}",
                format_bytes(sample.memory_used),
                format_bytes(sample.memory_total)
            ),
            format!("{:.1}% used", sample.memory_ratio()),
            &sample.memory_history,
            PerfFocus::Memory,
            focus == PerfFocus::Memory,
            cobalt,
        ))
        .child(subsystem_card(
            k,
            "perf-card-gpu",
            "GPU",
            format_pct(sample.gpu),
            if sample.gpu_memory_total > 0 {
                format!(
                    "{} · {} / {}",
                    sample.gpu_name,
                    format_bytes(sample.gpu_memory_used),
                    format_bytes(sample.gpu_memory_total)
                )
            } else {
                sample.gpu_name.clone()
            },
            &sample.gpu_history,
            PerfFocus::Gpu,
            focus == PerfFocus::Gpu,
            mint,
        ))
        .child(subsystem_card(
            k,
            "perf-card-network",
            "Network",
            format_rate(sample.network_total_bps()),
            format!("{} ifaces", sample.interfaces.len()),
            &sample.network_history,
            PerfFocus::Network,
            focus == PerfFocus::Network,
            mint,
        ));

    let chart = col()
        .key("perf-chart")
        .grow(1.0)
        .min_w(0.0)
        .padding(14.0)
        .gap(10.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text(focus_title(focus)).font(FONT_TITLE).color(k.c.text_base))
        .child(
            text(focus_subtitle(sample, focus))
                .font(FONT_MONO_SM)
                .color(k.c.text_muted),
        )
        .child(
            col()
                .w_full()
                .padding(10.0)
                .gap(8.0)
                .radius(4.0)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(history_bars(
                    focus_history(sample, focus),
                    accent,
                    k.c.border_muted,
                    140.0,
                ))
                .child(
                    row()
                        .w_full()
                        .child(text("32s ago").font(FONT_MONO_SM).color(k.c.text_muted))
                        .child(el().grow(1.0))
                        .child(text("Now").font(FONT_MONO_SM).color(k.c.text_muted)),
                ),
        )
        .child(memory_composition(k, sample));

    let hardware = col()
        .key("perf-hardware")
        .w(280.0)
        .padding(14.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(
            row()
                .w_full()
                .child(text("Hardware & Kernel").font(FONT_UI_SEMI).color(k.c.text_base))
                .child(el().grow(1.0))
                .child(
                    text(sample.hostname.clone())
                        .font(FONT_MONO_SM)
                        .color(mint),
                ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(detail_row(
            k,
            "Clock",
            format!("{:.2} GHz", sample.cpu_freq_mhz as f32 / 1000.0),
            true,
        ))
        .child(detail_row(k, "Logical CPUs", format!("{}", sample.cpu_cores), false))
        .child(detail_row(
            k,
            "Load avg",
            format!(
                "{:.2} · {:.2} · {:.2}",
                sample.load_avg[0], sample.load_avg[1], sample.load_avg[2]
            ),
            false,
        ))
        .child(detail_row(k, "OS", sample.os_version.clone(), false))
        .child(detail_row(
            k,
            "Swap",
            format!(
                "{} / {}",
                format_bytes(sample.swap_used),
                format_bytes(sample.swap_total)
            ),
            false,
        ))
        .child(detail_row(
            k,
            "Processes",
            format!("{}", sample.processes.len()),
            false,
        ));

    let body = row()
        .key("perf-body")
        .w_full()
        .gap(12.0)
        .child(chart)
        .child(hardware);

    col()
        .key("content")
        .w_full()
        .h_full()
        .padding(12.0)
        .gap(12.0)
        .min_w(0.0)
        .fill(k.c.layer_01)
        .child(cards)
        .child(body)
        .child(
            col()
                .key("perf-core-scroll")
                .w_full()
                .scroll(ScrollSpec::default())
                .child(per_core_grid(k, sample)),
        )
}
