//! Startup Apps workspace: summary cards + filterable table.

use rune::{El, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::Kit;
use telemetry::{StartupApp, filter_startup};

use crate::State;

const RADIUS: f32 = 6.0;
const ROW_H: f32 = 34.0;
const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_UI: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
const FONT_UI_SEMI: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).mono().features("'tnum' 1");
const FONT_MONO_SM: TextStyle = TextStyle::new(11.0, 400.0).lh(15.0).mono().features("'tnum' 1");
const FONT_KPI: TextStyle = TextStyle::new(20.0, 600.0).lh(26.0).mono().features("'tnum' 1");

fn summary_card(k: &Kit, key: &str, label: &str, value: String) -> El {
    col()
        .key(key)
        .grow(1.0)
        .padding(12.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text(label).font(FONT_LABEL).color(k.c.text_muted))
        .child(text(value).font(FONT_KPI).color(k.c.text_base))
}

fn startup_row(k: &Kit, app: &StartupApp, selected: bool) -> El {
    let id = app.id.clone();
    let bg = if selected {
        k.c.layer_01
    } else {
        k.c.bg_deep.alpha(0.0)
    };
    row()
        .key(format!("startup-{}", app.id))
        .w_full()
        .h(ROW_H)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .fill(bg)
        .on_press(move |s: &mut State| s.selected_startup = Some(id.clone()))
        .child(
            row()
                .w(160.0)
                .clip_rounded(0.0)
                .child(
                    text(app.name.clone())
                        .font(FONT_UI)
                        .color(k.c.text_base)
                        .w_full()
                        .max_lines(1)
                        .truncate_fade(),
                ),
        )
        .child(
            row()
                .w(72.0)
                .child(
                    text(if app.enabled { "On" } else { "Off" })
                        .font(FONT_MONO)
                        .color(if app.enabled {
                            rune_theme_opencode::scale("mint", true, 8)
                        } else {
                            k.c.text_muted
                        }),
                ),
        )
        .child(
            row()
                .w(88.0)
                .child(
                    text(app.impact.as_str())
                        .font(FONT_MONO_SM)
                        .color(k.c.text_muted),
                ),
        )
        .child(
            row()
                .w(140.0)
                .clip_rounded(0.0)
                .child(
                    text(app.location.clone())
                        .font(FONT_MONO_SM)
                        .color(k.c.text_muted)
                        .w_full()
                        .max_lines(1)
                        .truncate_fade(),
                ),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .clip_rounded(0.0)
                .child(
                    text(app.command.clone())
                        .font(FONT_MONO_SM)
                        .color(k.c.text_muted)
                        .w_full()
                        .max_lines(1)
                        .truncate_fade(),
                ),
        )
}

pub fn startup_workspace(s: &State, k: &Kit) -> El {
    let apps = &s.sample.startup_apps;
    let enabled = apps.iter().filter(|a| a.enabled).count();
    let disabled = apps.len().saturating_sub(enabled);
    let high = apps
        .iter()
        .filter(|a| a.impact == telemetry::StartupImpact::High)
        .count();

    let cards = row()
        .key("startup-cards")
        .w_full()
        .gap(10.0)
        .child(summary_card(
            k,
            "startup-card-total",
            "Entries",
            format!("{}", apps.len()),
        ))
        .child(summary_card(
            k,
            "startup-card-enabled",
            "Enabled",
            format!("{enabled}"),
        ))
        .child(summary_card(
            k,
            "startup-card-disabled",
            "Disabled",
            format!("{disabled}"),
        ))
        .child(summary_card(
            k,
            "startup-card-high",
            "High impact",
            format!("{high}"),
        ));

    let rows = filter_startup(apps, &s.query.text, s.startup_filter);
    let mut body = col().key("startup-body").w_full();
    if rows.is_empty() {
        body = body.child(
            row()
                .key("startup-empty")
                .w_full()
                .h(48.0)
                .px(10.0)
                .center_y()
                .child(
                    text(if apps.is_empty() {
                        "No startup entries found on this host."
                    } else {
                        "No startup entries match this filter."
                    })
                    .font(FONT_MONO_SM)
                    .color(k.c.text_muted),
                ),
        );
    } else {
        for app in rows {
            body = body.child(startup_row(
                k,
                app,
                s.selected_startup.as_deref() == Some(app.id.as_str()),
            ));
        }
    }

    let selected = s
        .selected_startup
        .as_deref()
        .and_then(|id| s.sample.startup(id));

    let detail = col()
        .key("startup-detail")
        .w(280.0)
        .padding(14.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text("Details").font(FONT_UI_SEMI).color(k.c.text_base))
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(match selected {
            Some(app) => col()
                .w_full()
                .gap(8.0)
                .child(text(app.name.clone()).font(FONT_UI_SEMI).color(k.c.text_base))
                .child(
                    text(app.command.clone())
                        .font(FONT_MONO_SM)
                        .color(k.c.text_muted),
                )
                .child(
                    text(format!("Location · {}", app.location))
                        .font(FONT_MONO_SM)
                        .color(k.c.text_muted),
                )
                .child(
                    text(format!(
                        "{} · Impact {}",
                        if app.enabled { "Enabled" } else { "Disabled" },
                        app.impact.as_str()
                    ))
                    .font(FONT_MONO_SM)
                    .color(k.c.text_muted),
                )
                .child(
                    text(if app.publisher.is_empty() {
                        "Publisher unknown".into()
                    } else {
                        format!("Publisher · {}", app.publisher)
                    })
                    .font(FONT_MONO_SM)
                    .color(k.c.text_muted),
                ),
            None => col()
                .w_full()
                .child(
                    text("Select a startup entry.")
                        .font(FONT_UI)
                        .color(k.c.text_muted),
                ),
        });

    let table = col()
        .key("startup-table")
        .grow(1.0)
        .min_w(0.0)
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
                .child(row().w(160.0).child(text("Name").font(FONT_LABEL).color(k.c.text_muted)))
                .child(row().w(72.0).child(text("State").font(FONT_LABEL).color(k.c.text_muted)))
                .child(row().w(88.0).child(text("Impact").font(FONT_LABEL).color(k.c.text_muted)))
                .child(
                    row()
                        .w(140.0)
                        .child(text("Location").font(FONT_LABEL).color(k.c.text_muted)),
                )
                .child(
                    row()
                        .grow(1.0)
                        .child(text("Command").font(FONT_LABEL).color(k.c.text_muted)),
                ),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(
            col()
                .key("startup-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body),
        );

    col()
        .key("content")
        .w_full()
        .h_full()
        .padding(12.0)
        .gap(12.0)
        .min_w(0.0)
        .fill(k.c.layer_01)
        .child(cards)
        .child(
            row()
                .key("startup-split")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(12.0)
                .child(table)
                .child(detail),
        )
}

