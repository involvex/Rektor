//! Processes row context menu. Overlay mounts in the root layer, not inside the table.

use rune::{El, Tx, el};
use rune_kit::{Kit, MenuEntry, MenuItem, context_menu};
use telemetry::{ProcessPriority, query_process_priority, subtree_pids};

use crate::State;
use crate::ui::table::process_table;

pub const PROCESS_ROW_MENU: &str = "process-row-menu";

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

/// Wrap the Processes table so the split context menu has a stable trigger.
pub fn process_table_with_menu(s: &State, k: &Kit) -> El {
    let point = s.process_menu.map(|(_, point)| point);
    context_menu(PROCESS_ROW_MENU, process_table(s, k), point).build_trigger(k).grow(1.0).min_w(0.0).min_h(0.0)
}

fn with_live_menu_pid(s: &mut State, act: impl FnOnce(&mut State, u32)) {
    let pid = s.live_process_menu_pid();
    s.close_process_menu();
    if let Some(pid) = pid {
        s.selected_pid = Some(pid);
        act(s, pid);
    }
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

    let mut menu = context_menu(PROCESS_ROW_MENU, el(), Some(point))
        .item(MenuItem::new("View details").key("ctx-view-details").on_select(|s: &mut State| {
            with_live_menu_pid(s, |s, _pid| {
                s.inspector_open = true;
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
