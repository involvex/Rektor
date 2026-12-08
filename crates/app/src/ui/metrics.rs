//! Four-card host telemetry strip with fixed-slot sparklines.

use rune::{Color, El, TextStyle, col, el, row, text};
use rune_kit::Kit;
use telemetry::{HostSample, HISTORY_LEN, format_bytes, format_pct, format_rate};

use crate::State;

const CARD_H: f32 = 88.0;
const RADIUS: f32 = 6.0;
const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_KPI: TextStyle = TextStyle::new(20.0, 600.0).lh(26.0).tracking(-0.25).mono().features("'tnum' 1");

fn sparkline(history: &[f32; HISTORY_LEN], fill: Color, track: Color) -> El {
    let max = history.iter().cloned().fold(0.01_f32, f32::max);
    let mut bars = row().key("spark").w_full().h(28.0).gap(2.0).center_y();
    for (i, v) in history.iter().enumerate() {
        let h = ((*v / max) * 26.0).clamp(2.0, 26.0);
        bars = bars.child(
            el()
                .key(format!("bar-{i}"))
                .w(4.0)
                .h(h)
                .radius(1.0)
                .fill(if *v > 0.0 { fill } else { track }),
        );
    }
    bars
}

fn metric_card(
    k: &Kit,
    key: &str,
    label: &str,
    value: String,
    history: &[f32; HISTORY_LEN],
    accent: Color,
) -> El {
    col()
        .key(key)
        .grow(1.0)
        .h(CARD_H)
        .padding(12.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text(label).font(FONT_LABEL).color(k.c.text_muted))
        .child(text(value).font(FONT_KPI).color(k.c.text_base))
        .child(sparkline(history, accent, k.c.border_muted))
}

pub fn metric_strip(s: &State, k: &Kit) -> El {
    let sample: &HostSample = &s.sample;
    let cobalt = rune_theme_opencode::scale("cobalt", true, 8);
    let mint = rune_theme_opencode::scale("mint", true, 8);
    let mem = format!(
        "{} / {}",
        format_bytes(sample.memory_used),
        format_bytes(sample.memory_total)
    );
    let net = format!(
        "↓ {}  ↑ {}",
        format_rate(sample.network_down_bps),
        format_rate(sample.network_up_bps)
    );

    row()
        .key("metric-strip")
        .w_full()
        .gap(10.0)
        .child(metric_card(
            k,
            "metric-cpu",
            "CPU",
            format_pct(sample.cpu),
            &sample.cpu_history,
            cobalt,
        ))
        .child(metric_card(
            k,
            "metric-memory",
            "Memory",
            mem,
            &sample.memory_history,
            cobalt,
        ))
        .child(metric_card(
            k,
            "metric-gpu",
            "GPU",
            format_pct(sample.gpu),
            &sample.gpu_history,
            mint,
        ))
        .child(metric_card(
            k,
            "metric-network",
            "Network",
            net,
            &sample.network_history,
            mint,
        ))
}
