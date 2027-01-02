//! Services workspace: summary cards + filterable / sortable SCM table.

use rune::{El, ScrollSpec, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit, ScrollBar, ScrollBarStyle};
use telemetry::{ServiceRow, ServiceSortColumn, ServiceStartType, ServiceStatus, visible_services};

use crate::PageMenu;
use crate::State;
use crate::settings_file::{ColumnTable, PanelId};
use crate::ui::context_menu::{SERVICE_ROW_MENU, table_with_menu};
use crate::ui::fonts::{UiFonts, row_h};
use crate::ui::panel_splitter;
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
fn sort_header(k: &Kit, fonts: &UiFonts, row_h: f32, label: &str, key: &str, col: ServiceSortColumn, s: &State, id: &'static str) -> El {
    let active = s.service_sort == col;
    let mark = if active {
        match s.service_sort_dir {
            telemetry::SortDir::Asc => " ↑",
            telemetry::SortDir::Desc => " ↓",
        }
    } else {
        ""
    };
    let title = format!("{label}{mark}");
    let width = s.column_width(ColumnTable::Services, id);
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
                .on_press(move |st: &mut State| st.set_service_sort(col))
                .role("columnheader")
                .help(format!("Sort by {label}"))
                .child(text(title).font(fonts.label).color(if active { k.c.text_accent } else { k.c.text_muted })),
        )
        .child(column_resize_handle(s, k, ColumnTable::Services, id))
}

fn service_row(k: &Kit, fonts: &UiFonts, row_h: f32, s: &State, svc: &ServiceRow, selected: bool) -> El {
    let name = svc.name.clone();
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let name_font = if selected { fonts.ui_semi } else { fonts.ui };
    let status_color = match svc.status {
        ServiceStatus::Running => rune_theme_opencode::scale("mint", k.dark, 8),
        ServiceStatus::Stopped => k.c.text_muted,
        _ => k.c.text_base,
    };
    col()
        .key(format!("service-{}", svc.name))
        .w_full()
        .role("row")
        .label(svc.display_name.clone())
        .help(format!("{}, {}", svc.display_name, svc.status.as_str()))
        .child(
            row()
                .w_full()
                .h(row_h)
                .fill(bg)
                .on_press({
                    let name = name.clone();
                    move |s: &mut State| s.selected_service = Some(name.clone())
                })
                .on_secondary_press({
                    let name = svc.name.clone();
                    move |s: &mut State, point, _tx| s.open_service_menu(name.clone(), point)
                })
                .child(el().w(3.0).h_full().fill(if selected { k.c.bg_accent } else { k.c.bg_deep.alpha(0.0) }))
                .child(
                    row()
                        .grow(1.0)
                        .h_full()
                        .px(10.0)
                        .gap(8.0)
                        .center_y()
                        .child(row().w(s.column_width(ColumnTable::Services, "display")).clip_rounded(0.0).child(
                            text(svc.display_name.clone()).font(name_font).color(k.c.text_base).w_full().max_lines(1).truncate_fade(),
                        ))
                        .child(
                            row().w(s.column_width(ColumnTable::Services, "name")).clip_rounded(0.0).child(
                                text(svc.name.clone()).font(fonts.mono_sm).color(k.c.text_muted).w_full().max_lines(1).truncate_fade(),
                            ),
                        )
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Services, "status"))
                                .child(text(svc.status.as_str()).font(fonts.mono).color(status_color)),
                        )
                        .child(
                            row()
                                .w(s.column_width(ColumnTable::Services, "startup"))
                                .child(text(svc.start_type.as_str()).font(fonts.mono_sm).color(k.c.text_muted)),
                        )
                        .child(
                            row().w(s.column_width(ColumnTable::Services, "pid")).child(
                                text(match svc.pid {
                                    Some(pid) => format!("{pid}"),
                                    None => "—".into(),
                                })
                                .font(fonts.mono)
                                .color(k.c.text_muted),
                            ),
                        )
                        .child(el().grow(1.0)),
                ),
        )
}

