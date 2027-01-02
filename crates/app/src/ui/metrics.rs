//! Four-card host telemetry strip with fixed-slot sparklines.

use rune::{Color, El, col, el, row, text};
use rune_kit::Kit;
use telemetry::{HISTORY_LEN, HostSample, bar_fill, format_bytes, format_pct, format_rate};

use crate::PageMenu;
use crate::State;
use crate::ui::fonts::UiFonts;

const CARD_H: f32 = 104.0;
const RADIUS: f32 = 6.0;

pub(crate) fn sparkline(history: &[f32; HISTORY_LEN], fill: Color, track: Color, scale_max: Option<f32>) -> El {
    let max = scale_max.unwrap_or_else(|| history.iter().cloned().fold(0.01_f32, f32::max));
    let mut bars = row().key("spark").w_full().h(28.0).gap(2.0).min_w(0.0);
    for (i, v) in history.iter().enumerate() {
        let h = (bar_fill(*v, max) * 26.0).clamp(2.0, 26.0);
        bars = bars.child(
            col()
                .key(format!("bar-{i}"))
                .grow(1.0)
                .h_full()
                .child(el().grow(1.0))
                .child(el().w_full().h(h).radius(1.0).fill(if *v > 0.0 { fill } else { track })),
        );
    }
    bars
}

#[allow(clippy::too_many_arguments)]
fn metric_card(
    k: &Kit,
    fonts: &UiFonts,
    key: &str,
    label: &str,
    value: String,
    history: &[f32; HISTORY_LEN],
    accent: Color,
    scale_max: Option<f32>,
    wrap_value: bool,
) -> El {
    let value_font = if wrap_value { fonts.kpi } else { fonts.kpi_strip };
    let lines = if wrap_value { 2 } else { 1 };
    col()
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .h(CARD_H)
        .padding(12.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press({
            let metric = key.to_string();
            move |s: &mut State, point, _tx| {
                s.open_page_menu(PageMenu::Metric(metric.clone()), point);
            }
        })
        .child(text(label).font(fonts.label).color(k.c.text_muted))
        .child(text(value).font(value_font).color(k.c.text_base).w_full().min_w(0.0).max_lines(lines))
        .child(sparkline(history, accent, k.c.border_muted, scale_max))
}

pub fn metric_strip(s: &State, k: &Kit) -> El {
    let sample: &HostSample = &s.sample;
    let fonts = UiFonts::for_state(s);
    let cobalt = rune_theme_opencode::scale("cobalt", k.dark, 8);
    let mint = rune_theme_opencode::scale("mint", k.dark, 8);
    let mem = format!("{} / {}", format_bytes(sample.memory_used), format_bytes(sample.memory_total));
    let net = format!("↓ {}\n↑ {}", format_rate(sample.network_down_bps), format_rate(sample.network_up_bps));

    row()
        .key("metric-strip")
        .w_full()
        .min_w(0.0)
        .gap(10.0)
        .child(metric_card(k, &fonts, "metric-cpu", "CPU", format_pct(sample.cpu), &sample.cpu_history, cobalt, Some(100.0), false))
        .child(metric_card(k, &fonts, "metric-memory", "Memory", mem, &sample.memory_history, cobalt, None, false))
        .child(metric_card(k, &fonts, "metric-gpu", "GPU", format_pct(sample.gpu), &sample.gpu_history, mint, Some(100.0), false))
        .child(metric_card(k, &fonts, "metric-network", "Network", net, &sample.network_history, mint, None, true))
}
