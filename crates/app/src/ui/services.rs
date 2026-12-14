//! Services workspace: summary cards + filterable / sortable SCM table.

use rune::{El, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit};
use telemetry::{ServiceRow, ServiceSortColumn, ServiceStartType, ServiceStatus, visible_services};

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

fn sort_header(k: &Kit, label: &str, key: &str, col: ServiceSortColumn, s: &State, width: f32) -> El {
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
    row()
        .key(key)
        .w(width)
        .h(ROW_H)
        .center_y()
        .on_press(move |st: &mut State| st.set_service_sort(col))
        .role("columnheader")
        .help(format!("Sort by {label}"))
        .child(text(title).font(FONT_LABEL).color(if active { k.c.text_accent } else { k.c.text_muted }))
}

fn service_row(k: &Kit, svc: &ServiceRow, selected: bool) -> El {
    let name = svc.name.clone();
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep.alpha(0.0) };
    let status_color = match svc.status {
        ServiceStatus::Running => rune_theme_opencode::scale("mint", true, 8),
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
                .h(ROW_H)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(bg)
                .on_press(move |s: &mut State| s.selected_service = Some(name.clone()))
                .child(
                    row()
                        .w(180.0)
                        .clip_rounded(0.0)
                        .child(text(svc.display_name.clone()).font(FONT_UI).color(k.c.text_base).w_full().max_lines(1).truncate_fade()),
                )
                .child(
                    row()
                        .w(120.0)
                        .clip_rounded(0.0)
                        .child(text(svc.name.clone()).font(FONT_MONO_SM).color(k.c.text_muted).w_full().max_lines(1).truncate_fade()),
                )
                .child(row().w(88.0).child(text(svc.status.as_str()).font(FONT_MONO).color(status_color)))
                .child(row().w(96.0).child(text(svc.start_type.as_str()).font(FONT_MONO_SM).color(k.c.text_muted)))
                .child(
                    row().w(72.0).child(
                        text(match svc.pid {
                            Some(pid) => format!("{pid}"),
                            None => "—".into(),
                        })
                        .font(FONT_MONO)
                        .color(k.c.text_muted),
                    ),
                )
                .child(el().grow(1.0)),
        )
}

pub fn services_workspace(s: &State, k: &Kit) -> El {
    let services = &s.sample.services;
    let running = services.iter().filter(|r| r.status == ServiceStatus::Running).count();
    let stopped = services.iter().filter(|r| r.status == ServiceStatus::Stopped).count();
    let automatic = services.iter().filter(|r| r.start_type == telemetry::ServiceStartType::Automatic).count();

    let cards = row()
        .key("services-cards")
        .w_full()
        .gap(10.0)
        .child(summary_card(k, "services-card-total", "Services", format!("{}", services.len())))
        .child(summary_card(k, "services-card-running", "Running", format!("{running}")))
        .child(summary_card(k, "services-card-stopped", "Stopped", format!("{stopped}")))
        .child(summary_card(k, "services-card-auto", "Automatic", format!("{automatic}")));

    let rows = visible_services(services, &s.service_query.text, s.service_filter, s.service_sort, s.service_sort_dir);
    let mut body = col().key("services-body").w_full();
    if rows.is_empty() {
        body = body.child(
            row().key("services-empty").w_full().h(48.0).px(10.0).center_y().child(
                text(if services.is_empty() { "No services enumerated on this host." } else { "No services match this filter." })
                    .font(FONT_MONO_SM)
                    .color(k.c.text_muted),
            ),
        );
    } else {
        for svc in rows {
            body = body.child(service_row(k, svc, s.selected_service.as_deref() == Some(svc.name.as_str())));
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
                .on_press(|s: &mut State| s.stop_selected_service())
                .build(k)
                .key("service-stop");
            let restart = Button::new("Restart")
                .disabled(!can_restart)
                .on_press(|s: &mut State| s.restart_selected_service())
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
        .w(280.0)
        .padding(14.0)
        .gap(8.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text("Details").font(FONT_UI_SEMI).color(k.c.text_base))
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(match selected {
            Some(svc) => col()
                .w_full()
                .gap(8.0)
                .child(text(svc.display_name.clone()).font(FONT_UI_SEMI).color(k.c.text_base))
                .child(text(svc.name.clone()).font(FONT_MONO_SM).color(k.c.text_muted))
                .child(text(format!("{} · {}", svc.status.as_str(), svc.start_type.as_str())).font(FONT_MONO_SM).color(k.c.text_muted))
                .child(
                    text(match svc.pid {
                        Some(pid) => format!("PID {pid}"),
                        None => "No process".into(),
                    })
                    .font(FONT_MONO_SM)
                    .color(k.c.text_muted),
                )
                .child(
                    text(if svc.description.is_empty() { "No description from SCM.".into() } else { svc.description.clone() })
                        .font(FONT_UI)
                        .color(k.c.text_muted),
                )
                .child(el().w_full().h(1.0).fill(k.c.border_muted))
                .child(actions),
            None => col().w_full().child(text("Select a service.").font(FONT_UI).color(k.c.text_muted)),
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
        .child(
            row()
                .key("services-header")
                .w_full()
                .h(ROW_H)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(k.c.layer_01)
                .child(sort_header(k, "Display name", "service-sort-display", ServiceSortColumn::DisplayName, s, 180.0))
                .child(sort_header(k, "Service", "service-sort-name", ServiceSortColumn::Name, s, 120.0))
                .child(sort_header(k, "Status", "service-sort-status", ServiceSortColumn::Status, s, 88.0))
                .child(sort_header(k, "Startup", "service-sort-start", ServiceSortColumn::StartType, s, 96.0))
                .child(sort_header(k, "PID", "service-sort-pid", ServiceSortColumn::Pid, s, 72.0))
                .child(el().grow(1.0)),
        )
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(col().key("services-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(body));

    let mut page = col().key("content").grow(1.0).h_full().padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01);
    if s.sample.services_stale {
        page = page.child(super::provenance::stale_badge(k, "stale-services"));
    }
    page.child(cards).child(row().key("services-split").w_full().grow(1.0).min_h(0.0).min_w(0.0).gap(12.0).child(table).child(detail))
}
