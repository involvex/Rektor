//! Row context menus. Overlay mounts in the root layer, not inside the table.

use rune::{El, PointerPress, Tx, el};
use rune_kit::{Kit, MenuEntry, MenuItem, context_menu};
use telemetry::{
    ProcessPriority, ServiceSortColumn, ServiceStartType, ServiceStatus, SocketSortColumn, StartupSortColumn, affinity_has_cpu,
    all_cpus_mask, disk_copy_text, format_bytes, format_pct, format_rate, gpu_adapter_text, hardware_summary_text, host_summary_text,
    process_details_text, process_field_text, query_process_affinity, query_process_efficiency_mode, query_process_priority,
    subsystem_summary_text, subtree_pids,
};

use crate::ui::socket_identity;
use crate::ui::table::process_table;
use crate::{PageMenu, PerfFocus, SECTION_GPU, SECTION_NETWORK, SECTION_PERFORMANCE, State};

pub const PROCESS_ROW_MENU: &str = "process-row-menu";
pub const SOCKET_ROW_MENU: &str = "socket-row-menu";
pub const STARTUP_ROW_MENU: &str = "startup-row-menu";
pub const SERVICE_ROW_MENU: &str = "service-row-menu";
pub const PAGE_MENU: &str = "page-menu";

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
    menu = menu
        .separator()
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
        );
    let current_affinity = proc.as_ref().and_then(|row| row.affinity.or_else(|| query_process_affinity(row.pid)));
    let cores = s.sample.cpu_cores.clamp(1, 64);
    let mut affinity_entries = Vec::new();
    affinity_entries.push(MenuEntry::item(
        MenuItem::new("All CPUs")
            .key("ctx-affinity-all")
            .checked(current_affinity == Some(all_cpus_mask(cores)))
            .disabled(proc.is_none())
            .on_select(|s: &mut State| {
                with_live_menu_pid(s, |s, _pid| {
                    let mask = all_cpus_mask(s.sample.cpu_cores);
                    s.set_selected_affinity(mask);
                });
            }),
    ));
    for cpu in 0..cores {
        affinity_entries.push(MenuEntry::item(
            MenuItem::new(format!("CPU {cpu}"))
                .key(format!("ctx-affinity-{cpu}"))
                .checked(current_affinity.is_some_and(|mask| affinity_has_cpu(mask, cpu)))
                .disabled(proc.is_none())
                .on_select(move |s: &mut State| {
                    with_live_menu_pid(s, |s, _pid| s.toggle_selected_affinity_cpu(cpu));
                }),
        ));
    }
    let mut copy_entries = Vec::new();
    for col in &s.process_columns {
        let col = *col;
        copy_entries.push(MenuEntry::item(MenuItem::new(col.label()).key(format!("ctx-copy-field-{}", col.file_id())).on_select_tx(
            move |s: &mut State, tx: &mut Tx| {
                let pid = s.live_process_menu_pid();
                s.close_process_menu();
                if let Some(row) = pid.and_then(|pid| s.sample.process(pid)) {
                    tx.copy(process_field_text(row, col));
                }
            },
        )));
    }
    copy_entries.push(MenuEntry::item(MenuItem::new("All fields").key("ctx-copy-all-fields").on_select_tx(
        |s: &mut State, tx: &mut Tx| {
            let pid = s.live_process_menu_pid();
            s.close_process_menu();
            if let Some(row) = pid.and_then(|pid| s.sample.process(pid)) {
                tx.copy(process_details_text(row));
            }
        },
    )));
    menu.item(
        MenuItem::new("Set affinity")
            .key("ctx-set-affinity")
            .disabled(proc.is_none())
            .submenu(affinity_entries, s.process_menu_affinity_open)
            .on_submenu(|s: &mut State, open| s.process_menu_affinity_open = open),
    )
    .item(MenuItem::new("Create dump file").key("ctx-create-dump").disabled(proc.is_none()).on_select(|s: &mut State| {
        with_live_menu_pid(s, |s, _pid| s.create_selected_dump());
    }))
    .separator()
    .item(
        MenuItem::new("Copy details")
            .key("ctx-copy-details")
            .disabled(proc.is_none())
            .submenu(copy_entries, s.process_menu_copy_open)
            .on_submenu(|s: &mut State, open| s.process_menu_copy_open = open),
    )
    .separator()
    .item(MenuItem::new("Open file location").key("ctx-open-location").disabled(!has_exe).on_select(|s: &mut State| {
        with_live_menu_pid(s, |s, _pid| s.open_selected_file_location());
    }))
    .item(MenuItem::new("Copy executable path").key("ctx-copy-exe").disabled(!has_exe).on_select_tx(move |s: &mut State, tx: &mut Tx| {
        let live = s.live_process_menu_pid().is_some();
        s.close_process_menu();
        if live && !copy_exe.is_empty() {
            tx.copy(copy_exe.clone());
        }
    }))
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
        .item(MenuItem::new("Copy details").key("net-ctx-copy-details").disabled(sock.is_none()).on_select_tx({
            let details = sock.as_ref().map(|row| {
                format!("{} {} {} {} {} {}", row.process_name, row.pid, row.protocol, row.local_addr, row.remote_addr, row.state)
            });
            move |s: &mut State, tx: &mut Tx| {
                let live = s.live_socket_menu_identity().is_some();
                s.close_socket_menu();
                if live && let Some(details) = details.clone() {
                    tx.copy(details);
                }
            }
        }))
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
        .item(MenuItem::new("Open file location").key("startup-ctx-open").disabled(command.is_empty()).on_select(|s: &mut State| {
            with_live_startup(s, |s, _id| s.open_startup_file_location());
        }))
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
        .separator()
        .item(MenuItem::new("Copy name").key("svc-ctx-copy-name").disabled(svc.is_none()).on_select_tx({
            let name = name.clone();
            move |s: &mut State, tx: &mut Tx| {
                let live = s.live_service_menu_name().is_some();
                s.close_service_menu();
                if live {
                    tx.copy(name.clone());
                }
            }
        }))
        .on_close(|s: &mut State| s.close_service_menu())
        .build_overlay(k, layer);
}

