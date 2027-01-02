//! Desktop user settings: sample interval, pause, always-on-top, tray icon, taskbar monitor, session history, appearance, panel widths, table column widths, Processes columns, hotkeys, last-used UI state, and window placement.
//!
//! Headless `State::default()` never calls this. A missing or malformed file
//! keeps the defaults (`1.0` seconds, not paused, not always on top, tray off,
//! taskbar monitor on, session history off, Dark / Ember / Default / bundled
//! mono, 200px sidebar / 280px detail panels, the default Processes column
//! order, default table column widths, default hotkeys, Processes section, CPU
//! descending, empty filter, List view, inspector open, no saved window
//! placement) and is not created until a setting changes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rune::WindowPlacement;
use telemetry::{ProcessView, SortColumn, SortDir, default_process_columns, normalize_process_columns};

use crate::appearance::{AccentPreset, AppearanceMode, FontSize, MonoFont};
use crate::keymap::{Chord, HotkeyAction, Keymap};
use crate::{SECTION_COUNT, SECTION_PROCESSES};

/// One resizable shell panel. File ids match `panel.<id>` keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelId {
    Sidebar,
    Inspector,
    PerfHardware,
    GpuDetails,
    NetSummary,
    StartupDetail,
    ServicesDetail,
}

impl PanelId {
    pub const ALL: [Self; 7] =
        [Self::Sidebar, Self::Inspector, Self::PerfHardware, Self::GpuDetails, Self::NetSummary, Self::StartupDetail, Self::ServicesDetail];

    pub const fn file_id(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::Inspector => "inspector",
            Self::PerfHardware => "perf_hardware",
            Self::GpuDetails => "gpu_details",
            Self::NetSummary => "net_summary",
            Self::StartupDetail => "startup_detail",
            Self::ServicesDetail => "services_detail",
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|panel| panel.file_id() == id)
    }

    pub const fn splitter_key(self) -> &'static str {
        match self {
            Self::Sidebar => "splitter-sidebar",
            Self::Inspector => "splitter-inspector",
            Self::PerfHardware => "splitter-perf-hardware",
            Self::GpuDetails => "splitter-gpu-details",
            Self::NetSummary => "splitter-net-summary",
            Self::StartupDetail => "splitter-startup-detail",
            Self::ServicesDetail => "splitter-services-detail",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Sidebar => "Sidebar",
            Self::Inspector => "Inspector",
            Self::PerfHardware => "Hardware panel",
            Self::GpuDetails => "GPU details",
            Self::NetSummary => "Network summary",
            Self::StartupDetail => "Startup details",
            Self::ServicesDetail => "Service details",
        }
    }

    pub const fn default_width(self) -> f32 {
        match self {
            Self::Sidebar => 200.0,
            _ => 280.0,
        }
    }

    pub const fn min_width(self) -> f32 {
        match self {
            Self::Sidebar => 140.0,
            _ => 220.0,
        }
    }

    pub const fn max_width(self) -> f32 {
        match self {
            Self::Sidebar => 320.0,
            _ => 480.0,
        }
    }

    /// Sidebar sits on the leading edge, so dragging right widens it. Detail panels sit trailing.
    pub const fn leading(self) -> bool {
        matches!(self, Self::Sidebar)
    }
}

/// Finite pixels clamp into the panel range. Non-finite values keep the default.
pub fn clamp_panel_width(id: PanelId, px: f32) -> f32 {
    if px.is_finite() { px.clamp(id.min_width(), id.max_width()) } else { id.default_width() }
}

/// Persisted widths for the sidebar and the six right-hand detail panels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelWidths {
    pub sidebar: f32,
    pub inspector: f32,
    pub perf_hardware: f32,
    pub gpu_details: f32,
    pub net_summary: f32,
    pub startup_detail: f32,
    pub services_detail: f32,
}

impl Default for PanelWidths {
    fn default() -> Self {
        Self {
            sidebar: PanelId::Sidebar.default_width(),
            inspector: PanelId::Inspector.default_width(),
            perf_hardware: PanelId::PerfHardware.default_width(),
            gpu_details: PanelId::GpuDetails.default_width(),
            net_summary: PanelId::NetSummary.default_width(),
            startup_detail: PanelId::StartupDetail.default_width(),
            services_detail: PanelId::ServicesDetail.default_width(),
        }
    }
}

