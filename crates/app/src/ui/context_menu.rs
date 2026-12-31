//! Row context menus. Overlay mounts in the root layer, not inside the table.

use rune::{El, PointerPress, Tx, el};
use rune_kit::{Kit, MenuEntry, MenuItem, context_menu};
use telemetry::{ProcessPriority, ServiceStartType, ServiceStatus, query_process_efficiency_mode, query_process_priority, subtree_pids};

use crate::State;
use crate::ui::socket_identity;
use crate::ui::table::process_table;

pub const PROCESS_ROW_MENU: &str = "process-row-menu";
pub const SOCKET_ROW_MENU: &str = "socket-row-menu";
pub const STARTUP_ROW_MENU: &str = "startup-row-menu";
pub const SERVICE_ROW_MENU: &str = "service-row-menu";

fn priority_item_key(priority: ProcessPriority) -> &'static str {
    match priority {
        ProcessPriority::Idle => "ctx-priority-idle",
        ProcessPriority::BelowNormal => "ctx-priority-below",
        ProcessPriority::Normal => "ctx-priority-normal",
        ProcessPriority::AboveNormal => "ctx-priority-above",
        ProcessPriority::High => "ctx-priority-high",
        ProcessPriority::Realtime => "ctx-priority-realtime",
    }
}

fn start_type_item_key(kind: ServiceStartType) -> &'static str {
    match kind {
        ServiceStartType::Automatic => "svc-starttype-automatic",
        ServiceStartType::Manual => "svc-starttype-manual",
        ServiceStartType::Disabled => "svc-starttype-disabled",
        ServiceStartType::Boot | ServiceStartType::System | ServiceStartType::Unknown => "svc-starttype-other",
    }
}

/// Wrap a table so the split context menu has a stable trigger.
pub fn table_with_menu(key: &str, table: El, point: Option<PointerPress>, k: &Kit) -> El {
    context_menu(key, table, point).build_trigger(k).grow(1.0).min_w(0.0).min_h(0.0)
}

/// Wrap the Processes table so the split context menu has a stable trigger.
pub fn process_table_with_menu(s: &State, k: &Kit) -> El {
    let point = s.process_menu.map(|(_, point)| point);
    table_with_menu(PROCESS_ROW_MENU, process_table(s, k), point, k)
}

fn with_live_menu_pid(s: &mut State, act: impl FnOnce(&mut State, u32)) {
    let pid = s.live_process_menu_pid();
    s.close_process_menu();
    if let Some(pid) = pid {
        s.selected_pid = Some(pid);
        act(s, pid);
    }
}

fn with_live_socket(s: &mut State, act: impl FnOnce(&mut State, String)) {
    let identity = s.live_socket_menu_identity().map(str::to_string);
    s.close_socket_menu();
    if let Some(identity) = identity {
        act(s, identity);
    }
}

fn with_live_startup(s: &mut State, act: impl FnOnce(&mut State, String)) {
    let id = s.live_startup_menu_id().map(str::to_string);
    s.close_startup_menu();
    if let Some(id) = id {
        s.selected_startup = Some(id.clone());
        act(s, id);
    }
}

fn with_live_service(s: &mut State, act: impl FnOnce(&mut State, String)) {
    let name = s.live_service_menu_name().map(str::to_string);
    s.close_service_menu();
    if let Some(name) = name {
        s.selected_service = Some(name.clone());
        act(s, name);
    }
}

fn remote_copyable(remote: &str) -> bool {
    !remote.is_empty() && remote != "—"
}