fn with_live_page(s: &mut State, act: impl FnOnce(&mut State, PageMenu)) {
    let menu = s.page_menu.as_ref().map(|(menu, _)| menu.clone());
    s.close_page_menu();
    if let Some(menu) = menu {
        act(s, menu);
    }
}

fn copy_page(s: &mut State, tx: &mut Tx, text: String) {
    s.close_page_menu();
    if !text.is_empty() {
        tx.copy(text);
    }
}

fn update_speed_entries(s: &State) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for (label, key, secs) in [("0.5 s", "ctx-speed-05", 0.5), ("1.0 s", "ctx-speed-10", 1.0), ("2.0 s", "ctx-speed-20", 2.0)] {
        entries.push(MenuEntry::item(MenuItem::new(label).key(key).checked(!s.paused && (s.sample_secs - secs).abs() < 0.01).on_select(
            move |s: &mut State| {
                with_live_page(s, |s, _| {
                    if s.paused {
                        s.toggle_paused();
                    }
                    s.set_sample_secs(secs);
                });
            },
        )));
    }
    entries.push(MenuEntry::item(MenuItem::new("Paused").key("ctx-speed-paused").checked(s.paused).on_select(|s: &mut State| {
        with_live_page(s, |s, _| {
            if !s.paused {
                s.toggle_paused();
            }
        });
    })));
    entries
}

fn update_speed_item(s: &State) -> MenuItem {
    MenuItem::new("Update speed")
        .key("ctx-update-speed")
        .submenu(update_speed_entries(s), s.page_menu_sub_open)
        .on_submenu(|s: &mut State, open| s.page_menu_sub_open = open)
}

fn iface_copy_text(s: &State, name: &str) -> String {
    let Some(iface) = s.sample.iface(name) else {
        return String::new();
    };
    let ips = if iface.ips.is_empty() { "—".into() } else { iface.ips.join(", ") };
    format!(
        "{} · {} · down {} · up {} · rx {} · tx {}",
        iface.name,
        ips,
        format_rate(iface.received_bps),
        format_rate(iface.transmitted_bps),
        format_bytes(iface.total_received),
        format_bytes(iface.total_transmitted)
    )
}

