//! Hot-patchable shell. Prefer editing function bodies under `rune dev`.

use rune::{Cx, El, Spring, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, TextInput, Toast, ToastRegion, WindowTitlebar, root};

use crate::State;
use crate::ui::{
    gpu_workspace, inspector_panel, metric_strip, network_toolbar, network_workspace, performance_workspace, process_table_with_menu,
    processes_toolbar, push_process_row_menu, section_toolbar, services_toolbar, services_workspace, settings_workspace, startup_toolbar,
    startup_workspace,
};

const SIDEBAR_W: f32 = 200.0;
const RADIUS: f32 = 6.0;
const NAV_SPRING: Spring = Spring::new(0.16, 0.0);

const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
const FONT_UI_SEMIBOLD: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);

fn nav_item(s: &State, k: &Kit, section: &crate::NavSection, selected: bool, position: usize) -> El {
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
        .on_press(move |s: &mut State| s.section = id)
        .role("tab")
        .checked(selected)
        .label(section.label)
        .help(format!("Open {}", section.label))
        .help_keys(s.keymap.keycaps(crate::keymap::HotkeyAction::Section((position as u8).saturating_add(1))))
        .child(el().size(8.0, 8.0).radius(4.0).fill(if selected { k.c.bg_accent } else { k.c.border_base }))
        .child(text(section.label).font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI }).color(if selected {
            k.c.text_base
        } else {
            k.c.text_muted
        }))
}

fn sidebar(s: &State, k: &Kit, active: usize) -> El {
    let mut side = col().key("sidebar").w(SIDEBAR_W).h_full().padding(8.0).gap(4.0).fill(k.c.bg_base).role("navigation").label("Sections");
    for (position, section) in crate::visible_nav(cfg!(windows)).enumerate() {
        side = side.child(nav_item(s, k, section, active == section.id, position));
    }
    side
}

fn processes_workspace(s: &State, k: &Kit) -> El {
    let mut split = row().key("workspace-split").w_full().grow(1.0).min_h(0.0).min_w(0.0).gap(12.0).child(process_table_with_menu(s, k));
    if s.inspector_open {
        split = split.child(inspector_panel(s, k));
    }

    // grow+min_w so the pane shares the body row with the fixed sidebar instead of
    // requesting full window width and clipping the right edge.
    col().key("content").grow(1.0).h_full().padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01).child(metric_strip(s, k)).child(split)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    // Dark mode is the product default regardless of system appearance.
    let k = rune_theme_opencode::kit(true);
    let mut layer = Vec::new();
    let [top, right, bottom, left] = cx.safe_area();
    let bottom_pad = bottom.max(cx.keyboard_inset());

    let insets = cx.chrome_insets();
    let mut titlebar = WindowTitlebar::from_insets(insets).title(crate::TITLE).fill(k.c.bg_deep);
    if insets.height <= 0.0 {
        titlebar = titlebar.height(28.0);
    }
    let title_strip = titlebar.build(k);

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
    let side = sidebar(s, k, active);

    let content = match active {
        crate::SECTION_PROCESSES => processes_workspace(s, k),
        crate::SECTION_PERFORMANCE => performance_workspace(s, k),
        crate::SECTION_GPU => gpu_workspace(s, k),
        crate::SECTION_NETWORK => network_workspace(s, k),
        crate::SECTION_STARTUP => startup_workspace(s, k),
        crate::SECTION_SERVICES => services_workspace(s, k),
        _ => settings_workspace(s, k),
    };

    // Toolbar lives in the content column (design mock), not full-width over the sidebar.
    let pane = col()
        .key("pane")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .min_w(0.0)
        .child(toolbar)
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(content);

    let body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .child(side)
        .child(el().w(1.0).h_full().fill(k.c.border_muted))
        .child(pane);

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