/// Push the open Processes row menu into the root overlay layer.
pub fn push_process_row_menu(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some((pid, point)) = s.process_menu else {
        return;
    };
    let proc = s.sample.process(pid).cloned();
    let exe = proc.as_ref().map(|row| row.exe.clone()).unwrap_or_default();
    let cmd = proc.as_ref().map(|row| row.cmd.clone()).unwrap_or_default();
    let has_exe = !exe.is_empty();
    let has_children = proc.is_some() && subtree_pids(&s.sample.processes, pid).len() > 1;
    // Mock rows keep a stored class. Live samples leave `priority` empty so the
    // sampler does not OpenProcess every PID; query only the menu target.
    let current = proc.as_ref().and_then(|row| row.priority.or_else(|| query_process_priority(row.pid)));
    let efficiency_mode = proc.as_ref().and_then(|row| row.efficiency_mode.or_else(|| query_process_efficiency_mode(row.pid)));

    let mut menu = context_menu(PROCESS_ROW_MENU, el(), Some(point))
        .item(MenuItem::new("View details").key("ctx-view-details").on_select(|s: &mut State| {
            with_live_menu_pid(s, |s, _pid| {
                s.set_inspector_open(true);
            });
        }))
        .item(MenuItem::new("End Task").key("ctx-end-task").danger(true).shortcut("Del").on_select(|s: &mut State| {
            with_live_menu_pid(s, |s, _pid| s.request_end_selected_task());
        }));
    if has_children {
        menu = menu.item(MenuItem::new("End tree").key("ctx-end-tree").danger(true).on_select(|s: &mut State| {
            with_live_menu_pid(s, |s, _pid| s.request_end_selected_task());
        }));
    }

    let mut priority_entries = Vec::new();
    for priority in ProcessPriority::SETTABLE {
        priority_entries.push(MenuEntry::item(
            MenuItem::new(priority.as_str()).key(priority_item_key(priority)).checked(current == Some(priority)).on_select(
                move |s: &mut State| {
                    with_live_menu_pid(s, |s, _pid| s.set_selected_priority(priority));
                },
            ),
        ));
    }

    let copy_exe = exe.clone();
    let copy_cmd = cmd.clone();
    menu.separator()
        .item(
            MenuItem::new("Set priority")
                .key("ctx-set-priority")
                .submenu(priority_entries, s.process_menu_priority_open)
                .on_submenu(|s: &mut State, open| s.process_menu_priority_open = open),
        )
        .item(
            MenuItem::new("Efficiency mode")
                .key("ctx-efficiency-mode")
                .checked(efficiency_mode == Some(true))
                .disabled(proc.is_none())
                .on_select(|s: &mut State| {
                    with_live_menu_pid(s, |s, _pid| s.toggle_selected_efficiency_mode());
                }),
        )
        .separator()
        .item(MenuItem::new("Open file location").key("ctx-open-location").disabled(!has_exe).on_select(|s: &mut State| {
            with_live_menu_pid(s, |s, _pid| s.open_selected_file_location());
        }))
        .item(MenuItem::new("Copy executable path").key("ctx-copy-exe").disabled(!has_exe).on_select_tx(
            move |s: &mut State, tx: &mut Tx| {
                let live = s.live_process_menu_pid().is_some();
                s.close_process_menu();
                if live && !copy_exe.is_empty() {
                    tx.copy(copy_exe.clone());
                }
            },
        ))
        .item(MenuItem::new("Copy command").key("ctx-copy-cmd").disabled(proc.is_none()).on_select_tx(move |s: &mut State, tx: &mut Tx| {
            let live = s.live_process_menu_pid().is_some();
            s.close_process_menu();
            if live {
                tx.copy(copy_cmd.clone());
            }
        }))
        .on_close(|s: &mut State| s.close_process_menu())
        .build_overlay(k, layer);
}

/// Push the open Network socket row menu into the root overlay layer.
pub fn push_socket_row_menu(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some((identity, point)) = s.socket_menu.as_ref() else {
        return;
    };
    let sock = s.sample.sockets.iter().find(|sock| socket_identity(sock) == *identity).cloned();
    let pid = sock.as_ref().map(|row| row.pid).unwrap_or(0);
    let can_view = pid != 0 && s.sample.process(pid).is_some();
    let local = sock.as_ref().map(|row| row.local_addr.clone()).unwrap_or_default();
    let remote = sock.as_ref().map(|row| row.remote_addr.clone()).unwrap_or_default();
    let copy_local = local.clone();
    let copy_remote = remote.clone();
    let can_close = sock.as_ref().is_some_and(|row| row.closable());

    context_menu(SOCKET_ROW_MENU, el(), Some(*point))
        .item(MenuItem::new("View process").key("net-ctx-view-process").disabled(!can_view).on_select(move |s: &mut State| {
            with_live_socket(s, |s, identity| {
                let Some(sock) = s.sample.sockets.iter().find(|sock| socket_identity(sock) == identity) else {
                    return;
                };
                let pid = sock.pid;
                if pid == 0 || s.sample.process(pid).is_none() {
                    return;
                }
                s.set_section(crate::SECTION_PROCESSES);
                s.selected_pid = Some(pid);
                s.set_inspector_open(true);
            });
        }))
        .item(MenuItem::new("Copy local address").key("net-ctx-copy-local").disabled(local.is_empty()).on_select_tx(
            move |s: &mut State, tx: &mut Tx| {
                let live = s.live_socket_menu_identity().is_some();
                s.close_socket_menu();
                if live && !copy_local.is_empty() {
                    tx.copy(copy_local.clone());
                }
            },
        ))
        .item(MenuItem::new("Copy remote address").key("net-ctx-copy-remote").disabled(!remote_copyable(&remote)).on_select_tx(
            move |s: &mut State, tx: &mut Tx| {
                let live = s.live_socket_menu_identity().is_some();
                s.close_socket_menu();
                if live && remote_copyable(&copy_remote) {
                    tx.copy(copy_remote.clone());
                }
            },
        ))
        .separator()
        .item(MenuItem::new("Close connection").key("net-ctx-close").danger(true).disabled(!can_close).on_select(|s: &mut State| {
            with_live_socket(s, |s, identity| s.request_close_socket(identity));
        }))
        .on_close(|s: &mut State| s.close_socket_menu())
        .build_overlay(k, layer);
}

