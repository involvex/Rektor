//! Tray icon, taskbar monitor, and the global show/hide chord.
//!
//! Headless `State` keeps these as flags only: no `Tray`, no `AppHandle`, and no
//! `WindowHandle`. Desktop `App::on_window` attaches the shell after the native
//! window exists.

use rune::{
    AppHandle, CloseResponse, ShortcutError, Taskbar, TaskbarProgress, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, WindowPlacement,
};
use telemetry::{HISTORY_LEN, HostSample};

use crate::{State, TITLE};

/// Global show/hide accelerator. Ctrl+Shift+Esc stays out of scope (the installer owns Task Manager).
pub const SHOW_HIDE_ACCELERATOR: &str = "ctrl+alt+r";
/// Stable registration id for [`SHOW_HIDE_ACCELERATOR`].
pub const SHOW_HIDE_ID: &str = "rektor.show-hide";
/// Settings label for the global chord.
pub const SHOW_HIDE_LABEL: &str = "Ctrl+Alt+R";

/// Host CPU at or above this percent paints the taskbar button Busy.
pub const HOST_BUSY_CPU: f32 = 80.0;
/// Consecutive host samples at or above [`HOST_BUSY_CPU`] before the taskbar paints Busy.
pub const HOST_BUSY_SAMPLES: usize = 3;
/// A process at or above this machine-wide CPU percent counts toward the taskbar badge.
pub const PROCESS_BUSY_CPU: f32 = 25.0;

const TRAY_TOGGLE: &str = "toggle";
const TRAY_QUIT: &str = "quit";
const TRAY_SIDE: u32 = 32;

/// Taskbar button state for the current sample.
///
/// Disabled or paused sampling clears both the Busy bar and the badge. Host CPU
/// paints Busy only when the current sample and the last [`HOST_BUSY_SAMPLES`]
/// history entries are all at or above [`HOST_BUSY_CPU`]. A single spike stays
/// clear. The badge counts processes at or above [`PROCESS_BUSY_CPU`].
pub fn taskbar_state(sample: &HostSample, paused: bool, enabled: bool) -> Taskbar {
    if paused || !enabled {
        return Taskbar::new();
    }
    let count = sample.processes.iter().filter(|process| process.cpu >= PROCESS_BUSY_CPU).count() as u32;
    let mut bar = Taskbar::new();
    if host_cpu_sustained(sample) {
        bar = bar.progress(TaskbarProgress::Busy);
    }
    if count > 0 {
        let description =
            if count == 1 { "1 process at or above 25% CPU".to_string() } else { format!("{count} processes at or above 25% CPU") };
        bar = bar.badge(count, description);
    }
    bar
}

/// Current host CPU and the newest [`HOST_BUSY_SAMPLES`] history slots are all at
/// or above [`HOST_BUSY_CPU`]. `poll` applies this after `sample` has already
/// pushed the current reading into `cpu_history`.
fn host_cpu_sustained(sample: &HostSample) -> bool {
    sample.cpu >= HOST_BUSY_CPU && sample.cpu_history[HISTORY_LEN - HOST_BUSY_SAMPLES..].iter().all(|cpu| *cpu >= HOST_BUSY_CPU)
}

/// Close hides to the tray only while a live tray icon can bring the window back.
pub fn close_hides_to_tray(tray_icon: bool, tray_live: bool, force_quit: bool) -> bool {
    tray_icon && tray_live && !force_quit
}

/// User-initiated close: hide and stay running when the tray is live, otherwise quit.
pub fn on_close_request(s: &mut State, _tx: &mut Tx) -> CloseResponse {
    if close_hides_to_tray(s.tray_icon, s.tray.is_some(), s.force_quit) {
        s.hide_window();
        CloseResponse::Defer
    } else {
        CloseResponse::Close
    }
}

/// Global shortcut handler. Must stay a `fn` pointer for `App::global_shortcut_named`.
pub fn on_global_show_hide(s: &mut State, _tx: &mut Tx) {
    s.toggle_window_visibility();
}

/// A later launch of the same executable: show this process's window and keep going.
pub fn on_reopen(s: &mut State, _has_visible_windows: bool, _tx: &mut Tx) -> bool {
    s.show_window();
    s.apply_taskbar();
    true
}

/// Persist a usable window placement. Returning `false` keeps dragging from redrawing the view.
pub fn on_window_placement(s: &mut State, placement: WindowPlacement, _tx: &mut Tx) -> bool {
    if !crate::settings_file::placement_is_usable(&placement) {
        return false;
    }
    if s.window_placement == Some(placement) {
        return false;
    }
    s.window_placement = Some(placement);
    s.persist_settings();
    false
}

