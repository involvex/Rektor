//! Startup Apps workspace: summary cards + filterable / sortable table.

use rune::{El, ScrollSpec, col, el, row, text};
use rune_kit::{Button, Kit, ScrollBar, ScrollBarStyle};
use telemetry::{StartupApp, StartupImpactAvailability, StartupSortColumn, visible_startup};

use crate::PageMenu;
use crate::State;
use crate::settings_file::{ColumnTable, PanelId};
use crate::ui::context_menu::{STARTUP_ROW_MENU, table_with_menu};
use crate::ui::fonts::{UiFonts, row_h};
use crate::ui::panel_splitter;
use crate::ui::provenance::provenance_badge;
use crate::ui::splitter::column_resize_handle;

const RADIUS: f32 = 6.0;

fn summary_card(k: &Kit, fonts: &UiFonts, key: &str, label: &str, value: String) -> El {
    col()
        .key(key)
        .grow(1.0)
        .padding(12.0)
        .gap(6.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text(label).font(fonts.label).color(k.c.text_muted))
        .child(text(value).font(fonts.kpi_lg).color(k.c.text_base))
}

#[allow(clippy::too_many_arguments)]
fn sort_header(k: &Kit, fonts: &UiFonts, row_h: f32, label: &str, key: &str, col: StartupSortColumn, s: &State, id: &'static str) -> El {
    let active = s.startup_sort == col;
    let mark = if active {
        match s.startup_sort_dir {
            telemetry::SortDir::Asc => " ↑",
            telemetry::SortDir::Desc => " ↓",
        }
    } else {
        ""
    };
    let title = format!("{label}{mark}");
    let width = s.column_width(ColumnTable::Startup, id);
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
                .on_press(move |st: &mut State| st.set_startup_sort(col))
                .role("columnheader")
                .help(format!("Sort by {label}"))
                .child(text(title).font(fonts.label).color(if active { k.c.text_accent } else { k.c.text_muted })),
        )
        .child(column_resize_handle(s, k, ColumnTable::Startup, id))
}

fn sort_header_grow(k: &Kit, fonts: &UiFonts, row_h: f32, label: &str, key: &str, col: StartupSortColumn, s: &State) -> El {
    let active = s.startup_sort == col;
    let title = if active {
        match s.startup_sort_dir {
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
        .on_press(move |st: &mut State| st.set_startup_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(fonts.label).color(if active { k.c.text_accent } else { k.c.text_muted }))
}

fn startup_provenance_cell(k: &Kit, fonts: &UiFonts, app: &StartupApp, impact_available: bool) -> El {
    if impact_available {
        provenance_badge(k, fonts, app.impact.provenance(), &format!("startup-prov-{}", app.id))
    } else {
        // Host-level unavailability is explained once in the banner. A dash keeps the
        // column from repeating Unavailable on every row.
        text("—").font(fonts.mono_sm).color(k.c.text_muted)
    }
}

fn startup_row(k: &Kit, fonts: &UiFonts, row_h: f32, s: &State, app: &StartupApp, selected: bool, impact_available: bool) -> El {
    let id = app.id.clone();
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let name_font = if selected { fonts.ui_semi } else { fonts.ui };
    col()
        .key(format!("startup-{}", app.id))
        .w_full()
        .role("row")
        .label(app.name.clone())
        .help(format!("{}, {}", app.name, if app.enabled { "enabled" } else { "disabled" }))
        .child(
            row()
                .w_full()
                .h(row_h)
                .fill(bg)
                .on_press({
                    let id = id.clone();
                    move |s: &mut State| s.selected_startup = Some(id.clone())
                })
                .on_secondary_press({
                    let id = app.id.clone();
                    move |s: &mut State, point, _tx| s.open_startup_menu(id.clone(), point)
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
                                .w(s.column_width(ColumnTable::Startup, "name"))
                                .clip_rounded(0.0)
                                .child(text(app.name.clone()).font(name_font).color(k.c.text_base).w_full().max_lines(1).truncate_fade()),
                        )
                        .child(row().w(s.column_width(ColumnTable::Startup, "state")).child(
                            text(if app.enabled { "On" } else { "Off" }).font(fonts.mono).color(if app.enabled {
                                rune_theme_opencode::scale("mint", k.dark, 8)
                            } else {
                                k.c.text_muted
                            }),
                        ))
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Startup, "impact"))
                                .child(text(app.impact.as_str()).font(fonts.mono_sm).color(k.c.text_muted)),
                        )
                        .child(row().w(s.column_width(ColumnTable::Startup, "provenance")).child(startup_provenance_cell(
                            k,
                            fonts,
                            app,
                            impact_available,
                        )))
                        .child(row().w(s.column_width(ColumnTable::Startup, "location")).clip_rounded(0.0).child(
                            text(app.location.clone()).font(fonts.mono_sm).color(k.c.text_muted).w_full().max_lines(1).truncate_fade(),
                        ))
                        .child(row().grow(1.0).min_w(0.0).clip_rounded(0.0).child(
                            text(app.command.clone()).font(fonts.mono_sm).color(k.c.text_muted).w_full().max_lines(1).truncate_fade(),
                        )),
                ),
        )
}