impl PanelWidths {
    pub fn get(self, id: PanelId) -> f32 {
        match id {
            PanelId::Sidebar => self.sidebar,
            PanelId::Inspector => self.inspector,
            PanelId::PerfHardware => self.perf_hardware,
            PanelId::GpuDetails => self.gpu_details,
            PanelId::NetSummary => self.net_summary,
            PanelId::StartupDetail => self.startup_detail,
            PanelId::ServicesDetail => self.services_detail,
        }
    }

    pub fn set(&mut self, id: PanelId, px: f32) {
        let width = clamp_panel_width(id, px);
        match id {
            PanelId::Sidebar => self.sidebar = width,
            PanelId::Inspector => self.inspector = width,
            PanelId::PerfHardware => self.perf_hardware = width,
            PanelId::GpuDetails => self.gpu_details = width,
            PanelId::NetSummary => self.net_summary = width,
            PanelId::StartupDetail => self.startup_detail = width,
            PanelId::ServicesDetail => self.services_detail = width,
        }
    }

    pub fn clamped(mut self) -> Self {
        for id in PanelId::ALL {
            self.set(id, self.get(id));
        }
        self
    }
}

/// One resizable table column. Command / State / Command flex columns are omitted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnSpec {
    pub id: &'static str,
    pub default: f32,
    pub min: f32,
    pub max: f32,
}

pub const PROCESS_COLUMNS: [ColumnSpec; 7] = [
    ColumnSpec { id: "name", default: 176.0, min: 120.0, max: 480.0 },
    ColumnSpec { id: "pid", default: 72.0, min: 48.0, max: 160.0 },
    ColumnSpec { id: "cpu", default: 64.0, min: 48.0, max: 160.0 },
    ColumnSpec { id: "ram", default: 80.0, min: 56.0, max: 200.0 },
    ColumnSpec { id: "gpu", default: 64.0, min: 48.0, max: 160.0 },
    ColumnSpec { id: "network", default: 88.0, min: 64.0, max: 240.0 },
    ColumnSpec { id: "disk", default: 88.0, min: 64.0, max: 240.0 },
];

pub const SOCKET_COLUMNS: [ColumnSpec; 5] = [
    ColumnSpec { id: "process", default: 120.0, min: 72.0, max: 320.0 },
    ColumnSpec { id: "pid", default: 64.0, min: 48.0, max: 160.0 },
    ColumnSpec { id: "protocol", default: 48.0, min: 40.0, max: 120.0 },
    ColumnSpec { id: "local", default: 170.0, min: 96.0, max: 360.0 },
    ColumnSpec { id: "remote", default: 170.0, min: 96.0, max: 360.0 },
];

pub const STARTUP_COLUMNS: [ColumnSpec; 5] = [
    ColumnSpec { id: "name", default: 160.0, min: 96.0, max: 360.0 },
    ColumnSpec { id: "state", default: 72.0, min: 48.0, max: 160.0 },
    ColumnSpec { id: "impact", default: 80.0, min: 56.0, max: 180.0 },
    ColumnSpec { id: "provenance", default: 110.0, min: 72.0, max: 240.0 },
    ColumnSpec { id: "location", default: 140.0, min: 80.0, max: 320.0 },
];

pub const SERVICE_COLUMNS: [ColumnSpec; 5] = [
    ColumnSpec { id: "display", default: 180.0, min: 96.0, max: 400.0 },
    ColumnSpec { id: "name", default: 120.0, min: 72.0, max: 280.0 },
    ColumnSpec { id: "status", default: 88.0, min: 56.0, max: 180.0 },
    ColumnSpec { id: "startup", default: 96.0, min: 64.0, max: 200.0 },
    ColumnSpec { id: "pid", default: 72.0, min: 48.0, max: 160.0 },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnTable {
    Processes,
    Sockets,
    Startup,
    Services,
}

impl ColumnTable {
    pub const fn file_id(self) -> &'static str {
        match self {
            Self::Processes => "processes",
            Self::Sockets => "sockets",
            Self::Startup => "startup",
            Self::Services => "services",
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        match id {
            "processes" => Some(Self::Processes),
            "sockets" => Some(Self::Sockets),
            "startup" => Some(Self::Startup),
            "services" => Some(Self::Services),
            _ => None,
        }
    }

    pub fn specs(self) -> &'static [ColumnSpec] {
        match self {
            Self::Processes => &PROCESS_COLUMNS,
            Self::Sockets => &SOCKET_COLUMNS,
            Self::Startup => &STARTUP_COLUMNS,
            Self::Services => &SERVICE_COLUMNS,
        }
    }

    pub fn spec(self, id: &str) -> Option<ColumnSpec> {
        self.specs().iter().copied().find(|spec| spec.id == id)
    }
}

