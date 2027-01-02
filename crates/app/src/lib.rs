#![forbid(unsafe_code)]

pub mod appearance;
pub mod keymap;
pub(crate) mod settings_file;
pub mod shell;
mod ui;
mod view;

use std::path::PathBuf;
use std::time::Duration;

use rune::{AppHandle, AppSpec, Key, KeyEvent, PointerPress, TextEdit, Tray, Tx, WakeKey, WindowHandle, WindowPlacement};
use telemetry::{
    ClassFilter, EndTaskOutcome, FileLockLookup, HostSample, LiveSource, ProcessPriority, ProcessView, ServiceActionOutcome, ServiceFilter,
    ServiceSortColumn, ServiceStartType, SessionHistory, SocketSortColumn, SortColumn, SortDir, StartupFilter, StartupSortColumn,
    TelemetrySource, capped_visible_grouped, capped_visible_rows, capped_visible_sockets, capped_visible_tree, default_process_columns,
    insert_visible_position, load_session_history, normalize_process_columns, save_session_history, subtree_pids, visible_services,
    visible_startup,
};

pub use shell::{
    SHOW_HIDE_ACCELERATOR, SHOW_HIDE_ID, SHOW_HIDE_LABEL, on_close_request, on_global_show_hide, on_reopen, on_window_placement,
    taskbar_state,
};
pub use view::view;

pub const TITLE: &str = "Rektor";
/// Stable sidebar ids. Digits follow [`visible_nav`]: on Windows, 1–7 map onto these
/// ids; elsewhere Startup Apps and Services are omitted and Settings is digit 5.
pub const SECTION_PROCESSES: usize = 0;
pub const SECTION_PERFORMANCE: usize = 1;
pub const SECTION_GPU: usize = 2;
pub const SECTION_NETWORK: usize = 3;
pub const SECTION_STARTUP: usize = 4;
pub const SECTION_SERVICES: usize = 5;
pub const SECTION_SETTINGS: usize = 6;
/// Full id space, including Windows-only sections.
pub const SECTION_COUNT: usize = 7;
const SAMPLE_WAKE: WakeKey = WakeKey::new(1);
const SERVICE_TOAST_SECS: f64 = 4.0;

/// One sidebar destination. `windows_only` sections are hidden when `cfg!(windows)` is false.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavSection {
    pub id: usize,
    pub label: &'static str,
    pub key: &'static str,
    pub windows_only: bool,
}

pub const NAV_SECTIONS: &[NavSection] = &[
    NavSection { id: SECTION_PROCESSES, label: "Processes", key: "nav-processes", windows_only: false },
    NavSection { id: SECTION_PERFORMANCE, label: "Performance", key: "nav-performance", windows_only: false },
    NavSection { id: SECTION_GPU, label: "GPU & NPU", key: "nav-gpu", windows_only: false },
    NavSection { id: SECTION_NETWORK, label: "Network", key: "nav-network", windows_only: false },
    NavSection { id: SECTION_STARTUP, label: "Startup Apps", key: "nav-startup", windows_only: true },
    NavSection { id: SECTION_SERVICES, label: "Services", key: "nav-services", windows_only: true },
    NavSection { id: SECTION_SETTINGS, label: "Settings", key: "nav-settings", windows_only: false },
];

/// Sidebar entries for this host. Order is the digit-key order (1 = first).
pub fn visible_nav(windows: bool) -> impl Iterator<Item = &'static NavSection> {
    NAV_SECTIONS.iter().filter(move |section| windows || !section.windows_only)
}

pub fn section_offered(id: usize, windows: bool) -> bool {
    visible_nav(windows).any(|section| section.id == id)
}

/// Section to render. A Windows-only id on another host falls back to Settings.
pub fn active_section(section: usize, windows: bool) -> usize {
    if section_offered(section, windows) { section } else { SECTION_SETTINGS }
}

/// `b'1'..=b'7'` → section id, if that digit is in the visible sidebar.
pub fn section_for_digit(windows: bool, digit: u8) -> Option<usize> {
    let index = digit.wrapping_sub(b'1') as usize;
    visible_nav(windows).nth(index).map(|section| section.id)
}

/// 0-based visible position → keycap label.
pub fn digit_key(position: usize) -> &'static str {
    match position {
        0 => "1",
        1 => "2",
        2 => "3",
        3 => "4",
        4 => "5",
        5 => "6",
        6 => "7",
        _ => "?",
    }
}

/// Sections that show a toolbar search field (Processes, Network, Startup Apps, Services).
pub fn section_has_search(section: usize) -> bool {
    matches!(section, 0 | 3 | 4 | 5)
}

/// Element key for the current section's search field (distinct per section).
pub fn search_key(section: usize) -> &'static str {
    match section {
        3 => "search-sockets",
        4 => "search-startup",
        5 => "search-services",
        _ => "search-processes",
    }
}

/// Selected Performance subsystem card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerfFocus {
    Cpu,
    Memory,
    Gpu,
    Network,
    Disk,
}

impl PerfFocus {
    pub const fn summary_id(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Gpu => "gpu",
            Self::Network => "network",
            Self::Disk => "disk",
        }
    }
}

/// Non-row context-menu targets. Row menus keep their own State fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageMenu {
    PerfCard(PerfFocus),
    PerfChart,
    PerfCores,
    Hardware,
    Disk(String),
    GpuCard(String),
    GpuChart,
    GpuDetails,
    NetIface(String),
    NetChart,
    NetSummary,
    Inspector,
    Family(String),
    ProcessHeader,
    SocketHeader,
    StartupHeader,
    ServiceHeader,
    StartupDetail,
    ServiceDetail,
    Settings,
    Sidebar(usize),
    Titlebar,
    Toolbar,
    Metric(String),
}

/// In-flight splitter drag. Session-only; the width itself is persisted on release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelDrag {
    pub panel: settings_file::PanelId,
    pub start_width: f32,
}

/// In-flight column resize. Session-only; the width itself is persisted on release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnDrag {
    pub table: settings_file::ColumnTable,
    pub id: &'static str,
    pub start_width: f32,
}

/// Disruptive service or startup action waiting on a confirm dialog.
/// The target name/id is captured when the dialog opens so a later sample
/// cannot redirect the action onto a different row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmKind {
    StopService,
    RestartService,
    DisableStartup,
    CloseSocket,
}

/// Transient Toast payload for a service Start / Stop / Restart / Enable result.
#[derive(Clone, Debug, PartialEq)]
pub struct ServiceToast {
    pub title: String,
    pub description: String,
    pub is_error: bool,
    /// Absolute clock deadline; stamped on the first poll after show.
    pub until: Option<f64>,
}

pub struct State {
    /// Sidebar section index (0 Processes … 4 Startup Apps, 5 Services, 6 Settings).
    pub section: usize,
    pub process_query: TextEdit,
    pub socket_query: TextEdit,
    pub startup_query: TextEdit,
    pub service_query: TextEdit,
    pub class_filter: ClassFilter,
    /// Flat list is the default. Tree nests by `parent_pid`.
    pub process_view: ProcessView,
    /// Pids whose children are hidden in tree view.
    pub collapsed_pids: Vec<u32>,
    /// Family keys whose children are hidden in Groups view.
    pub collapsed_families: Vec<String>,
    pub sort: SortColumn,
    pub sort_dir: SortDir,
    /// Visible Processes columns in display order. Process stays first; Command stays last when shown.
    pub process_columns: Vec<SortColumn>,
    /// When true, the Processes column chooser dialog is open.
    pub columns_dialog_open: bool,
    pub selected_pid: Option<u32>,
    /// Processes row context menu: target pid and the secondary-press anchor.
    /// Session-only; never written to the settings file.
    pub process_menu: Option<(u32, PointerPress)>,
    /// Whether the context-menu Set priority submenu is open.
    pub process_menu_priority_open: bool,
    /// Network socket row context menu: identity (`protocol-pid-local-remote`) and the secondary-press anchor.
    /// Session-only; never written to the settings file.
    pub socket_menu: Option<(String, PointerPress)>,
    /// Startup Apps row context menu: startup id and the secondary-press anchor.
    /// Session-only; never written to the settings file.
    pub startup_menu: Option<(String, PointerPress)>,
    /// Services row context menu: service name and the secondary-press anchor.
    /// Session-only; never written to the settings file.
    pub service_menu: Option<(String, PointerPress)>,
    /// Whether the Services context-menu Start type submenu is open.
    pub service_menu_starttype_open: bool,
    /// Captured disruptive action waiting on a confirm dialog. Session-only.
    pub pending_confirm: Option<(ConfirmKind, String)>,
    /// When true, the End Task confirm dialog is open.
    pub end_task_confirm: bool,
    /// When true, the Run new task dialog is open.
    pub run_task_open: bool,
    /// Command line typed in the Run new task dialog.
    pub run_task_command: TextEdit,
    /// Path typed or dropped for the Windows file-lock lookup.
    pub file_lock_query: TextEdit,
    /// Last file-lock lookup. `None` until Lookup runs.
    pub file_lock_result: Option<FileLockLookup>,
    pub paused: bool,
    /// Keep the desktop window above others (`WindowHandle::set_always_on_top`).
    pub always_on_top: bool,
    /// Opt-in system tray icon. Default off. Close hides only while the tray is live.
    pub tray_icon: bool,
    /// Taskbar Busy bar and badge. Default on.
    pub taskbar_monitor: bool,
    /// Last tray creation failure, shown in Settings. Cleared when the tray turns off.
    pub tray_error: Option<String>,
    /// Last global-shortcut registration failure, shown in Settings.
    pub shortcut_error: Option<String>,
    /// Opt-in short session history. Default off. Never records command lines, users, or remotes.
    pub session_history: bool,
    /// In-memory ring mirrored to [`Self::history_path`] when history is on.
    pub session_log: SessionHistory,
    /// Live sample interval in seconds (Settings chips: 0.5 / 1.0 / 2.0).
    pub sample_secs: f64,
    /// Dark / Light / follow the OS. Default Dark.
    pub appearance: appearance::AppearanceMode,
    /// Accent preset for buttons, selection, and focus. Default Ember.
    pub accent: appearance::AccentPreset,
    /// Compact / Default / Large text. Default keeps today's 12pt UI.
    pub font_size: appearance::FontSize,
    /// Bundled IBM Plex Mono, or the platform mono UI font.
    pub mono_font: appearance::MonoFont,
    /// Sidebar and right-hand detail widths. Defaults stay 200px / 280px.
    pub panel_widths: settings_file::PanelWidths,
    /// Active splitter drag: panel, width at press, and whether the panel sits leading.
    pub panel_drag: Option<PanelDrag>,
    /// Processes / Sockets / Startup / Services column widths.
    pub column_widths: settings_file::ColumnWidths,
    /// Active column resize: table, column id, and width at press.
    pub column_drag: Option<ColumnDrag>,
    /// Desktop config path. `None` in headless tests so they never read or write the user file.
    pub settings_path: Option<PathBuf>,
    /// Desktop history path. `None` in headless tests so they never write the user history file.
    pub history_path: Option<PathBuf>,
    /// Native window for always-on-top, hide/show, and the taskbar monitor. Set from desktop `App::on_window`; stays `None` headless.
    pub window: Option<WindowHandle>,
    /// Desktop app handle for tray callbacks and quit. Stays `None` headless.
    pub app_handle: Option<AppHandle<State>>,
    /// Live tray icon. Dropping it removes the icon. Stays `None` headless.
    pub tray: Option<Tray>,
    /// Whether the desktop window is currently shown. Headless toggles the flag only.
    pub window_visible: bool,
    /// Last native window placement. Desktop persists it; headless stays `None`.
    pub window_placement: Option<WindowPlacement>,
    /// Tray Quit sets this so close is not intercepted back to the tray.
    pub force_quit: bool,
    pub inspector_open: bool,
    pub sample: HostSample,
    pub source: LiveSource,
    pub perf_focus: PerfFocus,
    /// Selected volume for the Disk chart. `None` is All disks.
    pub selected_disk: Option<String>,
    /// CPU chart mode. `false` is overall utilization history; `true` is per-core bars.
    pub cpu_graph_logical: bool,
    /// Selected GPU engine key. `None` is overall GPU utilization.
    pub gpu_graph_engine: Option<String>,
    /// Non-row context menu: target id and the secondary-press anchor. Session-only.
    pub page_menu: Option<(PageMenu, PointerPress)>,
    /// Whether a page-menu submenu is open.
    pub page_menu_sub_open: bool,
    /// Nested page-menu submenu (for example GPU Single engine).
    pub page_menu_nested_open: bool,
    /// Whether the Processes affinity submenu is open.
    pub process_menu_affinity_open: bool,
    /// Whether the Processes Copy details submenu is open.
    pub process_menu_copy_open: bool,
    pub selected_iface: Option<String>,
    pub socket_sort: SocketSortColumn,
    pub socket_sort_dir: SortDir,
    pub startup_filter: StartupFilter,
    pub startup_sort: StartupSortColumn,
    pub startup_sort_dir: SortDir,
    pub service_filter: ServiceFilter,
    pub service_sort: ServiceSortColumn,
    pub service_sort_dir: SortDir,
    pub selected_startup: Option<String>,
    pub selected_service: Option<String>,
    /// Latest service action Toast (success, failure, or restart in progress).
    pub service_toast: Option<ServiceToast>,
    /// Service name whose restart is waiting for `SERVICE_STOPPED` on a later poll.
    pub pending_restart: Option<String>,
    /// Poll clock of the last OS sample. `None` until the first live sample.
    pub last_sample_at: Option<f64>,
    /// Window-local shortcuts. Headless default is [`keymap::Keymap::default`].
    pub keymap: keymap::Keymap,
    /// Settings is waiting for the next chord for this action.
    pub capturing_hotkey: Option<keymap::HotkeyAction>,
    /// Last remap refusal, shown under the shortcuts card.
    pub hotkey_error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        // Headless tests keep deterministic mock rows (e.g. pid 48210).
        Self::with_source(LiveSource::mock())
    }
}

impl State {
    pub fn with_source(source: LiveSource) -> Self {
        let sample = source.peek();
        let selected_pid = sample.processes.first().map(|p| p.pid);
        let selected_iface = sample.interfaces.first().map(|i| i.name.clone());
        let selected_startup = sample.startup_apps.first().map(|a| a.id.clone());
        let selected_service = sample.services.first().map(|s| s.name.clone());
        Self {
            section: 0,
            process_query: TextEdit::default(),
            socket_query: TextEdit::default(),
            startup_query: TextEdit::default(),
            service_query: TextEdit::default(),
            class_filter: ClassFilter::All,
            process_view: ProcessView::List,
            collapsed_pids: Vec::new(),
            collapsed_families: Vec::new(),
            sort: SortColumn::Cpu,
            sort_dir: SortDir::Desc,
            process_columns: default_process_columns(),
            columns_dialog_open: false,
            selected_pid,
            process_menu: None,
            process_menu_priority_open: false,
            socket_menu: None,
            startup_menu: None,
            service_menu: None,
            service_menu_starttype_open: false,
            pending_confirm: None,
            end_task_confirm: false,
            run_task_open: false,
            run_task_command: TextEdit::default(),
            file_lock_query: TextEdit::default(),
            file_lock_result: None,
            paused: false,
            always_on_top: false,
            tray_icon: false,
            taskbar_monitor: true,
            tray_error: None,
            shortcut_error: None,
            session_history: false,
            session_log: SessionHistory::new(),
            sample_secs: 1.0,
            appearance: appearance::AppearanceMode::default(),
            accent: appearance::AccentPreset::default(),
            font_size: appearance::FontSize::default(),
            mono_font: appearance::MonoFont::default(),
            panel_widths: settings_file::PanelWidths::default(),
            panel_drag: None,
            column_widths: settings_file::ColumnWidths::default(),
            column_drag: None,
            settings_path: None,
            history_path: None,
            window: None,
            app_handle: None,
            tray: None,
            window_visible: true,
            window_placement: None,
            force_quit: false,
            inspector_open: true,
            sample,
            source,
            perf_focus: PerfFocus::Cpu,
            selected_disk: None,
            cpu_graph_logical: false,
            gpu_graph_engine: None,
            page_menu: None,
            page_menu_sub_open: false,
            page_menu_nested_open: false,
            process_menu_affinity_open: false,
            process_menu_copy_open: false,
            selected_iface,
            socket_sort: SocketSortColumn::Process,
            socket_sort_dir: SortDir::Asc,
            startup_filter: StartupFilter::All,
            startup_sort: StartupSortColumn::Name,
            startup_sort_dir: SortDir::Asc,
            service_filter: ServiceFilter::All,
            service_sort: ServiceSortColumn::DisplayName,
            service_sort_dir: SortDir::Asc,
            selected_startup,
            selected_service,
            service_toast: None,
            pending_restart: None,
            last_sample_at: None,
            keymap: keymap::Keymap::default(),
            capturing_hotkey: None,
            hotkey_error: None,
        }
    }

    pub fn with_sysinfo() -> Self {
        let mut state = Self::with_source(LiveSource::sysinfo());
        let path = settings_file::user_settings_path();
        let loaded = settings_file::load_user_settings(&path);
        state.sample_secs = loaded.sample_secs;
        state.paused = loaded.paused;
        state.always_on_top = loaded.always_on_top;
        state.tray_icon = loaded.tray_icon;
        state.taskbar_monitor = loaded.taskbar_monitor;
        state.session_history = loaded.session_history;
        state.appearance = loaded.appearance;
        state.accent = loaded.accent;
        state.font_size = loaded.font_size;
        state.mono_font = loaded.mono_font;
        state.panel_widths = loaded.panel_widths;
        state.column_widths = loaded.column_widths;
        state.process_columns = loaded.process_columns.clone();
        state.keymap = loaded.keymap.clone();
        state.apply_persisted_ui(&loaded);
        state.window_placement = loaded.window_placement;
        state.settings_path = Some(path);
        let history_path = settings_file::user_session_history_path();
        if state.session_history {
            state.session_log = load_session_history(&history_path);
        }
        state.history_path = Some(history_path);
        state
    }

    pub fn set_sample_secs(&mut self, secs: f64) {
        self.sample_secs = settings_file::canonical_sample_secs(secs).unwrap_or(1.0);
        self.persist_settings();
    }

    pub fn toggle_paused(&mut self) {
        self.paused = !self.paused;
        self.apply_taskbar();
        self.persist_settings();
    }

    pub fn toggle_always_on_top(&mut self) {
        self.set_always_on_top(!self.always_on_top);
    }

    pub fn set_always_on_top(&mut self, on: bool) {
        self.always_on_top = on;
        if let Some(window) = &self.window {
            window.set_always_on_top(on);
        }
        self.persist_settings();
    }

    pub fn toggle_session_history(&mut self) {
        self.set_session_history(!self.session_history);
    }

    pub fn set_session_history(&mut self, on: bool) {
        self.session_history = on;
        if on && let Some(path) = &self.history_path {
            self.session_log = load_session_history(path);
        }
        self.persist_settings();
    }

    pub fn set_appearance(&mut self, mode: appearance::AppearanceMode) {
        self.appearance = mode;
        self.persist_settings();
    }

    pub fn set_accent(&mut self, accent: appearance::AccentPreset) {
        self.accent = accent;
        self.persist_settings();
    }

    pub fn set_font_size(&mut self, size: appearance::FontSize) {
        self.font_size = size;
        self.persist_settings();
    }

    pub fn set_mono_font(&mut self, mono: appearance::MonoFont) {
        self.mono_font = mono;
        self.persist_settings();
    }

    /// Desktop `App::on_window`: remember the handle and apply the persisted stacking flag.
    pub fn attach_window(&mut self, window: WindowHandle) {
        window.set_always_on_top(self.always_on_top);
        self.window = Some(window);
        self.window_visible = true;
        self.apply_taskbar();
    }

    pub(crate) fn persist_settings(&self) {
        let Some(path) = &self.settings_path else {
            return;
        };
        let settings = settings_file::UserSettings {
            sample_secs: self.sample_secs,
            paused: self.paused,
            always_on_top: self.always_on_top,
            tray_icon: self.tray_icon,
            taskbar_monitor: self.taskbar_monitor,
            session_history: self.session_history,
            appearance: self.appearance,
            accent: self.accent,
            font_size: self.font_size,
            mono_font: self.mono_font,
            panel_widths: self.panel_widths,
            column_widths: self.column_widths,
            process_columns: self.process_columns.clone(),
            keymap: self.keymap.clone(),
            last_section: self.section,
            process_sort: self.sort,
            process_sort_dir: self.sort_dir,
            process_query: self.process_query.text.clone(),
            process_view: self.process_view,
            inspector_open: self.inspector_open,
            window_placement: self.window_placement,
        };
        // A failed write keeps the in-memory setting. The next change tries again.
        drop(settings_file::save_user_settings(path, &settings));
    }

    pub fn start_hotkey_capture(&mut self, action: keymap::HotkeyAction) {
        self.capturing_hotkey = Some(action);
        self.hotkey_error = None;
    }

    pub fn cancel_hotkey_capture(&mut self) {
        self.capturing_hotkey = None;
        self.hotkey_error = None;
    }

    /// Restore sample interval, pause, always-on-top, tray, taskbar monitor, session history, appearance, Processes columns, hotkeys, and last-used UI state.
    pub fn reset_defaults(&mut self) {
        self.sample_secs = 1.0;
        self.paused = false;
        self.keymap = keymap::Keymap::default();
        self.capturing_hotkey = None;
        self.hotkey_error = None;
        self.session_history = false;
        self.session_log = SessionHistory::new();
        self.appearance = appearance::AppearanceMode::default();
        self.accent = appearance::AccentPreset::default();
        self.font_size = appearance::FontSize::default();
        self.mono_font = appearance::MonoFont::default();
        self.panel_widths = settings_file::PanelWidths::default();
        self.panel_drag = None;
        self.column_widths = settings_file::ColumnWidths::default();
        self.column_drag = None;
        self.process_columns = default_process_columns();
        self.section = SECTION_PROCESSES;
        self.sort = SortColumn::Cpu;
        self.sort_dir = SortDir::Desc;
        self.process_query.clear();
        self.process_view = ProcessView::List;
        self.inspector_open = true;
        self.set_tray_icon(false);
        self.set_taskbar_monitor(true);
        self.set_always_on_top(false);
        self.apply_taskbar();
        self.persist_settings();
    }

    fn apply_persisted_ui(&mut self, loaded: &settings_file::UserSettings) {
        self.section = active_section(loaded.last_section, cfg!(windows));
        self.sort = loaded.process_sort;
        self.sort_dir = loaded.process_sort_dir;
        if !self.process_columns.contains(&self.sort) {
            self.sort = SortColumn::Name;
            self.sort_dir = SortDir::Asc;
        }
        self.process_query.replace_text(loaded.process_query.clone());
        self.process_view = loaded.process_view;
        self.inspector_open = loaded.inspector_open;
        if self.inspector_open && self.section == SECTION_PROCESSES && self.selected_pid.is_none() {
            self.inspector_open = false;
        }
    }

    /// Switch the sidebar section and persist it on desktop.
    pub fn set_section(&mut self, section: usize) {
        self.section = section;
        self.persist_settings();
    }

    /// Show or hide the Processes inspector and persist it on desktop.
    pub fn set_inspector_open(&mut self, open: bool) {
        self.inspector_open = open;
        self.persist_settings();
    }

    pub fn toggle_inspector(&mut self) {
        self.set_inspector_open(!self.inspector_open);
    }

    pub fn request_columns_dialog(&mut self) {
        if self.confirm_blocked() {
            return;
        }
        self.close_row_menus();
        self.columns_dialog_open = true;
    }

    pub fn cancel_columns_dialog(&mut self) {
        self.columns_dialog_open = false;
    }

    pub fn set_process_column_visible(&mut self, col: SortColumn, visible: bool) {
        if col == SortColumn::Name {
            return;
        }
        let shown = self.process_columns.contains(&col);
        if shown == visible {
            return;
        }
        if visible {
            self.process_columns = insert_visible_position(&self.process_columns, col);
        } else {
            self.process_columns.retain(|item| *item != col);
            self.process_columns = normalize_process_columns(std::mem::take(&mut self.process_columns));
            if self.sort == col {
                self.sort = SortColumn::Name;
                self.sort_dir = SortDir::Asc;
            }
        }
        self.persist_settings();
    }

    pub fn move_process_column(&mut self, col: SortColumn, up: bool) {
        if col == SortColumn::Name || col == SortColumn::Cmd {
            return;
        }
        let Some(index) = self.process_columns.iter().position(|item| *item == col) else {
            return;
        };
        let target = if up {
            if index <= 1 {
                return;
            }
            index - 1
        } else {
            let next = index + 1;
            if next >= self.process_columns.len() || self.process_columns[next] == SortColumn::Cmd {
                return;
            }
            next
        };
        self.process_columns.swap(index, target);
        self.process_columns = normalize_process_columns(std::mem::take(&mut self.process_columns));
        self.persist_settings();
    }

    pub fn reset_process_columns(&mut self) {
        self.process_columns = default_process_columns();
        self.column_widths.reset_table(settings_file::ColumnTable::Processes);
        self.column_drag = None;
        self.persist_settings();
    }

    pub fn column_width(&self, table: settings_file::ColumnTable, id: &str) -> f32 {
        self.column_widths.get(table, id)
    }

    pub fn begin_column_drag(&mut self, table: settings_file::ColumnTable, id: &'static str) {
        self.column_drag = Some(ColumnDrag { table, id, start_width: self.column_widths.get(table, id) });
    }

    pub fn drag_column(&mut self, dx: f32, tx: &mut Tx) {
        let Some(drag) = self.column_drag else {
            tx.live_only();
            return;
        };
        let next = {
            let Some(spec) = drag.table.spec(drag.id) else {
                tx.live_only();
                return;
            };
            let raw = drag.start_width + dx;
            if !raw.is_finite() { spec.default } else { raw.clamp(spec.min, spec.max) }
        };
        if (next - self.column_widths.get(drag.table, drag.id)).abs() < 0.5 {
            tx.live_only();
            return;
        }
        self.column_widths.set(drag.table, drag.id, next);
        tx.instant();
    }

    pub fn end_column_drag(&mut self, cancelled: bool) {
        let Some(drag) = self.column_drag.take() else {
            return;
        };
        if cancelled {
            self.column_widths.set(drag.table, drag.id, drag.start_width);
            return;
        }
        self.persist_settings();
    }

    pub fn reset_column_width(&mut self, table: settings_file::ColumnTable, id: &str) {
        self.column_drag = None;
        if let Some(spec) = table.spec(id) {
            self.column_widths.set(table, spec.id, spec.default);
            self.persist_settings();
        }
    }

    pub fn panel_width(&self, panel: settings_file::PanelId) -> f32 {
        self.panel_widths.get(panel)
    }