pub fn services_workspace(s: &State, k: &Kit) -> El {
    let services = &s.sample.services;
    let fonts = UiFonts::for_state(s);
    let row_h = row_h(s.font_size);
    let running = services.iter().filter(|r| r.status == ServiceStatus::Running).count();
    let stopped = services.iter().filter(|r| r.status == ServiceStatus::Stopped).count();
    let automatic = services.iter().filter(|r| r.start_type == telemetry::ServiceStartType::Automatic).count();

    let cards = row()
        .key("services-cards")
        .w_full()
        .gap(10.0)
        .child(summary_card(k, &fonts, "services-card-total", "Services", format!("{}", services.len())))
        .child(summary_card(k, &fonts, "services-card-running", "Running", format!("{running}")))
        .child(summary_card(k, &fonts, "services-card-stopped", "Stopped", format!("{stopped}")))
        .child(summary_card(k, &fonts, "services-card-auto", "Automatic", format!("{automatic}")));

    let rows = visible_services(services, &s.service_query.text, s.service_filter, s.service_sort, s.service_sort_dir);
    let mut body = col().key("services-body").w_full();
    if rows.is_empty() {
        body = body.child(
            row().key("services-empty").w_full().h(48.0).px(12.0).center_y().child(
                text(if services.is_empty() { "No services enumerated on this host." } else { "No services match this filter." })
                    .font(fonts.ui)
                    .color(k.c.text_muted),
            ),
        );
    } else {
        for svc in rows {
            body = body.child(service_row(k, &fonts, row_h, s, svc, s.selected_service.as_deref() == Some(svc.name.as_str())));
        }
    }

    let selected = s.selected_service.as_deref().and_then(|name| s.sample.service(name));

    let actions = match selected {
        Some(svc) => {
            let can_start = matches!(svc.status, ServiceStatus::Stopped | ServiceStatus::Paused);
            let can_stop = matches!(svc.status, ServiceStatus::Running | ServiceStatus::Paused);
            let can_restart = matches!(svc.status, ServiceStatus::Running | ServiceStatus::Paused | ServiceStatus::Stopped);
            let can_enable = svc.start_type != ServiceStartType::Automatic;
            let start = Button::new("Start")
                .disabled(!can_start)
                .on_press(|s: &mut State| s.start_selected_service())
                .build(k)
                .key("service-start");
            let stop = Button::new("Stop")
                .variant(ButtonVariant::Danger)
                .disabled(!can_stop)
                .on_press(|s: &mut State| s.request_stop_selected_service())
                .build(k)
                .key("service-stop");
            let restart = Button::new("Restart")
                .disabled(!can_restart)
                .on_press(|s: &mut State| s.request_restart_selected_service())
                .build(k)
                .key("service-restart");
            let enable = Button::new("Automatic")
                .variant(ButtonVariant::Outline)
                .disabled(!can_enable)
                .on_press(|s: &mut State| s.enable_selected_service(true))
                .build(k)
                .key("service-enable");
            let manual = Button::new("Manual")
                .variant(ButtonVariant::Outline)
                .disabled(svc.start_type == ServiceStartType::Manual)
                .on_press(|s: &mut State| s.set_selected_start_type(ServiceStartType::Manual))
                .build(k)
                .key("service-start-manual");
            let disabled_start = Button::new("Disabled")
                .variant(ButtonVariant::Outline)
                .disabled(svc.start_type == ServiceStartType::Disabled)
                .on_press(|s: &mut State| s.set_selected_start_type(ServiceStartType::Disabled))
                .build(k)
                .key("service-start-disabled");
            col()
                .key("services-actions")
                .w_full()
                .gap(8.0)
                .child(start)
                .child(stop)
                .child(restart)
                .child(enable)
                .child(manual)
                .child(disabled_start)
        }
        None => col().key("services-actions").w_full(),
    };

    let detail = col()
        .key("services-detail")
        .w(s.panel_width(PanelId::ServicesDetail))
        .padding(14.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::ServiceDetail, point);
        })
        .child(text("Details").font(fonts.ui_semi).color(k.c.text_base))
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(match selected {
            Some(svc) => col()
                .w_full()
                .gap(8.0)
                .child(text(svc.display_name.clone()).font(fonts.ui_semi).color(k.c.text_base))
                .child(text(svc.name.clone()).font(fonts.mono_sm).color(k.c.text_muted))
                .child(text(format!("{} · {}", svc.status.as_str(), svc.start_type.as_str())).font(fonts.mono_sm).color(k.c.text_muted))
                .child(
                    text(match svc.pid {
                        Some(pid) => format!("PID {pid}"),
                        None => "No process".into(),
                    })
                    .font(fonts.mono_sm)
                    .color(k.c.text_muted),
                )
                .child(
                    text(if svc.description.is_empty() { "No description from SCM.".into() } else { svc.description.clone() })
                        .font(fonts.ui)
                        .color(k.c.text_muted),
                )
                .child(el().w_full().h(1.0).fill(k.c.border_muted))
                .child(actions),
            None => col().w_full().child(text("Select a service.").font(fonts.ui).color(k.c.text_muted)),
        });

    let table = col()
        .key("services-table")
        .role("table")
        .label("Services")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child({
            let mut header = row()
                .key("services-header")
                .w_full()
                .h(row_h)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .on_secondary_press(|s: &mut State, point, _tx| {
                    s.open_page_menu(PageMenu::ServiceHeader, point);
                })
                .child(el().w(3.0))
                .child(sort_header(k, &fonts, row_h, "Display name", "service-sort-display", ServiceSortColumn::DisplayName, s, "display"))
                .child(sort_header(k, &fonts, row_h, "Service", "service-sort-name", ServiceSortColumn::Name, s, "name"))
                .child(sort_header(k, &fonts, row_h, "Status", "service-sort-status", ServiceSortColumn::Status, s, "status"))
                .child(sort_header(k, &fonts, row_h, "Startup", "service-sort-start", ServiceSortColumn::StartType, s, "startup"))
                .child(sort_header(k, &fonts, row_h, "PID", "service-sort-pid", ServiceSortColumn::Pid, s, "pid"))
                .child(el().grow(1.0));
            if s.sample.services_stale {
                header = header.child(super::provenance::stale_badge(k, &fonts, "stale-services"));
            }
            header
        })
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(
            col()
                .key("services-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body)
                .scroll_bar_styled(ScrollBarStyle::from_kit(k).always_visible()),
        );

    let page = col().key("content").grow(1.0).h_full().padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01);
    let table = table_with_menu(SERVICE_ROW_MENU, table, s.service_menu.as_ref().map(|(_, point)| *point), k);
    page.child(cards).child(
        row()
            .key("services-split")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .min_w(0.0)
            .child(table)
            .child(panel_splitter(s, k, PanelId::ServicesDetail))
            .child(detail),
    )
}