fn clamp_column(spec: ColumnSpec, px: f32) -> f32 {
    if !px.is_finite() { spec.default } else { px.clamp(spec.min, spec.max) }
}

/// Persisted widths for the four tables. Hidden Processes columns keep their stored width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnWidths {
    pub processes: [f32; 7],
    pub sockets: [f32; 5],
    pub startup: [f32; 5],
    pub services: [f32; 5],
}

impl Default for ColumnWidths {
    fn default() -> Self {
        Self {
            processes: PROCESS_COLUMNS.map(|spec| spec.default),
            sockets: SOCKET_COLUMNS.map(|spec| spec.default),
            startup: STARTUP_COLUMNS.map(|spec| spec.default),
            services: SERVICE_COLUMNS.map(|spec| spec.default),
        }
    }
}

impl ColumnWidths {
    fn slot_mut(&mut self, table: ColumnTable, id: &str) -> Option<&mut f32> {
        let index = table.specs().iter().position(|spec| spec.id == id)?;
        Some(match table {
            ColumnTable::Processes => &mut self.processes[index],
            ColumnTable::Sockets => &mut self.sockets[index],
            ColumnTable::Startup => &mut self.startup[index],
            ColumnTable::Services => &mut self.services[index],
        })
    }

    fn slot(self, table: ColumnTable, id: &str) -> Option<f32> {
        let index = table.specs().iter().position(|spec| spec.id == id)?;
        Some(match table {
            ColumnTable::Processes => self.processes[index],
            ColumnTable::Sockets => self.sockets[index],
            ColumnTable::Startup => self.startup[index],
            ColumnTable::Services => self.services[index],
        })
    }

    pub fn get(self, table: ColumnTable, id: &str) -> f32 {
        let spec = table.spec(id);
        match (self.slot(table, id), spec) {
            (Some(width), Some(spec)) => clamp_column(spec, width),
            (_, Some(spec)) => spec.default,
            _ => 0.0,
        }
    }

    pub fn set(&mut self, table: ColumnTable, id: &str, px: f32) {
        let Some(spec) = table.spec(id) else {
            return;
        };
        if let Some(slot) = self.slot_mut(table, id) {
            *slot = clamp_column(spec, px);
        }
    }

    pub fn reset_table(&mut self, table: ColumnTable) {
        for spec in table.specs() {
            self.set(table, spec.id, spec.default);
        }
    }

    pub fn clamped(mut self) -> Self {
        for table in [ColumnTable::Processes, ColumnTable::Sockets, ColumnTable::Startup, ColumnTable::Services] {
            for spec in table.specs() {
                let width = self.get(table, spec.id);
                self.set(table, spec.id, width);
            }
        }
        self
    }

    /// Bit patterns so `virtual_rows_version` remounts rows during a live drag.
    pub fn process_bits(self) -> [u32; 7] {
        self.processes.map(f32::to_bits)
    }

    pub fn socket_bits(self) -> [u32; 5] {
        self.sockets.map(f32::to_bits)
    }
}

