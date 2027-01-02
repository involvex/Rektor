//! Hot-patchable shell. Prefer editing function bodies under `rune dev`.

use rune::{Cx, El, Spring, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, TextInput, Toast, ToastRegion, WindowTitlebar, root};

use telemetry::SortColumn;

use crate::State;
use crate::settings_file::PanelId;
use crate::ui::fonts::UiFonts;
use crate::ui::{
    gpu_workspace, inspector_panel, metric_strip, network_toolbar, network_workspace, panel_splitter, performance_workspace,
    process_table_with_menu, processes_toolbar, push_page_menu, push_process_row_menu, push_service_row_menu, push_socket_row_menu,
    push_startup_row_menu, section_toolbar, services_toolbar, services_workspace, settings_workspace, startup_toolbar, startup_workspace,
};

const RADIUS: f32 = 6.0;
const NAV_SPRING: Spring = Spring::new(0.16, 0.0);

fn nav_item(s: &State, k: &Kit, fonts: &UiFonts, section: &crate::NavSection, selected: bool, position: usize) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_base.alpha(0.0) };
    let id = section.id;
    row()
        .key(section.key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(RADIUS)
        .fill(bg)
        .motion(NAV_SPRING)
        .on_press(move |s: &mut State| s.set_section(id))
        .on_secondary_press(move |s: &mut State, point, _tx| {
            s.open_page_menu(crate::PageMenu::Sidebar(id), point);
        })
        .role("tab")
        .checked(selected)
        .label(section.label)
        .help(format!("Open {}", section.label))
        .help_keys(s.keymap.keycaps(crate::keymap::HotkeyAction::Section((position as u8).saturating_add(1))))
        .child(el().size(8.0, 8.0).radius(4.0).fill(if selected { k.c.bg_accent } else { k.c.border_base }))
        .child(text(section.label).font(if selected { fonts.ui_semi } else { fonts.ui_nav }).color(if selected {
            k.c.text_base
        } else {
            k.c.text_muted
        }))
}

fn sidebar(s: &State, k: &Kit, fonts: &UiFonts, active: usize) -> El {
    let mut side = col()
        .key("sidebar")
        .w(s.panel_width(PanelId::Sidebar))
        .h_full()
        .padding(8.0)
        .gap(4.0)
        .fill(k.c.bg_base)
        .role("navigation")
        .label("Sections");
    for (position, section) in crate::visible_nav(cfg!(windows)).enumerate() {
        side = side.child(nav_item(s, k, fonts, section, active == section.id, position));
    }
    side
}

fn column_can_move(s: &State, col: SortColumn, up: bool) -> bool {
    if col == SortColumn::Name || col == SortColumn::Cmd {
        return false;
    }
    let Some(index) = s.process_columns.iter().position(|item| *item == col) else {
        return false;
    };
    if up {
        index > 1
    } else {
        let next = index + 1;
        next < s.process_columns.len() && s.process_columns[next] != SortColumn::Cmd
    }
}

fn column_chooser_row(s: &State, k: &Kit, col: SortColumn) -> El {
    let id = col.file_id();
    let visible = s.process_columns.contains(&col);
    let pinned = col == SortColumn::Name;
    let toggle_label = if visible { "Shown" } else { "Hidden" };
    let toggle = Button::new(toggle_label)
        .variant(ButtonVariant::Ghost)
        .disabled(pinned)
        .on_press(move |s: &mut State| s.set_process_column_visible(col, !visible))
        .build(k)
        .key(format!("column-toggle-{id}"))
        .role("switch")
        .checked(visible)
        .help(if pinned {
            "Process stays visible".into()
        } else if visible {
            format!("Hide {}", col.label())
        } else {
            format!("Show {}", col.label())
        });
    let up = Button::new("Up")
        .variant(ButtonVariant::Ghost)
        .disabled(!column_can_move(s, col, true))
        .on_press(move |s: &mut State| s.move_process_column(col, true))
        .build(k)
        .key(format!("column-up-{id}"))
        .help(format!("Move {} up", col.label()));
    let down = Button::new("Down")
        .variant(ButtonVariant::Ghost)
        .disabled(!column_can_move(s, col, false))
        .on_press(move |s: &mut State| s.move_process_column(col, false))
        .build(k)
        .key(format!("column-down-{id}"))
        .help(format!("Move {} down", col.label()));
    row()
        .key(format!("column-row-{id}"))
        .w_full()
        .h(32.0)
        .gap(8.0)
        .center_y()
        .child(text(col.label()).font(UiFonts::for_state(s).ui).color(k.c.text_base).grow(1.0).min_w(0.0))
        .child(toggle)
        .child(up)
        .child(down)
}