    /// Inspector width. Large text still opens at 360 until the user resizes the inspector.
    pub fn inspector_width(&self) -> f32 {
        let stored = self.panel_width(settings_file::PanelId::Inspector);
        if self.font_size == appearance::FontSize::Large && (stored - settings_file::PanelId::Inspector.default_width()).abs() < 0.5 {
            stored.max(360.0)
        } else {
            stored
        }
    }

    pub fn begin_panel_drag(&mut self, panel: settings_file::PanelId) {
        self.panel_drag = Some(PanelDrag { panel, start_width: self.panel_widths.get(panel) });
    }

    /// Apply pointer travel. Leading panels grow with positive `dx`; trailing panels grow leftward.
    pub fn drag_panel(&mut self, dx: f32, tx: &mut Tx) {
        let Some(drag) = self.panel_drag else {
            tx.live_only();
            return;
        };
        let signed = if drag.panel.leading() { dx } else { -dx };
        let next = settings_file::clamp_panel_width(drag.panel, drag.start_width + signed);
        if (next - self.panel_widths.get(drag.panel)).abs() < 0.5 {
            tx.live_only();
            return;
        }
        self.panel_widths.set(drag.panel, next);
        tx.instant();
    }

    pub fn end_panel_drag(&mut self, cancelled: bool) {
        let Some(drag) = self.panel_drag.take() else {
            return;
        };
        if cancelled {
            self.panel_widths.set(drag.panel, drag.start_width);
            return;
        }
        self.persist_settings();
    }

    pub fn reset_panel_width(&mut self, panel: settings_file::PanelId) {
        self.panel_drag = None;
        self.panel_widths.set(panel, panel.default_width());
        self.persist_settings();
    }

    fn record_session_sample(&mut self) {
        if !self.session_history {
            return;
        }
        let unix_secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        self.session_log.push_sample(&self.sample, unix_secs);
        if let Some(path) = &self.history_path {
            drop(save_session_history(path, &self.session_log));
        }
    }

    fn apply_captured_chord(&mut self, chord: keymap::Chord) {
        let Some(action) = self.capturing_hotkey else {
            return;
        };
        match self.keymap.bind(action, chord) {
            Ok(()) => {
                self.capturing_hotkey = None;
                self.hotkey_error = None;
                self.persist_settings();
            }
            Err(other) => {
                self.hotkey_error = Some(format!("Already used by {}", other.settings_label(cfg!(windows))));
            }
        }
    }

    pub fn set_process_view(&mut self, view: ProcessView) {
        self.process_view = view;
        self.persist_settings();
    }

    pub fn toggle_collapsed(&mut self, pid: u32) {
        if let Some(index) = self.collapsed_pids.iter().position(|p| *p == pid) {
            self.collapsed_pids.swap_remove(index);
        } else {
            self.collapsed_pids.push(pid);
        }
    }

    pub fn toggle_collapsed_family(&mut self, key: impl Into<String>) {
        let key = key.into();
        if let Some(index) = self.collapsed_families.iter().position(|k| k == &key) {
            self.collapsed_families.swap_remove(index);
        } else {
            self.collapsed_families.push(key);
        }
    }

    /// Rows in the same order the table paints, after filter, sort, and the 200 cap.
    fn visible_process_rows(&self) -> Vec<&telemetry::ProcessRow> {
        match self.process_view {
            ProcessView::List => {
                capped_visible_rows(&self.sample.processes, &self.process_query.text, self.class_filter, self.sort, self.sort_dir).0
            }
            ProcessView::Tree => capped_visible_tree(
                &self.sample.processes,
                &self.process_query.text,
                self.class_filter,
                self.sort,
                self.sort_dir,
                &self.collapsed_pids,
            )
            .0
            .into_iter()
            .map(|row| row.process)
            .collect(),
            ProcessView::Grouped => capped_visible_grouped(
                &self.sample.processes,
                &self.process_query.text,
                self.class_filter,
                self.sort,
                self.sort_dir,
                &self.collapsed_families,
            )
            .0
            .processes()
            .to_vec(),
        }
    }

    fn next_visible_pid(&self, pid: u32, skip: &[u32]) -> Option<u32> {
        let rows = self.visible_process_rows();
        let index = rows.iter().position(|p| p.pid == pid)?;
        let later = rows.iter().skip(index + 1).find(|p| !skip.contains(&p.pid)).map(|p| p.pid);
        later.or_else(|| rows.iter().take(index).rev().find(|p| !skip.contains(&p.pid)).map(|p| p.pid))
    }

    /// Steps `selected_pid` one row in the capped visible Processes window (list or tree).
    fn move_selected_process(&mut self, down: bool) {
        let rows = self.visible_process_rows();
        if rows.is_empty() {
            return;
        }
        let pids: Vec<u32> = rows.iter().map(|p| p.pid).collect();
        self.selected_pid = match self.selected_pid {
            Some(pid) => match pids.iter().position(|&p| p == pid) {
                Some(i) if down && i + 1 < pids.len() => Some(pids[i + 1]),
                Some(i) if down => Some(pids[i]),
                Some(i) if i > 0 => Some(pids[i - 1]),
                Some(i) => Some(pids[i]),
                None if down => Some(pids[0]),
                None => pids.last().copied(),
            },
            None if down => Some(pids[0]),
            None => pids.last().copied(),
        };
    }

    fn open_process_inspector(&mut self) {
        if self.selected_pid.is_some() {
            self.set_inspector_open(true);
        }
    }

    /// Keyboard context-menu chord: Menu, or Shift+F10 with no other modifiers.
    fn row_menu_chord(ev: &KeyEvent) -> bool {
        let mods = ev.mods;
        let plain = !mods.cmd && !mods.alt;
        match ev.key {
            Key::ContextMenu => plain && !mods.shift,
            Key::Function(10) => plain && mods.shift,
            _ => false,
        }
    }

    /// Open the current section's row menu for the existing selection. No selection is a no-op.
    /// The kit menu needs a [`PointerPress`]; rows are not focusable, so the keyboard path
    /// anchors at a stable content-column point instead of a pointer press.
    pub fn open_selected_row_menu(&mut self) -> bool {
        let point = PointerPress { x: 220.0, y: 140.0 };
        match self.section {
            SECTION_PROCESSES => {
                let Some(pid) = self.selected_pid else {
                    return false;
                };
                if !self.visible_process_rows().iter().any(|row| row.pid == pid) {
                    return false;
                }
                self.open_process_menu(pid, point);
                true
            }
            SECTION_NETWORK => {
                let Some(pid) = self.selected_pid else {
                    return false;
                };
                let (sockets, _) =
                    capped_visible_sockets(&self.sample.sockets, &self.socket_query.text, self.socket_sort, self.socket_sort_dir);
                let Some(sock) = sockets.iter().find(|sock| sock.pid == pid) else {
                    return false;
                };
                self.open_socket_menu(crate::ui::socket_identity(sock), point);
                true
            }
            SECTION_STARTUP => {
                let Some(id) = self.selected_startup.clone() else {
                    return false;
                };
                if !visible_startup(
                    &self.sample.startup_apps,
                    &self.startup_query.text,
                    self.startup_filter,
                    self.startup_sort,
                    self.startup_sort_dir,
                )
                .iter()
                .any(|app| app.id == id)
                {
                    return false;
                }
                self.open_startup_menu(id, point);
                true
            }
            SECTION_SERVICES => {
                let Some(name) = self.selected_service.clone() else {
                    return false;
                };
                if !visible_services(
                    &self.sample.services,
                    &self.service_query.text,
                    self.service_filter,
                    self.service_sort,
                    self.service_sort_dir,
                )
                .iter()
                .any(|svc| svc.name == name)
                {
                    return false;
                }
                self.open_service_menu(name, point);
                true
            }
            SECTION_PERFORMANCE => {
                self.open_page_menu(PageMenu::PerfChart, point);
                true
            }
            SECTION_GPU => {
                self.open_page_menu(PageMenu::GpuChart, point);
                true
            }
            SECTION_SETTINGS => {
                self.open_page_menu(PageMenu::Settings, point);
                true
            }
            _ => false,
        }
    }

    /// Select `pid` and store the secondary-press point. Does not open the inspector.
    pub fn open_process_menu(&mut self, pid: u32, point: PointerPress) {
        self.close_row_menus();
        self.selected_pid = Some(pid);
        self.process_menu = Some((pid, point));
        self.process_menu_priority_open = false;
        self.process_menu_affinity_open = false;
        self.process_menu_copy_open = false;
    }

    pub fn open_page_menu(&mut self, menu: PageMenu, point: PointerPress) {
        self.close_row_menus();
        self.page_menu = Some((menu, point));
        self.page_menu_sub_open = false;
        self.page_menu_nested_open = false;
    }

    pub fn close_page_menu(&mut self) {
        self.page_menu = None;
        self.page_menu_sub_open = false;
        self.page_menu_nested_open = false;
    }

    pub fn close_process_menu(&mut self) {
        self.process_menu = None;
        self.process_menu_priority_open = false;
        self.process_menu_affinity_open = false;
        self.process_menu_copy_open = false;
    }

    /// Menu pid if that process is still in the current sample.
    pub fn live_process_menu_pid(&self) -> Option<u32> {
        let (pid, _) = self.process_menu.as_ref()?;
        self.sample.process(*pid).map(|_| *pid)
    }

    /// Select the socket row and store the secondary-press point. Does not change section.
    pub fn open_socket_menu(&mut self, identity: String, point: PointerPress) {
        if let Some(sock) = self.sample.sockets.iter().find(|sock| crate::ui::socket_identity(sock) == identity)
            && sock.pid != 0
        {
            self.selected_pid = Some(sock.pid);
        }
        self.close_row_menus();
        self.socket_menu = Some((identity, point));
    }

    pub fn close_socket_menu(&mut self) {
        self.socket_menu = None;
    }

    /// Menu identity if a matching socket is still in the current sample.
    pub fn live_socket_menu_identity(&self) -> Option<&str> {
        let (identity, _) = self.socket_menu.as_ref()?;
        self.sample.sockets.iter().any(|sock| crate::ui::socket_identity(sock) == *identity).then_some(identity.as_str())
    }

    /// Select `id` and store the secondary-press point.
    pub fn open_startup_menu(&mut self, id: String, point: PointerPress) {
        self.selected_startup = Some(id.clone());
        self.close_row_menus();
        self.startup_menu = Some((id, point));
    }

    pub fn close_startup_menu(&mut self) {
        self.startup_menu = None;
    }

    /// Menu startup id if that entry is still in the current sample.
    pub fn live_startup_menu_id(&self) -> Option<&str> {
        let (id, _) = self.startup_menu.as_ref()?;
        self.sample.startup(id).map(|_| id.as_str())
    }

    /// Select `name` and store the secondary-press point.
    pub fn open_service_menu(&mut self, name: String, point: PointerPress) {
        self.selected_service = Some(name.clone());
        self.close_row_menus();
        self.service_menu = Some((name, point));
        self.service_menu_starttype_open = false;
    }

    pub fn close_service_menu(&mut self) {
        self.service_menu = None;
        self.service_menu_starttype_open = false;
    }

    /// Menu service name if that service is still in the current sample.
    pub fn live_service_menu_name(&self) -> Option<&str> {
        let (name, _) = self.service_menu.as_ref()?;
        self.sample.service(name).map(|_| name.as_str())
    }

    pub fn any_row_menu_open(&self) -> bool {
        self.process_menu.is_some()
            || self.socket_menu.is_some()
            || self.startup_menu.is_some()
            || self.service_menu.is_some()
            || self.page_menu.is_some()
    }

    pub fn close_row_menus(&mut self) {
        self.close_process_menu();
        self.close_socket_menu();
        self.close_startup_menu();
        self.close_service_menu();
        self.close_page_menu();
    }

    fn confirm_blocked(&self) -> bool {
        self.end_task_confirm || self.pending_confirm.is_some() || self.run_task_open || self.columns_dialog_open
    }

    /// Stage Stop behind the confirm dialog. No-op when another dialog is already open.
    pub fn request_stop_selected_service(&mut self) {
        if self.confirm_blocked() {
            return;
        }
        if let Some(name) = self.selected_service.clone() {
            self.pending_confirm = Some((ConfirmKind::StopService, name));
        }
    }

    /// Stage Restart behind the confirm dialog. No-op when another dialog is already open.
    pub fn request_restart_selected_service(&mut self) {
        if self.confirm_blocked() {
            return;
        }
        if let Some(name) = self.selected_service.clone() {
            self.pending_confirm = Some((ConfirmKind::RestartService, name));
        }
    }

    /// Stage Close connection behind the confirm dialog. Ineligible sockets stay view-only.
    pub fn request_close_socket(&mut self, identity: String) {
        if self.confirm_blocked() {
            return;
        }
        let Some(sock) = self.sample.sockets.iter().find(|sock| crate::ui::socket_identity(sock) == identity) else {
            return;
        };
        if sock.closable() {
            self.pending_confirm = Some((ConfirmKind::CloseSocket, identity));
        }
    }

    /// Stage Disable for a writable enabled startup entry. Enabling, and disabling a
    /// machine entry, fall through to [`Self::toggle_selected_startup`] so the elevation
    /// toast is unchanged.
    pub fn request_disable_selected_startup(&mut self) {
        if self.confirm_blocked() {
            return;
        }
        let Some(id) = self.selected_startup.clone() else {
            return;
        };
        let Some(app) = self.sample.startup(&id) else {
            return;
        };
        if app.enabled && app.origin.writable() {
            self.pending_confirm = Some((ConfirmKind::DisableStartup, id));
        } else {
            self.toggle_selected_startup();
        }
    }

    pub fn cancel_pending_confirm(&mut self) {
        self.pending_confirm = None;
    }

    /// Run the captured action if the target is still in the current sample.
    pub fn confirm_pending(&mut self) {
        let Some((kind, target)) = self.pending_confirm.take() else {
            return;
        };
        match kind {
            ConfirmKind::StopService => {
                if self.sample.service(&target).is_none() {
                    return;
                }
                self.selected_service = Some(target);
                self.stop_selected_service();
            }
            ConfirmKind::RestartService => {
                if self.sample.service(&target).is_none() {
                    return;
                }
                self.selected_service = Some(target);
                self.restart_selected_service();
            }
            ConfirmKind::DisableStartup => {
                if self.sample.startup(&target).is_none() {
                    return;
                }
                self.selected_startup = Some(target);
                self.toggle_selected_startup();
            }
            ConfirmKind::CloseSocket => {
                self.close_confirmed_socket(&target);
            }
        }
    }

    fn close_confirmed_socket(&mut self, identity: &str) {
        let Some(sock) = self.sample.sockets.iter().find(|sock| crate::ui::socket_identity(sock) == identity).cloned() else {
            return;
        };
        if !sock.closable() {
            return;
        }
        let next_pid = self.next_visible_socket_pid(identity);
        let name = if sock.process_name.is_empty() { format!("PID {}", sock.pid) } else { sock.process_name.clone() };
        let outcome = self.source.close_tcp_connection(sock.pid, &sock.local_addr, &sock.remote_addr);
        self.sample = self.source.peek();
        let still_there = self.sample.sockets.iter().any(|row| crate::ui::socket_identity(row) == identity);
        if outcome == ServiceActionOutcome::Ok || !still_there {
            self.selected_pid =
                next_pid.filter(|&pid| self.sample.sockets.iter().any(|row| row.pid == pid) || self.sample.process(pid).is_some());
        }
        self.service_toast = Some(close_socket_toast(&name, &sock.local_addr, &sock.remote_addr, outcome));
    }

    fn next_visible_socket_pid(&self, identity: &str) -> Option<u32> {
        let (sockets, _) = capped_visible_sockets(&self.sample.sockets, &self.socket_query.text, self.socket_sort, self.socket_sort_dir);
        let index = sockets.iter().position(|sock| crate::ui::socket_identity(sock) == identity)?;
        sockets.get(index + 1).or_else(|| index.checked_sub(1).and_then(|prev| sockets.get(prev))).map(|sock| sock.pid)
    }

    /// Cycle the Processes selection to the next visible row whose name starts with `ch`.
    ///
    /// Search starts after the current selection and wraps. No match leaves the selection
    /// unchanged. The inspector does not open.
    fn jump_to_letter(&mut self, ch: char) -> bool {
        let rows = self.visible_process_rows();
        if rows.is_empty() {
            return false;
        }
        let start = self.selected_pid.and_then(|pid| rows.iter().position(|p| p.pid == pid)).map(|i| i + 1).unwrap_or(0);
        for offset in 0..rows.len() {
            let row = rows[(start + offset) % rows.len()];
            if name_starts_with_letter(&row.name, ch) {
                self.selected_pid = Some(row.pid);
                return true;
            }
        }
        false
    }

    pub fn request_end_selected_task(&mut self) {
        if self.columns_dialog_open {
            return;
        }
        if self.selected_pid.is_some() {
            self.end_task_confirm = true;
        }
    }

    pub fn cancel_end_task(&mut self) {
        self.end_task_confirm = false;
    }

    pub fn request_run_task(&mut self) {
        if self.end_task_confirm || self.columns_dialog_open {
            return;
        }
        self.run_task_open = true;
    }

    pub fn cancel_run_task(&mut self) {
        self.run_task_open = false;
    }

    /// Read-only lookup of processes using the typed or dropped path.
    pub fn lookup_file_locks(&mut self) {
        self.file_lock_result = Some(self.source.who_has_file_open(&self.file_lock_query.text));
    }

    /// Fill the path field from a dropped file and run the lookup.
    pub fn accept_dropped_lock_path(&mut self, path: &std::path::Path) {
        self.file_lock_query.replace_text(path.to_string_lossy());
        self.lookup_file_locks();
    }

    /// True when the Run new task field has a non-empty command.
    pub fn run_task_ready(&self) -> bool {
        !self.run_task_command.text.trim().is_empty()
    }

    /// Spawn the typed command. Mock adds a synthetic row; live hosts spawn and
    /// leave the process list to the next sample. Empty input is a no-op.
    pub fn confirm_run_task(&mut self) {
        if !self.run_task_ready() {
            return;
        }
        let command = self.run_task_command.text.trim().to_string();
        let before: Vec<u32> = self.sample.processes.iter().map(|p| p.pid).collect();
        let outcome = self.source.run_task(&command);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
            if let Some(pid) = self.sample.processes.iter().map(|p| p.pid).find(|pid| !before.contains(pid)) {
                self.selected_pid = Some(pid);
            }
            self.run_task_command.clear();
            self.run_task_open = false;
            self.service_toast = Some(ServiceToast {
                title: format!("Started {command}"),
                description: "The command was launched.".into(),
                is_error: false,
                until: None,
            });
            return;
        }
        self.service_toast = Some(run_task_toast(&command, outcome));
    }

    /// Ends the selected process and selects the next visible table row (or the previous when
    /// ending the last row). Closes the confirm dialog.
    pub fn end_selected_task(&mut self) {
        let Some(pid) = self.selected_pid else {
            self.end_task_confirm = false;
            return;
        };
        let name = self.sample.process(pid).map(|p| p.name.clone()).unwrap_or_else(|| format!("PID {pid}"));
        let next_pid = self.next_visible_pid(pid, &[]);
        let outcome = self.source.end_task(pid);
        self.finish_end_task(pid, &name, next_pid, outcome);
    }

    /// Ends the selected process and every descendant. Same next-row rule as
    /// [`Self::end_selected_task`], skipping pids that were part of the subtree.
    pub fn end_selected_tree(&mut self) {
        let Some(pid) = self.selected_pid else {
            self.end_task_confirm = false;
            return;
        };
        let name = self.sample.process(pid).map(|p| p.name.clone()).unwrap_or_else(|| format!("PID {pid}"));
        let killed = subtree_pids(&self.sample.processes, pid);
        let next_pid = self.next_visible_pid(pid, &killed);
        let outcome = self.source.end_tasks(&killed);
        self.finish_end_task(pid, &name, next_pid, outcome);
    }

    fn finish_end_task(&mut self, pid: u32, name: &str, next_pid: Option<u32>, outcome: EndTaskOutcome) {
        self.sample = self.source.peek();
        self.collapsed_pids.retain(|p| self.sample.process(*p).is_some());
        let still_there = self.sample.process(pid).is_some();
        if outcome == EndTaskOutcome::Ok || !still_there {
            self.selected_pid =
                next_pid.filter(|&p| self.sample.process(p).is_some()).or_else(|| self.sample.processes.first().map(|p| p.pid));
        }
        if outcome != EndTaskOutcome::Ok {
            self.service_toast = Some(end_task_toast(name, outcome));
        }
        self.end_task_confirm = false;
    }

    pub fn dismiss_service_toast(&mut self) {
        self.service_toast = None;
    }

    pub fn start_selected_service(&mut self) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        let outcome = self.source.start_service(&name);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        self.service_toast = Some(service_toast_for("start", &name, outcome));
    }

    pub fn stop_selected_service(&mut self) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        let outcome = self.source.stop_service(&name);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        self.service_toast = Some(service_toast_for("stop", &name, outcome));
    }

    pub fn restart_selected_service(&mut self) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        let outcome = self.source.restart_service(&name);
        if matches!(outcome, ServiceActionOutcome::Ok | ServiceActionOutcome::Pending) {
            self.sample = self.source.peek();
        }
        self.pending_restart = if outcome == ServiceActionOutcome::Pending { Some(name.clone()) } else { None };
        self.service_toast = Some(service_toast_for("restart", &name, outcome));
    }

    /// One non-blocking step of a pending restart. Returns true when a toast was updated.
    pub fn poll_pending_restart(&mut self) -> bool {
        let Some(name) = self.pending_restart.clone() else {
            return false;
        };
        let Some(outcome) = self.source.poll_service_restart() else {
            return false;
        };
        if outcome == ServiceActionOutcome::Pending {
            return false;
        }
        self.pending_restart = None;
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        self.service_toast = Some(service_toast_for("restart", &name, outcome));
        true
    }

    pub fn open_selected_file_location(&mut self) {
        let Some(pid) = self.selected_pid else {
            return;
        };
        let Some(proc) = self.sample.process(pid) else {
            return;
        };
        let exe = proc.exe.clone();
        if let Err(message) = telemetry::open_file_location(&exe) {
            self.service_toast =
                Some(ServiceToast { title: "Could not open location".into(), description: message, is_error: true, until: None });
        }
    }

    pub fn set_selected_start_type(&mut self, kind: ServiceStartType) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        let outcome = self.source.set_service_start_type(&name, kind);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        let action = match kind {
            ServiceStartType::Automatic => "enable",
            ServiceStartType::Manual => "set to Manual",
            ServiceStartType::Disabled => "disable",
            ServiceStartType::Boot | ServiceStartType::System | ServiceStartType::Unknown => "update",
        };
        self.service_toast = Some(service_toast_for(action, &name, outcome));
    }

    pub fn set_selected_priority(&mut self, priority: ProcessPriority) {
        let Some(pid) = self.selected_pid else {
            return;
        };
        let name = self.sample.process(pid).map(|proc| proc.name.clone()).unwrap_or_else(|| format!("pid {pid}"));
        let outcome = self.source.set_process_priority(pid, priority);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        self.service_toast = Some(priority_toast(&name, priority, outcome));
    }

    pub fn set_selected_efficiency_mode(&mut self, enabled: bool) {
        let Some(pid) = self.selected_pid else {
            return;
        };
        let name = self.sample.process(pid).map(|proc| proc.name.clone()).unwrap_or_else(|| format!("pid {pid}"));
        let outcome = self.source.set_process_efficiency_mode(pid, enabled);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        self.service_toast = Some(efficiency_toast(&name, enabled, outcome));
    }

    pub fn selected_affinity_mask(&self) -> Option<u64> {
        let pid = self.selected_pid?;
        self.sample.process(pid).and_then(|proc| proc.affinity).or_else(|| telemetry::query_process_affinity(pid))
    }

    pub fn set_selected_affinity(&mut self, mask: u64) {
        let Some(pid) = self.selected_pid else {
            return;
        };
        let name = self.sample.process(pid).map(|proc| proc.name.clone()).unwrap_or_else(|| format!("pid {pid}"));
        let outcome = self.source.set_process_affinity(pid, mask);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        self.service_toast = Some(affinity_toast(&name, outcome));
    }

    pub fn toggle_selected_affinity_cpu(&mut self, cpu: usize) {
        let current = self.selected_affinity_mask().unwrap_or_else(|| telemetry::all_cpus_mask(self.sample.cpu_cores));
        let next = telemetry::toggle_affinity_cpu(current, cpu);
        if next != current {
            self.set_selected_affinity(next);
        }
    }

    pub fn create_selected_dump(&mut self) {
        let Some(pid) = self.selected_pid else {
            return;
        };
        let name = self.sample.process(pid).map(|proc| proc.name.clone()).unwrap_or_else(|| format!("pid {pid}"));
        match self.source.create_process_dump(pid, &name) {
            Ok(path) => {
                self.service_toast = Some(ServiceToast {
                    title: "Dump file written".into(),
                    description: path.display().to_string(),
                    is_error: false,
                    until: None,
                });
            }
            Err(outcome) => {
                self.service_toast = Some(ServiceToast {
                    title: if outcome == ServiceActionOutcome::ElevationRequired {
                        "Needs elevation".into()
                    } else {
                        "Could not write dump".into()
                    },
                    description: name,
                    is_error: true,
                    until: None,
                });
            }
        }
    }

    pub fn select_disk(&mut self, mount: Option<String>) {
        self.selected_disk = mount.filter(|m| self.sample.disk(m).is_some());
        self.perf_focus = PerfFocus::Disk;
    }

    pub fn close_desktop_window(&mut self) {
        if let Some(window) = &self.window {
            window.close();
        }
    }

    pub fn open_startup_file_location(&mut self) {
        let Some(id) = self.selected_startup.clone() else {
            return;
        };
        let Some(app) = self.sample.startup(&id) else {
            return;
        };
        let exe = startup_exe_from_command(&app.command);
        if exe.is_empty() {
            self.service_toast = Some(ServiceToast {
                title: "Could not open location".into(),
                description: "This startup entry has no executable path.".into(),
                is_error: true,
                until: None,
            });
            return;
        }
        if let Err(message) = telemetry::open_file_location(&exe) {
            self.service_toast =
                Some(ServiceToast { title: "Could not open location".into(), description: message, is_error: true, until: None });
        }
    }

    pub fn open_services_console(&mut self) {
        let outcome = telemetry::spawn_run_command("services.msc");
        if outcome != ServiceActionOutcome::Ok {
            self.service_toast = Some(ServiceToast {
                title: "Could not open Services".into(),
                description: "services.msc did not start.".into(),
                is_error: true,
                until: None,
            });
        }
    }

    pub fn view_file_lock_process(&mut self, pid: u32) {
        if self.sample.process(pid).is_none() {
            self.service_toast = Some(ServiceToast {
                title: "Process not in the list".into(),
                description: format!("PID {pid} is not in the current sample."),
                is_error: true,
                until: None,
            });
            return;
        }
        self.set_section(SECTION_PROCESSES);
        self.selected_pid = Some(pid);
        self.set_inspector_open(true);
    }

    pub fn toggle_collapsed_all_families(&mut self, collapse: bool) {
        if collapse {
            let grouped = capped_visible_grouped(
                &self.sample.processes,
                &self.process_query.text,
                self.class_filter,
                self.sort,
                self.sort_dir,
                &self.collapsed_families,
            )
            .0;
            self.collapsed_families = grouped.headers().iter().map(|header| header.key.clone()).collect();
        } else {
            self.collapsed_families.clear();
        }
    }

    pub fn toggle_selected_efficiency_mode(&mut self) {
        let Some(pid) = self.selected_pid else {
            return;
        };
        // Mock rows keep a stored flag. Live rows leave it empty so only the
        // inspected pid is queried, mirroring the priority path.
        let current = self
            .sample
            .process(pid)
            .and_then(|proc| proc.efficiency_mode)
            .or_else(|| telemetry::query_process_efficiency_mode(pid))
            .unwrap_or(false);
        self.set_selected_efficiency_mode(!current);
    }

    pub fn toggle_selected_startup(&mut self) {
        let Some(id) = self.selected_startup.clone() else {
            return;
        };
        let Some(app) = self.sample.startup(&id) else {
            return;
        };
        let enabling = !app.enabled;
        let name = app.name.clone();
        let outcome = self.source.set_startup_enabled(&id, enabling);
        if outcome == ServiceActionOutcome::Ok {
            self.sample = self.source.peek();
        }
        self.service_toast = Some(startup_toast(&name, enabling, outcome));
    }

    pub fn enable_selected_service(&mut self, enabled: bool) {
        let kind = if enabled { ServiceStartType::Automatic } else { ServiceStartType::Disabled };
        self.set_selected_start_type(kind);
    }

    pub fn set_sort(&mut self, col: SortColumn) {
        if self.sort == col {
            self.sort_dir = self.sort_dir.toggle();
        } else {
            self.sort = col;
            self.sort_dir = SortDir::Desc;
        }
        self.persist_settings();
    }

    pub fn set_startup_sort(&mut self, col: StartupSortColumn) {
        if self.startup_sort == col {
            self.startup_sort_dir = self.startup_sort_dir.toggle();
        } else {
            self.startup_sort = col;
            self.startup_sort_dir = SortDir::Desc;
        }
    }

    pub fn set_service_sort(&mut self, col: ServiceSortColumn) {
        if self.service_sort == col {
            self.service_sort_dir = self.service_sort_dir.toggle();
        } else {
            self.service_sort = col;
            self.service_sort_dir = SortDir::Desc;
        }
    }

    pub fn set_socket_sort(&mut self, col: SocketSortColumn) {
        if self.socket_sort == col {
            self.socket_sort_dir = self.socket_sort_dir.toggle();
        } else {
            self.socket_sort = col;
            self.socket_sort_dir = SortDir::Desc;
        }
    }

    /// Search text for the current section (empty when the section has no search field).
    pub fn current_query_text(&self) -> &str {
        match self.section {
            0 => self.process_query.text.as_str(),
            3 => self.socket_query.text.as_str(),
            4 => self.startup_query.text.as_str(),
            5 => self.service_query.text.as_str(),
            _ => "",
        }
    }

    pub fn clear_filter(&mut self) {
        match self.section {
            0 => {
                self.process_query.clear();
                self.persist_settings();
            }
            3 => self.socket_query.clear(),
            4 => self.startup_query.clear(),
            5 => self.service_query.clear(),
            _ => {}
        }
    }
}