pub fn process_column_id(col: SortColumn) -> Option<&'static str> {
    Some(match col {
        SortColumn::Name => "name",
        SortColumn::Pid => "pid",
        SortColumn::Cpu => "cpu",
        SortColumn::Ram => "ram",
        SortColumn::Gpu => "gpu",
        SortColumn::Network => "network",
        SortColumn::Disk => "disk",
        SortColumn::Cmd => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct UserSettings {
    pub sample_secs: f64,
    pub paused: bool,
    pub always_on_top: bool,
    /// Opt-in system tray icon. Default off.
    pub tray_icon: bool,
    /// Taskbar Busy bar and badge. Default on.
    pub taskbar_monitor: bool,
    pub session_history: bool,
    pub appearance: AppearanceMode,
    pub accent: AccentPreset,
    pub font_size: FontSize,
    pub mono_font: MonoFont,
    pub panel_widths: PanelWidths,
    /// Processes / Sockets / Startup / Services column widths.
    pub column_widths: ColumnWidths,
    /// Visible Processes columns in display order. Process is always first.
    pub process_columns: Vec<SortColumn>,
    pub keymap: Keymap,
    /// Last sidebar section id. Default Processes.
    pub last_section: usize,
    /// Processes table sort column. Default CPU.
    pub process_sort: SortColumn,
    /// Processes table sort direction. Default descending.
    pub process_sort_dir: SortDir,
    /// Processes filter text. Default empty.
    pub process_query: String,
    /// Processes List / Tree / Groups. Default List.
    pub process_view: ProcessView,
    /// Whether the Processes inspector is open. Default true.
    pub inspector_open: bool,
    /// Last desktop window placement. `None` until the window reports one.
    pub window_placement: Option<WindowPlacement>,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            sample_secs: 1.0,
            paused: false,
            always_on_top: false,
            tray_icon: false,
            taskbar_monitor: true,
            session_history: false,
            appearance: AppearanceMode::default(),
            accent: AccentPreset::default(),
            font_size: FontSize::default(),
            mono_font: MonoFont::default(),
            panel_widths: PanelWidths::default(),
            column_widths: ColumnWidths::default(),
            process_columns: default_process_columns(),
            keymap: Keymap::default(),
            last_section: SECTION_PROCESSES,
            process_sort: SortColumn::Cpu,
            process_sort_dir: SortDir::Desc,
            process_query: String::new(),
            process_view: ProcessView::List,
            inspector_open: true,
            window_placement: None,
        }
    }
}

/// Stable settings-file token for a sidebar section id.
pub fn section_file_id(section: usize) -> &'static str {
    match section {
        0 => "processes",
        1 => "performance",
        2 => "gpu",
        3 => "network",
        4 => "startup",
        5 => "services",
        6 => "settings",
        _ => "processes",
    }
}

/// Parse a sidebar section token. Unknown tokens return `None`.
pub fn section_from_file_id(id: &str) -> Option<usize> {
    match id {
        "processes" => Some(0),
        "performance" => Some(1),
        "gpu" => Some(2),
        "network" => Some(3),
        "startup" => Some(4),
        "services" => Some(5),
        "settings" => Some(6),
        _ => None,
    }
}

fn sort_dir_file_id(dir: SortDir) -> &'static str {
    match dir {
        SortDir::Asc => "asc",
        SortDir::Desc => "desc",
    }
}

fn sort_dir_from_file_id(id: &str) -> Option<SortDir> {
    match id {
        "asc" => Some(SortDir::Asc),
        "desc" => Some(SortDir::Desc),
        _ => None,
    }
}

fn process_view_file_id(view: ProcessView) -> &'static str {
    match view {
        ProcessView::List => "list",
        ProcessView::Tree => "tree",
        ProcessView::Grouped => "grouped",
    }
}

fn process_view_from_file_id(id: &str) -> Option<ProcessView> {
    match id {
        "list" => Some(ProcessView::List),
        "tree" => Some(ProcessView::Tree),
        "grouped" | "groups" => Some(ProcessView::Grouped),
        _ => None,
    }
}

fn sanitize_process_query(query: &str) -> String {
    query.chars().filter(|ch| *ch != '\n' && *ch != '\r').collect()
}

/// A placement Rune can reopen: positive content size and a finite positive scale.
pub fn placement_is_usable(placement: &WindowPlacement) -> bool {
    placement.content_size.0 > 0 && placement.content_size.1 > 0 && placement.scale.is_finite() && placement.scale > 0.0
}

/// Canonical form written to and read from `settings.txt`. Drops fields Rune
/// rederives on reopen (`content_position`, display, work area, minimized).
fn canonical_placement(placement: WindowPlacement) -> Option<WindowPlacement> {
    if !placement_is_usable(&placement) {
        return None;
    }
    let restore = placement.restore.filter(|(_, (w, h))| *w > 0 && *h > 0);
    Some(WindowPlacement {
        position: placement.position,
        content_position: placement.position,
        content_size: placement.content_size,
        scale: placement.scale,
        maximized: placement.maximized,
        minimized: false,
        full_screen: placement.full_screen,
        restore,
        display: None,
        work_area: None,
    })
}

