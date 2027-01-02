//! GPU & NPU workspace: adapter cards, utilization chart, top GPU consumers.

use rune::{Color, El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit, ScrollBar, ScrollBarStyle};
use telemetry::{HISTORY_LEN, Provenance, bar_fill, format_bytes, format_pct, gpu_adapter_text, history_ago_label, vram_commit_pct};

use crate::settings_file::PanelId;
use crate::ui::fonts::{UiFonts, control_h, row_h};
use crate::ui::panel_splitter;
use crate::ui::provenance::provenance_footer;
use crate::{PageMenu, State};

const RADIUS: f32 = 6.0;

fn history_bars(history: &[f32; HISTORY_LEN], fill: Color, track: Color, height: f32, scale_max: Option<f32>) -> El {
    let max = scale_max.unwrap_or_else(|| history.iter().cloned().fold(0.01_f32, f32::max));
    let mut bars = row().key("gpu-chart-bars").w_full().h(height).gap(3.0).center_y();
    for (i, v) in history.iter().enumerate() {
        let h = (bar_fill(*v, max) * (height - 4.0)).clamp(2.0, height - 4.0);
        bars = bars.child(el().key(format!("gbar-{i}")).grow(1.0).h(h).radius(1.0).fill(if *v > 0.0 { fill } else { track }));
    }
    bars
}

#[allow(clippy::too_many_arguments)]
fn adapter_card(
    k: &Kit,
    fonts: &UiFonts,
    key: &str,
    title: &str,
    value: String,
    sub: String,
    history: &[f32; HISTORY_LEN],
    accent: Color,
    selected: bool,
) -> El {
    let border = if selected { k.c.bg_accent } else { k.c.border_muted };
    let menu_key = key.to_string();
    col()
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .padding(12.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, border)
        .on_secondary_press(move |s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::GpuCard(menu_key.clone()), point);
        })
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(title).font(fonts.ui_semi).color(if selected { k.c.bg_accent } else { k.c.text_muted }))
                .child(el().grow(1.0))
                .child(text(value).font(fonts.kpi).color(k.c.text_base)),
        )
        .child(history_bars(history, accent, k.c.border_muted, 28.0, Some(100.0)))
        .child(text(sub).font(fonts.mono_sm).color(k.c.text_muted))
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

fn consumer_row(k: &Kit, fonts: &UiFonts, row_h: f32, name: &str, pid: u32, gpu: f32, selected: bool) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let name_font = if selected { fonts.ui_semi } else { fonts.ui };
    col()
        .key(format!("gpu-consumer-{pid}"))
        .w_full()
        .role("row")
        .label(name.to_string())
        .help(format!("{name}, PID {pid}, GPU {} — open in Processes", format_pct(gpu)))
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
                        .child(row().w(160.0).child(text(name.to_string()).font(name_font).color(k.c.text_base).truncate()))
                        .child(row().w(72.0).child(text(format!("{pid}")).font(fonts.mono).color(k.c.text_muted)))
                        .child(el().grow(1.0))
                        .child(text(format_pct(gpu)).font(fonts.mono).color(k.c.text_base)),
                ),
        )
}