pub fn startup_workspace(s: &State, k: &Kit) -> El {
    let apps = &s.sample.startup_apps;
    let fonts = UiFonts::for_state(s);
    let row_h = row_h(s.font_size);
    let enabled = apps.iter().filter(|a| a.enabled).count();
    let disabled = apps.len().saturating_sub(enabled);
    let impact_available = s.sample.startup_impact == StartupImpactAvailability::Available;
    let high = if impact_available {
        apps.iter().filter(|a| a.impact == telemetry::StartupImpact::High).count().to_string()
    } else {
        "—".into()
    };

    let cards = row()
        .key("startup-cards")
        .w_full()
        .gap(10.0)
        .child(summary_card(k, &fonts, "startup-card-total", "Entries", format!("{}", apps.len())))
        .child(summary_card(k, &fonts, "startup-card-enabled", "Enabled", format!("{enabled}")))
        .child(summary_card(k, &fonts, "startup-card-disabled", "Disabled", format!("{disabled}")))
        .child(summary_card(k, &fonts, "startup-card-high", "High impact", high));

    let rows = visible_startup(apps, &s.startup_query.text, s.startup_filter, s.startup_sort, s.startup_sort_dir);
    let mut body = col().key("startup-body").w_full();
    if rows.is_empty() {
        body = body.child(
            row().key("startup-empty").w_full().h(48.0).px(12.0).center_y().child(
                text(if apps.is_empty() { "No startup entries found on this host." } else { "No startup entries match this filter." })
                    .font(fonts.ui)
                    .color(k.c.text_muted),
            ),
        );
    } else {
        for app in rows {
            body =
                body.child(startup_row(k, &fonts, row_h, s, app, s.selected_startup.as_deref() == Some(app.id.as_str()), impact_available));
        }
    }

    let selected = s.selected_startup.as_deref().and_then(|id| s.sample.startup(id));

    let detail = col()
        .key("startup-detail")
        .w(s.panel_width(PanelId::StartupDetail))
        .padding(14.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::StartupDetail, point);
        })
        .child(text("Details").font(fonts.ui_semi).color(k.c.text_base))
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(match selected {
            Some(app) => col()
                .w_full()
                .gap(8.0)
                .child(text(app.name.clone()).font(fonts.ui_semi).color(k.c.text_base))
                .child(text(app.command.clone()).font(fonts.mono_sm).color(k.c.text_muted).w_full().min_w(0.0).max_lines(3))
                .child(
                    text(format!("Location · {}", app.location))
                        .font(fonts.mono_sm)
                        .color(k.c.text_muted)
                        .w_full()
                        .min_w(0.0)
                        .max_lines(1)
                        .truncate_fade(),
                )
                .child(
                    text(format!("{} · Impact {}", if app.enabled { "Enabled" } else { "Disabled" }, app.impact.as_str()))
                        .font(fonts.mono_sm)
                        .color(k.c.text_muted)
                        .w_full()
                        .min_w(0.0)
                        .max_lines(1)
                        .truncate_fade(),
                )
                .child(if impact_available {
                    row()
                        .w_full()
                        .min_w(0.0)
                        .gap(8.0)
                        .center_y()
                        .child(text("Provenance").font(fonts.mono_sm).color(k.c.text_muted))
                        .child(provenance_badge(k, &fonts, app.impact.provenance(), "startup-detail-provenance"))
                } else {
                    text(s.sample.startup_impact.reason()).font(fonts.ui).color(k.c.text_muted).w_full().min_w(0.0).max_lines(4)
                })
                .child(
                    text(if app.publisher.is_empty() { "Publisher unknown".into() } else { format!("Publisher · {}", app.publisher) })
                        .font(fonts.mono_sm)
                        .color(k.c.text_muted)
                        .w_full()
                        .min_w(0.0)
                        .max_lines(1)
                        .truncate_fade(),
                )
                .child(
                    Button::new(if app.enabled { "Disable" } else { "Enable" })
                        .on_press(|s: &mut State| s.request_disable_selected_startup())
                        .build(k)
                        .key("startup-toggle")
                        .help(if app.origin.writable() {
                            "Turn this startup entry on or off"
                        } else {
                            "Machine startup entries need elevation"
                        }),
                ),
            None => col().w_full().child(text("Select a startup entry.").font(fonts.ui).color(k.c.text_muted)),
        });

    let table = col()
        .key("startup-table")
        .role("table")
        .label("Startup apps")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child({
            let mut header = row()
                .key("startup-header")
                .w_full()
                .h(row_h)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .on_secondary_press(|s: &mut State, point, _tx| {
                    s.open_page_menu(PageMenu::StartupHeader, point);
                })
                .child(el().w(3.0))
                .child(sort_header(k, &fonts, row_h, "Name", "startup-sort-name", StartupSortColumn::Name, s, "name"))
                .child(sort_header(k, &fonts, row_h, "State", "startup-sort-state", StartupSortColumn::State, s, "state"))
                .child(sort_header(k, &fonts, row_h, "Impact", "startup-sort-impact", StartupSortColumn::Impact, s, "impact"))
                .child(sort_header(
                    k,
                    &fonts,
                    row_h,
                    "Provenance",
                    "startup-sort-provenance",
                    StartupSortColumn::Provenance,
                    s,
                    "provenance",
                ))
                .child(sort_header(k, &fonts, row_h, "Location", "startup-sort-location", StartupSortColumn::Location, s, "location"))
                .child(sort_header_grow(k, &fonts, row_h, "Command", "startup-sort-command", StartupSortColumn::Command, s));
            if s.sample.startup_stale {
                header = header.child(super::provenance::stale_badge(k, &fonts, "stale-startup"));
            }
            header
        })
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(
            col()
                .key("startup-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body)
                .scroll_bar_styled(ScrollBarStyle::from_kit(k).always_visible()),
        );

    let mut page = col().key("content").grow(1.0).h_full().padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01).child(cards);
    if !impact_available {
        page = page.child(
            row()
                .key("startup-impact-banner")
                .w_full()
                .min_w(0.0)
                .padding(10.0)
                .radius(RADIUS)
                .fill(k.c.bg_deep)
                .border(1.0, k.c.border_muted)
                .child(text(s.sample.startup_impact.reason()).font(fonts.ui).color(k.c.text_muted).w_full().min_w(0.0).max_lines(3)),
        );
    }
    let table = table_with_menu(STARTUP_ROW_MENU, table, s.startup_menu.as_ref().map(|(_, point)| *point), k);
    page.child(
        row()
            .key("startup-split")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .min_w(0.0)
            .child(table)
            .child(panel_splitter(s, k, PanelId::StartupDetail))
            .child(detail),
    )
}