fn parse_restore(value: &str) -> Option<((i32, i32), (u32, u32))> {
    let mut parts = value.split(',');
    let x = parts.next()?.trim().parse::<i32>().ok()?;
    let y = parts.next()?.trim().parse::<i32>().ok()?;
    let w = parts.next()?.trim().parse::<u32>().ok()?;
    let h = parts.next()?.trim().parse::<u32>().ok()?;
    if parts.next().is_some() || w == 0 || h == 0 {
        return None;
    }
    Some(((x, y), (w, h)))
}

fn parse_bool_token(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// `%APPDATA%\Rektor\settings.txt` on Windows, else the XDG config dir.
pub fn user_settings_path() -> PathBuf {
    if cfg!(windows)
        && let Some(appdata) = std::env::var_os("APPDATA")
    {
        return PathBuf::from(appdata).join("Rektor").join("settings.txt");
    }
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|home| PathBuf::from(home).join(".config")));
    match config_home {
        Some(dir) => dir.join("rektor").join("settings.txt"),
        None => PathBuf::from("rektor-settings.txt"),
    }
}

/// Sibling of [`user_settings_path`]: `session-history.txt` in the same directory.
pub fn user_session_history_path() -> PathBuf {
    user_settings_path().with_file_name("session-history.txt")
}

/// `Some` only for the Settings chips `0.5`, `1.0`, and `2.0`.
pub fn canonical_sample_secs(secs: f64) -> Option<f64> {
    const CHOICES: [f64; 3] = [0.5, 1.0, 2.0];
    CHOICES.into_iter().find(|choice| (secs - choice).abs() < 0.01)
}

pub fn format_user_settings(settings: &UserSettings) -> String {
    let secs = match canonical_sample_secs(settings.sample_secs) {
        Some(secs) if (secs - 0.5).abs() < 0.01 => "0.5",
        Some(secs) if (secs - 2.0).abs() < 0.01 => "2.0",
        _ => "1.0",
    };
    let paused = if settings.paused { "true" } else { "false" };
    let always_on_top = if settings.always_on_top { "true" } else { "false" };
    let tray_icon = if settings.tray_icon { "true" } else { "false" };
    let taskbar_monitor = if settings.taskbar_monitor { "true" } else { "false" };
    let session_history = if settings.session_history { "true" } else { "false" };
    let mut out = format!(
        "sample_secs={secs}\npaused={paused}\nalways_on_top={always_on_top}\ntray_icon={tray_icon}\ntaskbar_monitor={taskbar_monitor}\nsession_history={session_history}\nappearance={}\naccent={}\nfont_size={}\nmono_font={}\n",
        settings.appearance.file_id(),
        settings.accent.file_id(),
        settings.font_size.file_id(),
        settings.mono_font.file_id(),
    );
    for id in PanelId::ALL {
        out.push_str("panel.");
        out.push_str(id.file_id());
        out.push('=');
        out.push_str(&format!("{:.0}", clamp_panel_width(id, settings.panel_widths.get(id))));
        out.push('\n');
    }
    for table in [ColumnTable::Processes, ColumnTable::Sockets, ColumnTable::Startup, ColumnTable::Services] {
        for spec in table.specs() {
            out.push_str("column_width.");
            out.push_str(table.file_id());
            out.push('.');
            out.push_str(spec.id);
            out.push('=');
            out.push_str(&format!("{:.0}", settings.column_widths.get(table, spec.id)));
            out.push('\n');
        }
    }
    out.push_str("process_columns=");
    let columns = normalize_process_columns(settings.process_columns.clone());
    for (index, col) in columns.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(col.file_id());
    }
    out.push('\n');
    for (action, chord) in settings.keymap.overrides() {
        out.push_str("hotkey.");
        out.push_str(&action.file_id());
        out.push('=');
        out.push_str(&chord.to_file());
        out.push('\n');
    }
    let last_section = if settings.last_section < SECTION_COUNT { settings.last_section } else { SECTION_PROCESSES };
    out.push_str("last_section=");
    out.push_str(section_file_id(last_section));
    out.push('\n');
    out.push_str("process_sort=");
    out.push_str(settings.process_sort.file_id());
    out.push('\n');
    out.push_str("process_sort_dir=");
    out.push_str(sort_dir_file_id(settings.process_sort_dir));
    out.push('\n');
    out.push_str("process_query=");
    out.push_str(&sanitize_process_query(&settings.process_query));
    out.push('\n');
    out.push_str("process_view=");
    out.push_str(process_view_file_id(settings.process_view));
    out.push('\n');
    out.push_str("inspector_open=");
    out.push_str(if settings.inspector_open { "true" } else { "false" });
    out.push('\n');
    if let Some(placement) = settings.window_placement.and_then(canonical_placement) {
        out.push_str(&format!(
            "window_x={}\nwindow_y={}\nwindow_w={}\nwindow_h={}\nwindow_scale={:.3}\nwindow_maximized={}\nwindow_full_screen={}\n",
            placement.position.0,
            placement.position.1,
            placement.content_size.0,
            placement.content_size.1,
            placement.scale,
            if placement.maximized { "true" } else { "false" },
            if placement.full_screen { "true" } else { "false" },
        ));
        if let Some(((x, y), (w, h))) = placement.restore {
            out.push_str(&format!("window_restore={x},{y},{w},{h}\n"));
        }
    }
    out
}