/// Record startup registration failures that `App::global_shortcut_named` only prints to stderr.
pub fn shortcut_error_message(errors: &[ShortcutError]) -> Option<String> {
    if errors.is_empty() {
        return None;
    }
    Some(errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
}

pub(crate) fn tray_menu(window_visible: bool) -> Vec<TrayItem> {
    let toggle = if window_visible { "Hide" } else { "Show" };
    vec![TrayItem::action(TRAY_TOGGLE, toggle), TrayItem::Separator, TrayItem::action(TRAY_QUIT, "Quit")]
}

/// Small programmatic tray glyph. The window and executable icons live in `crates/desktop/assets`.
pub(crate) fn tray_icon() -> TrayIcon {
    let mut rgba = vec![0u8; (TRAY_SIDE * TRAY_SIDE * 4) as usize];
    for y in 0..TRAY_SIDE {
        for x in 0..TRAY_SIDE {
            let i = ((y * TRAY_SIDE + x) * 4) as usize;
            let inset = x >= 3 && y >= 3 && x < TRAY_SIDE - 3 && y < TRAY_SIDE - 3;
            let bar = ((6..11).contains(&x) && (18..27).contains(&y))
                || ((13..18).contains(&x) && (12..27).contains(&y))
                || ((20..25).contains(&x) && (8..27).contains(&y));
            let (r, g, b, a) = if bar {
                (232, 140, 64, 255)
            } else if inset {
                (36, 36, 40, 255)
            } else {
                (0, 0, 0, 0)
            };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }
    }
    TrayIcon::rgba(TRAY_SIDE, TRAY_SIDE, rgba)
}

pub(crate) fn create_tray(handle: AppHandle<State>, window_visible: bool) -> Result<Tray, String> {
    let spec = TraySpec::new("rektor", TITLE, tray_icon()).tooltip(TITLE).menu(tray_menu(window_visible));
    Tray::new(spec, move |event| {
        let handle = handle.clone();
        handle.update(move |s, tx| s.on_tray_event(event, tx));
    })
    .map_err(|err| err.to_string())
}

impl State {
    /// Desktop `App::on_window`: remember the handle, create the tray when enabled, and keep sampling while hidden.
    pub fn attach_shell(&mut self, handle: AppHandle<Self>) {
        self.app_handle = Some(handle);
        self.sync_tray();
        self.apply_taskbar();
    }

    pub fn toggle_tray_icon(&mut self) {
        self.set_tray_icon(!self.tray_icon);
    }

    pub fn set_tray_icon(&mut self, on: bool) {
        self.tray_icon = on;
        if !on {
            self.tray_error = None;
        }
        self.sync_tray();
        self.persist_settings();
    }

    pub fn toggle_taskbar_monitor(&mut self) {
        self.set_taskbar_monitor(!self.taskbar_monitor);
    }

    pub fn set_taskbar_monitor(&mut self, on: bool) {
        self.taskbar_monitor = on;
        self.apply_taskbar();
        self.persist_settings();
    }

    pub fn toggle_window_visibility(&mut self) {
        if self.window_visible {
            self.hide_window();
        } else {
            self.show_window();
        }
    }

    pub fn hide_window(&mut self) {
        if let Some(window) = &self.window {
            window.hide();
        }
        self.window_visible = false;
        self.sync_tray_menu();
    }

    pub fn show_window(&mut self) {
        if let Some(window) = &self.window {
            window.show();
            window.focus();
        }
        self.window_visible = true;
        self.sync_tray_menu();
    }

    pub fn apply_taskbar(&self) {
        if let Some(window) = &self.window {
            window.set_taskbar(taskbar_state(&self.sample, self.paused, self.taskbar_monitor));
        }
    }

    pub fn note_shortcut_errors(&mut self, errors: &[ShortcutError]) {
        if let Some(message) = shortcut_error_message(errors) {
            self.shortcut_error = Some(message);
        }
    }

    pub(crate) fn on_tray_event(&mut self, event: TrayEvent, _tx: &mut Tx) {
        match event {
            TrayEvent::Activate { token } => {
                if let (Some(token), Some(window)) = (token.filter(|token| !token.is_empty()), self.window.as_ref()) {
                    window.activate(token);
                    self.window_visible = true;
                    self.sync_tray_menu();
                } else {
                    self.show_window();
                }
            }
            TrayEvent::MenuOpened => self.sync_tray_menu(),
            TrayEvent::Menu(id) if id == TRAY_TOGGLE => self.toggle_window_visibility(),
            TrayEvent::Menu(id) if id == TRAY_QUIT => self.quit_from_tray(),
            _ => {}
        }
    }

    fn quit_from_tray(&mut self) {
        self.force_quit = true;
        if let Some(window) = &self.window {
            window.close();
        } else if let Some(handle) = &self.app_handle {
            handle.close();
        }
    }

    fn sync_tray(&mut self) {
        if self.app_handle.is_none() {
            // Headless tests flip the flag only. Never create a live tray without a desktop handle.
            self.tray = None;
            return;
        }
        if !self.tray_icon {
            self.tray = None;
            return;
        }
        if self.tray.is_some() {
            self.sync_tray_menu();
            return;
        }
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        match create_tray(handle, self.window_visible) {
            Ok(tray) => {
                self.tray = Some(tray);
                self.tray_error = None;
            }
            Err(err) => {
                self.tray = None;
                self.tray_error = Some(err);
            }
        }
    }

    fn sync_tray_menu(&self) {
        if let Some(tray) = &self.tray {
            tray.set_menu(tray_menu(self.window_visible));
        }
    }
}
