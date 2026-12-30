//! Shell toolbars: Processes filters plus shared sampling controls.

use rune::{El, Spring, TextEdit, Tx, col, el, row, spacer, text};
use rune_kit::{Button, ButtonVariant, Kit, TextInput};
use telemetry::{ClassFilter, ProcessClass, ProcessView, ServiceFilter, StartupFilter};

use crate::State;
use crate::appearance::FontSize;
use crate::keymap::HotkeyAction;
use crate::ui::fonts::{UiFonts, control_h};

const TOOLBAR_H: f32 = 50.0;
const CHIP_SPRING: Spring = Spring::new(0.16, 0.0);

pub fn filter_chip(k: &Kit, fonts: &UiFonts, label: &str, key: &str, selected: bool, filter: ClassFilter) -> El {
    let bg = if selected { k.c.bg_accent } else { k.c.bg_deep };
    let fg = if selected { k.c.text_inverse } else { k.c.text_muted };
    row()
        .key(key)
        .h(26.0)
        .px(12.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(move |s: &mut State| s.class_filter = filter)
        .role("radio")
        .checked(selected)
        .help(match label {
            "All" => "Show every process",
            "Apps" => "Show apps",
            "Background" => "Show background processes",
            "System" => "Show system processes",
            _ => "Filter processes",
        })
        .child(text(label).font(fonts.label).color(fg))
}

fn view_chip(k: &Kit, fonts: &UiFonts, label: &str, key: &str, selected: bool, view: ProcessView) -> El {
    let bg = if selected { k.c.bg_accent } else { k.c.bg_deep };
    let fg = if selected { k.c.text_inverse } else { k.c.text_muted };
    row()
        .key(key)
        .h(26.0)
        .px(10.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(move |s: &mut State| s.set_process_view(view))
        .role("radio")
        .checked(selected)
        .help(match view {
            ProcessView::Tree => "Show processes by parent",
            ProcessView::Grouped => "Group processes by executable",
            ProcessView::List => "Show a flat process list",
        })
        .child(text(label).font(fonts.label).color(fg))
}

fn live_badge(s: &State, k: &Kit, fonts: &UiFonts) -> El {
    let badge_label = if s.paused { "Paused".to_string() } else { format!("Live · {:.1}s", s.sample_secs) };
    row()
        .key("live-badge")
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(9999.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(el().size(6.0, 6.0).radius(3.0).fill(if s.paused { k.c.text_muted } else { rune_theme_opencode::scale("mint", k.dark, 8) }))
        .child(text(badge_label).font(fonts.label).color(k.c.text_muted))
}

fn fallback_badge(k: &Kit, fonts: &UiFonts) -> El {
    row()
        .key("fallback-badge")
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(9999.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .help("Live counters failed to open. Numbers are sample data.")
        .child(el().size(6.0, 6.0).radius(3.0).fill(k.c.text_accent))
        .child(text("Sample data").font(fonts.label).color(k.c.text_accent))
}

fn sampling_badges(s: &State, k: &Kit, fonts: &UiFonts) -> El {
    let badges = row().gap(8.0).center_y().child(live_badge(s, k, fonts));
    if s.source.fallback_reason().is_some() { badges.child(fallback_badge(k, fonts)) } else { badges }
}

fn pause_button(s: &State, k: &Kit) -> El {
    // Short label keeps the filter bar dense; Settings still says "Pause Telemetry".
    Button::new(if s.paused { "Resume" } else { "Pause" })
        .on_press(|s: &mut State| s.toggle_paused())
        .build(k)
        .key("pause")
        .help(if s.paused { "Resume telemetry" } else { "Pause telemetry" })
        .help_keys(s.keymap.keycaps(HotkeyAction::Pause))
}

fn search_field(
    s: &State,
    edit: &TextEdit,
    k: &Kit,
    key: &'static str,
    placeholder: &str,
    label: &str,
    on_edit: impl for<'a> Fn(&'a mut State) -> &'a mut TextEdit + 'static,
) -> El {
    search_field_width(s, edit, k, key, placeholder, label, 280.0, on_edit)
}

#[allow(clippy::too_many_arguments)]
fn search_field_width(
    s: &State,
    edit: &TextEdit,
    k: &Kit,
    key: &'static str,
    placeholder: &str,
    label: &str,
    width: f32,
    on_edit: impl for<'a> Fn(&'a mut State) -> &'a mut TextEdit + 'static,
) -> El {
    let search_caps = s.keymap.keycaps(HotkeyAction::FocusSearch);
    let cmd_caps = s.keymap.keycaps(HotkeyAction::FocusSearchCmd);
    TextInput::new(edit)
        .placeholder(placeholder)
        .label(label)
        .leading_icon(k.glyph.search)
        .width(Some(width))
        .height(control_h(s.font_size, 32.0).max(32.0))
        .on_edit(on_edit)
        .build(k)
        // Distinct keys per section so Rune does not reuse one TextEdit model across Processes /
        // Startup / Services (shared "search" was wiping the other sections' queries).
        .key(key)
        .help("Focus filter")
        .help_keys(search_caps)
        .help_row("Focus filter")
        .help_keys(cmd_caps)
}

fn toolbar_shell(k: &Kit, s: &State) -> El {
    // One step lighter than the title strip so the filter bar reads as content chrome.
    row()
        .key("toolbar")
        .w_full()
        .h(control_h(s.font_size, TOOLBAR_H).max(TOOLBAR_H))
        .px(12.0)
        .gap(10.0)
        .center_y()
        .min_w(0.0)
        .fill(k.c.layer_01)
}

pub fn processes_toolbar(s: &State, k: &Kit) -> El {
    let fonts = UiFonts::for_state(s);
    let search = search_field_width(
        s,
        &s.process_query,
        k,
        "search-processes",
        "Filter by name, PID, or cmd",
        "Search processes",
        if s.font_size == FontSize::Large { 200.0 } else { 160.0 },
        |s: &mut State| &mut s.process_query,
    );

    let chips = row()
        .key("filter-chips")
        .role("radiogroup")
        .label("Process class")
        .gap(6.0)
        .center_y()
        .child(filter_chip(k, &fonts, "All", "chip-all", s.class_filter == ClassFilter::All, ClassFilter::All))
        .child(filter_chip(
            k,
            &fonts,
            "Apps",
            "chip-apps",
            s.class_filter == ClassFilter::Only(ProcessClass::App),
            ClassFilter::Only(ProcessClass::App),
        ))
        .child(filter_chip(
            k,
            &fonts,
            "Background",
            "chip-background",
            s.class_filter == ClassFilter::Only(ProcessClass::Background),
            ClassFilter::Only(ProcessClass::Background),
        ))
        .child(filter_chip(
            k,
            &fonts,
            "System",
            "chip-system",
            s.class_filter == ClassFilter::Only(ProcessClass::System),
            ClassFilter::Only(ProcessClass::System),
        ));

    let view = row()
        .key("view-chips")
        .role("radiogroup")
        .label("Process view")
        .gap(6.0)
        .center_y()
        .child(view_chip(k, &fonts, "List", "view-list", s.process_view == ProcessView::List, ProcessView::List))
        .child(view_chip(k, &fonts, "Tree", "view-tree", s.process_view == ProcessView::Tree, ProcessView::Tree))
        .child(view_chip(k, &fonts, "Groups", "view-groups", s.process_view == ProcessView::Grouped, ProcessView::Grouped));

    let columns = Button::new("Columns")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.request_columns_dialog())
        .build(k)
        .key("columns-button")
        .help("Choose which process columns are shown");

    let filters = row().key("toolbar-filters").gap(10.0).center_y().min_w(0.0).child(search).child(chips).child(view).child(columns);

    let inspector_toggle = Button::new(if s.inspector_open { "Hide" } else { "Inspector" })
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.inspector_open = !s.inspector_open)
        .build(k)
        .key("toggle-inspector")
        .help(if s.inspector_open { "Hide the process inspector" } else { "Show the process inspector" })
        .help_keys(s.keymap.keycaps(HotkeyAction::OpenInspector));

    let copy = Button::new("Copy")
        .variant(ButtonVariant::Ghost)
        .icon(k.glyph.copy)
        .on_press(|s: &mut State, tx: &mut Tx| {
            let rows = s.visible_process_rows();
            tx.copy(telemetry::processes_tsv(&rows));
        })
        .build(k)
        .key("copy-processes-tsv")
        .help("Copy visible process rows as TSV");

    let csv = Button::new("CSV")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State, tx: &mut Tx| {
            let rows = s.visible_process_rows();
            tx.copy(telemetry::processes_csv(&rows));
        })
        .build(k)
        .key("copy-processes-csv")
        .help("Copy visible process rows as CSV");

    let run = Button::new("Run")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.request_run_task();
            tx.focus("run-task-command", true);
        })
        .build(k)
        .key("run-new-task")
        .help("Run a new task");

    let end = Button::new("End Task")
        .variant(ButtonVariant::Danger)
        .disabled(s.selected_pid.is_none())
        .on_press(|s: &mut State| s.request_end_selected_task())
        .build(k)
        .key("end-task")
        .help("End the selected process")
        .help_keys(s.keymap.keycaps(HotkeyAction::EndTask));

    let actions = row()
        .key("toolbar-actions")
        .gap(8.0)
        .center_y()
        .min_w(0.0)
        .child(sampling_badges(s, k, &fonts))
        .child(pause_button(s, k))
        .child(run)
        .child(copy)
        .child(csv)
        .child(inspector_toggle)
        .child(end);

    // Columns plus the existing filters overflow a single 1280px Processes row.
    col()
        .key("toolbar")
        .w_full()
        .h(control_h(s.font_size, TOOLBAR_H) * 2.0)
        .px(12.0)
        .py(6.0)
        .gap(6.0)
        .min_w(0.0)
        .fill(k.c.layer_01)
        .child(filters)
        .child(row().key("toolbar-actions-row").w_full().gap(8.0).center_y().child(spacer()).child(actions))
}