fn family_copy_text(s: &State, key: &str) -> String {
    let grouped = telemetry::capped_visible_grouped(
        &s.sample.processes,
        &s.process_query.text,
        s.class_filter,
        s.sort,
        s.sort_dir,
        &s.collapsed_families,
    )
    .0;
    grouped
        .headers()
        .iter()
        .find(|header| header.key == key)
        .map(|header| {
            format!(
                "{} ×{} · CPU {} · RAM {} · GPU {} · Net {} · Disk {}",
                header.name,
                header.count,
                format_pct(header.cpu),
                format_bytes(header.ram_bytes),
                format_pct(header.gpu),
                format_rate(header.network_bps),
                format_rate(header.disk_bps)
            )
        })
        .unwrap_or_default()
}

fn socket_sort_label(col: SocketSortColumn) -> &'static str {
    match col {
        SocketSortColumn::Process => "Process",
        SocketSortColumn::Pid => "PID",
        SocketSortColumn::Protocol => "Proto",
        SocketSortColumn::Local => "Local",
        SocketSortColumn::Remote => "Remote",
        SocketSortColumn::State => "State",
    }
}

fn startup_sort_label(col: StartupSortColumn) -> &'static str {
    match col {
        StartupSortColumn::Name => "Name",
        StartupSortColumn::State => "State",
        StartupSortColumn::Impact => "Impact",
        StartupSortColumn::Provenance => "Provenance",
        StartupSortColumn::Location => "Location",
        StartupSortColumn::Command => "Command",
    }
}

fn service_sort_label(col: ServiceSortColumn) -> &'static str {
    match col {
        ServiceSortColumn::DisplayName => "Display name",
        ServiceSortColumn::Name => "Service",
        ServiceSortColumn::Status => "Status",
        ServiceSortColumn::StartType => "Startup",
        ServiceSortColumn::Pid => "PID",
    }
}