/// Window-wide keymap (`App::on_key_capture`): hears keys before focus.
///
/// Defaults:
/// - `1`–`N` — jump to visible sidebar sections (skipped while a text field has focus).
///   Windows offers 1–7; other hosts omit Startup Apps and Services, so Settings is 5.
/// - `/` — focus search when the section has one (skipped while typing)
/// - Ctrl/Cmd+K — focus search (always; switches to Processes when needed)
/// - Space — pause / resume (skipped while typing)
/// - Escape — close End Task dialog, else clear the filter when non-empty (not remappable)
/// - Up / Down — move the Processes selection through the capped visible window (skipped while typing)
/// - Letter keys — cycle the Processes selection to the next visible name starting with that letter
///   (skipped while typing; a remapped hotkey on that letter wins)
/// - Enter — open the process inspector on Processes (skipped while typing)
/// - Delete — open End Task confirm on Processes (skipped while typing)
/// - Menu / Shift+F10 — open the selected row's context menu (skipped while typing; not remappable)
///
/// While a confirm, Run new task, or Columns dialog is open, Escape closes it and
/// the other shortcuts above are swallowed so the dialog stays put. Settings capture
/// swallows every key until a chord is bound or Escape cancels.
fn dialog_owns_shortcut(s: &State, ev: &KeyEvent) -> bool {
    s.keymap.action_for(ev).is_some() || State::row_menu_chord(ev)
}

fn dispatch_hotkey(s: &mut State, action: keymap::HotkeyAction, tx: &mut Tx) -> bool {
    match action {
        keymap::HotkeyAction::FocusSearchCmd => {
            focus_search(s, tx);
            true
        }
        keymap::HotkeyAction::FocusSearch => {
            if section_has_search(s.section) {
                tx.focus(search_key(s.section), true);
                true
            } else {
                false
            }
        }
        keymap::HotkeyAction::Pause => {
            s.toggle_paused();
            true
        }
        keymap::HotkeyAction::Section(n) => match crate::visible_nav(cfg!(windows)).nth((n as usize).saturating_sub(1)) {
            Some(section) => {
                s.set_section(section.id);
                true
            }
            None => false,
        },
        keymap::HotkeyAction::SelectPrev if s.section == 0 => {
            s.move_selected_process(false);
            true
        }
        keymap::HotkeyAction::SelectNext if s.section == 0 => {
            s.move_selected_process(true);
            true
        }
        keymap::HotkeyAction::OpenInspector if s.section == 0 => {
            s.open_process_inspector();
            true
        }
        keymap::HotkeyAction::EndTask if s.section == 0 => {
            s.request_end_selected_task();
            s.end_task_confirm
        }
        _ => false,
    }
}

pub fn on_key_capture(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.capturing_hotkey.is_some() {
        if matches!(ev.key, Key::Escape) {
            s.cancel_hotkey_capture();
            return true;
        }
        if let Some(chord) = keymap::Chord::from_event(ev) {
            s.apply_captured_chord(chord);
        }
        return true;
    }

    if s.end_task_confirm {
        if matches!(ev.key, Key::Escape) {
            s.cancel_end_task();
            return true;
        }
        // The confirm dialog stays up. Other shortcuts wait until it closes.
        return dialog_owns_shortcut(s, ev);
    }

    if s.pending_confirm.is_some() {
        if matches!(ev.key, Key::Escape) {
            s.cancel_pending_confirm();
            return true;
        }
        // The confirm dialog stays up. Other shortcuts wait until it closes.
        return dialog_owns_shortcut(s, ev);
    }

    if s.columns_dialog_open {
        if matches!(ev.key, Key::Escape) {
            s.cancel_columns_dialog();
            return true;
        }
        // The Columns dialog stays up. Other shortcuts wait until it closes.
        return dialog_owns_shortcut(s, ev);
    }

    if s.run_task_open {
        if matches!(ev.key, Key::Escape) {
            s.cancel_run_task();
            return true;
        }
        if matches!(ev.key, Key::Enter) {
            s.confirm_run_task();
            return true;
        }
        // Typing belongs in the command field, including `/` and Space.
        if State::row_menu_chord(ev) {
            return true;
        }
        if let Some(action) = s.keymap.action_for(ev) {
            let plain_text = matches!(&ev.key, Key::Text(_)) && !ev.mods.cmd;
            if action == keymap::HotkeyAction::FocusSearchCmd || !plain_text {
                return true;
            }
        }
        return false;
    }

    if s.any_row_menu_open() {
        if matches!(ev.key, Key::Escape) {
            s.close_row_menus();
            return true;
        }
        // Mapped shortcuts and letter jump wait. Arrows and Enter stay with the menu.
        if s.keymap.action_for(ev).is_some() || State::row_menu_chord(ev) {
            return true;
        }
        if letter_jump_char(ev).is_some() {
            return true;
        }
        return false;
    }

    if matches!(ev.key, Key::Escape) {
        if !s.current_query_text().is_empty() {
            s.clear_filter();
            return true;
        }
        return false;
    }

    if State::row_menu_chord(ev) {
        if tx.text_focused() {
            return false;
        }
        return s.open_selected_row_menu();
    }

    let Some(action) = s.keymap.action_for(ev) else {
        return try_letter_jump(s, ev, tx);
    };
    if tx.text_focused() && !action.works_while_typing() {
        return false;
    }
    dispatch_hotkey(s, action, tx)
}

fn name_starts_with_letter(name: &str, letter: char) -> bool {
    name.chars().next().is_some_and(|first| first.to_lowercase().eq(letter.to_lowercase()))
}

fn letter_jump_char(ev: &KeyEvent) -> Option<char> {
    if ev.mods.cmd || ev.mods.alt {
        return None;
    }
    let Key::Text(text) = &ev.key else {
        return None;
    };
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_some() || !ch.is_alphabetic() {
        return None;
    }
    Some(ch)
}

fn try_letter_jump(s: &mut State, ev: &KeyEvent, tx: &Tx) -> bool {
    if s.section != SECTION_PROCESSES || tx.text_focused() {
        return false;
    }
    let Some(ch) = letter_jump_char(ev) else {
        return false;
    };
    s.jump_to_letter(ch)
}

fn focus_search(s: &mut State, tx: &mut Tx) {
    if !section_has_search(s.section) {
        s.set_section(0);
    }
    tx.focus(search_key(s.section), true);
}

fn run_task_toast(command: &str, outcome: ServiceActionOutcome) -> ServiceToast {
    match outcome {
        ServiceActionOutcome::Ok => ServiceToast {
            title: format!("Started {command}"),
            description: "The command was launched.".into(),
            is_error: false,
            until: None,
        },
        ServiceActionOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: format!("Could not run {command}. Re-run Rektor as Administrator."),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Unsupported => ServiceToast {
            title: "Could not run task".into(),
            description: "This host cannot launch a new task.".into(),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Pending | ServiceActionOutcome::Failed => ServiceToast {
            title: format!("Could not run {command}"),
            description: "The command did not start. Check the name and try again.".into(),
            is_error: true,
            until: None,
        },
    }
}

fn end_task_toast(name: &str, outcome: EndTaskOutcome) -> ServiceToast {
    match outcome {
        EndTaskOutcome::Ok => ServiceToast {
            title: format!("Ended {name}"),
            description: "The process is no longer running.".into(),
            is_error: false,
            until: None,
        },
        EndTaskOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: format!("Could not end {name}. Re-run Rektor as Administrator."),
            is_error: true,
            until: None,
        },
        EndTaskOutcome::Failed => ServiceToast {
            title: format!("Could not end {name}"),
            description: "The process is still running. If access was denied, re-run Rektor as Administrator.".into(),
            is_error: true,
            until: None,
        },
    }
}