pub fn gpu_workspace(s: &State, k: &Kit) -> El {
    let sample = &s.sample;
    let fonts = UiFonts::for_state(s);
    let row_h = row_h(s.font_size);
    let detail_h = control_h(s.font_size, 28.0);
    let mint = rune_theme_opencode::scale("mint", k.dark, 8);
    let cobalt = rune_theme_opencode::scale("cobalt", k.dark, 8);

    let vram = if sample.gpu_memory_total > 0 {
        format!("{} / {}", format_bytes(sample.gpu_memory_used), format_bytes(sample.gpu_memory_total))
    } else {
        "n/a".into()
    };
    let vram_ratio = vram_commit_pct(sample.gpu_memory_used, sample.gpu_memory_total);

    let cards = row()
        .key("gpu-cards")
        .w_full()
        .gap(10.0)
        .child(adapter_card(
            k,
            &fonts,
            "gpu-card-util",
            "GPU",
            format_pct(sample.gpu),
            sample.gpu_name.clone(),
            &sample.gpu_history,
            mint,
            true,
        ))
        .child(adapter_card(
            k,
            &fonts,
            "gpu-card-vram",
            "VRAM",
            vram,
            format!("{vram_ratio:.1}% committed"),
            &sample.vram_history,
            cobalt,
            false,
        ))
        .child(adapter_card(
            k,
            &fonts,
            "gpu-card-npu",
            "NPU",
            "Not sampled".into(),
            "No NPU counter on this host".into(),
            &[0.0; HISTORY_LEN],
            cobalt,
            false,
        ))
        .child(adapter_card(
            k,
            &fonts,
            "gpu-card-host",
            "Host",
            format_pct(sample.cpu),
            format!("{} logical cores", sample.cpu_cores),
            &sample.cpu_history,
            cobalt,
            false,
        ));

    let engine_label = s.gpu_graph_engine.as_deref().and_then(|key| sample.gpu_engine(key)).map(|engine| engine.label.clone());
    let chart_history = s
        .gpu_graph_engine
        .as_deref()
        .and_then(|key| sample.gpu_engine_histories.get(key))
        .map(|history| history.util)
        .unwrap_or(sample.gpu_history);
    let chart_title = match engine_label.as_deref() {
        Some(label) => format!("{label} engine"),
        None => "GPU Utilization".into(),
    };
    let chart_sub = match engine_label.as_deref() {
        Some(label) => format!("{} · {label}", sample.gpu_name),
        None if sample.gpu_memory_total > 0 => {
            format!("{} · {} / {} VRAM", sample.gpu_name, format_bytes(sample.gpu_memory_used), format_bytes(sample.gpu_memory_total))
        }
        None => format!("{} · VRAM unavailable", sample.gpu_name),
    };

    let copy_summary = Button::new("Copy summary")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.copy(gpu_adapter_text(&s.sample));
        })
        .build(k)
        .key("gpu-copy-summary")
        .help("Copy adapter details");

    let chart = col()
        .key("gpu-chart")
        .grow(1.0)
        .min_w(0.0)
        .padding(14.0)
        .gap(10.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::GpuChart, point);
        })
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(chart_title).font(fonts.title).color(k.c.text_base))
                .child(el().grow(1.0))
                .child(copy_summary),
        )
        .child(text(chart_sub).font(fonts.mono_sm).color(k.c.text_muted))
        .child(
            col()
                .w_full()
                .padding(10.0)
                .gap(8.0)
                .radius(4.0)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(history_bars(&chart_history, mint, k.c.border_muted, 140.0, Some(100.0)))
                .child(
                    row()
                        .w_full()
                        .child(text(history_ago_label(s.sample_secs)).font(fonts.mono_sm).color(k.c.text_muted))
                        .child(el().grow(1.0))
                        .child(text("Now").font(fonts.mono_sm).color(k.c.text_muted)),
                ),
        );

    let details = col()
        .key("gpu-details")
        .w(s.panel_width(PanelId::GpuDetails))
        .padding(14.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::GpuDetails, point);
        })
        .child(text("Adapter").font(fonts.ui_semi).color(k.c.text_base))
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(detail_row(k, &fonts, detail_h, "Name", sample.gpu_name.clone(), true))
        .child(detail_row(k, &fonts, detail_h, "Utilization", format_pct(sample.gpu), false))
        .child(detail_row(k, &fonts, detail_h, "VRAM used", format_bytes(sample.gpu_memory_used), false))
        .child(detail_row(k, &fonts, detail_h, "VRAM total", format_bytes(sample.gpu_memory_total), false))
        .child(detail_row(k, &fonts, detail_h, "Hostname", sample.hostname.clone(), false))
        .child(detail_row(k, &fonts, detail_h, "Host source", "sysinfo Gpus".into(), false))
        .child(detail_row(k, &fonts, detail_h, "Per-process", sample.process_gpu_provenance.as_str().into(), false));

    let mut consumers: Vec<_> = sample.processes.iter().filter(|p| p.gpu > 0.05).collect();
    consumers.sort_by(|a, b| b.gpu.partial_cmp(&a.gpu).unwrap_or(std::cmp::Ordering::Equal));
    consumers.truncate(16);

    let mut list = col().key("gpu-consumer-list").w_full();
    if consumers.is_empty() {
        let empty_msg = match sample.process_gpu_provenance {
            Provenance::Estimated => "PDH warm-up — waiting for GPU Engine counters.",
            Provenance::Unavailable => "No per-process GPU engines available on this host.",
            Provenance::Measured => "No busy GPU engines this sample.",
        };
        list = list.child(
            row()
                .key("gpu-consumer-empty")
                .w_full()
                .h(48.0)
                .px(12.0)
                .center_y()
                .child(text(empty_msg).font(fonts.ui).color(k.c.text_muted)),
        );
    } else {
        for p in consumers {
            list = list.child(consumer_row(k, &fonts, row_h, &p.name, p.pid, p.gpu, s.selected_pid == Some(p.pid)));
        }
    }

    let table = col()
        .key("gpu-consumers")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(
            row()
                .w_full()
                .h(row_h)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(el().w(3.0))
                .child(row().w(160.0).child(text("Process").font(fonts.label).color(k.c.text_muted)))
                .child(row().w(72.0).child(text("PID").font(fonts.label).color(k.c.text_muted)))
                .child(el().grow(1.0))
                .child(text("GPU").font(fonts.label).color(k.c.text_muted)),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(
            col()
                .key("gpu-consumer-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(list)
                .scroll_bar_styled(ScrollBarStyle::from_kit(k).always_visible()),
        )
        .child(provenance_footer(k, &fonts, sample.process_gpu_provenance, sample.process_gpu_provenance.gpu_detail(), "gpu-provenance"));

    col()
        .key("content")
        .grow(1.0)
        .h_full()
        .padding(12.0)
        .gap(12.0)
        .min_w(0.0)
        .fill(k.c.layer_01)
        .child(cards)
        .child(row().key("gpu-body").w_full().min_w(0.0).child(chart).child(panel_splitter(s, k, PanelId::GpuDetails)).child(details))
        .child(table)
}