/// `None` when a required key is missing, duplicated, unknown, or has a value outside the chip set.
/// `always_on_top` is optional so pre-v0.1.4 files still load (`false`).
/// `tray_icon` is optional so older files keep the default (`false`).
/// `taskbar_monitor` is optional so older files keep the default (`true`).
/// `session_history` is optional so older files keep the default (`false`).
/// Appearance keys are optional so older files keep Dark / Ember / Default / bundled mono.
/// `panel.*` keys are optional; missing widths keep 200px sidebar and 280px detail panels.
/// Out-of-range widths clamp. Duplicate or unreadable panel keys reject the file.
/// `column_width.<table>.<col>` keys are optional; missing widths keep the table defaults.
/// Out-of-range column widths clamp. Duplicate or unreadable column keys reject the file.
/// `process_columns` is optional so older files keep today's Process…Command order.
/// An unknown, empty, or duplicate column token rejects the file.
/// `hotkey.*` keys are optional; missing binds keep [`Keymap::default`].
/// `last_section`, `process_sort`, `process_sort_dir`, `process_query`, `process_view`,
/// and `inspector_open` are optional so older files keep Processes / CPU descending /
/// empty filter / List / inspector open. Unknown or malformed values keep that default.
/// `window_*` keys are optional; a missing, partial, duplicated, or malformed group
/// keeps no saved placement and never rejects the rest of the file.
pub fn parse_user_settings(text: &str) -> Option<UserSettings> {
    let mut sample_secs = None;
    let mut paused = None;
    let mut always_on_top = None;
    let mut tray_icon = None;
    let mut taskbar_monitor = None;
    let mut session_history = None;
    let mut appearance = None;
    let mut accent = None;
    let mut font_size = None;
    let mut mono_font = None;
    let mut panel_widths = PanelWidths::default();
    let mut seen_panels: Vec<PanelId> = Vec::new();
    let mut column_widths = ColumnWidths::default();
    let mut seen_columns: Vec<(ColumnTable, &'static str)> = Vec::new();
    let mut process_columns = None;
    let mut keymap = Keymap::default();
    let mut seen_hotkeys: Vec<HotkeyAction> = Vec::new();
    let mut last_section = None;
    let mut process_sort = None;
    let mut process_sort_dir = None;
    let mut process_query = None;
    let mut process_view = None;
    let mut inspector_open = None;
    let mut window_x = None;
    let mut window_y = None;
    let mut window_w = None;
    let mut window_h = None;
    let mut window_scale = None;
    let mut window_maximized = None;
    let mut window_full_screen = None;
    let mut window_restore = None;
    let mut window_invalid = false;
    let mut saw_window_key = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=')?;
        let value = value.trim();
        match key.trim() {
            "sample_secs" if sample_secs.is_none() => {
                let parsed = value.parse::<f64>().ok()?;
                sample_secs = Some(canonical_sample_secs(parsed)?);
            }
            "paused" if paused.is_none() => {
                paused = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "always_on_top" if always_on_top.is_none() => {
                always_on_top = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "tray_icon" if tray_icon.is_none() => {
                tray_icon = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "taskbar_monitor" if taskbar_monitor.is_none() => {
                taskbar_monitor = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "session_history" if session_history.is_none() => {
                session_history = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return None,
                };
            }
            "appearance" if appearance.is_none() => {
                appearance = Some(AppearanceMode::from_file_id(value)?);
            }
            "accent" if accent.is_none() => {
                accent = Some(AccentPreset::from_file_id(value)?);
            }
            "font_size" if font_size.is_none() => {
                font_size = Some(FontSize::from_file_id(value)?);
            }
            "mono_font" if mono_font.is_none() => {
                mono_font = Some(MonoFont::from_file_id(value)?);
            }
            other if other.starts_with("panel.") => {
                let id = PanelId::from_file_id(other.strip_prefix("panel.")?)?;
                if seen_panels.contains(&id) {
                    return None;
                }
                let parsed = value.parse::<f32>().ok()?;
                panel_widths.set(id, parsed);
                seen_panels.push(id);
            }
            other if other.starts_with("column_width.") => {
                let rest = other.strip_prefix("column_width.")?;
                let (table_id, col_id) = rest.split_once('.')?;
                let table = ColumnTable::from_file_id(table_id)?;
                let spec = table.spec(col_id)?;
                if seen_columns.iter().any(|(seen_table, seen_col)| *seen_table == table && *seen_col == spec.id) {
                    return None;
                }
                let parsed = value.parse::<f32>().ok()?;
                column_widths.set(table, spec.id, parsed);
                seen_columns.push((table, spec.id));
            }
            "process_columns" if process_columns.is_none() => {
                process_columns = Some(parse_process_columns(value)?);
            }
            other if other.starts_with("hotkey.") => {
                let action = HotkeyAction::from_file_id(other.strip_prefix("hotkey.")?)?;
                if seen_hotkeys.contains(&action) {
                    return None;
                }
                let chord = Chord::parse(value)?;
                keymap.apply_file_binding(action, chord);
                seen_hotkeys.push(action);
            }
            "last_section" if last_section.is_none() => {
                last_section = Some(section_from_file_id(value).filter(|id| *id < SECTION_COUNT).unwrap_or(SECTION_PROCESSES));
            }
            "process_sort" if process_sort.is_none() => {
                process_sort = Some(SortColumn::from_file_id(value).unwrap_or(SortColumn::Cpu));
            }
            "process_sort_dir" if process_sort_dir.is_none() => {
                process_sort_dir = Some(sort_dir_from_file_id(value).unwrap_or(SortDir::Desc));
            }
            "process_query" if process_query.is_none() => {
                process_query = Some(sanitize_process_query(value));
            }
            "process_view" if process_view.is_none() => {
                process_view = Some(process_view_from_file_id(value).unwrap_or(ProcessView::List));
            }
            "inspector_open" if inspector_open.is_none() => {
                inspector_open = Some(match value {
                    "true" => true,
                    "false" => false,
                    _ => true,
                });
            }
            "window_x" => {
                saw_window_key = true;
                if window_x.is_some() {
                    window_invalid = true;
                } else {
                    window_x = value.parse::<i32>().ok();
                    if window_x.is_none() {
                        window_invalid = true;
                    }
                }
            }
            "window_y" => {
                saw_window_key = true;
                if window_y.is_some() {
                    window_invalid = true;
                } else {
                    window_y = value.parse::<i32>().ok();
                    if window_y.is_none() {
                        window_invalid = true;
                    }
                }
            }
            "window_w" => {
                saw_window_key = true;
                if window_w.is_some() {
                    window_invalid = true;
                } else {
                    window_w = value.parse::<u32>().ok();
                    if window_w.is_none() {
                        window_invalid = true;
                    }
                }
            }
            "window_h" => {
                saw_window_key = true;
                if window_h.is_some() {
                    window_invalid = true;
                } else {
                    window_h = value.parse::<u32>().ok();
                    if window_h.is_none() {
                        window_invalid = true;
                    }
                }
            }
            "window_scale" => {
                saw_window_key = true;
                if window_scale.is_some() {
                    window_invalid = true;
                } else {
                    window_scale = value.parse::<f64>().ok().filter(|scale| scale.is_finite() && *scale > 0.0);
                    if window_scale.is_none() {
                        window_invalid = true;
                    }
                }
            }
            "window_maximized" => {
                saw_window_key = true;
                if window_maximized.is_some() {
                    window_invalid = true;
                } else {
                    window_maximized = parse_bool_token(value);
                    if window_maximized.is_none() {
                        window_invalid = true;
                    }
                }
            }
            "window_full_screen" => {
                saw_window_key = true;
                if window_full_screen.is_some() {
                    window_invalid = true;
                } else {
                    window_full_screen = parse_bool_token(value);
                    if window_full_screen.is_none() {
                        window_invalid = true;
                    }
                }
            }
            "window_restore" => {
                saw_window_key = true;
                if window_restore.is_some() {
                    window_invalid = true;
                } else {
                    window_restore = parse_restore(value);
                    if window_restore.is_none() {
                        window_invalid = true;
                    }
                }
            }
            _ => return None,
        }
    }
    Some(UserSettings {
        sample_secs: sample_secs?,
        paused: paused?,
        always_on_top: always_on_top.unwrap_or(false),
        tray_icon: tray_icon.unwrap_or(false),
        taskbar_monitor: taskbar_monitor.unwrap_or(true),
        session_history: session_history.unwrap_or(false),
        appearance: appearance.unwrap_or_default(),
        accent: accent.unwrap_or_default(),
        font_size: font_size.unwrap_or_default(),
        mono_font: mono_font.unwrap_or_default(),
        panel_widths: panel_widths.clamped(),
        column_widths: column_widths.clamped(),
        process_columns: process_columns.unwrap_or_else(default_process_columns),
        keymap,
        last_section: last_section.unwrap_or(SECTION_PROCESSES),
        process_sort: process_sort.unwrap_or(SortColumn::Cpu),
        process_sort_dir: process_sort_dir.unwrap_or(SortDir::Desc),
        process_query: process_query.unwrap_or_default(),
        process_view: process_view.unwrap_or(ProcessView::List),
        inspector_open: inspector_open.unwrap_or(true),
        window_placement: parse_window_placement(WindowPlacementParse {
            invalid: window_invalid,
            saw_key: saw_window_key,
            x: window_x,
            y: window_y,
            w: window_w,
            h: window_h,
            scale: window_scale,
            maximized: window_maximized,
            full_screen: window_full_screen,
            restore: window_restore,
        }),
    })
}

struct WindowPlacementParse {
    invalid: bool,
    saw_key: bool,
    x: Option<i32>,
    y: Option<i32>,
    w: Option<u32>,
    h: Option<u32>,
    scale: Option<f64>,
    maximized: Option<bool>,
    full_screen: Option<bool>,
    restore: Option<((i32, i32), (u32, u32))>,
}

fn parse_window_placement(parsed: WindowPlacementParse) -> Option<WindowPlacement> {
    if parsed.invalid || !parsed.saw_key {
        return None;
    }
    canonical_placement(WindowPlacement {
        position: (parsed.x?, parsed.y?),
        content_size: (parsed.w?, parsed.h?),
        scale: parsed.scale?,
        maximized: parsed.maximized.unwrap_or(false),
        full_screen: parsed.full_screen.unwrap_or(false),
        restore: parsed.restore,
        ..WindowPlacement::default()
    })
}

/// Comma-separated [`SortColumn::file_id`] tokens. Empty, unknown, or duplicate
/// tokens reject the file. The parsed list is then pinned to Process first and
/// Command last when those columns are present.
fn parse_process_columns(value: &str) -> Option<Vec<SortColumn>> {
    if value.is_empty() {
        return None;
    }
    let mut cols = Vec::new();
    for raw in value.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            return None;
        }
        let col = SortColumn::from_file_id(token)?;
        if cols.contains(&col) {
            return None;
        }
        cols.push(col);
    }
    Some(normalize_process_columns(cols))
}

/// Missing, unreadable, or malformed files return [`UserSettings::default`].
pub fn load_user_settings(path: &Path) -> UserSettings {
    match fs::read_to_string(path) {
        Ok(text) => parse_user_settings(&text).unwrap_or_default(),
        Err(_) => UserSettings::default(),
    }
}

/// Creates the parent directory. Writes a sibling temp file, then replaces `path`.
pub fn save_user_settings(path: &Path, settings: &UserSettings) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, format_user_settings(settings))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            if fs::remove_file(path).is_ok() && fs::rename(&tmp, path).is_ok() {
                Ok(())
            } else {
                // The temp file is left beside the config when this cleanup fails. The next save overwrites it.
                drop(fs::remove_file(&tmp));
                Err(err)
            }
        }
    }
}
