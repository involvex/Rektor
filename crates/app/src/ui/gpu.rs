//! GPU & NPU workspace: adapter cards, utilization chart, top GPU consumers.

use rune::{Color, El, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::Kit;
use telemetry::{HISTORY_LEN, Provenance, bar_fill, format_bytes, format_pct, history_ago_label, vram_commit_pct};

use crate::State;
use crate::ui::provenance::provenance_footer;

const RADIUS: f32 = 6.0;
const ROW_H: f32 = 34.0;
const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_UI: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
const FONT_UI_SEMI: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
const FONT_TITLE: TextStyle = TextStyle::new(16.0, 600.0).lh(22.0).tracking(-0.1);
const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).mono().features("'tnum' 1");
const FONT_MONO_SM: TextStyle = TextStyle::new(11.0, 400.0).lh(15.0).mono().features("'tnum' 1");
const FONT_KPI: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0).mono().features("'tnum' 1");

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
    key: &str,
    title: &str,
    value: String,
    sub: String,
    history: &[f32; HISTORY_LEN],
    accent: Color,
    selected: bool,
) -> El {
    let border = if selected { k.c.bg_accent } else { k.c.border_muted };
    col()
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .padding(12.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, border)
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(title).font(FONT_UI_SEMI).color(if selected { k.c.bg_accent } else { k.c.text_muted }))
                .child(el().grow(1.0))
                .child(text(value).font(FONT_KPI).color(k.c.text_base)),
        )
        .child(history_bars(history, accent, k.c.border_muted, 28.0, Some(100.0)))
        .child(text(sub).font(FONT_MONO_SM).color(k.c.text_muted))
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

fn consumer_row(k: &Kit, name: &str, pid: u32, gpu: f32, selected: bool) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    row()
        .key(format!("gpu-consumer-{pid}"))
        .w_full()
        .h(ROW_H)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .fill(bg)
        .on_press(move |s: &mut State| {
            s.selected_pid = Some(pid);
            s.section = 0;
            s.inspector_open = true;
        })
        .child(row().w(160.0).child(text(name.to_string()).font(FONT_UI).color(k.c.text_base).truncate()))
        .child(row().w(72.0).child(text(format!("{pid}")).font(FONT_MONO).color(k.c.text_muted)))
        .child(el().grow(1.0))
        .child(text(format_pct(gpu)).font(FONT_MONO).color(k.c.text_base))
}

pub fn gpu_workspace(s: &State, k: &Kit) -> El {
    let sample = &s.sample;
    let mint = rune_theme_opencode::scale("mint", true, 8);
    let cobalt = rune_theme_opencode::scale("cobalt", true, 8);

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
        .child(adapter_card(k, "gpu-card-util", "GPU", format_pct(sample.gpu), sample.gpu_name.clone(), &sample.gpu_history, mint, true))
        .child(adapter_card(k, "gpu-card-vram", "VRAM", vram, format!("{vram_ratio:.1}% committed"), &sample.vram_history, cobalt, false))
        .child(adapter_card(
            k,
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
            "gpu-card-host",
            "Host",
            format_pct(sample.cpu),
            format!("{} logical cores", sample.cpu_cores),
            &sample.cpu_history,
            cobalt,
            false,
        ));

    let chart = col()
        .key("gpu-chart")
        .grow(1.0)
        .min_w(0.0)
        .padding(14.0)
        .gap(10.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text("GPU Utilization").font(FONT_TITLE).color(k.c.text_base))
        .child(
            text(format!(
                "{} · {}",
                sample.gpu_name,
                if sample.gpu_memory_total > 0 {
                    format!("{} / {} VRAM", format_bytes(sample.gpu_memory_used), format_bytes(sample.gpu_memory_total))
                } else {
                    "VRAM unavailable".into()
                }
            ))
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
                .child(history_bars(&sample.gpu_history, mint, k.c.border_muted, 140.0, Some(100.0)))
                .child(
                    row()
                        .w_full()
                        .child(text(history_ago_label(s.sample_secs)).font(FONT_MONO_SM).color(k.c.text_muted))
                        .child(el().grow(1.0))
                        .child(text("Now").font(FONT_MONO_SM).color(k.c.text_muted)),
                ),
        );

    let details = col()
        .key("gpu-details")
        .w(280.0)
        .padding(14.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text("Adapter").font(FONT_UI_SEMI).color(k.c.text_base))
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(detail_row(k, "Name", sample.gpu_name.clone(), true))
        .child(detail_row(k, "Utilization", format_pct(sample.gpu), false))
        .child(detail_row(k, "VRAM used", format_bytes(sample.gpu_memory_used), false))
        .child(detail_row(k, "VRAM total", format_bytes(sample.gpu_memory_total), false))
        .child(detail_row(k, "Hostname", sample.hostname.clone(), false))
        .child(detail_row(k, "Host source", "sysinfo Gpus".into(), false))
        .child(detail_row(k, "Per-process", sample.process_gpu_provenance.as_str().into(), false));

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
                .px(10.0)
                .center_y()
                .child(text(empty_msg).font(FONT_MONO_SM).color(k.c.text_muted)),
        );
    } else {
        for p in consumers {
            list = list.child(consumer_row(k, &p.name, p.pid, p.gpu, s.selected_pid == Some(p.pid)));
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
                .h(ROW_H)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(row().w(160.0).child(text("Process").font(FONT_LABEL).color(k.c.text_muted)))
                .child(row().w(72.0).child(text("PID").font(FONT_LABEL).color(k.c.text_muted)))
                .child(el().grow(1.0))
                .child(text("GPU").font(FONT_LABEL).color(k.c.text_muted)),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(col().key("gpu-consumer-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(list))
        .child(provenance_footer(k, sample.process_gpu_provenance, sample.process_gpu_provenance.gpu_detail(), "gpu-provenance"));

    col()
        .key("content")
        .grow(1.0)
        .h_full()
        .padding(12.0)
        .gap(12.0)
        .min_w(0.0)
        .fill(k.c.layer_01)
        .child(cards)
        .child(row().key("gpu-body").w_full().min_w(0.0).gap(12.0).child(chart).child(details))
        .child(table)
}