/// Shared sampling toolbar for Performance / GPU / Settings.
pub fn section_toolbar(s: &State, k: &Kit, title: &str) -> El {
    let fonts = UiFonts::for_state(s);
    toolbar_shell(k, s)
        .child(text(title).font(fonts.ui_semi).color(k.c.text_base))
        .child(spacer())
        .child(sampling_badges(s, k, &fonts))
        .child(pause_button(s, k))
}

fn startup_chip(k: &Kit, fonts: &UiFonts, label: &str, key: &str, selected: bool, filter: StartupFilter) -> El {
    let bg = if selected { k.c.bg_accent } else { k.c.bg_deep };
    let fg = if selected { k.c.text_inverse } else { k.c.text_muted };
    row()
        .key(key)
        .h(26.0)
        .px(12.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(move |s: &mut State| s.startup_filter = filter)
        .role("radio")
        .checked(selected)
        .help(format!("Show {label} startup apps"))
        .child(text(label).font(fonts.label).color(fg))
}

fn service_chip(k: &Kit, fonts: &UiFonts, label: &str, key: &str, selected: bool, filter: ServiceFilter) -> El {
    let bg = if selected { k.c.bg_accent } else { k.c.bg_deep };
    let fg = if selected { k.c.text_inverse } else { k.c.text_muted };
    row()
        .key(key)
        .h(26.0)
        .px(12.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(move |s: &mut State| s.service_filter = filter)
        .role("radio")
        .checked(selected)
        .help(format!("Show {label} services"))
        .child(text(label).font(fonts.label).color(fg))
}

pub fn startup_toolbar(s: &State, k: &Kit) -> El {
    let fonts = UiFonts::for_state(s);
    let search = search_field(
        s,
        &s.startup_query,
        k,
        "search-startup",
        "Filter by name, command, or location",
        "Search startup apps",
        |s: &mut State| &mut s.startup_query,
    );

    let chips = row()
        .key("startup-filter-chips")
        .role("radiogroup")
        .label("Startup filter")
        .gap(6.0)
        .center_y()
        .child(startup_chip(k, &fonts, "All", "chip-startup-all", s.startup_filter == StartupFilter::All, StartupFilter::All))
        .child(startup_chip(
            k,
            &fonts,
            "Enabled",
            "chip-startup-enabled",
            s.startup_filter == StartupFilter::Enabled,
            StartupFilter::Enabled,
        ))
        .child(startup_chip(
            k,
            &fonts,
            "Disabled",
            "chip-startup-disabled",
            s.startup_filter == StartupFilter::Disabled,
            StartupFilter::Disabled,
        ));

    toolbar_shell(k, s).child(search).child(chips).child(spacer()).child(sampling_badges(s, k, &fonts)).child(pause_button(s, k))
}

pub fn services_toolbar(s: &State, k: &Kit) -> El {
    let fonts = UiFonts::for_state(s);
    let search =
        search_field(s, &s.service_query, k, "search-services", "Filter by name or description", "Search services", |s: &mut State| {
            &mut s.service_query
        });

    let chips = row()
        .key("service-filter-chips")
        .role("radiogroup")
        .label("Service filter")
        .gap(6.0)
        .center_y()
        .child(service_chip(k, &fonts, "All", "chip-service-all", s.service_filter == ServiceFilter::All, ServiceFilter::All))
        .child(service_chip(
            k,
            &fonts,
            "Running",
            "chip-service-running",
            s.service_filter == ServiceFilter::Running,
            ServiceFilter::Running,
        ))
        .child(service_chip(
            k,
            &fonts,
            "Stopped",
            "chip-service-stopped",
            s.service_filter == ServiceFilter::Stopped,
            ServiceFilter::Stopped,
        ))
        .child(service_chip(
            k,
            &fonts,
            "Automatic",
            "chip-service-auto",
            s.service_filter == ServiceFilter::Automatic,
            ServiceFilter::Automatic,
        ))
        .child(service_chip(k, &fonts, "Manual", "chip-service-manual", s.service_filter == ServiceFilter::Manual, ServiceFilter::Manual));

    toolbar_shell(k, s).child(search).child(chips).child(spacer()).child(sampling_badges(s, k, &fonts)).child(pause_button(s, k))
}

pub fn network_toolbar(s: &State, k: &Kit) -> El {
    let fonts = UiFonts::for_state(s);
    let search = search_field(
        s,
        &s.socket_query,
        k,
        "search-sockets",
        "Filter sockets by process, IP, or port",
        "Search sockets",
        |s: &mut State| &mut s.socket_query,
    );

    toolbar_shell(k, s)
        .child(text("Network").font(fonts.ui_semi).color(k.c.text_base))
        .child(search)
        .child(spacer())
        .child(sampling_badges(s, k, &fonts))
        .child(pause_button(s, k))
}