/// Push the open Startup Apps row menu into the root overlay layer.
pub fn push_startup_row_menu(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some((id, point)) = s.startup_menu.as_ref() else {
        return;
    };
    let app = s.sample.startup(id).cloned();
    let enabled = app.as_ref().is_some_and(|row| row.enabled);
    let command = app.as_ref().map(|row| row.command.clone()).unwrap_or_default();
    let copy_cmd = command.clone();
    let toggle_label = if enabled { "Disable" } else { "Enable" };

    context_menu(STARTUP_ROW_MENU, el(), Some(*point))
        .item(MenuItem::new(toggle_label).key("startup-ctx-toggle").danger(enabled).disabled(app.is_none()).on_select(|s: &mut State| {
            with_live_startup(s, |s, _id| s.request_disable_selected_startup());
        }))
        .separator()
        .item(MenuItem::new("Copy command").key("startup-ctx-copy-cmd").disabled(command.is_empty()).on_select_tx(
            move |s: &mut State, tx: &mut Tx| {
                let live = s.live_startup_menu_id().is_some();
                s.close_startup_menu();
                if live && !copy_cmd.is_empty() {
                    tx.copy(copy_cmd.clone());
                }
            },
        ))
        .on_close(|s: &mut State| s.close_startup_menu())
        .build_overlay(k, layer);
}

/// Push the open Services row menu into the root overlay layer.
pub fn push_service_row_menu(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some((name, point)) = s.service_menu.as_ref() else {
        return;
    };
    let svc = s.sample.service(name).cloned();
    let can_start = svc.as_ref().is_some_and(|row| matches!(row.status, ServiceStatus::Stopped | ServiceStatus::Paused));
    let can_stop = svc.as_ref().is_some_and(|row| matches!(row.status, ServiceStatus::Running | ServiceStatus::Paused));
    let can_restart =
        svc.as_ref().is_some_and(|row| matches!(row.status, ServiceStatus::Running | ServiceStatus::Paused | ServiceStatus::Stopped));
    let current = svc.as_ref().map(|row| row.start_type);

    let mut start_entries = Vec::new();
    for kind in [ServiceStartType::Automatic, ServiceStartType::Manual, ServiceStartType::Disabled] {
        start_entries.push(MenuEntry::item(
            MenuItem::new(kind.as_str()).key(start_type_item_key(kind)).checked(current == Some(kind)).disabled(svc.is_none()).on_select(
                move |s: &mut State| {
                    with_live_service(s, |s, _name| s.set_selected_start_type(kind));
                },
            ),
        ));
    }

    context_menu(SERVICE_ROW_MENU, el(), Some(*point))
        .item(MenuItem::new("Start").key("svc-ctx-start").disabled(!can_start).on_select(|s: &mut State| {
            with_live_service(s, |s, _name| s.start_selected_service());
        }))
        .item(MenuItem::new("Stop").key("svc-ctx-stop").danger(true).disabled(!can_stop).on_select(|s: &mut State| {
            with_live_service(s, |s, _name| s.request_stop_selected_service());
        }))
        .item(MenuItem::new("Restart").key("svc-ctx-restart").disabled(!can_restart).on_select(|s: &mut State| {
            with_live_service(s, |s, _name| s.request_restart_selected_service());
        }))
        .separator()
        .item(
            MenuItem::new("Start type")
                .key("svc-ctx-starttype")
                .disabled(svc.is_none())
                .submenu(start_entries, s.service_menu_starttype_open)
                .on_submenu(|s: &mut State, open| s.service_menu_starttype_open = open),
        )
        .on_close(|s: &mut State| s.close_service_menu())
        .build_overlay(k, layer);
}