fn columns_dialog(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let mut body = col().key("columns-dialog-body").w_full().gap(6.0).child(
        text("Process stays first. Command stays last when it is shown. Changes apply immediately.")
            .font(UiFonts::for_state(s).ui)
            .color(k.c.text_muted),
    );
    for col in &s.process_columns {
        body = body.child(column_chooser_row(s, k, *col));
    }
    for col in SortColumn::ALL {
        if !s.process_columns.contains(&col) {
            body = body.child(column_chooser_row(s, k, col));
        }
    }
    let footer = row()
        .gap(8.0)
        .child(
            Button::new("Reset columns")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.reset_process_columns())
                .build(k)
                .key("columns-reset")
                .help("Restore the default process columns and column widths"),
        )
        .child(
            Button::new("Close")
                .on_press(|s: &mut State| s.cancel_columns_dialog())
                .build(k)
                .key("columns-close")
                .help("Close the column chooser"),
        );
    Dialog::new("columns-dialog", "Columns")
        .description("Show, hide, and reorder the Processes table columns.")
        .open(s.columns_dialog_open)
        .fit()
        .body_padded(true)
        .on_close(|s: &mut State| s.cancel_columns_dialog())
        .child(body)
        .footer(footer)
        .build(k, layer);
}

fn processes_workspace(s: &State, k: &Kit) -> El {
    let mut split = row().key("workspace-split").w_full().grow(1.0).min_h(0.0).min_w(0.0).child(process_table_with_menu(s, k));
    if s.inspector_open {
        split = split.child(panel_splitter(s, k, PanelId::Inspector)).child(inspector_panel(s, k));
    }

    // grow+min_w so the pane shares the body row with the fixed sidebar instead of
    // requesting full window width and clipping the right edge.
    col().key("content").grow(1.0).h_full().padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01).child(metric_strip(s, k)).child(split)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = crate::appearance::resolve(s, cx.system_dark());
    let fonts = UiFonts::for_state(s);
    let mut layer = Vec::new();
    let [top, right, bottom, left] = cx.safe_area();
    let bottom_pad = bottom.max(cx.keyboard_inset());

    let insets = cx.chrome_insets();
    let mut titlebar = WindowTitlebar::from_insets(insets).title(crate::TITLE).fill(k.c.bg_deep);
    if insets.height <= 0.0 {
        titlebar = titlebar.height(28.0);
    }
    let title_strip = titlebar.build(k).on_secondary_press(|s: &mut State, point, _tx| {
        s.open_page_menu(crate::PageMenu::Titlebar, point);
    });

    // Startup Apps and Services are Windows-only; a stale id falls back to Settings.
    let active = crate::active_section(s.section, cfg!(windows));
    let toolbar = match active {
        crate::SECTION_PROCESSES => processes_toolbar(s, k),
        crate::SECTION_PERFORMANCE => section_toolbar(s, k, "Performance"),
        crate::SECTION_GPU => section_toolbar(s, k, "GPU & NPU"),
        crate::SECTION_NETWORK => network_toolbar(s, k),
        crate::SECTION_STARTUP => startup_toolbar(s, k),
        crate::SECTION_SERVICES => services_toolbar(s, k),
        _ => section_toolbar(s, k, "Settings"),
    };
    let side = sidebar(s, k, &fonts, active);

    let content = match active {
        crate::SECTION_PROCESSES => processes_workspace(s, k),
        crate::SECTION_PERFORMANCE => performance_workspace(s, k),
        crate::SECTION_GPU => gpu_workspace(s, k),
        crate::SECTION_NETWORK => network_workspace(s, k),
        crate::SECTION_STARTUP => startup_workspace(s, k),
        crate::SECTION_SERVICES => services_workspace(s, k),
        _ => settings_workspace(s, k),
    };
    let content = crate::ui::context_menu::table_with_menu("page-menu", content, s.page_menu.as_ref().map(|(_, point)| *point), k);

    // Toolbar lives in the content column (design mock), not full-width over the sidebar.
    let pane = col()
        .key("pane")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .min_w(0.0)
        .child(toolbar.on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(crate::PageMenu::Toolbar, point);
        }))
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(content);

    let body =
        row().key("body").w_full().grow(1.0).min_h(0.0).min_w(0.0).child(side).child(panel_splitter(s, k, PanelId::Sidebar)).child(pane);

    let shell = col().w_full().h_full().pt(top).pr(right).pb(bottom_pad).pl(left).fill(k.c.bg_base).child(title_strip).child(body);

    let subtree_len = s.selected_pid.map(|pid| telemetry::subtree_pids(&s.sample.processes, pid).len()).unwrap_or(0);
    let child_count = subtree_len.saturating_sub(1);
    let description = s
        .selected_pid
        .and_then(|pid| s.sample.process(pid).map(|p| format!("End \"{}\" (PID {pid})? This cannot be undone.", p.name)))
        .unwrap_or_else(|| "End the selected process? This cannot be undone.".into());
    let description = if child_count > 0 {
        format!("{description} End tree also ends {child_count} child process{}.", if child_count == 1 { "" } else { "es" })
    } else {
        description
    };
    let mut footer = row().gap(8.0).child(
        Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(|s: &mut State| s.cancel_end_task()).build(k).key("end-task-cancel"),
    );
    if child_count > 0 {
        footer = footer.child(
            Button::new("End tree")
                .variant(ButtonVariant::Danger)
                .on_press(|s: &mut State| s.end_selected_tree())
                .build(k)
                .key("end-task-tree"),
        );
    }
    let footer = footer.child(
        Button::new("End Task")
            .variant(ButtonVariant::Danger)
            .on_press(|s: &mut State| s.end_selected_task())
            .build(k)
            .key("end-task-confirm"),
    );
    Dialog::new("end-task-dialog", "End Task")
        .description(description)
        .open(s.end_task_confirm)
        .fit()
        .on_close(|s: &mut State| s.cancel_end_task())
        .footer(footer)
        .build(k, &mut layer);

    let run_ready = s.run_task_ready();
    let run_footer = row()
        .gap(8.0)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.cancel_run_task())
                .build(k)
                .key("run-task-cancel"),
        )
        .child(Button::new("Run").disabled(!run_ready).on_press(|s: &mut State| s.confirm_run_task()).build(k).key("run-task-confirm"));
    columns_dialog(s, k, &mut layer);

    Dialog::new("run-task-dialog", "Run new task")
        .description("Type a program name or path. Arguments after the first token are passed through.")
        .open(s.run_task_open)
        .fit()
        .body_padded(true)
        .on_close(|s: &mut State| s.cancel_run_task())
        .child(
            TextInput::new(&s.run_task_command)
                .placeholder(if cfg!(windows) { "notepad.exe" } else { "/bin/true" })
                .label("Command")
                .width(Some(360.0))
                .height(32.0)
                .on_edit(|s: &mut State| &mut s.run_task_command)
                .build(k)
                .key("run-task-command"),
        )
        .footer(run_footer)
        .build(k, &mut layer);

    push_process_row_menu(s, k, &mut layer);
    push_socket_row_menu(s, k, &mut layer);
    push_startup_row_menu(s, k, &mut layer);
    push_service_row_menu(s, k, &mut layer);
    push_page_menu(s, k, &mut layer);

    if let Some((kind, target)) = s.pending_confirm.as_ref() {
        match kind {
            crate::ConfirmKind::StopService | crate::ConfirmKind::RestartService => {
                let restart = matches!(kind, crate::ConfirmKind::RestartService);
                let display = s.sample.service(target).map(|svc| svc.display_name.clone()).unwrap_or_else(|| target.clone());
                let title = if restart { "Restart service" } else { "Stop service" };
                let description =
                    if restart { format!("Restart \"{display}\" ({target})?") } else { format!("Stop \"{display}\" ({target})?") };
                let confirm_label = if restart { "Restart" } else { "Stop" };
                let footer = row()
                    .gap(8.0)
                    .child(
                        Button::new("Cancel")
                            .variant(ButtonVariant::Ghost)
                            .on_press(|s: &mut State| s.cancel_pending_confirm())
                            .build(k)
                            .key("service-confirm-cancel"),
                    )
                    .child(
                        Button::new(confirm_label)
                            .variant(ButtonVariant::Danger)
                            .on_press(|s: &mut State| s.confirm_pending())
                            .build(k)
                            .key("service-confirm-confirm"),
                    );
                Dialog::new("service-confirm-dialog", title)
                    .description(description)
                    .open(true)
                    .fit()
                    .on_close(|s: &mut State| s.cancel_pending_confirm())
                    .footer(footer)
                    .build(k, &mut layer);
            }
            crate::ConfirmKind::DisableStartup => {
                let name = s.sample.startup(target).map(|app| app.name.clone()).unwrap_or_else(|| target.clone());
                let footer = row()
                    .gap(8.0)
                    .child(
                        Button::new("Cancel")
                            .variant(ButtonVariant::Ghost)
                            .on_press(|s: &mut State| s.cancel_pending_confirm())
                            .build(k)
                            .key("startup-confirm-cancel"),
                    )
                    .child(
                        Button::new("Disable")
                            .variant(ButtonVariant::Danger)
                            .on_press(|s: &mut State| s.confirm_pending())
                            .build(k)
                            .key("startup-confirm-confirm"),
                    );
                Dialog::new("startup-confirm-dialog", "Disable startup app")
                    .description(format!("Disable \"{name}\" at startup?"))
                    .open(true)
                    .fit()
                    .on_close(|s: &mut State| s.cancel_pending_confirm())
                    .footer(footer)
                    .build(k, &mut layer);
            }
            crate::ConfirmKind::CloseSocket => {
                let sock = s.sample.sockets.iter().find(|sock| crate::ui::socket_identity(sock) == *target);
                let name = sock.map(|row| row.process_name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| target.clone());
                let local = sock.map(|row| row.local_addr.clone()).unwrap_or_default();
                let remote = sock.map(|row| row.remote_addr.clone()).unwrap_or_default();
                let footer = row()
                    .gap(8.0)
                    .child(
                        Button::new("Cancel")
                            .variant(ButtonVariant::Ghost)
                            .on_press(|s: &mut State| s.cancel_pending_confirm())
                            .build(k)
                            .key("socket-confirm-cancel"),
                    )
                    .child(
                        Button::new("Close")
                            .variant(ButtonVariant::Danger)
                            .on_press(|s: &mut State| s.confirm_pending())
                            .build(k)
                            .key("socket-confirm-confirm"),
                    );
                Dialog::new("socket-confirm-dialog", "Close connection")
                    .description(format!("Close {name} {local} → {remote}?"))
                    .open(true)
                    .fit()
                    .on_close(|s: &mut State| s.cancel_pending_confirm())
                    .footer(footer)
                    .build(k, &mut layer);
            }
        }
    }

    if let Some(toast) = s.service_toast.as_ref() {
        let mut t = Toast::new("service-toast", toast.title.clone()).description(toast.description.clone()).on_close(|s: &mut State| {
            s.dismiss_service_toast();
        });
        if toast.is_error {
            t = t.role("alert");
        }
        layer.push(ToastRegion::new().toast(t.build(k)).build(k));
    }

    root(shell, layer)
}