/// Push the open page/card/chart/panel menu into the root overlay layer.
pub fn push_page_menu(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some((menu, point)) = s.page_menu.clone() else {
        return;
    };
    let mut ctx = context_menu(PAGE_MENU, el(), Some(point));
    ctx = match &menu {
        PageMenu::PerfCard(focus) => {
            let focus = *focus;
            let mut item = ctx.item(
                MenuItem::new(format!(
                    "Copy {} summary",
                    match focus {
                        PerfFocus::Cpu => "CPU",
                        PerfFocus::Memory => "memory",
                        PerfFocus::Gpu => "GPU",
                        PerfFocus::Network => "network",
                        PerfFocus::Disk => "disk",
                    }
                ))
                .key("page-copy-card")
                .on_select_tx(move |s: &mut State, tx: &mut Tx| {
                    copy_page(s, tx, subsystem_summary_text(&s.sample, focus.summary_id()));
                }),
            );
            if focus == PerfFocus::Disk {
                item = item.item(MenuItem::new("All disks").key("page-all-disks").on_select(|s: &mut State| {
                    with_live_page(s, |s, _| s.select_disk(None));
                }));
            }
            item
        }
        PageMenu::Disk(mount) => {
            let mount = mount.clone();
            let copy_mount = mount.clone();
            let view_mount = mount.clone();
            ctx.item(MenuItem::new("Copy disk info").key("page-copy-disk").on_select_tx(move |s: &mut State, tx: &mut Tx| {
                let text = s.sample.disk(&copy_mount).map(disk_copy_text).unwrap_or_default();
                copy_page(s, tx, text);
            }))
            .item(
                MenuItem::new("View this disk")
                    .key("page-view-disk")
                    .checked(s.selected_disk.as_deref() == Some(mount.as_str()))
                    .on_select(move |s: &mut State| {
                        with_live_page(s, |s, _| s.select_disk(Some(view_mount.clone())));
                    }),
            )
            .item(MenuItem::new("All disks").key("page-all-disks").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.select_disk(None));
            }))
        }
        PageMenu::PerfChart => {
            let mut graph = Vec::new();
            if s.perf_focus == PerfFocus::Cpu {
                graph.push(MenuEntry::item(
                    MenuItem::new("Overall utilization").key("page-cpu-overall").checked(!s.cpu_graph_logical).on_select(
                        |s: &mut State| {
                            with_live_page(s, |s, _| s.cpu_graph_logical = false);
                        },
                    ),
                ));
                graph.push(MenuEntry::item(
                    MenuItem::new("Logical processors").key("page-cpu-logical").checked(s.cpu_graph_logical).on_select(|s: &mut State| {
                        with_live_page(s, |s, _| s.cpu_graph_logical = true);
                    }),
                ));
            } else if s.perf_focus == PerfFocus::Disk {
                graph.push(MenuEntry::item(
                    MenuItem::new("Overall").key("page-disk-overall").checked(s.selected_disk.is_none()).on_select(|s: &mut State| {
                        with_live_page(s, |s, _| s.select_disk(None));
                    }),
                ));
                for disk in &s.sample.disks {
                    let mount = disk.mount_point.clone();
                    let checked = s.selected_disk.as_deref() == Some(mount.as_str());
                    graph.push(MenuEntry::item(
                        MenuItem::new(disk.mount_point.clone())
                            .key(format!("page-disk-{}", mount.replace(['\\', '/', ':'], "-")))
                            .checked(checked)
                            .on_select(move |s: &mut State| {
                                with_live_page(s, |s, _| s.select_disk(Some(mount.clone())));
                            }),
                    ));
                }
            }
            let mut item = ctx;
            if !graph.is_empty() {
                item = item.item(
                    MenuItem::new("Change graph to")
                        .key("page-change-graph")
                        .submenu(graph, s.page_menu_sub_open)
                        .on_submenu(|s: &mut State, open| s.page_menu_sub_open = open),
                );
            }
            item.item(update_speed_item(s)).item(MenuItem::new("Copy summary").key("page-copy-summary").on_select_tx(
                |s: &mut State, tx: &mut Tx| {
                    copy_page(s, tx, host_summary_text(&s.sample));
                },
            ))
        }
        PageMenu::PerfCores => {
            ctx.item(MenuItem::new("Change graph to Overall utilization").key("page-cores-overall").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.cpu_graph_logical = false);
            }))
        }
        PageMenu::Hardware => {
            ctx.item(MenuItem::new("Copy hardware summary").key("page-copy-hardware").on_select_tx(|s: &mut State, tx: &mut Tx| {
                copy_page(s, tx, hardware_summary_text(&s.sample));
            }))
        }
        PageMenu::GpuCard(key) => {
            let key = key.clone();
            ctx.item(MenuItem::new("Copy card value").key("page-copy-gpu-card").on_select_tx(move |s: &mut State, tx: &mut Tx| {
                let text = match key.as_str() {
                    "gpu-card-util" => format_pct(s.sample.gpu),
                    "gpu-card-vram" => {
                        if s.sample.gpu_memory_total > 0 {
                            format!("{} / {}", format_bytes(s.sample.gpu_memory_used), format_bytes(s.sample.gpu_memory_total))
                        } else {
                            "n/a".into()
                        }
                    }
                    "gpu-card-npu" => "Not sampled".into(),
                    "gpu-card-host" => format_pct(s.sample.cpu),
                    _ => gpu_adapter_text(&s.sample),
                };
                copy_page(s, tx, text);
            }))
        }
        PageMenu::GpuChart => {
            let mut graph = vec![MenuEntry::item(
                MenuItem::new("Overall utilization").key("page-gpu-overall").checked(s.gpu_graph_engine.is_none()).on_select(
                    |s: &mut State| {
                        with_live_page(s, |s, _| s.gpu_graph_engine = None);
                    },
                ),
            )];
            let mut engines = Vec::new();
            for engine in &s.sample.gpu_engines {
                let key = engine.key.clone();
                engines.push(MenuEntry::item(
                    MenuItem::new(engine.label.clone())
                        .key(format!("page-gpu-engine-{}", key.replace(':', "-")))
                        .checked(s.gpu_graph_engine.as_deref() == Some(key.as_str()))
                        .on_select(move |s: &mut State| {
                            with_live_page(s, |s, _| s.gpu_graph_engine = Some(key.clone()));
                        }),
                ));
            }
            graph.push(MenuEntry::item(
                MenuItem::new("Single engine")
                    .key("page-gpu-engine")
                    .disabled(engines.is_empty())
                    .submenu(engines, s.page_menu_nested_open)
                    .on_submenu(|s: &mut State, open| s.page_menu_nested_open = open),
            ));
            ctx.item(
                MenuItem::new("Change graph to")
                    .key("page-change-graph")
                    .submenu(graph, s.page_menu_sub_open)
                    .on_submenu(|s: &mut State, open| s.page_menu_sub_open = open),
            )
            .item(update_speed_item(s))
            .item(MenuItem::new("Copy summary").key("page-copy-summary").on_select_tx(|s: &mut State, tx: &mut Tx| {
                copy_page(s, tx, gpu_adapter_text(&s.sample));
            }))
        }
        PageMenu::GpuDetails => {
            ctx.item(MenuItem::new("Copy adapter details").key("page-copy-adapter").on_select_tx(|s: &mut State, tx: &mut Tx| {
                copy_page(s, tx, gpu_adapter_text(&s.sample));
            }))
        }
        PageMenu::NetIface(name) => {
            let name = name.clone();
            ctx.item(MenuItem::new("Copy all addresses").key("page-copy-iface").on_select_tx(move |s: &mut State, tx: &mut Tx| {
                copy_page(s, tx, iface_copy_text(s, &name));
            }))
        }
        PageMenu::NetChart => ctx.item(update_speed_item(s)).item(
            MenuItem::new("Copy current rates").key("page-copy-net-rates").on_select_tx(|s: &mut State, tx: &mut Tx| {
                copy_page(s, tx, format!("down {} · up {}", format_rate(s.sample.network_down_bps), format_rate(s.sample.network_up_bps)));
            }),
        ),
        PageMenu::NetSummary => {
            let name = s.selected_iface.clone().unwrap_or_default();
            ctx.item(MenuItem::new("Copy link summary").key("page-copy-link").on_select_tx(move |s: &mut State, tx: &mut Tx| {
                copy_page(s, tx, iface_copy_text(s, &name));
            }))
        }
        PageMenu::Inspector => {
            let mut copy_fields = Vec::new();
            if let Some(pid) = s.selected_pid
                && let Some(row) = s.sample.process(pid)
            {
                for (label, key, value) in [
                    ("Executable", "page-copy-exe", row.exe.clone()),
                    ("Command", "page-copy-cmd", row.cmd.clone()),
                    ("Working directory", "page-copy-cwd", row.cwd.clone()),
                    ("PID", "page-copy-pid", row.pid.to_string()),
                ] {
                    copy_fields.push(MenuEntry::item(MenuItem::new(label).key(key).disabled(value.is_empty()).on_select_tx({
                        let value = value.clone();
                        move |s: &mut State, tx: &mut Tx| copy_page(s, tx, value.clone())
                    })));
                }
            }
            ctx.item(
                MenuItem::new("Copy fields")
                    .key("page-copy-fields")
                    .disabled(copy_fields.is_empty())
                    .submenu(copy_fields, s.page_menu_sub_open)
                    .on_submenu(|s: &mut State, open| s.page_menu_sub_open = open),
            )
            .item(MenuItem::new("Set priority").key("page-inspector-priority").disabled(s.selected_pid.is_none()).on_select(
                |s: &mut State| {
                    with_live_page(s, |s, _| {
                        if let Some(pid) = s.selected_pid {
                            s.open_process_menu(pid, PointerPress { x: 220.0, y: 140.0 });
                            s.process_menu_priority_open = true;
                        }
                    });
                },
            ))
            .item(MenuItem::new("Efficiency mode").key("page-inspector-efficiency").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.toggle_selected_efficiency_mode());
            }))
            .item(MenuItem::new("End Task").key("page-inspector-end").danger(true).on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.request_end_selected_task());
            }))
        }
        PageMenu::Family(key) => {
            let key = key.clone();
            let toggle_key = key.clone();
            let copy_key = key.clone();
            let expanded = !s.collapsed_families.iter().any(|collapsed| collapsed == &key);
            ctx.item(MenuItem::new(if expanded { "Collapse family" } else { "Expand family" }).key("page-family-toggle").on_select(
                move |s: &mut State| {
                    with_live_page(s, |s, _| s.toggle_collapsed_family(toggle_key.clone()));
                },
            ))
            .item(MenuItem::new("Expand all").key("page-family-expand-all").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.toggle_collapsed_all_families(false));
            }))
            .item(MenuItem::new("Collapse all").key("page-family-collapse-all").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.toggle_collapsed_all_families(true));
            }))
            .item(MenuItem::new("Copy family summary").key("page-copy-family").on_select_tx(
                move |s: &mut State, tx: &mut Tx| {
                    copy_page(s, tx, family_copy_text(s, &copy_key));
                },
            ))
        }
        PageMenu::ProcessHeader => ctx
            .item(MenuItem::new("Select columns").key("page-select-columns").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.request_columns_dialog());
            }))
            .item(MenuItem::new("Reset columns").key("page-reset-columns").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.reset_process_columns());
            })),
        PageMenu::SocketHeader => {
            let mut entries = Vec::new();
            for col in [
                SocketSortColumn::Process,
                SocketSortColumn::Pid,
                SocketSortColumn::Protocol,
                SocketSortColumn::Local,
                SocketSortColumn::Remote,
                SocketSortColumn::State,
            ] {
                entries.push(MenuEntry::item(
                    MenuItem::new(socket_sort_label(col)).key(format!("page-socket-sort-{col:?}")).checked(s.socket_sort == col).on_select(
                        move |s: &mut State| {
                            with_live_page(s, |s, _| s.set_socket_sort(col));
                        },
                    ),
                ));
            }
            ctx.item(
                MenuItem::new("Sort by")
                    .key("page-socket-sort")
                    .submenu(entries, s.page_menu_sub_open)
                    .on_submenu(|s: &mut State, open| s.page_menu_sub_open = open),
            )
        }
        PageMenu::StartupHeader => {
            let mut entries = Vec::new();
            for col in [
                StartupSortColumn::Name,
                StartupSortColumn::State,
                StartupSortColumn::Impact,
                StartupSortColumn::Provenance,
                StartupSortColumn::Location,
                StartupSortColumn::Command,
            ] {
                entries.push(MenuEntry::item(
                    MenuItem::new(startup_sort_label(col))
                        .key(format!("page-startup-sort-{col:?}"))
                        .checked(s.startup_sort == col)
                        .on_select(move |s: &mut State| {
                            with_live_page(s, |s, _| s.set_startup_sort(col));
                        }),
                ));
            }
            ctx.item(
                MenuItem::new("Sort by")
                    .key("page-startup-sort")
                    .submenu(entries, s.page_menu_sub_open)
                    .on_submenu(|s: &mut State, open| s.page_menu_sub_open = open),
            )
        }
        PageMenu::ServiceHeader => {
            let mut entries = Vec::new();
            for col in [
                ServiceSortColumn::DisplayName,
                ServiceSortColumn::Name,
                ServiceSortColumn::Status,
                ServiceSortColumn::StartType,
                ServiceSortColumn::Pid,
            ] {
                entries.push(MenuEntry::item(
                    MenuItem::new(service_sort_label(col))
                        .key(format!("page-service-sort-{col:?}"))
                        .checked(s.service_sort == col)
                        .on_select(move |s: &mut State| {
                            with_live_page(s, |s, _| s.set_service_sort(col));
                        }),
                ));
            }
            ctx.item(
                MenuItem::new("Sort by")
                    .key("page-service-sort")
                    .submenu(entries, s.page_menu_sub_open)
                    .on_submenu(|s: &mut State, open| s.page_menu_sub_open = open),
            )
        }
        PageMenu::StartupDetail => {
            let app = s.selected_startup.as_deref().and_then(|id| s.sample.startup(id)).cloned();
            let command = app.as_ref().map(|row| row.command.clone()).unwrap_or_default();
            let location = app.as_ref().map(|row| row.location.clone()).unwrap_or_default();
            let publisher = app.as_ref().map(|row| row.publisher.clone()).unwrap_or_default();
            ctx.item(MenuItem::new("Copy command").key("page-copy-startup-cmd").disabled(command.is_empty()).on_select_tx({
                let command = command.clone();
                move |s: &mut State, tx: &mut Tx| copy_page(s, tx, command.clone())
            }))
            .item(MenuItem::new("Copy location").key("page-copy-startup-loc").disabled(location.is_empty()).on_select_tx({
                let location = location.clone();
                move |s: &mut State, tx: &mut Tx| copy_page(s, tx, location.clone())
            }))
            .item(MenuItem::new("Copy publisher").key("page-copy-startup-pub").disabled(publisher.is_empty()).on_select_tx({
                let publisher = publisher.clone();
                move |s: &mut State, tx: &mut Tx| copy_page(s, tx, publisher.clone())
            }))
            .item(MenuItem::new("Open file location").key("page-startup-open").disabled(command.is_empty()).on_select(
                |s: &mut State| {
                    with_live_page(s, |s, _| s.open_startup_file_location());
                },
            ))
        }
        PageMenu::ServiceDetail => {
            let svc = s.selected_service.as_deref().and_then(|name| s.sample.service(name)).cloned();
            let name = svc.as_ref().map(|row| row.name.clone()).unwrap_or_default();
            let description = svc.as_ref().map(|row| row.description.clone()).unwrap_or_default();
            ctx.item(MenuItem::new("Copy name").key("page-copy-svc-name").disabled(name.is_empty()).on_select_tx({
                let name = name.clone();
                move |s: &mut State, tx: &mut Tx| copy_page(s, tx, name.clone())
            }))
            .item(MenuItem::new("Copy description").key("page-copy-svc-desc").disabled(description.is_empty()).on_select_tx({
                let description = description.clone();
                move |s: &mut State, tx: &mut Tx| copy_page(s, tx, description.clone())
            }))
            .item(MenuItem::new("Open Services").key("page-open-services").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.open_services_console());
            }))
        }
        PageMenu::Settings => {
            let path = s.settings_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let backend = s.sample.hostname.clone();
            ctx.item(MenuItem::new("Copy settings path").key("page-copy-settings-path").disabled(path.is_empty()).on_select_tx({
                let path = path.clone();
                move |s: &mut State, tx: &mut Tx| copy_page(s, tx, path.clone())
            }))
            .item(MenuItem::new("Copy backend summary").key("page-copy-backend").on_select_tx(
                move |s: &mut State, tx: &mut Tx| {
                    copy_page(s, tx, format!("{} · {}", backend, s.sample.os_version));
                },
            ))
        }
        PageMenu::Sidebar(section) => {
            let section = *section;
            ctx.item(MenuItem::new("Open this section").key("page-open-section").on_select(move |s: &mut State| {
                with_live_page(s, |s, _| s.set_section(section));
            }))
        }
        PageMenu::Titlebar => ctx
            .item(MenuItem::new("Always on top").key("page-always-on-top").checked(s.always_on_top).on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.set_always_on_top(!s.always_on_top));
            }))
            .item(MenuItem::new("Close").key("page-close-window").on_select(|s: &mut State| {
                with_live_page(s, |s, _| s.close_desktop_window());
            })),
        PageMenu::Toolbar => ctx.item(update_speed_item(s)).item(MenuItem::new("Copy summary").key("page-copy-summary").on_select_tx(
            |s: &mut State, tx: &mut Tx| {
                copy_page(s, tx, host_summary_text(&s.sample));
            },
        )),
        PageMenu::Metric(key) => {
            let key = key.clone();
            let copy_key = key.clone();
            let section = match key.as_str() {
                "metric-gpu" => SECTION_GPU,
                "metric-network" => SECTION_NETWORK,
                _ => SECTION_PERFORMANCE,
            };
            let focus = match key.as_str() {
                "metric-memory" => Some(PerfFocus::Memory),
                "metric-gpu" => Some(PerfFocus::Gpu),
                "metric-network" => Some(PerfFocus::Network),
                _ => Some(PerfFocus::Cpu),
            };
            ctx.item(MenuItem::new("Go to Performance").key("page-metric-go").on_select(move |s: &mut State| {
                with_live_page(s, |s, _| {
                    s.set_section(section);
                    if let Some(focus) = focus {
                        s.perf_focus = focus;
                    }
                });
            }))
            .item(MenuItem::new("Copy value").key("page-copy-metric").on_select_tx(move |s: &mut State, tx: &mut Tx| {
                let text = match copy_key.as_str() {
                    "metric-memory" => format!("{} / {}", format_bytes(s.sample.memory_used), format_bytes(s.sample.memory_total)),
                    "metric-gpu" => format_pct(s.sample.gpu),
                    "metric-network" => {
                        format!("↓ {} ↑ {}", format_rate(s.sample.network_down_bps), format_rate(s.sample.network_up_bps))
                    }
                    _ => format_pct(s.sample.cpu),
                };
                copy_page(s, tx, text);
            }))
        }
    };
    ctx.on_close(|s: &mut State| s.close_page_menu()).build_overlay(k, layer);
}