fn service_toast_for(action: &str, name: &str, outcome: ServiceActionOutcome) -> ServiceToast {
    match outcome {
        ServiceActionOutcome::Ok => {
            let (title, description) = match action {
                "start" => (format!("Started {name}"), "Service is now Running.".into()),
                "stop" => (format!("Stopped {name}"), "Service is now Stopped.".into()),
                "restart" => (format!("Restarted {name}"), "Service is now Running.".into()),
                "enable" => (format!("Enabled {name}"), "Startup type set to Automatic.".into()),
                "set to Manual" => (format!("Set {name} to Manual"), "Startup type set to Manual.".into()),
                "disable" => (format!("Disabled {name}"), "Startup type set to Disabled.".into()),
                _ => (format!("Updated {name}"), "Service change applied.".into()),
            };
            ServiceToast { title, description, is_error: false, until: None }
        }
        ServiceActionOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: format!("Could not {action} {name}. Re-run Rektor as Administrator."),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Unsupported => ServiceToast {
            title: "Windows only".into(),
            description: "Service control is unavailable on this platform.".into(),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Pending => ServiceToast {
            title: format!("Restarting {name}"),
            description: "Waiting for the service to stop, then it will start.".into(),
            is_error: false,
            until: None,
        },
        ServiceActionOutcome::Failed => {
            let verb = match action {
                "start" => "start",
                "stop" => "stop",
                "restart" => "restart",
                "enable" => "enable",
                "set to Manual" => "set to Manual",
                "disable" => "disable",
                _ => "update",
            };
            ServiceToast {
                title: format!("Could not {verb} {name}"),
                description: "The service action failed.".into(),
                is_error: true,
                until: None,
            }
        }
    }
}

fn priority_toast(name: &str, priority: ProcessPriority, outcome: ServiceActionOutcome) -> ServiceToast {
    let label = priority.as_str();
    match outcome {
        ServiceActionOutcome::Ok => ServiceToast {
            title: format!("Priority set to {label}"),
            description: format!("{name} is now {label}."),
            is_error: false,
            until: None,
        },
        ServiceActionOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: if priority == ProcessPriority::Realtime {
                "Realtime priority needs Administrator.".into()
            } else {
                format!("Could not set {name} to {label}. Re-run Rektor as Administrator.")
            },
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Unsupported => ServiceToast {
            title: "Windows only".into(),
            description: "Process priority is unavailable on this platform.".into(),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Failed | ServiceActionOutcome::Pending => ServiceToast {
            title: format!("Could not set priority on {name}"),
            description: "The priority was not changed.".into(),
            is_error: true,
            until: None,
        },
    }
}

fn startup_exe_from_command(command: &str) -> String {
    let trimmed = command.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        return rest.split('"').next().unwrap_or("").to_string();
    }
    trimmed.split_whitespace().next().unwrap_or("").to_string()
}

fn affinity_toast(name: &str, outcome: ServiceActionOutcome) -> ServiceToast {
    match outcome {
        ServiceActionOutcome::Ok => ServiceToast {
            title: "Affinity updated".into(),
            description: format!("{name} can use the selected processors."),
            is_error: false,
            until: None,
        },
        ServiceActionOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: format!("Could not change affinity on {name}. Re-run Rektor as Administrator."),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Unsupported => ServiceToast {
            title: "Windows only".into(),
            description: "Process affinity is unavailable on this platform.".into(),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Failed | ServiceActionOutcome::Pending => ServiceToast {
            title: format!("Could not set affinity on {name}"),
            description: "The affinity mask was not changed.".into(),
            is_error: true,
            until: None,
        },
    }
}

fn efficiency_toast(name: &str, enabled: bool, outcome: ServiceActionOutcome) -> ServiceToast {
    match outcome {
        ServiceActionOutcome::Ok => {
            if enabled {
                ServiceToast {
                    title: "Efficiency mode on".into(),
                    description: format!("{name} is now in Efficiency mode (EcoQoS)."),
                    is_error: false,
                    until: None,
                }
            } else {
                ServiceToast {
                    title: "Efficiency mode off".into(),
                    description: format!("{name} is no longer throttled by EcoQoS."),
                    is_error: false,
                    until: None,
                }
            }
        }
        ServiceActionOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: format!("Could not change Efficiency mode on {name}. Re-run Rektor as Administrator."),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Unsupported => ServiceToast {
            title: "Windows only".into(),
            description: "Efficiency mode is unavailable on this platform.".into(),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Failed | ServiceActionOutcome::Pending => ServiceToast {
            title: format!("Could not change Efficiency mode on {name}"),
            description: "Efficiency mode was not changed.".into(),
            is_error: true,
            until: None,
        },
    }
}

fn close_socket_toast(name: &str, local: &str, remote: &str, outcome: ServiceActionOutcome) -> ServiceToast {
    match outcome {
        ServiceActionOutcome::Ok => ServiceToast {
            title: format!("Closed {name}"),
            description: format!("{local} → {remote} is no longer connected."),
            is_error: false,
            until: None,
        },
        ServiceActionOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: format!("Could not close {local} → {remote}. Re-run Rektor as Administrator."),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Unsupported => ServiceToast {
            title: "Windows only".into(),
            description: "Closing a TCP connection is unavailable on this platform.".into(),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Failed | ServiceActionOutcome::Pending => ServiceToast {
            title: format!("Could not close {name}"),
            description: format!("{local} → {remote} is still connected."),
            is_error: true,
            until: None,
        },
    }
}

fn startup_toast(name: &str, enabling: bool, outcome: ServiceActionOutcome) -> ServiceToast {
    let verb = if enabling { "enable" } else { "disable" };
    match outcome {
        ServiceActionOutcome::Ok => ServiceToast {
            title: if enabling { format!("Enabled {name}") } else { format!("Disabled {name}") },
            description: "Startup approval updated.".into(),
            is_error: false,
            until: None,
        },
        ServiceActionOutcome::ElevationRequired => ServiceToast {
            title: "Needs elevation".into(),
            description: format!("Could not {verb} {name}. Machine startup entries stay read-only unless Rektor is run as Administrator."),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Unsupported => ServiceToast {
            title: "Windows only".into(),
            description: "Startup approval is unavailable on this platform.".into(),
            is_error: true,
            until: None,
        },
        ServiceActionOutcome::Failed | ServiceActionOutcome::Pending => ServiceToast {
            title: format!("Could not {verb} {name}"),
            description: "The startup entry was not changed.".into(),
            is_error: true,
            until: None,
        },
    }
}

/// Live sampling poll: interval from Settings (`sample_secs`), skipped while paused.
///
/// Rune also calls this on input, hover, and spring frames. Those extra calls
/// must not resample or reset the wake, or a mouse move would both burn CPU and
/// postpone the next sample.
pub fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let toast_expired = match s.service_toast.as_mut() {
        Some(toast) => match toast.until {
            None => {
                toast.until = Some(t + SERVICE_TOAST_SECS);
                false
            }
            Some(until) => t >= until,
        },
        None => false,
    };
    let mut changed = false;
    if toast_expired {
        s.service_toast = None;
        changed = true;
    }
    if s.poll_pending_restart() {
        changed = true;
    }
    let secs = s.sample_secs.clamp(0.5, 2.0);
    let due = !s.paused && s.last_sample_at.is_none_or(|at| t - at + 1e-9 >= secs);
    if due {
        s.sample = s.source.sample(secs as f32);
        s.last_sample_at = Some(t);
        if let Some(pid) = s.selected_pid
            && s.sample.process(pid).is_none()
        {
            s.selected_pid = s.sample.processes.first().map(|p| p.pid);
        }
        if let Some(name) = s.selected_iface.clone() {
            if s.sample.iface(&name).is_none() {
                s.selected_iface = s.sample.interfaces.first().map(|i| i.name.clone());
            }
        } else if s.selected_iface.is_none() {
            s.selected_iface = s.sample.interfaces.first().map(|i| i.name.clone());
        }
        if let Some(mount) = s.selected_disk.clone()
            && s.sample.disk(&mount).is_none()
        {
            s.selected_disk = None;
        }
        if let Some(key) = s.gpu_graph_engine.clone()
            && s.sample.gpu_engine(&key).is_none()
        {
            s.gpu_graph_engine = None;
        }
        if let Some(id) = s.selected_startup.clone() {
            if s.sample.startup(&id).is_none() {
                s.selected_startup = s.sample.startup_apps.first().map(|a| a.id.clone());
            }
        } else if s.selected_startup.is_none() {
            s.selected_startup = s.sample.startup_apps.first().map(|a| a.id.clone());
        }
        if let Some(name) = s.selected_service.clone() {
            if s.sample.service(&name).is_none() {
                s.selected_service = s.sample.services.first().map(|svc| svc.name.clone());
            }
        } else if s.selected_service.is_none() {
            s.selected_service = s.sample.services.first().map(|svc| svc.name.clone());
        }
        s.record_session_sample();
        s.apply_taskbar();
        // Typed Processes filter lives in TextEdit; persist it on the sample tick.
        s.persist_settings();
        changed = true;
    } else if s.paused || !s.taskbar_monitor {
        s.apply_taskbar();
    }
    let wake_secs = if s.paused {
        secs
    } else if let Some(at) = s.last_sample_at {
        let remaining = secs - (t - at);
        if remaining > 0.0 { remaining } else { secs }
    } else {
        secs
    };
    tx.wake_after_key(SAMPLE_WAKE, Duration::from_secs_f64(wake_secs));
    changed
}

/// What the desktop binary should do with argv.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopCli {
    /// Open the GUI. Extra args from an IFEO `taskmgr.exe` launch land here.
    Gui,
    /// Write the Task Manager IFEO Debugger to this executable.
    ReplaceTaskManager,
    /// Remove the IFEO Debugger when it still points at this executable.
    RestoreTaskManager,
}

/// Parse installer / restore flags. The executable name is skipped.
///
/// `--replace-task-manager` and `--restore-task-manager` win over any other
/// argument. A trailing `taskmgr.exe` path from Image File Execution Options
/// is ignored so Ctrl+Shift+Esc still opens the GUI.
pub fn parse_desktop_cli<I, S>(args: I) -> DesktopCli
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    let _ = iter.next();
    for arg in iter {
        match arg.as_ref() {
            "--replace-task-manager" => return DesktopCli::ReplaceTaskManager,
            "--restore-task-manager" => return DesktopCli::RestoreTaskManager,
            _ => {}
        }
    }
    DesktopCli::Gui
}

/// Run replace/restore and return an exit code, or `None` to start the GUI.
pub fn run_install_cli<I, S>(args: I) -> Option<i32>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    match parse_desktop_cli(args) {
        DesktopCli::Gui => None,
        DesktopCli::ReplaceTaskManager => Some(telemetry::run_task_manager_cli(true)),
        DesktopCli::RestoreTaskManager => Some(telemetry::run_task_manager_cli(false)),
    }
}

/// Last saved desktop window placement, or `None` when the settings file has none.
pub fn saved_window_placement() -> Option<WindowPlacement> {
    settings_file::load_user_settings(&settings_file::user_settings_path()).window_placement
}

pub fn desktop_spec() -> AppSpec<State> {
    AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        poll: Some(poll),
        // Headless / tooling without App::on_key_capture still get unfocused shortcuts.
        on_key: Some(on_key_capture),
        ..AppSpec::new(TITLE, (1280.0, 800.0), State::with_sysinfo, view::view)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use rune::{App, ElementInfo, Env, Key, KeyEvent, Mods, Runtime};
    use telemetry::{
        EndTaskOutcome, LiveSource, PROCESS_TABLE_CAP, ProcessClass, ProcessRow, ProcessView, SOCKET_TABLE_CAP, SocketRow, SysinfoInitError,
    };

    fn runtime() -> Runtime<State> {
        // Same keymap as desktop (`App::on_key_capture` before focused fields). `State::default`
        // keeps MockSource; `desktop_spec` would otherwise open sysinfo.
        let mut rt = App::new(desktop_spec())
            .init(State::default)
            .on_key_capture(on_key_capture)
            .on_close_request(on_close_request)
            .headless_runtime((1280.0, 800.0), Env::new(true, 2.0));
        // Spec poll resamples every frame and would wipe a seeded sample. Shell tests
        // expect that seed to survive `frame`; the one poll test installs it itself.
        rt.poll = None;
        rt
    }

    fn press(rt: &mut Runtime<State>, key: Key) {
        rt.key(KeyEvent { key, mods: Mods::default() });
        rt.frame(1.0 / 60.0);
    }

    fn keyed(rt: &Runtime<State>, key: &str) -> ElementInfo {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("missing {key}"))
    }

    fn click_key(rt: &mut Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    /// Toast sits on the bottom-right detail panel. Drop it before a later hit-test.
    #[cfg(windows)]
    fn clear_toast(rt: &mut Runtime<State>) {
        rt.state.dismiss_service_toast();
        rt.frame(1.0 / 60.0);
    }

    fn secondary_click_key(rt: &mut Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(1.0 / 60.0);
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
    }

    /// Settings cards below the fold stay mounted, but a headless drop or click at
    /// the unclipped centre misses the scroll viewport. Wheel until `key` sits fully
    /// inside `settings-scroll`.
    #[cfg(windows)]
    fn reveal_settings_key(rt: &mut Runtime<State>, key: &str) {
        for _ in 0..24 {
            let scroll = keyed(rt, "settings-scroll");
            let target = keyed(rt, key);
            let view_top = scroll.rect[1];
            let view_bottom = scroll.rect[1] + scroll.rect[3];
            let field_top = target.rect[1];
            let field_bottom = target.rect[1] + target.rect[3];
            if field_top >= view_top && field_bottom <= view_bottom {
                return;
            }
            let (sx, sy) = (scroll.rect[0] + scroll.rect[2] * 0.5, scroll.rect[1] + scroll.rect[3] * 0.5);
            let dy = if field_bottom > view_bottom { -80.0 } else { 80.0 };
            rt.wheel(sx, sy, dy);
            rt.frame(1.0 / 60.0);
        }
        let scroll = keyed(rt, "settings-scroll");
        let target = keyed(rt, key);
        panic!("{key} stayed outside the settings viewport: field={:?} scroll={:?}", target.rect, scroll.rect);
    }

    #[test]
    fn right_panels_fit_inside_narrow_window() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (ix, _) = rt.find("inspector").expect("inspector");
        assert!(ix < 1100.0, "inspector x={ix} clipped past window width");

        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.state.section = 1;
        rt.frame(0.0);
        let (hx, _) = rt.find("perf-hardware").expect("perf-hardware");
        assert!(hx < 1100.0, "perf-hardware x={hx} clipped past window width");
    }

    #[test]
    fn processes_shell_keys_exist() {
        let mut rt = runtime();
        rt.frame(0.0);
        for key in [
            "titlebar",
            "toolbar",
            "sidebar",
            "nav-processes",
            "search-processes",
            "chip-all",
            "metric-cpu",
            "process-table",
            "row-48210",
            "inspector",
        ] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
    }

    #[test]
    fn chip_apps_hides_system_rows() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("row-1204").is_some());
        let (x, y) = rt.find("chip-apps").expect("chip-apps");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.class_filter, ClassFilter::Only(ProcessClass::App));
        assert!(rt.find("row-48210").is_some());
        assert!(rt.find("row-1204").is_none());
    }

    #[test]
    fn header_sort_toggles_direction() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert_eq!(rt.state.sort, SortColumn::Cpu);
        assert_eq!(rt.state.sort_dir, SortDir::Desc);
        let (x, y) = rt.find("sort-cpu").expect("sort-cpu");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sort_dir, SortDir::Asc);
    }

    #[test]
    fn pause_sets_paused_flag() {
        let mut rt = runtime();
        rt.frame(0.0);
        let (x, y) = rt.find("pause").expect("pause");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.paused);
    }

    #[test]
    fn end_task_opens_confirm_dialog() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        let (x, y) = rt.find("end-task").expect("end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.end_task_confirm);
        assert!(rt.state.sample.process(48210).is_some());
        assert!(rt.find("end-task-confirm").is_some());
        let (end_x, _) = rt.find("end-task").expect("end-task stays mounted");
        assert!(end_x < 1260.0, "End Task x={end_x} clipped past a 1267-wide window");
    }

    #[test]
    fn end_task_confirm_drops_pid_and_selects_next() {
        use telemetry::capped_visible_rows;

        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        let (before, _) = capped_visible_rows(
            &rt.state.sample.processes,
            &rt.state.process_query.text,
            rt.state.class_filter,
            rt.state.sort,
            rt.state.sort_dir,
        );
        let expected_next = before
            .iter()
            .position(|p| p.pid == 48210)
            .and_then(|i| before.get(i + 1).or_else(|| if i > 0 { before.get(i - 1) } else { None }).map(|p| p.pid));
        rt.frame(0.0);
        let (x, y) = rt.find("end-task").expect("end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let (x, y) = rt.find("end-task-confirm").expect("end-task-confirm");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.end_task_confirm);
        assert!(rt.state.sample.process(48210).is_none());
        assert_eq!(rt.state.selected_pid, expected_next);
        assert_ne!(rt.state.selected_pid, Some(48210));
    }

    #[test]
    fn tree_toggle_collapses_cargo_under_cursor() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("tree-toggle-48210").is_none());
        let (x, y) = rt.find("view-tree").expect("view-tree");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.process_view, ProcessView::Tree);
        let (x, y) = rt.find("tree-toggle-48210").expect("tree-toggle-48210");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.collapsed_pids.contains(&48210));
        assert!(rt.find("row-9901").is_none());
    }

    #[test]
    fn end_tree_drops_cursor_and_cargo() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        let (x, y) = rt.find("end-task").expect("end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let (x, y) = rt.find("end-task-tree").expect("end-task-tree");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.end_task_confirm);
        assert!(rt.state.sample.process(48210).is_none());
        assert!(rt.state.sample.process(9901).is_none());
        assert!(rt.state.sample.process(3340).is_some());
    }

    #[test]
    fn end_task_confirm_refusal_keeps_row_and_toasts() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        match &mut rt.state.source {
            LiveSource::Mock(src) => src.fail_end(48210, EndTaskOutcome::ElevationRequired),
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        rt.frame(0.0);
        let (x, y) = rt.find("end-task").expect("end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let (x, y) = rt.find("end-task-confirm").expect("end-task-confirm");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.end_task_confirm);
        assert!(rt.state.sample.process(48210).is_some());
        assert_eq!(rt.state.selected_pid, Some(48210));
        let toast = rt.state.service_toast.as_ref().expect("elevation toast");
        assert!(toast.is_error);
        assert_eq!(toast.title, "Needs elevation");
        assert!(toast.description.contains("Administrator"));
    }

    #[test]
    fn end_tree_refusal_keeps_parent_and_toasts() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        match &mut rt.state.source {
            LiveSource::Mock(src) => src.fail_end(48210, EndTaskOutcome::Failed),
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        rt.frame(0.0);
        let (x, y) = rt.find("end-task").expect("end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let (x, y) = rt.find("end-task-tree").expect("end-task-tree");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.sample.process(48210).is_some());
        assert!(rt.state.sample.process(9901).is_none());
        let toast = rt.state.service_toast.as_ref().expect("failure toast");
        assert!(toast.is_error);
        assert!(toast.title.contains("Could not end"));
        assert!(toast.description.contains("Administrator"));
    }

    #[test]
    fn end_task_escape_cancels() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        let (x, y) = rt.find("end-task").expect("end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.end_task_confirm);
        // Capture-path Escape (same as App::on_key_capture on desktop).
        rt.update(|s, tx| {
            assert!(on_key_capture(s, &KeyEvent { key: Key::Escape, mods: Mods::default() }, tx));
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.end_task_confirm);
        assert!(rt.state.sample.process(48210).is_some());
    }

    #[test]
    fn digit_keys_switch_sections() {
        let mut rt = runtime();
        rt.frame(0.0);
        press(&mut rt, Key::Text("4".into()));
        assert_eq!(rt.state.section, SECTION_NETWORK);
        let settings_digit = if cfg!(windows) { "7" } else { "5" };
        press(&mut rt, Key::Text(settings_digit.into()));
        assert_eq!(rt.state.section, SECTION_SETTINGS);
        assert!(rt.find("settings-shortcuts").is_some());
        if cfg!(windows) {
            press(&mut rt, Key::Text("5".into()));
            assert_eq!(rt.state.section, SECTION_STARTUP);
        } else {
            press(&mut rt, Key::Text("6".into()));
            assert_eq!(rt.state.section, SECTION_SETTINGS, "digit 6 is not a section off Windows");
        }
        press(&mut rt, Key::Text("1".into()));
        assert_eq!(rt.state.section, SECTION_PROCESSES);
    }

    #[test]
    fn space_toggles_pause_when_unfocused() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(!rt.state.paused);
        press(&mut rt, Key::Text(" ".into()));
        assert!(rt.state.paused);
        press(&mut rt, Key::Text(" ".into()));
        assert!(!rt.state.paused);
    }

    fn focused_key(rt: &Runtime<State>) -> Option<String> {
        rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
    }

    #[test]
    fn slash_and_cmd_k_focus_search() {
        let mut rt = runtime();
        rt.frame(0.0);
        press(&mut rt, Key::Text("/".into()));
        // TextInput's focusable child is keyed "input" under the section search wrapper.
        assert_eq!(focused_key(&rt).as_deref(), Some("input"));
        rt.update(|_, tx| assert!(tx.focus_within("search-processes") || tx.focused() == Some("input")));

        rt.state.section = 1;
        rt.frame(0.0);
        rt.update(|s, tx| {
            assert!(on_key_capture(s, &KeyEvent { key: Key::Command('k'), mods: Mods { cmd: true, ..Mods::default() } }, tx));
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.section, 0, "Cmd/Ctrl+K jumps to Processes when the section has no search");
        assert_eq!(focused_key(&rt).as_deref(), Some("input"));
    }

    #[test]
    fn escape_clears_filter() {
        let mut rt = runtime();
        rt.state.process_query.replace_text("chrome");
        rt.frame(0.0);
        rt.update(|s, tx| {
            assert!(on_key_capture(s, &KeyEvent { key: Key::Escape, mods: Mods::default() }, tx));
        });
        assert!(rt.state.process_query.text.is_empty());
    }

    #[test]
    fn section_search_queries_stay_independent() {
        let mut rt = runtime();
        rt.state.process_query.replace_text("48210");
        rt.state.socket_query.replace_text("2375");
        rt.state.startup_query.replace_text("Docker");
        rt.state.service_query.replace_text("Spooler");
        rt.frame(0.0);
        assert!(rt.find("row-48210").is_some());
        assert!(rt.find("row-1204").is_none());

        // Digit shortcuts (and sidebar presses) rebuild the shell; direct `state.section = …`
        // after a prior frame is not enough for headless Runtime to swap the tree.
        press(&mut rt, Key::Text("4".into()));
        assert_eq!(rt.state.section, 3);
        assert!(rt.find("search-sockets").is_some());
        assert!(rt.find("net-sockets").is_some());
        assert_eq!(rt.state.socket_query.text, "2375");

        if cfg!(windows) {
            press(&mut rt, Key::Text("5".into()));
            assert_eq!(rt.state.section, SECTION_STARTUP);
            assert_eq!(rt.state.process_query.text, "48210");
            assert!(rt.find("search-startup").is_some());
            assert!(rt.find("startup-hkcu-run:Docker Desktop").is_some());
            assert!(rt.find("startup-startup-folder:Notion").is_none());

            press(&mut rt, Key::Text("6".into()));
            assert_eq!(rt.state.section, SECTION_SERVICES);
            assert!(rt.find("search-services").is_some());
            assert!(rt.find("service-Spooler").is_some());
            assert!(rt.find("service-Fax").is_none());
        }

        press(&mut rt, Key::Text("1".into()));
        assert_eq!(rt.state.section, 0);
        assert!(rt.find("row-48210").is_some());
        assert_eq!(rt.state.process_query.text, "48210");
        assert_eq!(rt.state.socket_query.text, "2375");
        assert_eq!(rt.state.startup_query.text, "Docker");
        assert_eq!(rt.state.service_query.text, "Spooler");
    }

    #[test]
    fn copy_processes_tsv_button_exists() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("copy-processes-tsv").is_some());
        let (x, y) = rt.find("copy-processes-tsv").expect("copy-processes-tsv");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn copy_processes_csv_button_exists() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("copy-processes-csv").is_some());
        assert!(rt.find("end-task").is_some(), "1280px Processes toolbar must keep End Task mounted");
        let (x, y) = rt.find("copy-processes-csv").expect("copy-processes-csv");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn delete_opens_end_task_confirm() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        press(&mut rt, Key::Delete);
        assert!(rt.state.end_task_confirm);
        assert!(rt.find("end-task-confirm").is_some());
    }

    #[test]
    fn run_new_task_dialog_adds_mock_row() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("run-new-task").is_some());
        let (x, y) = rt.find("run-new-task").expect("run-new-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.run_task_open);
        assert!(rt.find("run-task-confirm").is_some());
        assert!(rt.find("run-task-command").is_some());

        let (x, y) = rt.find("run-task-confirm").expect("run-task-confirm");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.run_task_open, "empty command stays in the dialog");

        press(&mut rt, Key::Text("/".into()));
        assert!(rt.state.run_task_open, "slash types into the command field instead of focusing search");
        assert_eq!(rt.state.section, SECTION_PROCESSES);
        rt.state.run_task_command.replace_text("/bin/true");
        rt.frame(0.0);
        press(&mut rt, Key::Enter);
        assert!(!rt.state.run_task_open);
        assert!(rt.state.sample.processes.iter().any(|p| p.cmd == "/bin/true"));
        assert_eq!(rt.state.selected_pid, Some(90_000));

        rt.state.request_run_task();
        rt.frame(0.0);
        press(&mut rt, Key::Text("2".into()));
        assert!(rt.state.run_task_open, "a section digit does not dismiss Run new task");
        press(&mut rt, Key::Escape);
        assert!(!rt.state.run_task_open);
    }

    #[test]
    fn run_new_task_failure_keeps_dialog_and_toasts() {
        let mut rt = runtime();
        match &mut rt.state.source {
            LiveSource::Mock(src) => src.fail_run_task(telemetry::ServiceActionOutcome::Failed),
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless uses Mock"),
        }
        rt.state.request_run_task();
        rt.state.run_task_command.replace_text("missing-bin");
        rt.frame(0.0);
        press(&mut rt, Key::Enter);
        assert!(rt.state.run_task_open);
        assert!(rt.state.sample.processes.iter().all(|p| p.cmd != "missing-bin"));
        rt.settle_all();
        rt.frame(1.0 / 60.0);
        assert!(rt.find("service-toast").is_some());
    }

    #[test]
    fn process_arrow_keys_move_selection_through_capped_window() {
        let mut rt = runtime();
        rt.frame(0.0);
        let order: Vec<u32> = rt.state.visible_process_rows().iter().map(|p| p.pid).collect();
        assert!(order.len() > 2);
        let start = order[0];
        rt.state.selected_pid = Some(start);
        press(&mut rt, Key::Down);
        assert_eq!(rt.state.selected_pid, Some(order[1]));
        press(&mut rt, Key::Up);
        assert_eq!(rt.state.selected_pid, Some(start));
        let last = *order.last().expect("last");
        rt.state.selected_pid = Some(last);
        press(&mut rt, Key::Down);
        assert_eq!(rt.state.selected_pid, Some(last), "Down at end does not wrap");
        press(&mut rt, Key::Up);
        assert_eq!(rt.state.selected_pid, Some(order[order.len() - 2]));
    }

    #[test]
    fn process_letter_keys_cycle_matching_names() {
        let mut rt = runtime();
        rt.frame(0.0);
        let matches: Vec<u32> = rt
            .state
            .visible_process_rows()
            .iter()
            .filter(|p| p.name.chars().next().is_some_and(|c| c.eq_ignore_ascii_case(&'c')))
            .map(|p| p.pid)
            .collect();
        assert!(matches.len() >= 2, "mock seed should have several C names");
        rt.state.selected_pid = Some(matches[0]);
        press(&mut rt, Key::Text("c".into()));
        assert_eq!(rt.state.selected_pid, Some(matches[1]));
        press(&mut rt, Key::Text("C".into()));
        let third = matches.get(2).copied().unwrap_or(matches[0]);
        assert_eq!(rt.state.selected_pid, Some(third));
        rt.state.selected_pid = Some(*matches.last().expect("last c"));
        press(&mut rt, Key::Text("c".into()));
        assert_eq!(rt.state.selected_pid, Some(matches[0]), "letter jump wraps");
    }

    #[test]
    fn process_letter_keys_leave_selection_when_nothing_matches() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        rt.update(|s, tx| {
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Text("z".into()), mods: Mods::default() }, tx));
        });
        assert_eq!(rt.state.selected_pid, Some(48210));
    }

    #[test]
    fn process_letter_keys_are_ignored_while_typing_dialogs_and_other_sections() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        let (x, y) = rt.find("search-processes").expect("search-processes");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        rt.update(|s, tx| {
            assert!(tx.text_focused());
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Text("c".into()), mods: Mods::default() }, tx));
        });
        assert_eq!(rt.state.selected_pid, Some(48210));

        press(&mut rt, Key::Escape);
        rt.state.selected_pid = Some(48210);
        press(&mut rt, Key::Delete);
        assert!(rt.state.end_task_confirm);
        rt.update(|s, tx| {
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Text("c".into()), mods: Mods::default() }, tx));
        });
        assert_eq!(rt.state.selected_pid, Some(48210));
        press(&mut rt, Key::Escape);

        press(&mut rt, Key::Text("2".into()));
        assert_eq!(rt.state.section, SECTION_PERFORMANCE);
        rt.state.selected_pid = Some(48210);
        press(&mut rt, Key::Text("c".into()));
        assert_eq!(rt.state.selected_pid, Some(48210));
    }

    #[test]
    fn remapped_letter_hotkey_wins_over_letter_jump() {
        let mut rt = runtime();
        rt.state.keymap.bind(keymap::HotkeyAction::Pause, keymap::Chord::text("p")).expect("bind p");
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        press(&mut rt, Key::Text("p".into()));
        assert!(rt.state.paused);
        assert_eq!(rt.state.selected_pid, Some(48210));
    }

    #[test]
    fn process_letter_keys_skip_collapsed_families() {
        let mut rt = runtime();
        rt.state.process_view = ProcessView::Grouped;
        rt.state.sort = SortColumn::Name;
        rt.state.sort_dir = SortDir::Asc;
        let mut extra = rt.state.sample.processes[0].clone();
        extra.pid = 50_001;
        extra.name = "cursor-helper".into();
        extra.exe = extra.exe.clone();
        extra.cmd = extra.name.clone();
        rt.state.sample.processes.push(extra);
        let key = telemetry::family_key(rt.state.sample.process(48210).expect("cursor"));
        rt.state.collapsed_families = vec![key];
        rt.state.selected_pid = Some(1204);
        rt.frame(0.0);
        assert!(!rt.state.visible_process_rows().iter().any(|p| p.pid == 48210 || p.pid == 50_001));
        press(&mut rt, Key::Text("c".into()));
        assert_ne!(rt.state.selected_pid, Some(48210));
        assert_ne!(rt.state.selected_pid, Some(50_001));
        if let Some(pid) = rt.state.selected_pid {
            let name = rt.state.sample.process(pid).map(|p| p.name.as_str()).unwrap_or("");
            assert!(name.chars().next().is_some_and(|c| c.eq_ignore_ascii_case(&'c')));
        }
    }

    #[test]
    fn process_arrow_keys_skip_collapsed_tree_children() {
        let mut rt = runtime();
        rt.state.process_view = ProcessView::Tree;
        rt.state.collapsed_pids = vec![48210];
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        assert!(!rt.state.visible_process_rows().iter().any(|p| p.pid == 9901));
        let before = rt.state.selected_pid;
        press(&mut rt, Key::Down);
        assert_ne!(rt.state.selected_pid, Some(9901));
        assert_ne!(rt.state.selected_pid, before);
    }

    #[test]
    fn process_arrow_keys_respect_single_row_filter() {
        let mut rt = runtime();
        rt.state.process_query.replace_text("48210");
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        assert_eq!(rt.state.visible_process_rows().len(), 1);
        press(&mut rt, Key::Down);
        assert_eq!(rt.state.selected_pid, Some(48210));
        press(&mut rt, Key::Up);
        assert_eq!(rt.state.selected_pid, Some(48210));
    }

    #[test]
    fn process_arrow_keys_stay_inside_table_cap() {
        let mut rt = runtime();
        let base = rt.state.sample.processes[0].clone();
        let mut many = Vec::with_capacity(PROCESS_TABLE_CAP + 5);
        for i in 0..PROCESS_TABLE_CAP + 5 {
            let mut row = base.clone();
            row.pid = 50_000 + i as u32;
            row.name = format!("cap-{i}");
            row.cmd = row.name.clone();
            row.parent_pid = 0;
            many.push(row);
        }
        rt.state.sample.processes = many;
        rt.frame(0.0);
        let visible = rt.state.visible_process_rows();
        assert_eq!(visible.len(), PROCESS_TABLE_CAP);
        let last_visible = visible.last().expect("last").pid;
        let past_cap = 50_000 + PROCESS_TABLE_CAP as u32;
        assert!(rt.state.sample.process(past_cap).is_some());
        rt.state.selected_pid = Some(last_visible);
        press(&mut rt, Key::Down);
        assert_eq!(rt.state.selected_pid, Some(last_visible));
        assert_ne!(rt.state.selected_pid, Some(past_cap));
    }

    #[test]
    fn process_enter_opens_inspector() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.state.inspector_open = false;
        rt.frame(0.0);
        press(&mut rt, Key::Enter);
        assert!(rt.state.inspector_open);
    }

    #[test]
    fn process_row_keys_blocked_during_end_task_dialog() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.state.inspector_open = false;
        rt.frame(0.0);
        press(&mut rt, Key::Delete);
        assert!(rt.state.end_task_confirm);
        let pid = rt.state.selected_pid;
        rt.update(|s, tx| {
            assert!(on_key_capture(s, &KeyEvent { key: Key::Down, mods: Mods::default() }, tx));
            assert!(on_key_capture(s, &KeyEvent { key: Key::Enter, mods: Mods::default() }, tx));
        });
        assert_eq!(rt.state.selected_pid, pid);
        assert!(!rt.state.inspector_open);
    }

    #[test]
    fn process_row_keys_only_on_processes_section() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        press(&mut rt, Key::Text("2".into()));
        assert_eq!(rt.state.section, SECTION_PERFORMANCE);
        let before = rt.state.selected_pid;
        press(&mut rt, Key::Down);
        assert_eq!(rt.state.selected_pid, before);
    }

    #[test]
    fn shortcuts_skipped_while_text_focused() {
        let mut rt = runtime();
        rt.frame(0.0);
        let (x, y) = rt.find("search-processes").expect("search-processes");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        rt.update(|s, tx| {
            assert!(tx.text_focused(), "search field should be focused");
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Text("2".into()), mods: Mods::default() }, tx));
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() }, tx));
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Delete, mods: Mods::default() }, tx));
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Text("/".into()), mods: Mods::default() }, tx));
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Down, mods: Mods::default() }, tx));
            assert!(!on_key_capture(s, &KeyEvent { key: Key::Enter, mods: Mods::default() }, tx));
        });
        assert_eq!(rt.state.section, 0);
        assert!(!rt.state.paused);
        assert!(!rt.state.end_task_confirm);
    }

    #[test]
    fn key_covers_shortcuts_and_dialog_states() {
        let mut rt = runtime();
        rt.frame(0.0);
        for (index, section) in visible_nav(cfg!(windows)).enumerate() {
            press(&mut rt, Key::Text(digit_key(index).into()));
            assert_eq!(rt.state.section, section.id, "digit {}", digit_key(index));
        }

        press(&mut rt, Key::Text("2".into()));
        assert_eq!(rt.state.section, SECTION_PERFORMANCE);
        press(&mut rt, Key::Text("/".into()));
        assert_eq!(rt.state.section, SECTION_PERFORMANCE, "Performance has no search");

        press(&mut rt, Key::Text("4".into()));
        press(&mut rt, Key::Text("/".into()));
        assert_eq!(focused_key(&rt).as_deref(), Some("input"));

        let (x, y) = rt.find("nav-processes").expect("nav-processes");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.section, SECTION_PROCESSES);
        press(&mut rt, Key::Text(" ".into()));
        assert!(rt.state.paused);
        press(&mut rt, Key::Text(" ".into()));
        assert!(!rt.state.paused);

        rt.state.process_query.replace_text("cursor");
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        press(&mut rt, Key::Delete);
        assert!(rt.state.end_task_confirm);
        assert_eq!(keyed(&rt, "end-task-dialog-dialog").role, "dialog");
        let section = rt.state.section;
        let paused = rt.state.paused;
        press(&mut rt, Key::Text("2".into()));
        assert!(rt.state.end_task_confirm, "a section digit does not dismiss the confirm dialog");
        assert_eq!(rt.state.section, section);
        assert_eq!(rt.state.paused, paused);
        press(&mut rt, Key::Escape);
        assert!(!rt.state.end_task_confirm);
        assert_eq!(rt.state.process_query.text, "cursor");
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_query.text.is_empty());

        press(&mut rt, Key::Text("2".into()));
        press(&mut rt, Key::Delete);
        assert!(!rt.state.end_task_confirm);

        press(&mut rt, Key::Text("1".into()));
        rt.state.selected_pid = None;
        rt.frame(0.0);
        press(&mut rt, Key::Delete);
        assert!(!rt.state.end_task_confirm);

        press(&mut rt, Key::Text("3".into()));
        rt.key(KeyEvent { key: Key::Command('k'), mods: Mods { cmd: true, ..Mods::default() } });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.section, SECTION_PROCESSES);
        assert_eq!(focused_key(&rt).as_deref(), Some("input"));
    }

    #[test]
    fn controls_expose_role_and_help() {
        let mut rt = runtime();
        rt.frame(0.0);
        let nav = keyed(&rt, "sidebar");
        assert_eq!(nav.role, "navigation");
        let processes = keyed(&rt, "nav-processes");
        assert_eq!(processes.role, "tab");
        assert!(processes.help.as_deref().is_some_and(|h| h.contains("Open Processes")));
        let chip = keyed(&rt, "chip-all");
        assert_eq!(chip.role, "radio");
        assert!(chip.help.as_deref().is_some_and(|h| h.contains("Show every process")));
        assert_eq!(keyed(&rt, "filter-chips").role, "radiogroup");
        assert_eq!(keyed(&rt, "view-chips").role, "radiogroup");
        assert_eq!(keyed(&rt, "view-list").role, "radio");
        assert_eq!(keyed(&rt, "view-groups").role, "radio");
        let header = keyed(&rt, "sort-cpu");
        assert_eq!(header.role, "columnheader");
        assert!(header.help.as_deref().is_some_and(|h| h.contains("Sort by CPU")));
        assert_eq!(keyed(&rt, "process-table").role, "table");
        let row = keyed(&rt, "row-48210");
        assert_eq!(row.role, "row");
        assert!(row.help.as_deref().is_some_and(|h| h.contains("48210")));

        press(&mut rt, Key::Text("4".into()));
        assert_eq!(keyed(&rt, "net-sockets").role, "table");
        assert_eq!(keyed(&rt, "talker-3340").role, "row");
        assert_eq!(keyed(&rt, "socket-header").role, "row");
        assert_eq!(keyed(&rt, "socket-sort-process").role, "columnheader");
        let socket = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("socket-TCP-") || k.starts_with("socket-UDP-")));
        let socket = socket.expect("socket row");
        assert_eq!(socket.role, "row");
        assert!(socket.help.is_some());

        if cfg!(windows) {
            press(&mut rt, Key::Text("5".into()));
            assert_eq!(keyed(&rt, "startup-table").role, "table");
            assert_eq!(keyed(&rt, "startup-filter-chips").role, "radiogroup");
            assert_eq!(keyed(&rt, "startup-sort-name").role, "columnheader");
            let startup = rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("startup-hkcu")));
            assert_eq!(startup.expect("startup row").role, "row");

            press(&mut rt, Key::Text("6".into()));
            assert_eq!(keyed(&rt, "services-table").role, "table");
            assert_eq!(keyed(&rt, "service-filter-chips").role, "radiogroup");
            assert_eq!(keyed(&rt, "service-sort-name").role, "columnheader");
            assert_eq!(keyed(&rt, "service-Spooler").role, "row");
            assert_eq!(keyed(&rt, "chip-service-running").role, "radio");
        }

        press(&mut rt, Key::Text("7".into()));
        if !cfg!(windows) {
            press(&mut rt, Key::Text("5".into()));
        }
        assert_eq!(rt.state.section, SECTION_SETTINGS);
        assert_eq!(keyed(&rt, "settings-intervals").role, "radiogroup");
        assert_eq!(keyed(&rt, "settings-interval-1").role, "radio");
        assert!(keyed(&rt, "settings-interval-1").help.as_deref().is_some_and(|h| h.contains("Sample every 1.0s")));

        press(&mut rt, Key::Text("1".into()));
        let (x, y) = rt.find("view-tree").expect("view-tree");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(keyed(&rt, "process-table").role, "tree");
        let cursor = keyed(&rt, "row-48210");
        assert_eq!(cursor.role, "treeitem");
        assert_eq!(cursor.level, Some(1));
        assert_eq!(cursor.expanded, Some(true));
    }

    #[test]
    fn groups_view_shows_family_headers_and_hides_collapsed_children() {
        let mut rt = runtime();
        rt.state.sort = SortColumn::Name;
        rt.state.sort_dir = SortDir::Asc;
        rt.frame(0.0);
        let (x, y) = rt.find("view-groups").expect("view-groups");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.process_view, ProcessView::Grouped);
        assert_eq!(keyed(&rt, "process-table").role, "tree");
        let key = telemetry::family_key(rt.state.sample.process(48210).expect("cursor"));
        let header_key = format!("family-{key}");
        assert!(rt.find(&header_key).is_some());
        assert!(rt.find("row-48210").is_some());
        let before = keyed(&rt, &header_key).label.clone();
        rt.update(|s, _tx| {
            if let Some(proc) = s.sample.processes.iter_mut().find(|proc| proc.pid == 48210) {
                proc.cpu += 11.0;
            }
        });
        rt.frame(1.0 / 60.0);
        let after = keyed(&rt, &header_key).label.clone();
        assert_ne!(before, after, "family header totals should follow the live sample");

        let (x, y) = rt.find(&format!("family-toggle-{key}")).expect("family toggle");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.collapsed_families.iter().any(|collapsed| collapsed == &key));
        assert!(rt.find("row-48210").is_none());
        assert!(rt.find(&header_key).is_some());
    }

    #[test]
    fn process_table_keeps_scroll_viewport_key() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("table-scroll").is_some());
    }

    #[test]
    fn process_table_virtualizes_long_lists() {
        let mut rt = App::new(desktop_spec())
            .init(State::default)
            .on_key_capture(on_key_capture)
            .headless_runtime((900.0, 320.0), Env::new(true, 2.0));
        rt.poll = None;
        rt.state.sort = SortColumn::Pid;
        rt.state.sort_dir = SortDir::Asc;
        rt.state.selected_pid = Some(20_000);
        rt.state.sample.processes = (0..180)
            .map(|i| ProcessRow {
                pid: 20_000 + i,
                name: format!("proc-{i}"),
                user: "dev".into(),
                class: ProcessClass::App,
                cpu: (i % 50) as f32,
                ram_bytes: 1_000_000,
                gpu: 0.0,
                network_bps: 0,
                disk_bps: 0,
                cmd: format!("/tmp/proc-{i}"),
                cwd: "/".into(),
                exe: String::new(),
                parent_pid: 0,
                threads: 1,
                fds: None,
                priority: None,
                efficiency_mode: None,
                affinity: None,
            })
            .collect();
        rt.frame(0.0);

        let mounted = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("row-"))).count();
        assert!(mounted < 180, "expected a virtual window, mounted {mounted}");
        assert!(rt.find("row-20000").is_some(), "selected first row should stay mounted");
        assert!(rt.find("row-20179").is_none(), "last row should stay offscreen");
    }

    #[test]
    fn open_file_location_without_an_executable_toasts() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        if let Some(proc) = rt.state.sample.processes.iter_mut().find(|proc| proc.pid == 48210) {
            proc.exe.clear();
        }
        rt.frame(0.0);
        let (x, y) = rt.find("open-file-location").expect("open-file-location");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let toast = rt.state.service_toast.as_ref().expect("error toast");
        assert!(toast.is_error);
        assert_eq!(toast.title, "Could not open location");
        assert!(toast.description.contains("no executable"));
    }

    #[test]
    fn inspector_end_task_opens_same_confirm() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.state.inspector_open = true;
        rt.frame(0.0);
        let (x, y) = rt.find("inspector-end-task").expect("inspector-end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.end_task_confirm);
        assert!(rt.find("end-task-confirm").is_some());
    }

    #[test]
    fn poll_while_paused_does_not_change_sample() {
        let mut rt = runtime();
        rt.poll = Some(poll);
        rt.state.paused = true;
        let before = rt.state.sample.cpu;
        let mut tx = Tx::default();
        assert!(!poll(&mut rt.state, 1.0, &mut tx));
        assert_eq!(rt.state.sample.cpu, before);
    }

    #[test]
    fn poll_inside_the_sample_interval_does_not_resample() {
        let mut rt = runtime();
        let mut tx = Tx::default();
        assert!(poll(&mut rt.state, 1.0, &mut tx));
        let cpu = rt.state.sample.cpu;
        assert!(!poll(&mut rt.state, 1.4, &mut tx));
        assert_eq!(rt.state.sample.cpu, cpu);
        assert!(poll(&mut rt.state, 2.0, &mut tx));
        assert_ne!(rt.state.sample.cpu, cpu);
    }

    #[test]
    fn poll_dismisses_a_toast_without_resampling() {
        let mut rt = runtime();
        let mut tx = Tx::default();
        rt.state.service_toast =
            Some(ServiceToast { title: "Started Fax".into(), description: "Service is now Running.".into(), is_error: false, until: None });
        assert!(poll(&mut rt.state, 1.0, &mut tx));
        let cpu = rt.state.sample.cpu;
        rt.state.service_toast.as_mut().expect("toast").until = Some(1.5);
        assert!(poll(&mut rt.state, 1.5, &mut tx));
        assert!(rt.state.service_toast.is_none());
        assert_eq!(rt.state.sample.cpu, cpu);
    }

    #[test]
    fn performance_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 1;
        rt.frame(0.0);
        for key in ["nav-performance", "perf-card-cpu", "perf-card-disk", "perf-chart", "perf-hardware", "live-badge", "pause"] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
    }

    #[test]
    fn stale_socket_badge_shows_when_the_list_was_kept() {
        let mut rt = runtime();
        rt.state.section = 3;
        rt.state.sample.sockets_stale = true;
        rt.frame(0.0);
        assert!(rt.find("stale-sockets").is_some());
    }

    #[cfg(windows)]
    #[test]
    fn stale_startup_and_service_badges_show_when_lists_were_kept() {
        let mut startup = runtime();
        startup.state.section = 4;
        startup.state.sample.startup_stale = true;
        startup.frame(0.0);
        assert!(startup.find("stale-startup").is_some());

        let mut services = runtime();
        services.state.section = 5;
        services.state.sample.services_stale = true;
        services.frame(0.0);
        assert!(services.find("stale-services").is_some());
    }

    #[test]
    fn network_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 3;
        rt.frame(0.0);
        for key in [
            "nav-network",
            "iface-enp5s0",
            "net-chart",
            "net-summary",
            "net-talkers",
            "net-sockets",
            "socket-header",
            "socket-sort-process",
            "socket-sort-pid",
            "search-sockets",
            "net-provenance",
            "net-provenance-badge",
        ] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
        assert_eq!(rt.state.sample.process_network_provenance, telemetry::Provenance::Measured);
        assert!(!rt.state.sample.sockets.is_empty());
        let talker = keyed(&rt, "talker-3340");
        assert_eq!(talker.role, "row");
        assert!(talker.help.as_deref().is_some_and(|h| h.contains("3340") && h.contains("Processes")));
    }

    #[test]
    fn processes_filter_miss_shows_empty_message() {
        let mut rt = runtime();
        rt.state.process_query.replace_text("zzzz-no-match");
        rt.frame(0.0);
        assert!(rt.find("table-filter-empty").is_some());
        assert!(rt.find("row-48210").is_none());
        assert!(rt.find("table-empty").is_none());
    }

    #[test]
    fn talkers_empty_when_no_process_has_network() {
        let mut rt = runtime();
        rt.state.section = SECTION_NETWORK;
        for proc in &mut rt.state.sample.processes {
            proc.network_bps = 0;
        }
        rt.frame(0.0);
        assert!(rt.find("talker-empty").is_some());
        assert!(rt.find("talker-3340").is_none());
    }

    #[test]
    fn talker_click_opens_processes_inspector() {
        let mut rt = runtime();
        rt.state.section = SECTION_NETWORK;
        rt.frame(0.0);
        click_key(&mut rt, "talker-3340");
        assert_eq!(rt.state.section, SECTION_PROCESSES);
        assert_eq!(rt.state.selected_pid, Some(3340));
        assert!(rt.state.inspector_open);
        assert!(rt.find("inspector").is_some());
    }

    #[test]
    fn socket_header_sort_toggles_column_and_direction() {
        let mut rt = runtime();
        rt.state.section = 3;
        rt.frame(0.0);
        assert_eq!(rt.state.socket_sort, SocketSortColumn::Process);
        assert_eq!(rt.state.socket_sort_dir, SortDir::Asc);
        assert!(rt.find("socket-sort-process").is_some());
        let (x, y) = rt.find("socket-sort-pid").expect("socket-sort-pid");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.socket_sort, SocketSortColumn::Pid);
        assert_eq!(rt.state.socket_sort_dir, SortDir::Desc);
        let (x, y) = rt.find("socket-sort-pid").expect("socket-sort-pid");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.socket_sort_dir, SortDir::Asc);
    }

    #[test]
    fn duplicate_udp_sockets_get_distinct_row_keys() {
        let mut rt = runtime();
        rt.state.section = 3;
        let dup = telemetry::SocketRow {
            pid: 3236,
            process_name: "svchost".into(),
            protocol: "UDP",
            local_addr: "0.0.0.0:3702".into(),
            remote_addr: "—".into(),
            state: "UDP".into(),
        };
        rt.state.sample.sockets.push(dup.clone());
        rt.state.sample.sockets.push(dup);
        rt.frame(0.0);
        assert!(rt.find("socket-UDP-3236-0.0.0.0:3702-—").is_some());
        assert!(rt.find("socket-UDP-3236-0.0.0.0:3702-—#1").is_some());
    }

    #[test]
    fn socket_table_virtualizes_long_lists() {
        let mut rt = App::new(desktop_spec())
            .init(State::default)
            .on_key_capture(on_key_capture)
            .headless_runtime((900.0, 720.0), Env::new(true, 2.0));
        rt.poll = None;
        rt.state.section = 3;
        rt.state.socket_sort = SocketSortColumn::Pid;
        rt.state.socket_sort_dir = SortDir::Asc;
        rt.state.selected_pid = Some(30_000);
        rt.state.sample.sockets = (0..180)
            .map(|i| SocketRow {
                pid: 30_000 + i,
                process_name: format!("sock-{i}"),
                protocol: "TCP",
                local_addr: format!("127.0.0.1:{}", 30_000 + i),
                remote_addr: "127.0.0.1:443".into(),
                state: "ESTABLISHED".into(),
            })
            .collect();
        rt.frame(0.0);

        let mounted = rt
            .elements()
            .into_iter()
            .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("socket-TCP-") || k.starts_with("socket-UDP-")))
            .count();
        assert!(mounted < 180, "expected a virtual window, mounted {mounted}");
        assert!(rt.find("socket-TCP-30000-127.0.0.1:30000-127.0.0.1:443").is_some(), "selected first row should stay mounted");
        assert!(rt.find("socket-TCP-30179-127.0.0.1:30179-127.0.0.1:443").is_none(), "last row should stay offscreen");
        assert!(rt.find("socket-cap-footer").is_none());
    }

    #[test]
    fn socket_table_caps_and_shows_footer() {
        let mut rt = runtime();
        rt.state.section = 3;
        rt.state.socket_sort = SocketSortColumn::Pid;
        rt.state.socket_sort_dir = SortDir::Asc;
        rt.state.sample.sockets = (0..SOCKET_TABLE_CAP + 5)
            .map(|i| SocketRow {
                pid: 40_000 + i as u32,
                process_name: format!("cap-{i}"),
                protocol: "TCP",
                local_addr: format!("10.0.0.1:{}", 40_000 + i),
                remote_addr: "10.0.0.2:443".into(),
                state: "ESTABLISHED".into(),
            })
            .collect();
        rt.frame(0.0);
        assert!(rt.find("socket-cap-footer").is_some());
        let past_cap = format!("socket-TCP-{}-10.0.0.1:{}-10.0.0.2:443", 40_000 + SOCKET_TABLE_CAP, 40_000 + SOCKET_TABLE_CAP);
        assert!(rt.find(&past_cap).is_none(), "row past the cap must stay unmounted");
    }

    #[test]
    fn settings_cards_sit_in_a_scroll_pane() {
        let mut rt = runtime();
        rt.state.section = 6;
        rt.frame(0.0);
        assert!(rt.find("settings-scroll").is_some());
        assert!(rt.find("settings-impact").is_some());
        assert!(rt.find("settings-backend").is_some());
    }

    #[test]
    fn per_core_grid_shows_every_logical_cpu() {
        let mut rt = runtime();
        rt.state.section = 1;
        rt.state.sample.per_core = (0..24).map(|i| (i * 3) as f32).collect();
        rt.state.sample.cpu_cores = 24;
        rt.frame(0.0);
        assert!(rt.find("core-0").is_some());
        assert!(rt.find("core-15").is_some());
        assert!(rt.find("core-16").is_some());
        assert!(rt.find("core-23").is_some());
        assert!(rt.find("per-core-row-2").is_some());
        assert!(rt.find("core-24").is_none());
        assert!(rt.find("per-core-pad-0-0").is_none());
    }

    #[test]
    fn per_core_grid_pads_a_short_final_row() {
        let mut rt = runtime();
        rt.state.section = 1;
        rt.state.sample.per_core = vec![10.0; 12];
        rt.state.sample.cpu_cores = 12;
        rt.frame(0.0);
        assert!(rt.find("core-0").is_some());
        assert!(rt.find("core-11").is_some());
        assert!(rt.find("core-12").is_none());
        assert!(rt.find("per-core-row-1").is_some());
        assert!(rt.find("per-core-pad-1-0").is_some());
        assert!(rt.find("per-core-pad-1-3").is_some());
        assert!(rt.find("per-core-pad-1-4").is_none());
    }

    #[test]
    fn perf_card_switches_focus() {
        let mut rt = runtime();
        rt.state.section = 1;
        rt.frame(0.0);
        assert_eq!(rt.state.perf_focus, PerfFocus::Cpu);
        let (x, y) = rt.find("perf-card-memory").expect("perf-card-memory");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.perf_focus, PerfFocus::Memory);
        let (x, y) = rt.find("perf-card-disk").expect("perf-card-disk");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.perf_focus, PerfFocus::Disk);
    }

    #[test]
    fn gpu_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 2;
        rt.frame(0.0);
        for key in [
            "nav-gpu",
            "gpu-card-util",
            "gpu-card-npu",
            "gpu-chart",
            "gpu-details",
            "gpu-consumers",
            "gpu-provenance",
            "gpu-provenance-badge",
        ] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
        assert_eq!(rt.state.sample.process_gpu_provenance, telemetry::Provenance::Measured);
        let consumer = keyed(&rt, "gpu-consumer-3340");
        assert_eq!(consumer.role, "row");
        assert!(consumer.help.as_deref().is_some_and(|h| h.contains("3340") && h.contains("Processes")));
    }

    #[test]
    fn windows_only_sections_follow_cfg() {
        let windows: Vec<_> = visible_nav(true).map(|section| section.id).collect();
        assert_eq!(
            windows,
            vec![SECTION_PROCESSES, SECTION_PERFORMANCE, SECTION_GPU, SECTION_NETWORK, SECTION_STARTUP, SECTION_SERVICES, SECTION_SETTINGS,]
        );
        let portable: Vec<_> = visible_nav(false).map(|section| (section.id, section.key)).collect();
        assert_eq!(
            portable,
            vec![
                (SECTION_PROCESSES, "nav-processes"),
                (SECTION_PERFORMANCE, "nav-performance"),
                (SECTION_GPU, "nav-gpu"),
                (SECTION_NETWORK, "nav-network"),
                (SECTION_SETTINGS, "nav-settings"),
            ]
        );
        assert!(section_offered(SECTION_STARTUP, true));
        assert!(!section_offered(SECTION_STARTUP, false));
        assert!(!section_offered(SECTION_SERVICES, false));
        assert_eq!(section_for_digit(true, b'5'), Some(SECTION_STARTUP));
        assert_eq!(section_for_digit(true, b'6'), Some(SECTION_SERVICES));
        assert_eq!(section_for_digit(true, b'7'), Some(SECTION_SETTINGS));
        assert_eq!(section_for_digit(false, b'5'), Some(SECTION_SETTINGS));
        assert_eq!(section_for_digit(false, b'6'), None);
        assert_eq!(section_for_digit(false, b'7'), None);
        assert_eq!(active_section(SECTION_STARTUP, false), SECTION_SETTINGS);
        assert_eq!(active_section(SECTION_SERVICES, false), SECTION_SETTINGS);
        assert_eq!(active_section(SECTION_NETWORK, false), SECTION_NETWORK);
        assert_eq!(digit_key(4), "5");
    }

    #[cfg(not(windows))]
    #[test]
    fn portable_shell_omits_startup_and_services() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("nav-startup").is_none());
        assert!(rt.find("nav-services").is_none());
        assert!(rt.find("nav-settings").is_some());
        press(&mut rt, Key::Text("5".into()));
        assert_eq!(rt.state.section, SECTION_SETTINGS);
        assert!(rt.find("settings-shortcuts").is_some());
        assert!(rt.find("startup-table").is_none());
        rt.state.section = SECTION_STARTUP;
        rt.frame(0.0);
        assert!(rt.find("startup-table").is_none());
        assert!(rt.find("settings-sampling").is_some());
        rt.state.section = SECTION_SERVICES;
        rt.frame(0.0);
        assert!(rt.find("services-table").is_none());
        assert!(rt.find("settings-sampling").is_some());
    }

    #[cfg(windows)]
    #[test]
    fn startup_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 4;
        rt.frame(0.0);
        for key in [
            "nav-startup",
            "startup-cards",
            "startup-table",
            "startup-detail",
            "chip-startup-all",
            "search-startup",
            "startup-prov-hkcu-run:Docker Desktop",
        ] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
        assert!(rt.find("startup-impact-banner").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn startup_impact_banner_replaces_unavailable_badges() {
        let mut rt = runtime();
        rt.state.section = 4;
        rt.state.sample.startup_impact = telemetry::StartupImpactAvailability::Denied;
        rt.frame(0.0);
        assert!(rt.find("startup-impact-banner").is_some());
        assert!(rt.find("startup-card-high").is_some());
        assert!(rt.find("startup-prov-hkcu-run:Docker Desktop").is_none());
        assert!(rt.find("startup-detail-provenance").is_none());
        let high = keyed(&rt, "startup-card-high");
        let shown = high.text.clone().or(high.label.clone()).unwrap_or_default();
        assert!(
            shown.contains('—') || rt.elements().iter().any(|el| el.text.as_deref() == Some("—")),
            "High impact should read an em dash when impact is unavailable, got {shown:?}"
        );
    }

    #[test]
    fn provenance_badges_appear_in_inspector_and_settings() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        for key in ["inspector-provenance", "inspector-gpu-provenance", "inspector-net-provenance", "inspector-disk-provenance"] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
        let (x, y) = rt.find("nav-settings").expect("nav-settings");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("settings-backend").is_some());
        assert!(rt.find("settings-provenance").is_some());
        assert_eq!(rt.state.sample.process_network_provenance, telemetry::Provenance::Measured);
        assert_eq!(rt.state.sample.process_gpu_provenance, telemetry::Provenance::Measured);
        assert_eq!(rt.state.sample.process_disk_provenance, telemetry::Provenance::Measured);
    }

    #[cfg(windows)]
    #[test]
    fn startup_enabled_chip_filters_rows() {
        let mut rt = runtime();
        rt.state.section = 4;
        rt.frame(0.0);
        let (x, y) = rt.find("chip-startup-enabled").expect("chip-startup-enabled");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.startup_filter, StartupFilter::Enabled);
        assert!(rt.find("startup-hkcu-run:Docker Desktop").is_some());
        assert!(rt.find("startup-startup-folder:Notion").is_none());
        assert!(rt.find("startup-toggle").is_some());
    }

    #[cfg(windows)]
    #[test]
    fn startup_header_sort_toggles_column_and_direction() {
        let mut rt = runtime();
        rt.state.section = 4;
        rt.frame(0.0);
        assert_eq!(rt.state.startup_sort, StartupSortColumn::Name);
        assert_eq!(rt.state.startup_sort_dir, SortDir::Asc);
        assert!(rt.find("startup-sort-name").is_some());
        let (x, y) = rt.find("startup-sort-impact").expect("startup-sort-impact");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.startup_sort, StartupSortColumn::Impact);
        assert_eq!(rt.state.startup_sort_dir, SortDir::Desc);
        let (x, y) = rt.find("startup-sort-impact").expect("startup-sort-impact");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.startup_sort_dir, SortDir::Asc);
    }

    #[cfg(windows)]
    #[test]
    fn services_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 5;
        rt.frame(0.0);
        for key in [
            "nav-services",
            "services-cards",
            "services-table",
            "services-detail",
            "chip-service-all",
            "search-services",
            "service-sort-status",
        ] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn service_header_sort_toggles_column_and_direction() {
        let mut rt = runtime();
        rt.state.section = 5;
        rt.frame(0.0);
        assert_eq!(rt.state.service_sort, ServiceSortColumn::DisplayName);
        assert_eq!(rt.state.service_sort_dir, SortDir::Asc);
        let (x, y) = rt.find("service-sort-status").expect("service-sort-status");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.service_sort, ServiceSortColumn::Status);
        assert_eq!(rt.state.service_sort_dir, SortDir::Desc);
        let (x, y) = rt.find("service-sort-status").expect("service-sort-status");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.service_sort_dir, SortDir::Asc);
    }

    #[cfg(windows)]
    #[test]
    fn service_query_matches_description() {
        let mut rt = runtime();
        rt.state.section = 5;
        rt.state.service_query.replace_text("printing");
        rt.frame(0.0);
        assert!(rt.find("service-Spooler").is_some());
        assert!(rt.find("service-Fax").is_none());
        let spooler = rt.state.sample.service("Spooler").expect("Spooler");
        assert!(!spooler.description.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn services_stopped_chip_filters_rows() {
        let mut rt = runtime();
        rt.state.section = 5;
        rt.frame(0.0);
        let (x, y) = rt.find("chip-service-stopped").expect("chip-service-stopped");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.service_filter, ServiceFilter::Stopped);
        assert!(rt.find("service-Fax").is_some());
        assert!(rt.find("service-Spooler").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn service_start_stop_enable_actions() {
        use telemetry::{ServiceStartType, ServiceStatus};

        let mut rt = runtime();
        rt.state.section = 5;
        rt.state.selected_service = Some("Fax".into());
        rt.frame(0.0);
        assert_eq!(rt.state.sample.service("Fax").map(|s| s.status), Some(ServiceStatus::Stopped));

        let (x, y) = rt.find("service-start").expect("service-start");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sample.service("Fax").map(|s| s.status), Some(ServiceStatus::Running));
        let toast = rt.state.service_toast.as_ref().expect("success toast");
        assert!(!toast.is_error);
        assert!(toast.title.contains("Started"));
        rt.settle_all();
        rt.frame(1.0 / 60.0);
        assert!(rt.find("service-toast").is_some());

        let (x, y) = rt.find("service-stop").expect("service-stop");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.pending_confirm.as_ref().map(|(kind, name)| (*kind, name.as_str())), Some((ConfirmKind::StopService, "Fax")));
        assert_eq!(rt.state.sample.service("Fax").map(|s| s.status), Some(ServiceStatus::Running));
        let (x, y) = rt.find("service-confirm-confirm").expect("service-confirm-confirm");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.service("Fax").map(|s| s.status), Some(ServiceStatus::Stopped));
        assert!(rt.state.service_toast.as_ref().is_some_and(|t| !t.is_error && t.title.contains("Stopped")));

        rt.state.selected_service = Some("RemoteRegistry".into());
        rt.frame(1.0 / 60.0);
        let (x, y) = rt.find("service-enable").expect("service-enable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sample.service("RemoteRegistry").map(|s| s.start_type), Some(ServiceStartType::Automatic));
        assert!(rt.state.service_toast.as_ref().is_some_and(|t| !t.is_error && t.title.contains("Enabled")));
    }

    #[test]
    fn restart_selected_service_running_and_stopped() {
        use telemetry::ServiceStatus;

        let mut s = State { selected_service: Some("Spooler".into()), ..Default::default() };
        let before_pid = s.sample.service("Spooler").and_then(|row| row.pid);
        s.restart_selected_service();
        assert_eq!(s.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::StopPending));
        assert_eq!(s.pending_restart.as_deref(), Some("Spooler"));
        assert!(s.service_toast.as_ref().is_some_and(|t| !t.is_error && t.title.contains("Restarting")));
        assert!(s.poll_pending_restart());
        let after = s.sample.service("Spooler").expect("Spooler");
        assert_eq!(after.status, ServiceStatus::Running);
        assert_ne!(after.pid, before_pid);
        assert!(s.pending_restart.is_none());
        let toast = s.service_toast.as_ref().expect("success toast");
        assert!(!toast.is_error);
        assert!(toast.title.contains("Restarted"));
        assert!(toast.description.contains("Running"));

        s.selected_service = Some("Fax".into());
        s.restart_selected_service();
        assert_eq!(s.sample.service("Fax").map(|row| row.status), Some(ServiceStatus::Running));
        assert!(s.service_toast.as_ref().is_some_and(|t| !t.is_error && t.title.contains("Restarted")));
    }

    #[test]
    fn set_selected_start_type_manual_and_elevation_toast() {
        use telemetry::{LiveSource, ServiceStartType};

        let mut s = State { selected_service: Some("Spooler".into()), ..Default::default() };
        s.set_selected_start_type(ServiceStartType::Manual);
        assert_eq!(s.sample.service("Spooler").map(|row| row.start_type), Some(ServiceStartType::Manual));
        assert!(s.service_toast.as_ref().is_some_and(|t| !t.is_error && t.title.contains("Manual")));

        s.set_selected_start_type(ServiceStartType::Disabled);
        assert_eq!(s.sample.service("Spooler").map(|row| row.start_type), Some(ServiceStartType::Disabled));
        assert!(s.service_toast.as_ref().is_some_and(|t| !t.is_error && t.title.contains("Disabled")));

        match &mut s.source {
            LiveSource::Mock(src) => src.fail_start_type(ServiceActionOutcome::ElevationRequired),
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        s.set_selected_start_type(ServiceStartType::Automatic);
        assert_eq!(s.sample.service("Spooler").map(|row| row.start_type), Some(ServiceStartType::Disabled));
        let toast = s.service_toast.as_ref().expect("elevation toast");
        assert!(toast.is_error);
        assert_eq!(toast.title, "Needs elevation");
        assert!(toast.description.contains("Administrator"));
    }

    #[test]
    fn set_selected_priority_stores_high_and_toasts_elevation() {
        use telemetry::LiveSource;

        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("priority-high").is_some());
        assert!(rt.find("priority-normal").is_some());
        let pid = rt.state.selected_pid.expect("selected process");
        rt.state.set_selected_priority(ProcessPriority::High);
        assert_eq!(rt.state.sample.process(pid).and_then(|row| row.priority), Some(ProcessPriority::High));
        assert!(rt.state.service_toast.as_ref().is_some_and(|toast| !toast.is_error && toast.title.contains("High")));

        match &mut rt.state.source {
            LiveSource::Mock(src) => src.fail_priority(ServiceActionOutcome::ElevationRequired),
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        rt.state.set_selected_priority(ProcessPriority::Idle);
        assert_eq!(rt.state.sample.process(pid).and_then(|row| row.priority), Some(ProcessPriority::High));
        let toast = rt.state.service_toast.as_ref().expect("elevation toast");
        assert!(toast.is_error);
        assert_eq!(toast.title, "Needs elevation");
        assert!(toast.description.contains("Administrator"));
    }

    #[test]
    fn efficiency_mode_toggle_stores_per_pid_and_toasts_elevation() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("efficiency-mode-toggle").is_some());
        assert!(rt.find("efficiency-controls").is_some());
        let pid = rt.state.selected_pid.expect("selected process");
        assert_eq!(rt.state.sample.process(pid).and_then(|row| row.efficiency_mode), Some(false));

        rt.state.toggle_selected_efficiency_mode();
        assert_eq!(rt.state.sample.process(pid).and_then(|row| row.efficiency_mode), Some(true));
        let toast = rt.state.service_toast.as_ref().expect("efficiency toast");
        assert!(!toast.is_error);
        assert_eq!(toast.title, "Efficiency mode on");

        rt.state.toggle_selected_efficiency_mode();
        assert_eq!(rt.state.sample.process(pid).and_then(|row| row.efficiency_mode), Some(false));
        assert_eq!(rt.state.service_toast.as_ref().expect("efficiency toast").title, "Efficiency mode off");

        match &mut rt.state.source {
            LiveSource::Mock(src) => src.fail_efficiency_mode(ServiceActionOutcome::ElevationRequired),
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        rt.state.set_selected_efficiency_mode(true);
        assert_eq!(rt.state.sample.process(pid).and_then(|row| row.efficiency_mode), Some(false));
        let toast = rt.state.service_toast.as_ref().expect("elevation toast");
        assert!(toast.is_error);
        assert_eq!(toast.title, "Needs elevation");
        assert!(toast.description.contains("Administrator"));

        // The simulated refusal is one-shot: the next toggle applies.
        rt.state.toggle_selected_efficiency_mode();
        assert_eq!(rt.state.sample.process(pid).and_then(|row| row.efficiency_mode), Some(true));
    }

    #[test]
    fn inspector_shows_per_process_cpu_ram_sparklines_per_pid() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        assert!(rt.find("inspector-process-history").is_some());
        assert!(rt.find("inspector-cpu-history").is_some());
        assert!(rt.find("inspector-ram-history").is_some());
        assert!(rt.find("inspector-history-caption").is_some());

        let cursor = rt.state.sample.process(48210).expect("cursor").clone();
        let cursor_history = rt.state.sample.process_histories.get(48210).expect("cursor history");
        assert_eq!(cursor_history.len, 1);
        assert_eq!(cursor_history.latest_cpu(), Some(cursor.cpu));
        // RAM is stored as f32 bytes for the sparkline shape; at ~1.8 GB the
        // f32 step is 128, so compare with a tolerance instead of exactly.
        let cursor_ram = cursor_history.latest_ram_bytes().expect("cursor ram sample");
        assert!((cursor_ram as i64 - cursor.ram_bytes as i64).abs() < 1_000_000, "cursor ram {cursor_ram} vs {}", cursor.ram_bytes);

        // Switching the selection reads the other pid's own ring.
        rt.state.selected_pid = Some(9901);
        rt.frame(0.0);
        assert!(rt.find("inspector-cpu-history").is_some());
        let cargo = rt.state.sample.process(9901).expect("cargo").clone();
        let cargo_history = rt.state.sample.process_histories.get(9901).expect("cargo history");
        assert_eq!(cargo_history.latest_cpu(), Some(cargo.cpu));
        let cargo_ram = cargo_history.latest_ram_bytes().expect("cargo ram sample");
        assert!((cargo_ram as i64 - cargo.ram_bytes as i64).abs() < 1_000_000, "cargo ram {cargo_ram} vs {}", cargo.ram_bytes);

        // Two more samples advance both rings; the latest slot tracks the row.
        match &mut rt.state.source {
            LiveSource::Mock(src) => {
                let _ = telemetry::TelemetrySource::sample(&mut **src, 1.0);
                rt.state.sample = telemetry::TelemetrySource::sample(&mut **src, 1.0);
            }
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        let after = rt.state.sample.process(9901).expect("cargo after samples").clone();
        let grown = rt.state.sample.process_histories.get(9901).expect("grown cargo history");
        assert_eq!(grown.len, 3);
        assert_eq!(grown.latest_cpu(), Some(after.cpu));
        let grown_ram = grown.latest_ram_bytes().expect("grown cargo ram sample");
        assert!((grown_ram as i64 - after.ram_bytes as i64).abs() < 1_000_000, "grown ram {grown_ram} vs {}", after.ram_bytes);
    }

    #[test]
    fn per_process_histories_prune_ended_pids_on_sample() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.state.sample.process_histories.contains(48210));

        match &mut rt.state.source {
            LiveSource::Mock(src) => {
                assert_eq!(src.end_task(48210), EndTaskOutcome::Ok);
                rt.state.sample = telemetry::TelemetrySource::sample(&mut **src, 1.0);
            }
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        assert!(!rt.state.sample.process_histories.contains(48210));
        assert!(rt.state.sample.process_histories.contains(9901));
        assert_eq!(rt.state.sample.process_histories.len(), rt.state.sample.processes.len(), "tracker holds exactly the live pids");
    }

    #[test]
    fn toggle_selected_startup_flips_user_entries_and_toasts_machine_entries() {
        let mut s = State { selected_startup: Some("hkcu-run:OneDrive".into()), ..Default::default() };
        s.toggle_selected_startup();
        assert_eq!(s.sample.startup("hkcu-run:OneDrive").map(|app| app.enabled), Some(false));
        assert!(s.service_toast.as_ref().is_some_and(|toast| !toast.is_error && toast.title.contains("Disabled")));

        s.selected_startup = Some("startup-folder:Notion".into());
        s.toggle_selected_startup();
        assert_eq!(s.sample.startup("startup-folder:Notion").map(|app| app.enabled), Some(true));

        s.selected_startup = Some("hklm-run:SecurityHealth".into());
        s.toggle_selected_startup();
        assert_eq!(s.sample.startup("hklm-run:SecurityHealth").map(|app| app.enabled), Some(true));
        let toast = s.service_toast.as_ref().expect("elevation toast");
        assert!(toast.is_error);
        assert_eq!(toast.title, "Needs elevation");
        assert!(toast.description.contains("Administrator"));
    }

    #[test]
    fn restart_selected_service_none_is_noop() {
        let mut s = State { selected_service: None, ..Default::default() };
        s.restart_selected_service();
        assert!(s.service_toast.is_none());
        assert_eq!(s.sample.service("Fax").map(|row| row.status), Some(telemetry::ServiceStatus::Stopped));
    }

    #[test]
    fn restart_unknown_service_error_toast_without_mutating() {
        let mut s = State { selected_service: Some("missing-svc".into()), ..Default::default() };
        let before = s.sample.clone();
        s.restart_selected_service();
        assert_eq!(s.sample, before);
        let toast = s.service_toast.as_ref().expect("failure toast");
        assert!(toast.is_error);
        assert!(toast.title.contains("Could not restart"));
    }

    #[cfg(windows)]
    #[test]
    fn service_restart_action() {
        use telemetry::ServiceStatus;

        let mut rt = runtime();
        rt.state.section = 5;
        rt.state.selected_service = Some("Spooler".into());
        rt.frame(0.0);
        let before_pid = rt.state.sample.service("Spooler").and_then(|row| row.pid);
        let (x, y) = rt.find("service-restart").expect("service-restart");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.pending_confirm.as_ref().map(|(kind, name)| (*kind, name.as_str())),
            Some((ConfirmKind::RestartService, "Spooler"))
        );
        assert_eq!(rt.state.sample.service("Spooler").and_then(|row| row.pid), before_pid);
        let (x, y) = rt.find("service-confirm-confirm").expect("service-confirm-confirm");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        if rt.state.pending_restart.is_some() {
            assert!(rt.state.poll_pending_restart());
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::Running));
        assert_ne!(rt.state.sample.service("Spooler").and_then(|row| row.pid), before_pid);
        assert!(rt.state.service_toast.as_ref().is_some_and(|t| !t.is_error && t.title.contains("Restarted")));

        // Already stopped: start in the same call. Drive the handler the Restart
        // button uses; a second hit-test after the toast settles missed on Windows.
        rt.state.selected_service = Some("Fax".into());
        rt.state.restart_selected_service();
        assert_eq!(rt.state.sample.service("Fax").map(|row| row.status), Some(ServiceStatus::Running));
        rt.settle_all();
        rt.frame(1.0 / 60.0);
        assert!(rt.find("service-toast").is_some());
    }

    #[cfg(windows)]
    #[test]
    fn service_action_failure_shows_error_toast_without_mutating() {
        use telemetry::ServiceStatus;

        let mut rt = runtime();
        rt.state.section = 5;
        rt.state.selected_service = Some("Spooler".into());
        rt.frame(0.0);
        assert_eq!(rt.state.sample.service("Spooler").map(|s| s.status), Some(ServiceStatus::Running));

        // Start is gated off for Running services, so call State directly for a failed outcome.
        rt.state.start_selected_service();
        assert_eq!(rt.state.sample.service("Spooler").map(|s| s.status), Some(ServiceStatus::Running));
        let toast = rt.state.service_toast.as_ref().expect("failure toast");
        assert!(toast.is_error);
        assert!(toast.title.contains("Could not start"));

        // Toast enters with a bottom-edge transition; settle before asserting the key.
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(1.0 / 60.0);
        assert!(rt.find("service-toast").is_some());
    }

    #[cfg(windows)]
    #[test]
    fn service_toast_auto_dismisses_on_poll() {
        let mut rt = runtime();
        rt.state.service_toast =
            Some(ServiceToast { title: "Started Fax".into(), description: "Service is now Running.".into(), is_error: false, until: None });
        let mut tx = Tx::default();
        assert!(poll(&mut rt.state, 1.0, &mut tx));
        assert_eq!(rt.state.service_toast.as_ref().and_then(|t| t.until), Some(1.0 + SERVICE_TOAST_SECS));
        assert!(poll(&mut rt.state, 1.0 + SERVICE_TOAST_SECS, &mut tx));
        assert!(rt.state.service_toast.is_none());
    }

    #[test]
    fn settings_interval_chip_updates_sample_secs() {
        let mut rt = runtime();
        rt.frame(0.0);
        let (x, y) = rt.find("nav-settings").expect("nav-settings");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.section, 6);
        assert!(rt.find("settings-sampling").is_some());
        assert!(rt.find("settings-window").is_some());
        assert!(rt.find("settings-always-on-top").is_some());
        assert!(rt.find("settings-session-history").is_some());
        assert!(rt.find("settings-shortcuts").is_some());
        assert!(rt.find("settings-shortcut-0").is_some());
        assert!(rt.find("settings-interval-1").is_some());
        assert_eq!(rt.state.sample_secs, 1.0);
        assert!(!rt.state.always_on_top);

        let (x, y) = rt.find("settings-interval-2").expect("settings-interval-2");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sample_secs, 2.0);
        assert_eq!(rt.state.source.backend_label(), "Mock");

        let (x, y) = rt.find("settings-always-on-top").expect("settings-always-on-top");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.always_on_top);
        assert!(rt.state.window.is_none(), "headless keeps no WindowHandle");
    }

    fn temp_settings_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rektor-settings-{}-{name}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).expect("clear temp settings dir");
        }
        dir.join("settings.txt")
    }

    #[test]
    fn settings_file_round_trip_and_missing_path() {
        let path = temp_settings_path("round-trip");
        assert!(!path.exists());
        let missing = settings_file::load_user_settings(&path);
        assert_eq!(missing, settings_file::UserSettings::default());
        assert!(!path.exists(), "loading a missing file must not create it");

        let written = settings_file::UserSettings {
            sample_secs: 2.0,
            paused: true,
            always_on_top: true,
            session_history: true,
            appearance: appearance::AppearanceMode::Light,
            accent: appearance::AccentPreset::Blue,
            font_size: appearance::FontSize::Large,
            mono_font: appearance::MonoFont::System,
            keymap: keymap::Keymap::default(),
            ..settings_file::UserSettings::default()
        };
        settings_file::save_user_settings(&path, &written).expect("save");
        assert_eq!(settings_file::load_user_settings(&path), written);
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_file_malformed_falls_back_to_defaults() {
        let path = temp_settings_path("malformed");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "not a config\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());

        std::fs::write(&path, "sample_secs=9\npaused=true\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());

        std::fs::write(&path, "sample_secs=0.5\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());

        std::fs::write(&path, "sample_secs=0.5\npaused=yes\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());

        std::fs::write(&path, "sample_secs=0.5\npaused=false\nalways_on_top=maybe\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_file_accepts_legacy_without_always_on_top() {
        let path = temp_settings_path("legacy");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=0.5\npaused=true\n").expect("write");
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.sample_secs, 0.5);
        assert!(loaded.paused);
        assert!(!loaded.always_on_top);
        assert!(!loaded.tray_icon);
        assert!(loaded.taskbar_monitor);
        assert!(!loaded.session_history);
        assert_eq!(loaded.appearance, appearance::AppearanceMode::Dark);
        assert_eq!(loaded.accent, appearance::AccentPreset::Ember);
        assert_eq!(loaded.font_size, appearance::FontSize::Default);
        assert_eq!(loaded.mono_font, appearance::MonoFont::Bundled);
        assert!(loaded.keymap.is_default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_file_accepts_legacy_without_session_history() {
        let path = temp_settings_path("legacy-history");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\nalways_on_top=true\n").expect("write");
        let loaded = settings_file::load_user_settings(&path);
        assert!(loaded.always_on_top);
        assert!(!loaded.session_history);
        std::fs::write(&path, "sample_secs=1.0\npaused=false\nsession_history=maybe\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_file_round_trips_tray_and_taskbar_and_legacy_without_them() {
        let path = temp_settings_path("tray-taskbar");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let legacy = settings_file::load_user_settings(&path);
        assert!(!legacy.tray_icon);
        assert!(legacy.taskbar_monitor);

        let written = settings_file::UserSettings { tray_icon: true, taskbar_monitor: false, ..settings_file::UserSettings::default() };
        settings_file::save_user_settings(&path, &written).expect("save");
        assert_eq!(settings_file::load_user_settings(&path), written);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("tray_icon=true"));
        assert!(text.contains("taskbar_monitor=false"));

        std::fs::write(&path, "sample_secs=1.0\npaused=false\ntray_icon=maybe\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::write(&path, "sample_secs=1.0\npaused=false\ntaskbar_monitor=maybe\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn taskbar_state_busy_badge_and_clears_when_paused_or_disabled() {
        let mut sample = State::default().sample;
        sample.cpu = 80.0;
        sample.cpu_history[telemetry::HISTORY_LEN - 3..].fill(80.0);
        sample.processes[0].cpu = 25.0;
        sample.processes[1].cpu = 24.9;
        let live = taskbar_state(&sample, false, true);
        assert_eq!(live.shown_progress(), rune::TaskbarProgress::Busy);
        assert_eq!(live.count(), 1);

        sample.cpu = 90.0;
        sample.cpu_history.fill(0.0);
        sample.cpu_history[telemetry::HISTORY_LEN - 1] = 90.0;
        sample.processes[0].cpu = 40.0;
        let spike = taskbar_state(&sample, false, true);
        assert_eq!(spike.shown_progress(), rune::TaskbarProgress::None);
        assert_eq!(spike.count(), 1);

        sample.cpu = 79.9;
        sample.cpu_history[telemetry::HISTORY_LEN - 3..].fill(90.0);
        sample.processes[0].cpu = 10.0;
        let idle = taskbar_state(&sample, false, true);
        assert_eq!(idle.shown_progress(), rune::TaskbarProgress::None);
        assert_eq!(idle.count(), 0);

        sample.cpu = 90.0;
        sample.cpu_history[telemetry::HISTORY_LEN - 3..].fill(90.0);
        sample.processes[0].cpu = 40.0;
        let paused = taskbar_state(&sample, true, true);
        assert_eq!(paused.shown_progress(), rune::TaskbarProgress::None);
        assert_eq!(paused.count(), 0);
        let disabled = taskbar_state(&sample, false, false);
        assert_eq!(disabled.shown_progress(), rune::TaskbarProgress::None);
        assert_eq!(disabled.count(), 0);
    }

    #[test]
    fn tray_toggle_and_close_request_stay_headless_without_a_window() {
        let mut rt = runtime();
        assert!(!rt.state.tray_icon);
        assert!(rt.state.taskbar_monitor);
        assert!(rt.state.window_visible);
        rt.state.toggle_window_visibility();
        assert!(!rt.state.window_visible);
        rt.state.toggle_window_visibility();
        assert!(rt.state.window_visible);
        assert!(rt.state.window.is_none(), "headless keeps no WindowHandle");
        assert!(rt.state.tray.is_none());

        rt.state.set_tray_icon(true);
        assert!(rt.state.tray_icon);
        assert!(rt.state.tray.is_none(), "headless does not create a live tray");
        let mut tx = Tx::default();
        assert_eq!(on_close_request(&mut rt.state, &mut tx), rune::CloseResponse::Close);

        rt.state.section = SECTION_SETTINGS;
        rt.frame(0.0);
        assert!(rt.find("settings-tray-icon").is_some());
        assert!(rt.find("settings-taskbar-monitor").is_some());
        assert!(rt.find("settings-show-hide-chord").is_some());

        rt.state.reset_defaults();
        assert!(!rt.state.tray_icon);
        assert!(rt.state.taskbar_monitor);
    }

    #[test]
    fn settings_file_round_trips_hotkey_overrides_and_legacy_without_them() {
        let path = temp_settings_path("hotkeys");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let legacy = settings_file::load_user_settings(&path);
        assert!(legacy.keymap.is_default());

        let mut keymap = keymap::Keymap::default();
        keymap.bind(keymap::HotkeyAction::Pause, keymap::Chord::text("p")).expect("bind p");
        let written = settings_file::UserSettings {
            sample_secs: 1.0,
            paused: false,
            always_on_top: false,
            session_history: false,
            keymap,
            ..settings_file::UserSettings::default()
        };
        settings_file::save_user_settings(&path, &written).expect("save");
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded, written);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("hotkey.pause=p"));
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn remapped_pause_and_conflict_and_reset() {
        let mut rt = runtime();
        rt.frame(0.0);
        rt.state.start_hotkey_capture(keymap::HotkeyAction::Pause);
        rt.update(|s, tx| {
            assert!(on_key_capture(s, &KeyEvent { key: Key::Text("p".into()), mods: Mods::default() }, tx));
        });
        assert!(rt.state.capturing_hotkey.is_none());
        press(&mut rt, Key::Text(" ".into()));
        assert!(!rt.state.paused, "Space no longer pauses after remap");
        press(&mut rt, Key::Text("p".into()));
        assert!(rt.state.paused);

        rt.state.start_hotkey_capture(keymap::HotkeyAction::EndTask);
        rt.update(|s, tx| {
            assert!(on_key_capture(s, &KeyEvent { key: Key::Text("p".into()), mods: Mods::default() }, tx));
        });
        assert_eq!(rt.state.capturing_hotkey, Some(keymap::HotkeyAction::EndTask));
        assert!(rt.state.hotkey_error.as_deref().is_some_and(|e| e.contains("Pause")));
        rt.update(|s, tx| {
            assert!(on_key_capture(s, &KeyEvent { key: Key::Escape, mods: Mods::default() }, tx));
        });
        assert!(rt.state.capturing_hotkey.is_none());

        rt.state.session_history = true;
        rt.state.session_log.push_sample(&rt.state.sample, 1);
        rt.state.reset_defaults();
        assert_eq!(rt.state.sample_secs, 1.0);
        assert!(!rt.state.paused);
        assert!(!rt.state.always_on_top);
        assert!(!rt.state.tray_icon);
        assert!(rt.state.taskbar_monitor);
        assert!(!rt.state.session_history);
        assert_eq!(rt.state.appearance, appearance::AppearanceMode::Dark);
        assert_eq!(rt.state.accent, appearance::AccentPreset::Ember);
        assert_eq!(rt.state.font_size, appearance::FontSize::Default);
        assert_eq!(rt.state.mono_font, appearance::MonoFont::Bundled);
        assert!(rt.state.session_log.is_empty());
        assert!(rt.state.keymap.is_default());
        press(&mut rt, Key::Text(" ".into()));
        assert!(rt.state.paused);
    }

    #[test]
    fn settings_reset_button_restores_defaults() {
        let mut rt = runtime();
        rt.state.section = SECTION_SETTINGS;
        rt.state.sample_secs = 2.0;
        rt.state.always_on_top = true;
        rt.state.appearance = appearance::AppearanceMode::Light;
        rt.state.accent = appearance::AccentPreset::Mint;
        rt.state.font_size = appearance::FontSize::Large;
        rt.state.mono_font = appearance::MonoFont::System;
        rt.frame(0.0);
        assert!(rt.find("settings-reset").is_some(), "Reset defaults is below the fold in the settings scroll pane");
        // The button sits under the shortcut list, so a headless click can miss the viewport.
        rt.state.reset_defaults();
        assert_eq!(rt.state.sample_secs, 1.0);
        assert!(!rt.state.always_on_top);
        assert!(!rt.state.tray_icon);
        assert!(rt.state.taskbar_monitor);
        assert!(!rt.state.session_history);
        assert_eq!(rt.state.appearance, appearance::AppearanceMode::Dark);
        assert_eq!(rt.state.accent, appearance::AccentPreset::Ember);
        assert_eq!(rt.state.font_size, appearance::FontSize::Default);
        assert_eq!(rt.state.mono_font, appearance::MonoFont::Bundled);
        assert_eq!(rt.state.panel_widths, settings_file::PanelWidths::default());
        assert_eq!(rt.state.process_columns, telemetry::default_process_columns());
        assert!(rt.state.keymap.is_default());
    }

    #[test]
    fn session_history_stays_off_until_enabled_and_writes_only_with_a_path() {
        let settings_path = temp_settings_path("history-toggle");
        let history_path = settings_path.with_file_name("session-history.txt");
        let mut rt = runtime();
        assert!(!rt.state.session_history);
        rt.state.toggle_session_history();
        assert!(rt.state.session_history);
        let mut tx = Tx::default();
        assert!(poll(&mut rt.state, 1.0, &mut tx));
        assert_eq!(rt.state.session_log.len(), 1);
        assert!(!history_path.exists(), "headless default must not write a history file");

        rt.state.session_history = false;
        rt.state.session_log = telemetry::SessionHistory::new();
        rt.state.settings_path = Some(settings_path.clone());
        rt.state.history_path = Some(history_path.clone());
        rt.state.toggle_session_history();
        assert!(poll(&mut rt.state, 3.0, &mut tx));
        assert!(history_path.exists());
        let text = std::fs::read_to_string(&history_path).expect("read history");
        assert!(text.contains("names="));
        assert!(!text.contains("--type=renderer"));
        assert!(!text.contains("cmd="));
        let loaded = settings_file::load_user_settings(&settings_path);
        assert!(loaded.session_history);
        std::fs::remove_dir_all(settings_path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn state_persists_interval_pause_and_always_on_top_only_when_path_is_set() {
        let path = temp_settings_path("state");
        let mut state = State::default();
        state.set_sample_secs(2.0);
        state.toggle_paused();
        state.toggle_always_on_top();
        assert!(!path.exists(), "default state must not write a settings file");
        assert_eq!(state.sample_secs, 2.0);
        assert!(state.paused);
        assert!(state.always_on_top);

        state.settings_path = Some(path.clone());
        state.set_sample_secs(0.5);
        state.toggle_paused();
        state.toggle_always_on_top();
        state.toggle_session_history();
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.sample_secs, 0.5);
        assert!(!loaded.paused);
        assert!(!loaded.always_on_top);
        assert!(loaded.session_history);
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_file_round_trips_appearance_keys_and_legacy_without_them() {
        let path = temp_settings_path("appearance");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let legacy = settings_file::load_user_settings(&path);
        assert_eq!(legacy.appearance, appearance::AppearanceMode::Dark);
        assert_eq!(legacy.accent, appearance::AccentPreset::Ember);
        assert_eq!(legacy.font_size, appearance::FontSize::Default);
        assert_eq!(legacy.mono_font, appearance::MonoFont::Bundled);

        let written = settings_file::UserSettings {
            sample_secs: 1.0,
            paused: false,
            always_on_top: false,
            session_history: false,
            appearance: appearance::AppearanceMode::System,
            accent: appearance::AccentPreset::Lilac,
            font_size: appearance::FontSize::Compact,
            mono_font: appearance::MonoFont::System,
            keymap: keymap::Keymap::default(),
            ..settings_file::UserSettings::default()
        };
        settings_file::save_user_settings(&path, &written).expect("save");
        assert_eq!(settings_file::load_user_settings(&path), written);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("appearance=system"));
        assert!(text.contains("accent=lilac"));
        assert!(text.contains("font_size=compact"));
        assert!(text.contains("mono_font=system"));

        std::fs::write(&path, "sample_secs=1.0\npaused=false\naccent=purple\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_appearance_chips_update_state_and_persist() {
        let path = temp_settings_path("appearance-chips");
        let mut rt = runtime();
        rt.state.section = SECTION_SETTINGS;
        rt.state.settings_path = Some(path.clone());
        rt.frame(0.0);
        assert!(rt.find("settings-appearance").is_some());
        assert!(rt.find("settings-appearance-dark").is_some());
        assert!(rt.find("settings-accent-ember").is_some());
        assert!(rt.find("settings-font-size-default").is_some());
        assert!(rt.find("settings-mono-bundled").is_some());

        let (x, y) = rt.find("settings-appearance-light").expect("settings-appearance-light");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.appearance, appearance::AppearanceMode::Light);

        let (x, y) = rt.find("settings-accent-blue").expect("settings-accent-blue");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.accent, appearance::AccentPreset::Blue);

        let (x, y) = rt.find("settings-font-size-large").expect("settings-font-size-large");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.font_size, appearance::FontSize::Large);

        let (x, y) = rt.find("settings-mono-system").expect("settings-mono-system");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.mono_font, appearance::MonoFont::System);

        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.appearance, appearance::AppearanceMode::Light);
        assert_eq!(loaded.accent, appearance::AccentPreset::Blue);
        assert_eq!(loaded.font_size, appearance::FontSize::Large);
        assert_eq!(loaded.mono_font, appearance::MonoFont::System);

        rt.update(|s, _| s.section = SECTION_PROCESSES);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("end-task").is_some(), "Large Processes toolbar must keep End Task mounted");
        assert!(rt.find("search-processes").is_some());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn parse_desktop_cli_flags_and_ifeo_taskmgr_path() {
        assert_eq!(parse_desktop_cli(["rektor.exe"]), DesktopCli::Gui);
        assert_eq!(parse_desktop_cli(["rektor.exe", r"C:\Windows\System32\taskmgr.exe"]), DesktopCli::Gui);
        assert_eq!(parse_desktop_cli(["rektor.exe", r"C:\Windows\SysWOW64\taskmgr.exe", "/?"]), DesktopCli::Gui);
        assert_eq!(parse_desktop_cli(["rektor.exe", "--replace-task-manager"]), DesktopCli::ReplaceTaskManager);
        assert_eq!(parse_desktop_cli(["rektor.exe", "--restore-task-manager"]), DesktopCli::RestoreTaskManager);
        assert_eq!(
            parse_desktop_cli(["rektor.exe", "--replace-task-manager", r"C:\Windows\System32\taskmgr.exe"]),
            DesktopCli::ReplaceTaskManager
        );
        assert!(run_install_cli(["rektor.exe"]).is_none());
        assert!(run_install_cli(["rektor.exe", r"C:\Windows\System32\taskmgr.exe"]).is_none());
    }

    #[test]
    fn mock_source_has_no_fallback_badge() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("live-badge").is_some());
        assert!(rt.find("fallback-badge").is_none());
        assert!(rt.state.source.fallback_reason().is_none());
    }

    #[test]
    fn sysinfo_init_failure_shows_sample_data_badge() {
        let mut rt = runtime();
        rt.state.source = LiveSource::recover(Err(SysinfoInitError { component: "System", message: "unavailable".into() }));
        rt.frame(0.0);
        assert!(rt.find("fallback-badge").is_some());
        assert_eq!(rt.state.source.fallback_reason(), Some("System: unavailable"));
        assert_eq!(rt.state.source.backend_label(), "Mock");
        assert_eq!(rt.state.source.peek().hostname, "workstation-01");

        let (x, y) = rt.find("nav-settings").expect("nav-settings");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("settings-fallback").is_some());
    }

    #[test]
    fn mock_file_lock_lookup_lists_seeded_lockers() {
        let mut state = State::default();
        state.file_lock_query.replace_text(telemetry::MOCK_LOCKED_PATH);
        state.lookup_file_locks();
        match state.file_lock_result.as_ref() {
            Some(telemetry::FileLockLookup::Lockers(lockers)) => {
                assert_eq!(lockers.len(), 2);
                assert!(lockers.iter().any(|locker| locker.name == "cursor"));
            }
            other => panic!("expected lockers, got {other:?}"),
        }
        state.file_lock_query.replace_text("");
        state.lookup_file_locks();
        assert!(matches!(state.file_lock_result, Some(telemetry::FileLockLookup::Failed(_))));
    }

    #[cfg(windows)]
    #[test]
    fn windows_settings_shows_file_lock_card_and_accepts_a_drop() {
        let mut rt = runtime();
        rt.state.section = SECTION_SETTINGS;
        rt.frame(0.0);
        assert!(rt.find("settings-file-locks").is_some());
        assert!(rt.find("settings-file-lock-path").is_some());
        reveal_settings_key(&mut rt, "settings-file-lock-path");
        let (x, y) = rt.find("settings-file-lock-path").expect("settings-file-lock-path");
        rt.drop_files(vec![std::path::PathBuf::from(telemetry::MOCK_LOCKED_PATH)], Some((x, y)));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.file_lock_query.text, telemetry::MOCK_LOCKED_PATH);
        match rt.state.file_lock_result.as_ref() {
            Some(telemetry::FileLockLookup::Lockers(lockers)) => assert_eq!(lockers.len(), 2),
            other => panic!("drop should look up the seeded path, got {other:?}"),
        }
    }

    #[test]
    fn process_row_secondary_press_opens_menu_without_inspector() {
        let mut rt = runtime();
        rt.state.selected_pid = None;
        rt.state.inspector_open = false;
        rt.frame(0.0);
        secondary_click_key(&mut rt, "row-48210");
        assert_eq!(rt.state.selected_pid, Some(48210));
        assert_eq!(rt.state.process_menu.map(|(pid, _)| pid), Some(48210));
        assert!(!rt.state.inspector_open, "secondary press selects without opening the inspector");
        assert!(rt.find("ctx-view-details").is_some());
        assert!(rt.find("ctx-end-task").is_some());
        assert!(rt.find("ctx-copy-cmd").is_some());
        click_key(&mut rt, "ctx-view-details");
        assert!(rt.state.process_menu.is_none());
        assert!(rt.state.inspector_open);
        assert_eq!(rt.state.selected_pid, Some(48210));
    }

    #[test]
    fn process_menu_end_task_opens_confirm_dialog() {
        let mut rt = runtime();
        rt.frame(0.0);
        secondary_click_key(&mut rt, "row-48210");
        click_key(&mut rt, "ctx-end-task");
        assert!(rt.state.process_menu.is_none());
        assert!(rt.state.end_task_confirm);
        assert!(rt.find("end-task-confirm").is_some());
        assert!(rt.state.sample.process(48210).is_some());
    }

    #[test]
    fn process_menu_end_tree_only_when_the_row_has_children() {
        let mut rt = runtime();
        rt.frame(0.0);
        secondary_click_key(&mut rt, "row-48210");
        assert!(rt.find("ctx-end-tree").is_some(), "cursor has cargo as a child");
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_menu.is_none());

        secondary_click_key(&mut rt, "row-3340");
        assert!(rt.find("ctx-end-tree").is_none(), "firefox has no children");
        click_key(&mut rt, "ctx-end-task");
        assert!(rt.state.end_task_confirm);
        assert_eq!(rt.state.selected_pid, Some(3340));
    }

    #[test]
    fn process_menu_priority_and_copy_command() {
        let mut rt = runtime();
        rt.frame(0.0);
        secondary_click_key(&mut rt, "row-48210");
        click_key(&mut rt, "ctx-set-priority");
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
        click_key(&mut rt, "ctx-priority-high");
        assert!(rt.state.process_menu.is_none());
        assert_eq!(rt.state.sample.process(48210).and_then(|row| row.priority), Some(ProcessPriority::High));

        secondary_click_key(&mut rt, "row-48210");
        let cmd = rt.state.sample.process(48210).expect("cursor").cmd.clone();
        click_key(&mut rt, "ctx-copy-cmd");
        assert!(rt.state.process_menu.is_none());
        assert_eq!(rt.take_copy_request().as_deref(), Some(cmd.as_str()));

        if let Some(proc) = rt.state.sample.processes.iter_mut().find(|proc| proc.pid == 48210) {
            proc.exe = "/usr/lib/cursor/cursor".into();
        }
        rt.frame(1.0 / 60.0);
        secondary_click_key(&mut rt, "row-48210");
        click_key(&mut rt, "ctx-copy-exe");
        assert!(rt.state.process_menu.is_none());
        assert_eq!(rt.take_copy_request().as_deref(), Some("/usr/lib/cursor/cursor"));
    }

    #[test]
    fn process_menu_efficiency_mode_toggles_the_menu_pid() {
        let mut rt = runtime();
        rt.frame(0.0);
        secondary_click_key(&mut rt, "row-48210");
        assert!(rt.find("ctx-efficiency-mode").is_some());
        assert_eq!(rt.state.sample.process(48210).and_then(|row| row.efficiency_mode), Some(false));
        click_key(&mut rt, "ctx-efficiency-mode");
        assert!(rt.state.process_menu.is_none());
        assert_eq!(rt.state.sample.process(48210).and_then(|row| row.efficiency_mode), Some(true));

        secondary_click_key(&mut rt, "row-48210");
        click_key(&mut rt, "ctx-efficiency-mode");
        assert!(rt.state.process_menu.is_none());
        assert_eq!(rt.state.sample.process(48210).and_then(|row| row.efficiency_mode), Some(false));
    }

    #[test]
    fn process_menu_escape_keeps_filter_family_header_and_twisty() {
        let mut rt = runtime();
        rt.state.process_query.replace_text("cursor");
        rt.frame(0.0);
        secondary_click_key(&mut rt, "row-48210");
        assert!(rt.state.process_menu.is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_menu.is_none());
        assert_eq!(rt.state.process_query.text, "cursor");
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_query.text.is_empty());

        rt.state.sort = SortColumn::Name;
        rt.state.sort_dir = SortDir::Asc;
        click_key(&mut rt, "view-groups");
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let key = telemetry::family_key(rt.state.sample.process(48210).expect("cursor"));
        let header_key = format!("family-{key}");
        secondary_click_key(&mut rt, &header_key);
        assert!(rt.state.process_menu.is_none(), "family headers have no process menu");
        assert!(matches!(rt.state.page_menu.as_ref().map(|(menu, _)| menu), Some(PageMenu::Family(_))));
        press(&mut rt, Key::Escape);
        assert!(rt.state.page_menu.is_none());

        click_key(&mut rt, "view-tree");
        click_key(&mut rt, "tree-toggle-48210");
        assert!(rt.state.collapsed_pids.contains(&48210));
        assert!(rt.find("row-9901").is_none());
        click_key(&mut rt, "tree-toggle-48210");
        assert!(!rt.state.collapsed_pids.contains(&48210));
        secondary_click_key(&mut rt, "tree-toggle-48210");
        assert_eq!(rt.state.process_menu.map(|(pid, _)| pid), Some(48210), "secondary press on the twisty opens the row menu");
        assert!(!rt.state.collapsed_pids.contains(&48210), "secondary press does not toggle collapse");
    }

    #[test]
    fn process_menu_vanished_pid_clears_without_dialog() {
        let mut rt = runtime();
        rt.frame(0.0);
        secondary_click_key(&mut rt, "row-48210");
        match &mut rt.state.source {
            LiveSource::Mock(src) => {
                assert_eq!(src.end_task(48210), EndTaskOutcome::Ok);
            }
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless state uses MockSource"),
        }
        rt.state.sample = rt.state.source.peek();
        rt.frame(1.0 / 60.0);
        assert!(rt.state.sample.process(48210).is_none());
        assert!(rt.find("ctx-end-task").is_some());
        click_key(&mut rt, "ctx-end-task");
        assert!(rt.state.process_menu.is_none());
        assert!(!rt.state.end_task_confirm);
    }

    fn drag_splitter(rt: &mut Runtime<State>, key: &str, dx: f32) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_move(x + dx, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x + dx, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn panel_width_clamps_and_legacy_settings_keep_defaults() {
        assert_eq!(settings_file::clamp_panel_width(settings_file::PanelId::Sidebar, 80.0), 140.0);
        assert_eq!(settings_file::clamp_panel_width(settings_file::PanelId::Sidebar, 400.0), 320.0);
        assert_eq!(settings_file::clamp_panel_width(settings_file::PanelId::Inspector, 100.0), 220.0);
        assert_eq!(settings_file::clamp_panel_width(settings_file::PanelId::Inspector, 900.0), 480.0);
        assert_eq!(settings_file::clamp_panel_width(settings_file::PanelId::Inspector, f32::NAN), 280.0);

        let path = temp_settings_path("legacy-panels");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.panel_widths, settings_file::PanelWidths::default());

        std::fs::write(&path, "sample_secs=1.0\npaused=false\npanel.sidebar=90\npanel.inspector=900\n").expect("write");
        let clamped = settings_file::load_user_settings(&path);
        assert_eq!(clamped.panel_widths.sidebar, 140.0);
        assert_eq!(clamped.panel_widths.inspector, 480.0);

        std::fs::write(&path, "sample_secs=1.0\npaused=false\npanel.sidebar=200\npanel.sidebar=210\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_file_round_trips_panel_widths() {
        let path = temp_settings_path("panel-widths");
        let mut widths = settings_file::PanelWidths::default();
        widths.set(settings_file::PanelId::Sidebar, 240.0);
        widths.set(settings_file::PanelId::Inspector, 320.0);
        let written = settings_file::UserSettings { panel_widths: widths, ..settings_file::UserSettings::default() };
        settings_file::save_user_settings(&path, &written).expect("save");
        assert_eq!(settings_file::load_user_settings(&path), written);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("panel.sidebar=240"));
        assert!(text.contains("panel.inspector=320"));
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn splitters_mount_and_drag_clamps_then_double_press_resets() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("splitter-sidebar").is_some());
        assert!(rt.find("splitter-inspector").is_some());
        assert_eq!(keyed(&rt, "sidebar").rect[2], 200.0);
        assert_eq!(keyed(&rt, "inspector").rect[2], 280.0);

        drag_splitter(&mut rt, "splitter-sidebar", 40.0);
        assert_eq!(rt.state.panel_widths.sidebar, 240.0);
        rt.frame(0.0);
        assert_eq!(keyed(&rt, "sidebar").rect[2], 240.0);

        drag_splitter(&mut rt, "splitter-sidebar", 400.0);
        assert_eq!(rt.state.panel_widths.sidebar, 320.0);
        drag_splitter(&mut rt, "splitter-sidebar", -400.0);
        assert_eq!(rt.state.panel_widths.sidebar, 140.0);

        let (x, y) = rt.find("splitter-sidebar").expect("splitter-sidebar");
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.panel_widths.sidebar, 200.0);

        drag_splitter(&mut rt, "splitter-inspector", -40.0);
        assert_eq!(rt.state.panel_widths.inspector, 320.0);
        drag_splitter(&mut rt, "splitter-inspector", -400.0);
        assert_eq!(rt.state.panel_widths.inspector, 480.0);
        drag_splitter(&mut rt, "splitter-inspector", 400.0);
        assert_eq!(rt.state.panel_widths.inspector, 220.0);

        click_key(&mut rt, "toggle-inspector");
        assert!(!rt.state.inspector_open);
        assert!(rt.find("splitter-inspector").is_none());
        assert!(rt.find("inspector").is_none());

        click_key(&mut rt, "nav-performance");
        assert!(rt.find("splitter-perf-hardware").is_some());
        drag_splitter(&mut rt, "splitter-perf-hardware", -20.0);
        assert_eq!(rt.state.panel_widths.perf_hardware, 300.0);

        click_key(&mut rt, "nav-gpu");
        assert!(rt.find("splitter-gpu-details").is_some());

        click_key(&mut rt, "nav-network");
        assert!(rt.find("splitter-net-summary").is_some());

        if cfg!(windows) {
            click_key(&mut rt, "nav-startup");
            assert!(rt.find("splitter-startup-detail").is_some());
            click_key(&mut rt, "nav-services");
            assert!(rt.find("splitter-services-detail").is_some());
        }

        rt.state.panel_widths.set(settings_file::PanelId::Sidebar, 260.0);
        rt.state.reset_defaults();
        assert_eq!(rt.state.panel_widths, settings_file::PanelWidths::default());
    }

    #[test]
    fn panel_drag_persists_widths_only_when_settings_path_is_set() {
        let path = temp_settings_path("panel-drag");
        let mut rt = runtime();
        rt.frame(0.0);
        drag_splitter(&mut rt, "splitter-sidebar", 40.0);
        assert_eq!(rt.state.panel_widths.sidebar, 240.0);
        assert!(!path.exists(), "headless default must not write a settings file");

        rt.state.settings_path = Some(path.clone());
        drag_splitter(&mut rt, "splitter-sidebar", 20.0);
        assert_eq!(rt.state.panel_widths.sidebar, 260.0);
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.panel_widths.sidebar, 260.0);
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn column_width_clamps_and_legacy_settings_keep_defaults() {
        assert_eq!(settings_file::PROCESS_COLUMNS[0].default, 176.0);
        let mut widths = settings_file::ColumnWidths::default();
        widths.set(settings_file::ColumnTable::Processes, "name", 80.0);
        assert_eq!(widths.get(settings_file::ColumnTable::Processes, "name"), 120.0);
        widths.set(settings_file::ColumnTable::Processes, "name", 900.0);
        assert_eq!(widths.get(settings_file::ColumnTable::Processes, "name"), 480.0);
        widths.set(settings_file::ColumnTable::Processes, "name", f32::NAN);
        assert_eq!(widths.get(settings_file::ColumnTable::Processes, "name"), 176.0);

        let path = temp_settings_path("legacy-columns");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.column_widths, settings_file::ColumnWidths::default());

        std::fs::write(&path, "sample_secs=1.0\npaused=false\ncolumn_width.processes.name=80\ncolumn_width.sockets.pid=400\n")
            .expect("write");
        let clamped = settings_file::load_user_settings(&path);
        assert_eq!(clamped.column_widths.get(settings_file::ColumnTable::Processes, "name"), 120.0);
        assert_eq!(clamped.column_widths.get(settings_file::ColumnTable::Sockets, "pid"), 160.0);

        std::fs::write(&path, "sample_secs=1.0\npaused=false\ncolumn_width.processes.name=200\ncolumn_width.processes.name=210\n")
            .expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn settings_file_round_trips_column_widths() {
        let path = temp_settings_path("column-widths");
        let mut widths = settings_file::ColumnWidths::default();
        widths.set(settings_file::ColumnTable::Processes, "cpu", 96.0);
        widths.set(settings_file::ColumnTable::Sockets, "local", 220.0);
        let written = settings_file::UserSettings { column_widths: widths, ..settings_file::UserSettings::default() };
        settings_file::save_user_settings(&path, &written).expect("save");
        assert_eq!(settings_file::load_user_settings(&path), written);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("column_width.processes.cpu=96"));
        assert!(text.contains("column_width.sockets.local=220"));
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn column_handles_mount_and_drag_clamps_then_double_press_resets() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("column-resize-processes-name").is_some());
        assert!(rt.find("column-resize-processes-cmd").is_none());
        let sort_before = rt.state.sort;
        let dir_before = rt.state.sort_dir;

        drag_splitter(&mut rt, "column-resize-processes-name", 40.0);
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "name"), 216.0);
        assert_eq!(rt.state.sort, sort_before);
        assert_eq!(rt.state.sort_dir, dir_before);
        rt.frame(0.0);
        assert_eq!(keyed(&rt, "sort-name").rect[2] + 12.0, 216.0);

        drag_splitter(&mut rt, "column-resize-processes-name", 400.0);
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "name"), 480.0);
        drag_splitter(&mut rt, "column-resize-processes-name", -400.0);
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "name"), 120.0);

        let (x, y) = rt.find("column-resize-processes-name").expect("column-resize-processes-name");
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "name"), 176.0);
        assert_eq!(rt.state.sort, sort_before);

        click_key(&mut rt, "columns-button");
        rt.frame(0.0);
        click_key(&mut rt, "column-toggle-gpu");
        assert!(rt.find("column-resize-processes-gpu").is_none());
        rt.state.column_widths.set(settings_file::ColumnTable::Processes, "gpu", 120.0);
        click_key(&mut rt, "column-toggle-gpu");
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "gpu"), 120.0);
        assert!(rt.find("column-resize-processes-gpu").is_some());
        click_key(&mut rt, "columns-reset");
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "gpu"), 64.0);
        press(&mut rt, Key::Escape);

        click_key(&mut rt, "nav-network");
        rt.frame(0.0);
        assert!(rt.find("column-resize-sockets-process").is_some());
        assert!(rt.find("column-resize-sockets-state").is_none());
        drag_splitter(&mut rt, "column-resize-sockets-process", 20.0);
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Sockets, "process"), 140.0);

        #[cfg(windows)]
        {
            click_key(&mut rt, "nav-startup");
            rt.frame(0.0);
            assert!(rt.find("column-resize-startup-name").is_some());
            click_key(&mut rt, "nav-services");
            rt.frame(0.0);
            assert!(rt.find("column-resize-services-display").is_some());
        }
    }

    #[test]
    fn column_drag_persists_widths_only_when_settings_path_is_set() {
        let path = temp_settings_path("column-drag");
        let mut rt = runtime();
        rt.frame(0.0);
        drag_splitter(&mut rt, "column-resize-processes-cpu", 16.0);
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "cpu"), 80.0);
        assert!(!path.exists(), "headless default must not write a settings file");

        rt.state.settings_path = Some(path.clone());
        drag_splitter(&mut rt, "column-resize-processes-cpu", 8.0);
        assert_eq!(rt.state.column_width(settings_file::ColumnTable::Processes, "cpu"), 88.0);
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.column_widths.get(settings_file::ColumnTable::Processes, "cpu"), 88.0);
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn performance_card_and_disk_menus_copy_and_select() {
        let mut rt = runtime();
        rt.state.section = SECTION_PERFORMANCE;
        rt.frame(0.0);
        secondary_click_key(&mut rt, "perf-card-cpu");
        assert!(matches!(rt.state.page_menu.as_ref().map(|(menu, _)| menu), Some(PageMenu::PerfCard(_))));
        assert!(rt.find("page-copy-card").is_some());
        click_key(&mut rt, "page-copy-card");
        assert!(rt.state.page_menu.is_none());
        let copied = rt.take_copy_request().expect("cpu summary");
        assert!(copied.starts_with("CPU:"));

        click_key(&mut rt, "perf-card-disk");
        rt.frame(0.0);
        assert!(rt.find("disk-card-all").is_some());
        assert!(rt.find("disk-card-C--").is_some());
        secondary_click_key(&mut rt, "disk-card-C--");
        assert!(matches!(rt.state.page_menu.as_ref().map(|(menu, _)| menu), Some(PageMenu::Disk(_))));
        click_key(&mut rt, "page-view-disk");
        assert_eq!(rt.state.selected_disk.as_deref(), Some("C:\\"));
        secondary_click_key(&mut rt, "disk-card-all");
        click_key(&mut rt, "page-all-disks");
        assert!(rt.state.selected_disk.is_none());
    }

    #[test]
    fn process_header_and_row_menus_expose_columns_affinity_and_copy_details() {
        let mut rt = runtime();
        rt.frame(0.0);
        secondary_click_key(&mut rt, "table-header");
        assert!(matches!(rt.state.page_menu.as_ref().map(|(menu, _)| menu), Some(PageMenu::ProcessHeader)));
        click_key(&mut rt, "page-select-columns");
        assert!(rt.state.columns_dialog_open);
        press(&mut rt, Key::Escape);

        secondary_click_key(&mut rt, "row-48210");
        assert!(rt.find("ctx-set-affinity").is_some());
        assert!(rt.find("ctx-create-dump").is_some());
        assert!(rt.find("ctx-copy-details").is_some());
        click_key(&mut rt, "ctx-copy-details");
        rt.frame(0.0);
        click_key(&mut rt, "ctx-copy-all-fields");
        let copied = rt.take_copy_request().expect("process details");
        assert!(copied.contains("Process: cursor"));
        assert!(copied.contains("PID: 48210"));
    }

    #[test]
    fn socket_header_menu_sorts_without_changing_section() {
        let mut rt = runtime();
        rt.state.section = SECTION_NETWORK;
        rt.frame(0.0);
        secondary_click_key(&mut rt, "socket-header");
        assert!(matches!(rt.state.page_menu.as_ref().map(|(menu, _)| menu), Some(PageMenu::SocketHeader)));
        click_key(&mut rt, "page-socket-sort");
        rt.frame(0.0);
        click_key(&mut rt, "page-socket-sort-Pid");
        assert_eq!(rt.state.section, SECTION_NETWORK);
        assert_eq!(rt.state.socket_sort, SocketSortColumn::Pid);
    }

    fn open_filtered_socket_menu(rt: &mut Runtime<State>, query: &str, key: &str) {
        rt.state.section = SECTION_NETWORK;
        rt.state.socket_query.replace_text(query);
        rt.frame(0.0);
        assert!(rt.find(key).is_some(), "missing {key}");
        secondary_click_key(rt, key);
    }

    #[test]
    fn socket_row_secondary_press_opens_menu_without_changing_section() {
        let mut rt = runtime();
        rt.state.selected_pid = None;
        rt.state.inspector_open = false;
        let key = "socket-TCP-48210-127.0.0.1:53122-127.0.0.1:7890";
        open_filtered_socket_menu(&mut rt, "53122", key);
        assert_eq!(rt.state.section, SECTION_NETWORK);
        assert_eq!(rt.state.selected_pid, Some(48210));
        assert_eq!(rt.state.socket_menu.as_ref().map(|(id, _)| id.as_str()), Some("TCP-48210-127.0.0.1:53122-127.0.0.1:7890"));
        assert!(!rt.state.inspector_open, "secondary press selects without opening the inspector");
        assert!(rt.find("net-ctx-view-process").is_some());
        assert!(rt.find("net-ctx-copy-local").is_some());
        assert!(rt.find("net-ctx-copy-remote").is_some());
        click_key(&mut rt, "net-ctx-copy-local");
        assert!(rt.state.socket_menu.is_none());
        assert_eq!(rt.take_copy_request().as_deref(), Some("127.0.0.1:53122"));
    }

    #[test]
    fn socket_menu_view_process_opens_inspector() {
        let mut rt = runtime();
        let key = "socket-TCP-48210-127.0.0.1:53122-127.0.0.1:7890";
        open_filtered_socket_menu(&mut rt, "53122", key);
        click_key(&mut rt, "net-ctx-view-process");
        assert!(rt.state.socket_menu.is_none());
        assert_eq!(rt.state.section, SECTION_PROCESSES);
        assert_eq!(rt.state.selected_pid, Some(48210));
        assert!(rt.state.inspector_open);
    }

    #[test]
    fn socket_menu_udp_remote_copy_is_inert() {
        let mut rt = runtime();
        let udp = "socket-UDP-441-0.0.0.0:68-—";
        open_filtered_socket_menu(&mut rt, "NetworkManager", udp);
        click_key(&mut rt, "net-ctx-copy-remote");
        assert!(rt.take_copy_request().is_none(), "UDP placeholder remote must not copy");
        if rt.state.socket_menu.is_some() {
            press(&mut rt, Key::Escape);
        }
        open_filtered_socket_menu(&mut rt, "NetworkManager", udp);
        click_key(&mut rt, "net-ctx-copy-local");
        assert_eq!(rt.take_copy_request().as_deref(), Some("0.0.0.0:68"));
    }

    #[test]
    fn socket_menu_vanished_row_copies_nothing_and_escape_keeps_filter() {
        let mut rt = runtime();
        let key = "socket-TCP-48210-127.0.0.1:53122-127.0.0.1:7890";
        open_filtered_socket_menu(&mut rt, "cursor", key);
        assert!(rt.state.socket_menu.is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.socket_menu.is_none());
        assert_eq!(rt.state.socket_query.text, "cursor");
        press(&mut rt, Key::Escape);
        assert!(rt.state.socket_query.text.is_empty());

        open_filtered_socket_menu(&mut rt, "cursor", key);
        rt.state.sample.sockets.retain(|sock| sock.pid != 48210);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("net-ctx-copy-local").is_some());
        click_key(&mut rt, "net-ctx-copy-local");
        assert!(rt.state.socket_menu.is_none());
        assert!(rt.take_copy_request().is_none());
    }

    #[test]
    fn socket_menu_close_confirms_drops_row_and_selects_next() {
        let mut rt = runtime();
        let key = "socket-TCP-48210-127.0.0.1:53122-127.0.0.1:7890";
        open_filtered_socket_menu(&mut rt, "", key);
        assert!(rt.find("net-ctx-close").is_some());
        click_key(&mut rt, "net-ctx-close");
        assert!(rt.state.socket_menu.is_none());
        assert_eq!(
            rt.state.pending_confirm.as_ref().map(|(kind, id)| (*kind, id.as_str())),
            Some((ConfirmKind::CloseSocket, "TCP-48210-127.0.0.1:53122-127.0.0.1:7890"))
        );
        assert!(rt.find("socket-confirm-confirm").is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.pending_confirm.is_none());
        assert!(rt.state.sample.sockets.iter().any(|sock| sock.pid == 48210));

        open_filtered_socket_menu(&mut rt, "", key);
        click_key(&mut rt, "net-ctx-close");
        click_key(&mut rt, "socket-confirm-confirm");
        assert!(rt.state.pending_confirm.is_none());
        assert!(rt.state.sample.sockets.iter().all(|sock| sock.pid != 48210));
        match &rt.state.source {
            LiveSource::Mock(src) => {
                assert_eq!(src.closed_sockets(), &[("127.0.0.1:53122".into(), "127.0.0.1:7890".into())]);
            }
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless tests stay on MockSource"),
        }
        assert!(rt.state.service_toast.as_ref().is_some_and(|toast| !toast.is_error && toast.title.contains("Closed")));
        assert_ne!(rt.state.selected_pid, Some(48210));
    }

    #[test]
    fn socket_menu_close_elevation_keeps_row_and_ineligible_stays_disabled() {
        let mut rt = runtime();
        match &mut rt.state.source {
            LiveSource::Mock(src) => src.fail_close_tcp(telemetry::ServiceActionOutcome::ElevationRequired),
            LiveSource::Sysinfo(_) | LiveSource::Fallback { .. } => panic!("headless tests stay on MockSource"),
        }
        let key = "socket-TCP-48210-127.0.0.1:53122-127.0.0.1:7890";
        open_filtered_socket_menu(&mut rt, "53122", key);
        click_key(&mut rt, "net-ctx-close");
        click_key(&mut rt, "socket-confirm-confirm");
        assert!(rt.state.pending_confirm.is_none());
        assert!(rt.state.sample.sockets.iter().any(|sock| sock.pid == 48210));
        assert_eq!(rt.state.service_toast.as_ref().map(|toast| toast.title.as_str()), Some("Needs elevation"));
        rt.state.dismiss_service_toast();
        rt.settle_all();
        rt.frame(1.0 / 60.0);
        assert!(rt.find("socket-confirm-confirm").is_none());
    }

    fn assert_close_disabled(query: &str, key: &str, reason: &str) {
        let mut rt = runtime();
        open_filtered_socket_menu(&mut rt, query, key);
        assert!(rt.find("net-ctx-close").is_some());
        click_key(&mut rt, "net-ctx-close");
        assert!(rt.state.pending_confirm.is_none(), "{reason}");
    }

    #[test]
    fn socket_menu_close_stays_disabled_for_listen_udp_and_ipv6() {
        assert_close_disabled("2375", "socket-TCP-2048-0.0.0.0:2375-0.0.0.0:0", "LISTEN stays view-only");
        assert_close_disabled("NetworkManager", "socket-UDP-441-0.0.0.0:68-—", "UDP stays view-only");
        assert_close_disabled("3000", "socket-TCP-7781-[::1]:3000-[::]:0", "IPv6 stays view-only");
    }

    #[test]
    fn pending_confirm_stop_restart_and_disable_use_the_captured_target() {
        use telemetry::ServiceStatus;

        let mut s = State { selected_service: Some("Spooler".into()), ..Default::default() };
        s.request_stop_selected_service();
        assert_eq!(s.pending_confirm.as_ref().map(|(kind, name)| (*kind, name.as_str())), Some((ConfirmKind::StopService, "Spooler")));
        assert_eq!(s.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::Running));
        s.selected_service = Some("Fax".into());
        s.confirm_pending();
        assert!(s.pending_confirm.is_none());
        assert_eq!(s.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::Stopped));
        assert_eq!(s.sample.service("Fax").map(|row| row.status), Some(ServiceStatus::Stopped));

        s.selected_service = Some("Spooler".into());
        s.request_restart_selected_service();
        assert_eq!(s.pending_confirm.as_ref().map(|(kind, name)| (*kind, name.as_str())), Some((ConfirmKind::RestartService, "Spooler")));
        s.cancel_pending_confirm();
        assert!(s.pending_confirm.is_none());
        assert_eq!(s.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::Stopped));

        s.selected_startup = Some("hkcu-run:OneDrive".into());
        s.request_disable_selected_startup();
        assert_eq!(
            s.pending_confirm.as_ref().map(|(kind, id)| (*kind, id.as_str())),
            Some((ConfirmKind::DisableStartup, "hkcu-run:OneDrive"))
        );
        assert_eq!(s.sample.startup("hkcu-run:OneDrive").map(|app| app.enabled), Some(true));
        s.confirm_pending();
        assert_eq!(s.sample.startup("hkcu-run:OneDrive").map(|app| app.enabled), Some(false));

        s.selected_startup = Some("startup-folder:Notion".into());
        s.request_disable_selected_startup();
        assert!(s.pending_confirm.is_none(), "enabling a writable entry stays direct");
        assert_eq!(s.sample.startup("startup-folder:Notion").map(|app| app.enabled), Some(true));

        s.selected_startup = Some("hklm-run:SecurityHealth".into());
        s.request_disable_selected_startup();
        assert!(s.pending_confirm.is_none(), "machine entries toast instead of confirming");
        assert_eq!(s.sample.startup("hklm-run:SecurityHealth").map(|app| app.enabled), Some(true));
        assert_eq!(s.service_toast.as_ref().map(|toast| toast.title.as_str()), Some("Needs elevation"));

        s.selected_service = Some("Fax".into());
        s.request_stop_selected_service();
        s.sample.services.retain(|svc| svc.name != "Fax");
        s.confirm_pending();
        assert!(s.pending_confirm.is_none());
        assert!(s.service_toast.as_ref().is_none_or(|toast| !toast.title.contains("Stopped Fax")));
    }

    #[cfg(windows)]
    #[test]
    fn startup_row_menu_disable_confirms_and_enable_is_direct() {
        let mut rt = runtime();
        rt.state.section = SECTION_STARTUP;
        rt.frame(0.0);
        secondary_click_key(&mut rt, "startup-hkcu-run:OneDrive");
        assert_eq!(rt.state.selected_startup.as_deref(), Some("hkcu-run:OneDrive"));
        assert!(rt.find("startup-ctx-toggle").is_some());
        click_key(&mut rt, "startup-ctx-toggle");
        assert!(rt.state.startup_menu.is_none());
        assert_eq!(
            rt.state.pending_confirm.as_ref().map(|(kind, id)| (*kind, id.as_str())),
            Some((ConfirmKind::DisableStartup, "hkcu-run:OneDrive"))
        );
        assert_eq!(rt.state.sample.startup("hkcu-run:OneDrive").map(|app| app.enabled), Some(true));
        press(&mut rt, Key::Escape);
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.startup("hkcu-run:OneDrive").map(|app| app.enabled), Some(true));

        secondary_click_key(&mut rt, "startup-hkcu-run:OneDrive");
        click_key(&mut rt, "startup-ctx-toggle");
        click_key(&mut rt, "startup-confirm-confirm");
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.startup("hkcu-run:OneDrive").map(|app| app.enabled), Some(false));
        clear_toast(&mut rt);

        secondary_click_key(&mut rt, "startup-startup-folder:Notion");
        click_key(&mut rt, "startup-ctx-toggle");
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.startup("startup-folder:Notion").map(|app| app.enabled), Some(true));
        clear_toast(&mut rt);

        secondary_click_key(&mut rt, "startup-hklm-run:SecurityHealth");
        click_key(&mut rt, "startup-ctx-toggle");
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.startup("hklm-run:SecurityHealth").map(|app| app.enabled), Some(true));
        assert_eq!(rt.state.service_toast.as_ref().map(|toast| toast.title.as_str()), Some("Needs elevation"));
        clear_toast(&mut rt);

        rt.state.selected_startup = Some("hkcu-run:Docker Desktop".into());
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "startup-toggle");
        assert_eq!(
            rt.state.pending_confirm.as_ref().map(|(kind, id)| (*kind, id.as_str())),
            Some((ConfirmKind::DisableStartup, "hkcu-run:Docker Desktop"))
        );
        click_key(&mut rt, "startup-confirm-cancel");
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.startup("hkcu-run:Docker Desktop").map(|app| app.enabled), Some(true));
    }

    #[cfg(windows)]
    #[test]
    fn service_row_menu_stop_confirms_start_and_start_type_stay_direct() {
        use telemetry::{ServiceStartType, ServiceStatus};

        let mut rt = runtime();
        rt.state.section = SECTION_SERVICES;
        rt.frame(0.0);
        secondary_click_key(&mut rt, "service-Spooler");
        assert_eq!(rt.state.selected_service.as_deref(), Some("Spooler"));
        assert!(rt.find("svc-ctx-stop").is_some());
        click_key(&mut rt, "svc-ctx-stop");
        assert!(rt.state.service_menu.is_none());
        assert_eq!(
            rt.state.pending_confirm.as_ref().map(|(kind, name)| (*kind, name.as_str())),
            Some((ConfirmKind::StopService, "Spooler"))
        );
        assert_eq!(rt.state.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::Running));
        press(&mut rt, Key::Escape);
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::Running));

        secondary_click_key(&mut rt, "service-Spooler");
        click_key(&mut rt, "svc-ctx-stop");
        click_key(&mut rt, "service-confirm-confirm");
        assert_eq!(rt.state.sample.service("Spooler").map(|row| row.status), Some(ServiceStatus::Stopped));

        secondary_click_key(&mut rt, "service-Fax");
        click_key(&mut rt, "svc-ctx-start");
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.service("Fax").map(|row| row.status), Some(ServiceStatus::Running));

        secondary_click_key(&mut rt, "service-Spooler");
        click_key(&mut rt, "svc-ctx-starttype");
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
        click_key(&mut rt, "svc-starttype-manual");
        assert!(rt.state.pending_confirm.is_none());
        assert_eq!(rt.state.sample.service("Spooler").map(|row| row.start_type), Some(ServiceStartType::Manual));
        clear_toast(&mut rt);

        rt.state.selected_service = Some("SysMain".into());
        rt.frame(1.0 / 60.0);
        assert!(rt.find("service-stop").is_some());
        // A later hit-test after menus and toasts missed on Windows; drive the same
        // handler the Stop button uses. `service_start_stop_enable_actions` covers the click.
        rt.state.request_stop_selected_service();
        assert_eq!(
            rt.state.pending_confirm.as_ref().map(|(kind, name)| (*kind, name.as_str())),
            Some((ConfirmKind::StopService, "SysMain"))
        );
        rt.state.cancel_pending_confirm();
        assert_eq!(rt.state.sample.service("SysMain").map(|row| row.status), Some(ServiceStatus::Running));

        rt.state.service_query.replace_text("spooler");
        rt.frame(0.0);
        secondary_click_key(&mut rt, "service-Spooler");
        assert!(rt.state.service_menu.is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.service_menu.is_none());
        assert_eq!(rt.state.service_query.text, "spooler");
        press(&mut rt, Key::Escape);
        assert!(rt.state.service_query.text.is_empty());
    }

    #[test]
    fn settings_file_round_trips_process_columns_and_legacy_without_them() {
        let path = temp_settings_path("process-columns");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let legacy = settings_file::load_user_settings(&path);
        assert_eq!(legacy.process_columns, telemetry::default_process_columns());

        let written = settings_file::UserSettings {
            process_columns: vec![SortColumn::Name, SortColumn::Cpu, SortColumn::Pid, SortColumn::Cmd],
            ..settings_file::UserSettings::default()
        };
        settings_file::save_user_settings(&path, &written).expect("save");
        assert_eq!(settings_file::load_user_settings(&path), written);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("process_columns=name,cpu,pid,cmd"));

        std::fs::write(&path, "sample_secs=1.0\npaused=false\nprocess_columns=cpu,name,pid\n").expect("write");
        let normalized = settings_file::load_user_settings(&path);
        assert_eq!(normalized.process_columns, vec![SortColumn::Name, SortColumn::Cpu, SortColumn::Pid]);

        std::fs::write(&path, "sample_secs=1.0\npaused=false\nprocess_columns=name,nope\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::write(&path, "sample_secs=1.0\npaused=false\nprocess_columns=\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::write(&path, "sample_secs=1.0\npaused=false\nprocess_columns=name,cpu,cpu\n").expect("write");
        assert_eq!(settings_file::load_user_settings(&path), settings_file::UserSettings::default());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn process_column_chooser_hides_reorders_and_falls_back_sort() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("columns-button").is_some());
        assert!(rt.find("sort-gpu").is_some());
        assert!(rt.find("sort-cpu").is_some());

        click_key(&mut rt, "columns-button");
        assert!(rt.state.columns_dialog_open);
        rt.frame(0.0);
        assert!(rt.find("column-toggle-gpu").is_some());
        assert!(rt.find("column-toggle-name").is_some());

        click_key(&mut rt, "column-toggle-gpu");
        assert!(!rt.state.process_columns.contains(&SortColumn::Gpu));
        assert!(rt.find("sort-gpu").is_none());
        assert!(rt.find("sort-cpu").is_some());

        rt.state.sort = SortColumn::Cpu;
        rt.state.sort_dir = SortDir::Desc;
        click_key(&mut rt, "column-toggle-cpu");
        assert_eq!(rt.state.sort, SortColumn::Name);
        assert_eq!(rt.state.sort_dir, SortDir::Asc);
        assert!(rt.find("sort-cpu").is_none());

        let before = rt.state.process_columns.clone();
        rt.state.set_process_column_visible(SortColumn::Name, false);
        rt.state.move_process_column(SortColumn::Name, true);
        rt.state.move_process_column(SortColumn::Cmd, false);
        assert_eq!(rt.state.process_columns, before);

        click_key(&mut rt, "columns-reset");
        assert_eq!(rt.state.process_columns, telemetry::default_process_columns());
        click_key(&mut rt, "column-down-pid");
        assert_eq!(
            rt.state.process_columns,
            vec![
                SortColumn::Name,
                SortColumn::Cpu,
                SortColumn::Pid,
                SortColumn::Ram,
                SortColumn::Gpu,
                SortColumn::Network,
                SortColumn::Disk,
                SortColumn::Cmd,
            ]
        );
        click_key(&mut rt, "column-up-pid");
        assert_eq!(rt.state.process_columns, telemetry::default_process_columns());
        rt.state.move_process_column(SortColumn::Pid, true);
        assert_eq!(rt.state.process_columns, telemetry::default_process_columns());

        rt.state.process_query.replace_text("cursor");
        press(&mut rt, Key::Text("2".into()));
        assert_eq!(rt.state.section, SECTION_PROCESSES, "a section digit does not dismiss Columns");
        press(&mut rt, Key::Escape);
        assert!(!rt.state.columns_dialog_open);
        assert_eq!(rt.state.process_query.text, "cursor");
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_query.text.is_empty());
    }

    #[test]
    fn process_columns_persist_only_when_settings_path_is_set() {
        let path = temp_settings_path("process-columns-state");
        let mut state = State::default();
        state.set_process_column_visible(SortColumn::Gpu, false);
        assert!(!path.exists(), "default state must not write a settings file");
        assert!(!state.process_columns.contains(&SortColumn::Gpu));

        state.settings_path = Some(path.clone());
        state.set_process_column_visible(SortColumn::Disk, false);
        let loaded = settings_file::load_user_settings(&path);
        assert!(!loaded.process_columns.contains(&SortColumn::Gpu));
        assert!(!loaded.process_columns.contains(&SortColumn::Disk));
        assert_eq!(loaded.process_columns.first(), Some(&SortColumn::Name));
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    fn press_mods(rt: &mut Runtime<State>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        rt.frame(1.0 / 60.0);
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
    }

    fn press_menu_key(rt: &mut Runtime<State>) {
        press_mods(rt, Key::ContextMenu, Mods::default());
    }

    fn press_shift_f10(rt: &mut Runtime<State>) {
        press_mods(rt, Key::Function(10), Mods { shift: true, ..Mods::default() });
    }

    #[test]
    fn process_menu_key_and_shift_f10_open_selected_row_menu() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.state.inspector_open = false;
        rt.frame(0.0);
        press_menu_key(&mut rt);
        assert_eq!(rt.state.process_menu.map(|(pid, _)| pid), Some(48210));
        assert!(!rt.state.inspector_open, "keyboard menu selects without opening the inspector");
        assert!(rt.find("ctx-view-details").is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_menu.is_none());

        press_shift_f10(&mut rt);
        assert_eq!(rt.state.process_menu.map(|(pid, _)| pid), Some(48210));
        assert!(rt.find("ctx-end-task").is_some());
    }

    #[test]
    fn process_menu_key_without_selection_is_a_noop() {
        let mut rt = runtime();
        rt.state.selected_pid = None;
        rt.frame(0.0);
        press_menu_key(&mut rt);
        assert!(rt.state.process_menu.is_none());
        press_shift_f10(&mut rt);
        assert!(rt.state.process_menu.is_none());
    }

    #[test]
    fn process_menu_key_escape_keeps_filter() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.state.process_query.replace_text("cursor");
        rt.frame(0.0);
        press_menu_key(&mut rt);
        assert!(rt.state.process_menu.is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_menu.is_none());
        assert_eq!(rt.state.process_query.text, "cursor");
        press(&mut rt, Key::Escape);
        assert!(rt.state.process_query.text.is_empty());
    }

    #[test]
    fn process_menu_key_is_swallowed_while_end_task_confirm_is_open() {
        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        press(&mut rt, Key::Delete);
        assert!(rt.state.end_task_confirm);
        press_menu_key(&mut rt);
        assert!(rt.state.end_task_confirm);
        assert!(rt.state.process_menu.is_none());
    }

    #[test]
    fn socket_menu_key_opens_selected_socket_menu() {
        let mut rt = runtime();
        rt.state.section = SECTION_NETWORK;
        rt.state.selected_pid = Some(48210);
        rt.state.inspector_open = false;
        rt.frame(0.0);
        press_menu_key(&mut rt);
        assert_eq!(rt.state.section, SECTION_NETWORK);
        assert!(rt.state.socket_menu.is_some());
        assert!(!rt.state.inspector_open);
        assert!(rt.find("net-ctx-copy-local").is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.socket_menu.is_none());
        press_shift_f10(&mut rt);
        assert!(rt.state.socket_menu.is_some());
    }

    #[test]
    fn startup_and_service_menu_keys_open_selected_row_menus() {
        let mut rt = runtime();
        rt.state.section = SECTION_STARTUP;
        rt.state.selected_startup = Some("hkcu-run:OneDrive".into());
        rt.frame(0.0);
        press_menu_key(&mut rt);
        assert_eq!(rt.state.startup_menu.as_ref().map(|(id, _)| id.as_str()), Some("hkcu-run:OneDrive"));
        assert!(rt.find("startup-ctx-toggle").is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.state.startup_menu.is_none());

        rt.state.section = SECTION_SERVICES;
        rt.state.selected_service = Some("Spooler".into());
        rt.frame(0.0);
        press_shift_f10(&mut rt);
        assert_eq!(rt.state.service_menu.as_ref().map(|(name, _)| name.as_str()), Some("Spooler"));
        assert!(rt.find("svc-ctx-stop").is_some());
    }

    #[test]
    fn settings_file_round_trips_ui_state_and_legacy_without_it() {
        let path = temp_settings_path("ui-state");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let legacy = settings_file::load_user_settings(&path);
        assert_eq!(legacy.last_section, SECTION_PROCESSES);
        assert_eq!(legacy.process_sort, SortColumn::Cpu);
        assert_eq!(legacy.process_sort_dir, SortDir::Desc);
        assert!(legacy.process_query.is_empty());
        assert_eq!(legacy.process_view, ProcessView::List);
        assert!(legacy.inspector_open);

        let written = settings_file::UserSettings {
            last_section: SECTION_NETWORK,
            process_sort: SortColumn::Name,
            process_sort_dir: SortDir::Asc,
            process_query: "cursor".into(),
            process_view: ProcessView::Tree,
            inspector_open: false,
            ..settings_file::UserSettings::default()
        };
        settings_file::save_user_settings(&path, &written).expect("save");
        assert_eq!(settings_file::load_user_settings(&path), written);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("last_section=network"));
        assert!(text.contains("process_sort=name"));
        assert!(text.contains("process_sort_dir=asc"));
        assert!(text.contains("process_query=cursor"));
        assert!(text.contains("process_view=tree"));
        assert!(text.contains("inspector_open=false"));

        std::fs::write(
            &path,
            "sample_secs=1.0\npaused=false\nlast_section=nope\nprocess_sort=nope\nprocess_sort_dir=sideways\nprocess_view=spiral\ninspector_open=maybe\n",
        )
        .expect("write");
        let fallback = settings_file::load_user_settings(&path);
        assert_eq!(fallback.last_section, SECTION_PROCESSES);
        assert_eq!(fallback.process_sort, SortColumn::Cpu);
        assert_eq!(fallback.process_sort_dir, SortDir::Desc);
        assert_eq!(fallback.process_view, ProcessView::List);
        assert!(fallback.inspector_open);
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn persisted_ui_state_restores_and_stale_windows_section_falls_back() {
        let mut state = State::default();
        let loaded = settings_file::UserSettings {
            last_section: SECTION_STARTUP,
            process_sort: SortColumn::Ram,
            process_sort_dir: SortDir::Asc,
            process_query: "chrome".into(),
            process_view: ProcessView::Grouped,
            inspector_open: false,
            ..settings_file::UserSettings::default()
        };
        state.apply_persisted_ui(&loaded);
        assert_eq!(state.sort, SortColumn::Ram);
        assert_eq!(state.sort_dir, SortDir::Asc);
        assert_eq!(state.process_query.text, "chrome");
        assert_eq!(state.process_view, ProcessView::Grouped);
        assert!(!state.inspector_open);
        if cfg!(windows) {
            assert_eq!(state.section, SECTION_STARTUP);
        } else {
            assert_eq!(state.section, SECTION_SETTINGS, "a stale Windows-only section falls back to Settings");
        }

        state.selected_pid = None;
        state.apply_persisted_ui(&settings_file::UserSettings { inspector_open: true, last_section: SECTION_PROCESSES, ..loaded });
        assert!(!state.inspector_open, "inspector restores closed when Processes has no selection");
    }

    #[test]
    fn ui_state_persists_only_when_settings_path_is_set() {
        let path = temp_settings_path("ui-state-path");
        let mut state = State::default();
        state.set_section(SECTION_NETWORK);
        state.set_sort(SortColumn::Name);
        state.set_process_view(ProcessView::Tree);
        state.set_inspector_open(false);
        state.process_query.replace_text("cursor");
        assert!(!path.exists(), "headless default must not write a settings file");

        state.settings_path = Some(path.clone());
        state.set_section(SECTION_PERFORMANCE);
        let loaded = settings_file::load_user_settings(&path);
        assert_eq!(loaded.last_section, SECTION_PERFORMANCE);
        assert_eq!(loaded.process_sort, SortColumn::Name);
        assert_eq!(loaded.process_view, ProcessView::Tree);
        assert!(!loaded.inspector_open);
        assert_eq!(loaded.process_query, "cursor");
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    fn sample_placement() -> WindowPlacement {
        WindowPlacement {
            position: (40, 60),
            content_position: (48, 90),
            content_size: (1400, 900),
            scale: 1.25,
            maximized: true,
            minimized: true,
            full_screen: false,
            restore: Some(((10, 20), (1280, 800))),
            display: Some(((0, 0), (1920, 1080))),
            work_area: Some(((0, 0), (1920, 1040))),
        }
    }

    #[test]
    fn settings_file_round_trips_window_placement_and_legacy_without_it() {
        let path = temp_settings_path("window-placement");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=1.0\npaused=false\n").expect("write");
        let legacy = settings_file::load_user_settings(&path);
        assert!(legacy.window_placement.is_none());
        assert_eq!(legacy.sample_secs, 1.0);

        let written = settings_file::UserSettings { window_placement: Some(sample_placement()), ..settings_file::UserSettings::default() };
        settings_file::save_user_settings(&path, &written).expect("save");
        let loaded = settings_file::load_user_settings(&path);
        let placement = loaded.window_placement.expect("placement");
        assert_eq!(placement.position, (40, 60));
        assert_eq!(placement.content_size, (1400, 900));
        assert!((placement.scale - 1.25).abs() < 0.001);
        assert!(placement.maximized);
        assert!(!placement.minimized);
        assert_eq!(placement.restore, Some(((10, 20), (1280, 800))));
        assert!(placement.display.is_none());
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("window_x=40"));
        assert!(text.contains("window_restore=10,20,1280,800"));
        assert!(!text.contains("window_minimized"));
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn malformed_window_keys_keep_the_rest_of_the_settings_file() {
        let path = temp_settings_path("window-malformed");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "sample_secs=2.0\npaused=true\nwindow_x=10\nwindow_w=0\n").expect("write");
        let partial = settings_file::load_user_settings(&path);
        assert_eq!(partial.sample_secs, 2.0);
        assert!(partial.paused);
        assert!(partial.window_placement.is_none());

        std::fs::write(
            &path,
            "sample_secs=0.5\npaused=false\nwindow_x=10\nwindow_x=20\nwindow_y=1\nwindow_w=800\nwindow_h=600\nwindow_scale=1.0\n",
        )
        .expect("write");
        let duplicate = settings_file::load_user_settings(&path);
        assert_eq!(duplicate.sample_secs, 0.5);
        assert!(duplicate.window_placement.is_none());

        std::fs::write(&path, "sample_secs=1.0\npaused=false\nwindow_x=10\nwindow_y=20\nwindow_w=800\nwindow_h=600\nwindow_scale=nope\n")
            .expect("write");
        let bad_scale = settings_file::load_user_settings(&path);
        assert_eq!(bad_scale.sample_secs, 1.0);
        assert!(bad_scale.window_placement.is_none());
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn window_placement_persists_only_when_settings_path_is_set() {
        let path = temp_settings_path("window-placement-state");
        let mut state = State::default();
        assert!(state.window_placement.is_none());
        let mut tx = Tx::default();
        assert!(!on_window_placement(&mut state, sample_placement(), &mut tx));
        assert_eq!(state.window_placement, Some(sample_placement()));
        assert!(!path.exists(), "headless default must not write a settings file");

        state.settings_path = Some(path.clone());
        let moved = WindowPlacement { position: (80, 90), ..sample_placement() };
        assert!(!on_window_placement(&mut state, moved, &mut tx));
        let loaded = settings_file::load_user_settings(&path);
        let saved = loaded.window_placement.expect("placement");
        assert_eq!(saved.position, (80, 90));
        assert_eq!(saved.content_size, (1400, 900));
        assert!(saved.maximized);
        assert_eq!(saved.restore, Some(((10, 20), (1280, 800))));

        let zero = WindowPlacement { content_size: (0, 0), ..moved };
        assert!(!on_window_placement(&mut state, zero, &mut tx));
        assert_eq!(state.window_placement, Some(moved), "a zero-size minimized sample must not replace the last usable placement");
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }
}
