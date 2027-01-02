//! Process and host telemetry models for Rektor.
//!
//! No Rune dependency. Live UI talks to a [`TelemetrySource`]; desktop uses
//! [`SysinfoSource`] and falls back to [`MockSource`] when that sampler cannot
//! open. Headless tests keep [`MockSource`] directly.

#![deny(unsafe_code)]

use std::collections::HashMap;

mod affinity;
mod copy_text;
mod disk_history;
mod dump;
mod efficiency_mode;
mod file_locks;
mod gpu_engine_history;
mod priority;
mod process_gpu;
mod process_history;
mod process_net;
mod run_task;
mod services;
mod session_history;
mod socket_close;
mod sockets;
mod startup;
mod sysinfo_source;
mod task_manager;

pub use affinity::{affinity_has_cpu, all_cpus_mask, query_process_affinity, set_process_affinity, toggle_affinity_cpu};
pub use copy_text::{
    disk_copy_text, gpu_adapter_text, hardware_summary_text, host_summary_text, process_details_text, process_field_text,
    subsystem_summary_text,
};
pub use disk_history::{DiskHistory, DiskHistoryTracker};
pub use dump::{create_process_dump, dump_dir, dump_file_stem, dump_path};
pub use efficiency_mode::{query_process_efficiency_mode, set_process_efficiency_mode};
pub use file_locks::{
    FileLockLookup, FileLocker, MOCK_LOCKED_PATH, filter_lockers, mock_who_has_file_open, normalize_lock_path, parse_rm_app_name,
    seed_file_lockers, who_has_file_open,
};
pub use gpu_engine_history::{GpuEngineHistory, GpuEngineHistoryTracker};
pub use priority::{ProcessPriority, query_process_priority, set_process_priority};
pub use process_history::{ProcessHistory, ProcessHistoryTracker};
pub use run_task::{RunCommand, parse_run_command, run_command_name, spawn_run_command};
pub use services::{
    ServiceActionOutcome, ServiceFilter, ServiceRow, ServiceSortColumn, ServiceStartType, ServiceStatus, collect_services, filter_services,
    map_scm_error_code, parse_service_description_config, restart_service, seed_services, set_service_enabled, set_service_start_type,
    start_service, stop_service, visible_services,
};
pub use session_history::{
    SESSION_HISTORY_CAP, SESSION_TOP_NAMES, SessionHistory, SessionRecord, load_session_history, parse_session_history, record_from_sample,
    save_session_history,
};
pub use socket_close::close_tcp_connection;
pub use sockets::{
    SocketRow, SocketSnapshot, SocketSortColumn, attach_socket_process_names, capped_visible_sockets, collect_socket_snapshot,
    collect_sockets, filter_sockets, parse_ipv4_endpoint, seed_sockets, socket_closable, visible_sockets,
};
pub use startup::{
    StartupApp, StartupFilter, StartupImpact, StartupImpactAvailability, StartupMeasure, StartupSortColumn, apply_startup_impact,
    classify_startup_impact, classify_startup_impact_availability, collect_startup_apps, filter_startup, newest_startup_info_name,
    parse_startup_info_xml, seed_startup_apps, visible_startup,
};
pub use sysinfo_source::{SysinfoInitError, SysinfoSource};
pub use task_manager::{
    IFEO_TASKMGR_KEY, IFEO_TASKMGR_WOW_KEY, RestoreAction, debugger_command, debugger_targets_rektor, replace_task_manager, restore_action,
    restore_task_manager, run_task_manager_cli, task_manager_replaced_by,
};

/// Number of sparkline samples kept for each host metric card.
pub const HISTORY_LEN: usize = 32;

/// A folder-open command. Building it does not spawn a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLocationCommand {
    pub program: &'static str,
    pub arg: String,
}

/// `explorer /select,<exe>` on Windows, `open` on macOS, `xdg-open` of the parent directory elsewhere.
///
/// Programs are absolute so a PATH entry cannot replace them. A path that contains
/// any non-whitespace character is passed through unchanged.
pub fn file_location_command(exe: &str) -> Result<FileLocationCommand, String> {
    if exe.trim().is_empty() {
        return Err("This process has no executable path.".into());
    }
    #[cfg(windows)]
    {
        Ok(FileLocationCommand { program: r"C:\Windows\explorer.exe", arg: format!("/select,{exe}") })
    }
    #[cfg(target_os = "macos")]
    {
        Ok(FileLocationCommand { program: "/usr/bin/open", arg: folder_of(exe) })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(FileLocationCommand { program: "/usr/bin/xdg-open", arg: folder_of(exe) })
    }
}

#[cfg(not(windows))]
fn folder_of(exe: &str) -> String {
    std::path::Path::new(exe)
        .parent()
        .map(|path| path.to_string_lossy().into_owned())
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| exe.to_string())
}

/// Open the executable's folder. Failures are returned to the caller for a toast.
///
/// The child is not waited on: Explorer and `xdg-open` often stay running, and a
/// wait would block the UI thread.
pub fn open_file_location(exe: &str) -> Result<(), String> {
    let command = file_location_command(exe)?;
    std::process::Command::new(command.program).arg(command.arg).spawn().map(|_| ()).map_err(|err| err.to_string())
}

/// Keep `previous` when a collector returns nothing after a non-empty snapshot.
///
/// The bool is true when the returned list is the previous one (stale). A first
/// empty collect stays empty and is not stale.
pub fn keep_last_nonempty<T>(previous: Vec<T>, next: Vec<T>) -> (Vec<T>, bool) {
    if next.is_empty() && !previous.is_empty() { (previous, true) } else { (next, false) }
}

/// Bar height as a fraction of the track, clamped to `0.0..=1.0`.
///
/// Convert sysinfo per-core process CPU to a machine-wide percent (`0–100`).
///
/// `Process::cpu_usage()` reports 100% when a process saturates one logical CPU,
/// so a busy thread can read over 100% on a multi-core host. Divide by the
/// logical CPU count so the Processes table matches the host card and Task Manager.
pub fn machine_cpu_pct(per_core_pct: f32, logical_cpus: usize) -> f32 {
    if !per_core_pct.is_finite() || per_core_pct <= 0.0 {
        return 0.0;
    }
    let cores = logical_cpus.max(1) as f32;
    (per_core_pct / cores).clamp(0.0, 100.0)
}

/// CPU and GPU charts pass `scale_max = 100.0` so a quiet 2% sample stays short.
/// Throughput charts pass the series maximum instead.
pub fn bar_fill(value: f32, scale_max: f32) -> f32 {
    if !value.is_finite() || value <= 0.0 {
        return 0.0;
    }
    let scale = if scale_max.is_finite() && scale_max > 0.0 { scale_max } else { 0.01 };
    (value / scale).clamp(0.0, 1.0)
}

/// VRAM commitment as a percent of `total`. Zero when the adapter reports no memory.
pub fn vram_commit_pct(used: u64, total: u64) -> f32 {
    if total == 0 { 0.0 } else { (used as f32 / total as f32) * 100.0 }
}

/// Max process rows rendered after filter/sort (footer shows the uncapped total).
pub const PROCESS_TABLE_CAP: usize = 200;

/// Max socket rows rendered after filter/sort (footer shows the uncapped total).
pub const SOCKET_TABLE_CAP: usize = 200;

/// How a derived metric was obtained (badge copy for estimated / missing data).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    /// Direct counter (TCP Estats, PDH engines, WDI StartupInfo).
    Measured,
    /// Heuristic stand-in (connection-weighted host share, PDH warm-up).
    Estimated,
    /// No usable source this sample.
    Unavailable,
}

impl Provenance {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "Measured",
            Self::Estimated => "Estimated",
            Self::Unavailable => "Unavailable",
        }
    }

    /// Short caption for Network / GPU footers.
    pub fn network_detail(self) -> &'static str {
        match self {
            Self::Measured => "TCP Estats byte counters",
            Self::Estimated => "connection-weighted host share",
            Self::Unavailable => "no per-process network rates",
        }
    }

    pub fn gpu_detail(self) -> &'static str {
        match self {
            Self::Measured => "PDH GPU Engine counters",
            Self::Estimated => "PDH warm-up (waiting for engines)",
            Self::Unavailable => "no per-process GPU engines",
        }
    }

    /// Caption for per-process disk / I/O rates.
    ///
    /// On Windows, sysinfo process counters cover all read/write I/O (including
    /// network), not disk-only traffic.
    pub fn disk_detail(self) -> &'static str {
        match self {
            Self::Measured => "sysinfo process I/O counters",
            Self::Estimated => "sysinfo process I/O counters",
            Self::Unavailable => "no per-process disk rates",
        }
    }
}

/// Process category used by the All / Apps / Background / System chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessClass {
    App,
    Background,
    System,
}

impl ProcessClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Background => "background",
            Self::System => "system",
        }
    }
}

/// One process row shown in the Processes table and inspector.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub user: String,
    pub class: ProcessClass,
    /// Machine-wide CPU percent (`0–100`). Live samples convert sysinfo's per-core figure.
    pub cpu: f32,
    pub ram_bytes: u64,
    pub gpu: f32,
    pub network_bps: u64,
    /// Combined read+write bytes/sec (sysinfo process I/O; includes non-disk I/O on Windows).
    pub disk_bps: u64,
    pub cmd: String,
    pub cwd: String,
    /// Executable path. Empty when the OS did not report one.
    pub exe: String,
    pub parent_pid: u32,
    pub threads: u32,
    /// Open file descriptors / handles when the platform exposes them.
    pub fds: Option<u32>,
    /// Scheduling class. `None` when this platform did not report one.
    pub priority: Option<ProcessPriority>,
    /// EcoQoS efficiency mode. `None` when not reported for every row; the
    /// inspector queries only the selected pid on live samples (like priority).
    pub efficiency_mode: Option<bool>,
    /// CPU affinity mask. `None` when not reported for every row; the menu
    /// queries only the selected pid on live samples (like priority).
    pub affinity: Option<u64>,
}

/// One mounted volume. Rows are volumes/mounts, not physical drives: two
/// partitions of one SSD appear as two rows.
#[derive(Clone, Debug, PartialEq)]
pub struct DiskRow {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    /// `HDD`, `SSD`, or `Unknown`.
    pub kind: String,
    pub total_space: u64,
    pub available_space: u64,
    pub read_bps: u64,
    pub written_bps: u64,
    pub is_removable: bool,
}

impl DiskRow {
    pub fn used_space(&self) -> u64 {
        self.total_space.saturating_sub(self.available_space)
    }

    pub fn total_bps(&self) -> u64 {
        self.read_bps.saturating_add(self.written_bps)
    }
}

/// One host GPU engine, aggregated from PDH `\GPU Engine(*)` instances.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuEngineRow {
    /// Stable key `"<luid>:<engtype>"`.
    pub key: String,
    pub label: String,
    /// Utilization percent, clamped 0–100.
    pub util_pct: f32,
}

/// One network interface snapshot (host counters; not per-socket).
#[derive(Clone, Debug, PartialEq)]
pub struct NetIface {
    pub name: String,
    pub received_bps: u64,
    pub transmitted_bps: u64,
    pub total_received: u64,
    pub total_transmitted: u64,
    pub ips: Vec<String>,
}

impl NetIface {
    pub fn total_bps(&self) -> u64 {
        self.received_bps.saturating_add(self.transmitted_bps)
    }
}

/// Host-wide snapshot plus the current process list.
#[derive(Clone, Debug, PartialEq)]
pub struct HostSample {
    pub cpu: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub gpu: f32,
    pub network_up_bps: u64,
    pub network_down_bps: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub cpu_history: [f32; HISTORY_LEN],
    pub memory_history: [f32; HISTORY_LEN],
    pub gpu_history: [f32; HISTORY_LEN],
    /// VRAM commitment percent (0–100), not host RAM.
    pub vram_history: [f32; HISTORY_LEN],
    pub network_history: [f32; HISTORY_LEN],
    pub disk_history: [f32; HISTORY_LEN],
    pub processes: Vec<ProcessRow>,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub cpu_freq_mhz: u64,
    pub load_avg: [f32; 3],
    pub swap_used: u64,
    pub swap_total: u64,
    pub per_core: Vec<f32>,
    pub interfaces: Vec<NetIface>,
    /// Mounted volumes. Empty when the disks sampler could not open.
    pub disks: Vec<DiskRow>,
    /// Per-volume read/write rings keyed by `mount_point`. Absent volumes are pruned.
    pub disk_histories: HashMap<String, DiskHistory>,
    /// Host GPU engines. Empty when PDH is down or the host is not Windows.
    pub gpu_engines: Vec<GpuEngineRow>,
    /// Per-engine utilization rings keyed by [`GpuEngineRow::key`].
    pub gpu_engine_histories: HashMap<String, GpuEngineHistory>,
    pub hostname: String,
    pub os_version: String,
    pub gpu_name: String,
    pub gpu_memory_used: u64,
    pub gpu_memory_total: u64,
    pub startup_apps: Vec<StartupApp>,
    pub services: Vec<ServiceRow>,
    /// Live TCP/UDP sockets. A transient empty collect keeps the previous rows.
    pub sockets: Vec<SocketRow>,
    /// Last socket list was kept because the collector returned nothing.
    pub sockets_stale: bool,
    /// Last startup list was kept because the collector returned nothing.
    pub startup_stale: bool,
    /// Whether WDI StartupInfo measurements were readable for this sample.
    pub startup_impact: crate::StartupImpactAvailability,
    /// Last service list was kept because the collector returned nothing.
    pub services_stale: bool,
    /// Provenance of per-process `ProcessRow::network_bps` for this sample.
    pub process_network_provenance: Provenance,
    /// Provenance of per-process `ProcessRow::gpu` for this sample.
    pub process_gpu_provenance: Provenance,
    /// Provenance of per-process `ProcessRow::disk_bps` for this sample.
    pub process_disk_provenance: Provenance,
    /// Per-pid CPU / RAM rings next to the host histories. Pids absent from
    /// `processes` are pruned on each sample.
    pub process_histories: ProcessHistoryTracker,
}

impl HostSample {
    pub fn memory_ratio(&self) -> f32 {
        if self.memory_total == 0 { 0.0 } else { (self.memory_used as f32 / self.memory_total as f32) * 100.0 }
    }

    pub fn network_total_bps(&self) -> u64 {
        self.network_up_bps.saturating_add(self.network_down_bps)
    }

    pub fn disk_total_bps(&self) -> u64 {
        self.disk_read_bps.saturating_add(self.disk_write_bps)
    }

    pub fn process(&self, pid: u32) -> Option<&ProcessRow> {
        self.processes.iter().find(|p| p.pid == pid)
    }

    pub fn iface(&self, name: &str) -> Option<&NetIface> {
        self.interfaces.iter().find(|i| i.name == name)
    }

    pub fn disk(&self, mount_point: &str) -> Option<&DiskRow> {
        self.disks.iter().find(|d| d.mount_point == mount_point)
    }

    pub fn gpu_engine(&self, key: &str) -> Option<&GpuEngineRow> {
        self.gpu_engines.iter().find(|e| e.key == key)
    }

    pub fn startup(&self, id: &str) -> Option<&StartupApp> {
        self.startup_apps.iter().find(|s| s.id == id)
    }

    pub fn service(&self, name: &str) -> Option<&ServiceRow> {
        self.services.iter().find(|s| s.name == name)
    }
}

/// Filter chip state. `None` means All.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassFilter {
    All,
    Only(ProcessClass),
}

/// Sortable table columns. The same ids are the Processes column chooser keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Pid,
    Cpu,
    Ram,
    Gpu,
    Network,
    Disk,
    Cmd,
}

impl SortColumn {
    /// Default Processes display order: Process through Command.
    pub const ALL: [Self; 8] = [Self::Name, Self::Pid, Self::Cpu, Self::Ram, Self::Gpu, Self::Network, Self::Disk, Self::Cmd];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Process",
            Self::Pid => "PID",
            Self::Cpu => "CPU",
            Self::Ram => "RAM",
            Self::Gpu => "GPU",
            Self::Network => "Network",
            Self::Disk => "Disk",
            Self::Cmd => "Command",
        }
    }

    /// Stable settings-file token (`name`, `pid`, `cpu`, …).
    pub const fn file_id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Pid => "pid",
            Self::Cpu => "cpu",
            Self::Ram => "ram",
            Self::Gpu => "gpu",
            Self::Network => "network",
            Self::Disk => "disk",
            Self::Cmd => "cmd",
        }
    }

    pub fn from_file_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|col| col.file_id() == id)
    }
}

/// Visible Processes columns in display order.
///
/// Drops duplicates (first occurrence wins), pins Process first and always
/// visible, and keeps Command last when it is shown. Hidden columns are absent.
pub fn normalize_process_columns(cols: Vec<SortColumn>) -> Vec<SortColumn> {
    let mut out = Vec::with_capacity(SortColumn::ALL.len());
    for col in cols {
        if !out.contains(&col) {
            out.push(col);
        }
    }
    if let Some(pos) = out.iter().position(|col| *col == SortColumn::Name) {
        if pos != 0 {
            out.remove(pos);
            out.insert(0, SortColumn::Name);
        }
    } else {
        out.insert(0, SortColumn::Name);
    }
    if let Some(pos) = out.iter().position(|col| *col == SortColumn::Cmd)
        && pos != out.len() - 1
    {
        out.remove(pos);
        out.push(SortColumn::Cmd);
    }
    out
}

/// Default visible columns, matching today's Processes table.
pub fn default_process_columns() -> Vec<SortColumn> {
    SortColumn::ALL.to_vec()
}

/// Re-show `col` after its nearest visible predecessor in [`SortColumn::ALL`].
/// If none of those predecessors are visible, insert before the first visible
/// column, then normalize so Process stays first and Command stays last.
pub fn insert_visible_position(layout: &[SortColumn], col: SortColumn) -> Vec<SortColumn> {
    let mut next: Vec<SortColumn> = layout.iter().copied().filter(|item| *item != col).collect();
    if col == SortColumn::Name {
        next.insert(0, SortColumn::Name);
        return normalize_process_columns(next);
    }
    if col == SortColumn::Cmd {
        next.push(SortColumn::Cmd);
        return normalize_process_columns(next);
    }
    let pred = SortColumn::ALL.iter().copied().take_while(|item| *item != col).filter(|item| next.contains(item)).last();
    let idx = match pred {
        Some(item) => next.iter().position(|visible| *visible == item).map(|pos| pos + 1).unwrap_or(next.len()),
        None => 0,
    };
    let idx = match next.iter().position(|item| *item == SortColumn::Cmd) {
        Some(cmd_at) => idx.min(cmd_at),
        None => idx.min(next.len()),
    };
    next.insert(idx, col);
    normalize_process_columns(next)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

impl SortDir {
    pub fn toggle(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}

/// Processes table shape. List is the flat sort; Tree nests rows by `parent_pid`;
/// Grouped buckets rows that share an executable family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ProcessView {
    #[default]
    List,
    Tree,
    Grouped,
}

/// One flattened tree row. `depth` is 0 for roots.
#[derive(Clone, Copy, Debug)]
pub struct TreeRow<'a> {
    pub process: &'a ProcessRow,
    pub depth: u16,
    pub has_children: bool,
}

/// Result of ending one process or a tree.
///
/// `process.kill()` only reports success or failure. Unix `EPERM` / `EACCES`
/// map to [`Self::ElevationRequired`]. A `false` result on other hosts is
/// [`Self::Failed`]; the toast tells the user a protected process may need
/// Administrator. No kernel driver is involved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndTaskOutcome {
    /// Every targeted pid was signaled, or was already gone.
    Ok,
    /// The OS refused the signal because of permissions.
    ElevationRequired,
    /// The process is still running and the reason was not a permission error.
    Failed,
}

impl EndTaskOutcome {
    /// Keeps the more serious of two results (elevation over failure over success).
    pub fn worse(self, other: Self) -> Self {
        use EndTaskOutcome::{ElevationRequired, Failed, Ok};
        match (self, other) {
            (ElevationRequired, _) | (_, ElevationRequired) => ElevationRequired,
            (Failed, _) | (_, Failed) => Failed,
            (Ok, Ok) => Ok,
        }
    }
}

/// Provider of host + process samples.
pub trait TelemetrySource {
    fn sample(&mut self, dt_secs: f32) -> HostSample;
    fn end_task(&mut self, pid: u32) -> EndTaskOutcome;
    /// Ends every pid, in order. Callers pass children before the parent.
    /// Pids that refuse the signal stay in the sample.
    fn end_tasks(&mut self, pids: &[u32]) -> EndTaskOutcome;
    fn start_service(&mut self, name: &str) -> ServiceActionOutcome;
    fn stop_service(&mut self, name: &str) -> ServiceActionOutcome;
    fn restart_service(&mut self, name: &str) -> ServiceActionOutcome;
    /// Advance a [`ServiceActionOutcome::Pending`] restart by one non-blocking check.
    /// `None` means nothing is pending, or the service is still stopping.
    fn poll_service_restart(&mut self) -> Option<ServiceActionOutcome>;
    /// Set Manual, Automatic, or Disabled. Default is unsupported so older adapters keep compiling.
    fn set_service_start_type(&mut self, _name: &str, _start_type: ServiceStartType) -> ServiceActionOutcome {
        ServiceActionOutcome::Unsupported
    }
    fn enable_service(&mut self, name: &str, enabled: bool) -> ServiceActionOutcome;
    /// Set the scheduling class. Realtime is refused. Default is unsupported.
    fn set_process_priority(&mut self, _pid: u32, _priority: ProcessPriority) -> ServiceActionOutcome {
        ServiceActionOutcome::Unsupported
    }
    /// Enable or disable EcoQoS efficiency mode. Default is unsupported.
    fn set_process_efficiency_mode(&mut self, _pid: u32, _enabled: bool) -> ServiceActionOutcome {
        ServiceActionOutcome::Unsupported
    }
    /// Set the CPU affinity mask. Default is unsupported.
    fn set_process_affinity(&mut self, _pid: u32, _mask: u64) -> ServiceActionOutcome {
        ServiceActionOutcome::Unsupported
    }
    /// Write a user-mode minidump of `pid`. Default is unsupported.
    fn create_process_dump(&mut self, _pid: u32, _process_name: &str) -> Result<std::path::PathBuf, ServiceActionOutcome> {
        Err(ServiceActionOutcome::Unsupported)
    }
    /// Enable or disable one startup entry. Machine entries return elevation. Default is unsupported.
    fn set_startup_enabled(&mut self, _id: &str, _enabled: bool) -> ServiceActionOutcome {
        ServiceActionOutcome::Unsupported
    }
    /// Launch a user-typed command. Default is unsupported so older adapters keep compiling.
    fn run_task(&mut self, _command: &str) -> ServiceActionOutcome {
        ServiceActionOutcome::Unsupported
    }
    /// Read-only list of processes using `path`. Default is unsupported.
    fn who_has_file_open(&mut self, _path: &str) -> crate::FileLockLookup {
        crate::FileLockLookup::Unsupported
    }
    /// Close one established IPv4 TCP connection. Default is unsupported.
    fn close_tcp_connection(&mut self, _pid: u32, _local: &str, _remote: &str) -> ServiceActionOutcome {
        ServiceActionOutcome::Unsupported
    }
}

/// Runtime switch between mock and live backends.
pub enum LiveSource {
    Mock(Box<MockSource>),
    Sysinfo(Box<SysinfoSource>),
    /// Live sampler failed to open. `source` is seeded sample data; `reason` is the init error.
    Fallback {
        source: Box<MockSource>,
        reason: String,
    },
}

impl LiveSource {
    pub fn mock() -> Self {
        Self::Mock(Box::default())
    }

    /// Opens the live sampler. A failed `sysinfo` init keeps seeded sample data
    /// and records [`Self::fallback_reason`] for the toolbar badge.
    pub fn sysinfo() -> Self {
        Self::recover(SysinfoSource::try_new())
    }

    /// Maps a constructor result onto a live source or a visible mock fallback.
    pub fn recover(init: Result<SysinfoSource, SysinfoInitError>) -> Self {
        match init {
            Ok(src) => Self::Sysinfo(Box::new(src)),
            Err(err) => Self::Fallback { source: Box::new(MockSource::new()), reason: err.to_string() },
        }
    }

    pub fn peek(&self) -> HostSample {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.peek(),
            Self::Sysinfo(s) => s.peek(),
        }
    }

    /// Short label for the Settings backend row.
    pub fn backend_label(&self) -> &'static str {
        match self {
            Self::Mock(_) | Self::Fallback { .. } => "Mock",
            Self::Sysinfo(_) => "Sysinfo",
        }
    }

    /// Why the desktop session is showing sample data, when live init failed.
    pub fn fallback_reason(&self) -> Option<&str> {
        match self {
            Self::Fallback { reason, .. } => Some(reason.as_str()),
            Self::Mock(_) | Self::Sysinfo(_) => None,
        }
    }
}

impl TelemetrySource for LiveSource {
    fn sample(&mut self, dt_secs: f32) -> HostSample {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.sample(dt_secs),
            Self::Sysinfo(s) => s.sample(dt_secs),
        }
    }

    fn end_task(&mut self, pid: u32) -> EndTaskOutcome {
        self.end_tasks(&[pid])
    }

    fn end_tasks(&mut self, pids: &[u32]) -> EndTaskOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.end_tasks(pids),
            Self::Sysinfo(s) => s.end_tasks(pids),
        }
    }

    fn start_service(&mut self, name: &str) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.start_service(name),
            Self::Sysinfo(s) => s.start_service(name),
        }
    }

    fn stop_service(&mut self, name: &str) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.stop_service(name),
            Self::Sysinfo(s) => s.stop_service(name),
        }
    }

    fn restart_service(&mut self, name: &str) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.restart_service(name),
            Self::Sysinfo(s) => s.restart_service(name),
        }
    }

    fn poll_service_restart(&mut self) -> Option<ServiceActionOutcome> {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.poll_service_restart(),
            Self::Sysinfo(s) => s.poll_service_restart(),
        }
    }

    fn set_service_start_type(&mut self, name: &str, start_type: ServiceStartType) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.set_service_start_type(name, start_type),
            Self::Sysinfo(s) => s.set_service_start_type(name, start_type),
        }
    }

    fn enable_service(&mut self, name: &str, enabled: bool) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.enable_service(name, enabled),
            Self::Sysinfo(s) => s.enable_service(name, enabled),
        }
    }

    fn set_process_priority(&mut self, pid: u32, priority: ProcessPriority) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.set_process_priority(pid, priority),
            Self::Sysinfo(s) => s.set_process_priority(pid, priority),
        }
    }

    fn set_process_efficiency_mode(&mut self, pid: u32, enabled: bool) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.set_process_efficiency_mode(pid, enabled),
            Self::Sysinfo(s) => s.set_process_efficiency_mode(pid, enabled),
        }
    }

    fn set_process_affinity(&mut self, pid: u32, mask: u64) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.set_process_affinity(pid, mask),
            Self::Sysinfo(s) => s.set_process_affinity(pid, mask),
        }
    }

    fn create_process_dump(&mut self, pid: u32, process_name: &str) -> Result<std::path::PathBuf, ServiceActionOutcome> {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.create_process_dump(pid, process_name),
            Self::Sysinfo(s) => s.create_process_dump(pid, process_name),
        }
    }

    fn set_startup_enabled(&mut self, id: &str, enabled: bool) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.set_startup_enabled(id, enabled),
            Self::Sysinfo(s) => s.set_startup_enabled(id, enabled),
        }
    }

    fn run_task(&mut self, command: &str) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.run_task(command),
            Self::Sysinfo(s) => s.run_task(command),
        }
    }

    fn who_has_file_open(&mut self, path: &str) -> FileLockLookup {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.who_has_file_open(path),
            Self::Sysinfo(s) => s.who_has_file_open(path),
        }
    }

    fn close_tcp_connection(&mut self, pid: u32, local: &str, remote: &str) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.close_tcp_connection(pid, local, remote),
            Self::Sysinfo(s) => s.close_tcp_connection(pid, local, remote),
        }
    }
}

/// Seeded mock provider with gentle drift.
///
/// `end_task` drops the row unless [`Self::fail_end`] marked that pid.
#[derive(Clone, Debug)]
pub struct MockSource {
    tick: u64,
    processes: Vec<ProcessRow>,
    services: Vec<ServiceRow>,
    startup_apps: Vec<crate::StartupApp>,
    sockets: Vec<SocketRow>,
    /// Simulated `process.kill()` failures. The row stays.
    end_failures: Vec<(u32, EndTaskOutcome)>,
    cpu_history: [f32; HISTORY_LEN],
    memory_history: [f32; HISTORY_LEN],
    gpu_history: [f32; HISTORY_LEN],
    vram_history: [f32; HISTORY_LEN],
    network_history: [f32; HISTORY_LEN],
    disk_history: [f32; HISTORY_LEN],
    disks: Vec<DiskRow>,
    memory_total: u64,
    interfaces: Vec<NetIface>,
    gpu_engines: Vec<GpuEngineRow>,
    /// When set, the next start-type change returns this and leaves the row alone.
    start_type_failure: Option<ServiceActionOutcome>,
    /// When set, the next priority change returns this and leaves the row alone.
    priority_failure: Option<ServiceActionOutcome>,
    /// When set, the next efficiency-mode change returns this and leaves the row alone.
    efficiency_failure: Option<ServiceActionOutcome>,
    /// When set, the next affinity change returns this and leaves the row alone.
    affinity_failure: Option<ServiceActionOutcome>,
    /// When set, the next dump returns this and records nothing.
    dump_failure: Option<ServiceActionOutcome>,
    /// Paths recorded by a successful mock dump (no file is written).
    dumped: Vec<std::path::PathBuf>,
    /// When set, the next startup toggle returns this and leaves the row alone.
    startup_failure: Option<ServiceActionOutcome>,
    /// When set, the next Run new task returns this and does not add a row.
    run_task_failure: Option<ServiceActionOutcome>,
    /// When set, the next TCP close returns this and leaves the row alone.
    close_failure: Option<ServiceActionOutcome>,
    /// Local/remote pairs recorded by a successful mock close.
    closed_sockets: Vec<(String, String)>,
    /// Next synthetic pid for a successful Mock `run_task`.
    next_run_pid: u32,
    /// Service name waiting for the next poll to finish a restart.
    pending_restart: Option<String>,
    /// Per-pid CPU / RAM rings pushed on each sample.
    process_histories: ProcessHistoryTracker,
    /// Per-volume read/write rings pushed on each sample.
    disk_histories: DiskHistoryTracker,
    /// Per-engine GPU utilization rings pushed on each sample.
    gpu_engine_histories: GpuEngineHistoryTracker,
}

impl Default for MockSource {
    fn default() -> Self {
        Self::new()
    }
}

impl MockSource {
    pub fn new() -> Self {
        let processes = seed_processes();
        let mut src = Self {
            tick: 0,
            processes,
            services: seed_services(),
            startup_apps: seed_startup_apps(),
            sockets: seed_sockets(),
            cpu_history: [0.0; HISTORY_LEN],
            memory_history: [0.0; HISTORY_LEN],
            gpu_history: [0.0; HISTORY_LEN],
            vram_history: [0.0; HISTORY_LEN],
            network_history: [0.0; HISTORY_LEN],
            disk_history: [0.0; HISTORY_LEN],
            disks: seed_disks(),
            memory_total: 32 * 1024 * 1024 * 1024,
            interfaces: seed_interfaces(),
            gpu_engines: seed_gpu_engines(),
            start_type_failure: None,
            priority_failure: None,
            efficiency_failure: None,
            affinity_failure: None,
            dump_failure: None,
            dumped: Vec::new(),
            startup_failure: None,
            run_task_failure: None,
            close_failure: None,
            closed_sockets: Vec::new(),
            next_run_pid: 90_000,
            pending_restart: None,
            process_histories: ProcessHistoryTracker::new(),
            disk_histories: DiskHistoryTracker::new(),
            gpu_engine_histories: GpuEngineHistoryTracker::new(),
            end_failures: Vec::new(),
        };
        let first = src.build_sample();
        src.push_histories(&first);
        src
    }

    /// Snapshot without advancing drift (used for `State::default`).
    pub fn peek(&self) -> HostSample {
        self.build_sample()
    }

    /// Next start-type change returns `outcome` and does not edit the row.
    pub fn fail_start_type(&mut self, outcome: ServiceActionOutcome) {
        self.start_type_failure = Some(outcome);
    }

    /// The next `set_process_priority` returns `outcome` and leaves the row alone.
    pub fn fail_priority(&mut self, outcome: ServiceActionOutcome) {
        self.priority_failure = Some(outcome);
    }

    /// The next `set_process_efficiency_mode` returns `outcome` and leaves the row alone.
    pub fn fail_efficiency_mode(&mut self, outcome: ServiceActionOutcome) {
        self.efficiency_failure = Some(outcome);
    }

    /// The next `set_process_affinity` returns `outcome` and leaves the row alone.
    pub fn fail_affinity(&mut self, outcome: ServiceActionOutcome) {
        self.affinity_failure = Some(outcome);
    }

    /// The next `create_process_dump` returns `outcome` and records nothing.
    pub fn fail_dump(&mut self, outcome: ServiceActionOutcome) {
        self.dump_failure = Some(outcome);
    }

    /// Paths recorded by a successful mock dump, oldest first. No file is written.
    pub fn dumped_paths(&self) -> &[std::path::PathBuf] {
        &self.dumped
    }

    /// The next `close_tcp_connection` returns `outcome` and leaves the row alone.
    pub fn fail_close_tcp(&mut self, outcome: ServiceActionOutcome) {
        self.close_failure = Some(outcome);
    }

    /// Local/remote pairs dropped by a successful mock close, oldest first.
    pub fn closed_sockets(&self) -> &[(String, String)] {
        &self.closed_sockets
    }

    /// The next `run_task` returns `outcome` and does not add a row.
    pub fn fail_run_task(&mut self, outcome: ServiceActionOutcome) {
        self.run_task_failure = Some(outcome);
    }

    /// Next `end_task` / `end_tasks` for `pid` returns `outcome` and keeps the row.
    ///
    /// `EndTaskOutcome::Ok` clears a previous simulated failure.
    pub fn fail_end(&mut self, pid: u32, outcome: EndTaskOutcome) {
        self.end_failures.retain(|(marked, _)| *marked != pid);
        if outcome != EndTaskOutcome::Ok {
            self.end_failures.push((pid, outcome));
        }
    }

    fn build_sample(&self) -> HostSample {
        let cpu = self.processes.iter().map(|p| p.cpu).sum::<f32>().clamp(0.0, 100.0);
        let memory_used: u64 = self.processes.iter().map(|p| p.ram_bytes).sum();
        let gpu = self.processes.iter().map(|p| p.gpu).sum::<f32>().clamp(0.0, 100.0);
        let network_down_bps: u64 = self.interfaces.iter().map(|i| i.received_bps).sum();
        let network_up_bps: u64 = self.interfaces.iter().map(|i| i.transmitted_bps).sum();
        let disk_read_bps: u64 = self.disks.iter().map(|d| d.read_bps).sum();
        let disk_write_bps: u64 = self.disks.iter().map(|d| d.written_bps).sum();
        let per_core = vec![
            (cpu * 0.9).clamp(0.0, 100.0),
            (cpu * 1.1).clamp(0.0, 100.0),
            (cpu * 0.7).clamp(0.0, 100.0),
            (cpu * 1.05).clamp(0.0, 100.0),
            (cpu * 0.85).clamp(0.0, 100.0),
            (cpu * 0.95).clamp(0.0, 100.0),
            (cpu * 0.6).clamp(0.0, 100.0),
            (cpu * 1.2).clamp(0.0, 100.0),
        ];
        HostSample {
            cpu,
            memory_used: memory_used.min(self.memory_total),
            memory_total: self.memory_total,
            gpu,
            network_up_bps,
            network_down_bps,
            disk_read_bps,
            disk_write_bps,
            cpu_history: self.cpu_history,
            memory_history: self.memory_history,
            gpu_history: self.gpu_history,
            vram_history: self.vram_history,
            network_history: self.network_history,
            disk_history: self.disk_history,
            processes: self.processes.clone(),
            cpu_brand: "Mock Ryzen 9 7900X".into(),
            cpu_cores: per_core.len(),
            cpu_freq_mhz: 4_120,
            load_avg: [2.14, 1.98, 1.72],
            swap_used: 512 * 1024 * 1024,
            swap_total: 8 * 1024 * 1024 * 1024,
            per_core,
            interfaces: self.interfaces.clone(),
            disks: self.disks.clone(),
            disk_histories: self.disk_histories.snapshot(),
            gpu_engines: self.gpu_engines.clone(),
            gpu_engine_histories: self.gpu_engine_histories.snapshot(),
            hostname: "workstation-01".into(),
            os_version: "Mock OS".into(),
            gpu_name: "Mock GPU".into(),
            gpu_memory_used: 2_100_000_000,
            gpu_memory_total: 16_000_000_000,
            startup_apps: self.startup_apps.clone(),
            services: self.services.clone(),
            sockets: self.sockets.clone(),
            sockets_stale: false,
            startup_stale: false,
            services_stale: false,
            startup_impact: crate::StartupImpactAvailability::Available,
            process_network_provenance: Provenance::Measured,
            process_gpu_provenance: Provenance::Measured,
            process_disk_provenance: Provenance::Measured,
            process_histories: self.process_histories.clone(),
        }
    }

    fn push_histories(&mut self, sample: &HostSample) {
        shift_push(&mut self.cpu_history, sample.cpu);
        shift_push(&mut self.memory_history, sample.memory_ratio());
        shift_push(&mut self.gpu_history, sample.gpu);
        shift_push(&mut self.vram_history, vram_commit_pct(sample.gpu_memory_used, sample.gpu_memory_total));
        let net_mbps = sample.network_total_bps() as f32 / (1024.0 * 1024.0);
        shift_push(&mut self.network_history, net_mbps);
        let disk_mbps = sample.disk_total_bps() as f32 / (1024.0 * 1024.0);
        shift_push(&mut self.disk_history, disk_mbps);
        self.process_histories.push_sample(&sample.processes);
        self.disk_histories.push_sample(&sample.disks);
        self.gpu_engine_histories.push_sample(&sample.gpu_engines);
    }

    fn drift(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let t = self.tick as f32;
        for (i, p) in self.processes.iter_mut().enumerate() {
            let phase = (t * 0.17 + i as f32 * 0.9).sin();
            p.cpu = (p.cpu + phase * 0.35).clamp(0.05, 98.0);
            p.gpu = (p.gpu + phase * 0.2).clamp(0.0, 96.0);
            let net_delta = ((phase + 1.0) * 40_000.0) as u64;
            p.network_bps = p.network_bps.saturating_add(net_delta) / 2 + 12_000;
            let disk_delta = ((phase + 1.0) * 80_000.0) as u64;
            p.disk_bps = p.disk_bps.saturating_add(disk_delta) / 2 + 24_000;
        }
        for (i, iface) in self.interfaces.iter_mut().enumerate() {
            let phase = (t * 0.21 + i as f32 * 1.3).sin();
            let rx = ((phase + 1.2) * 1_200_000.0) as u64 / (i as u64 + 1);
            let tx = rx / 6;
            iface.received_bps = rx;
            iface.transmitted_bps = tx;
            iface.total_received = iface.total_received.saturating_add(rx);
            iface.total_transmitted = iface.total_transmitted.saturating_add(tx);
        }
        let disk_phase = (t * 0.19).sin();
        let total_read = ((disk_phase + 1.4) * 8_000_000.0) as u64;
        let total_write = ((disk_phase + 1.1) * 2_500_000.0) as u64;
        if let Some(c) = self.disks.iter_mut().find(|d| d.mount_point == "C:\\") {
            c.read_bps = total_read.saturating_mul(14) / 18;
            c.written_bps = total_write.saturating_mul(32) / 42;
        }
        if let Some(d) = self.disks.iter_mut().find(|d| d.mount_point == "D:\\") {
            d.read_bps = total_read.saturating_sub(total_read.saturating_mul(14) / 18);
            d.written_bps = total_write.saturating_sub(total_write.saturating_mul(32) / 42);
        }
        let gpu = self.processes.iter().map(|p| p.gpu).sum::<f32>().clamp(0.0, 100.0);
        for (i, engine) in self.gpu_engines.iter_mut().enumerate() {
            let phase = (t * 0.23 + i as f32).sin();
            engine.util_pct = (gpu * (0.85 - i as f32 * 0.25) + phase).clamp(0.0, 100.0);
        }
    }
}

impl TelemetrySource for MockSource {
    fn sample(&mut self, _dt_secs: f32) -> HostSample {
        self.drift();
        let sample = self.build_sample();
        self.push_histories(&sample);
        // Rebuild so histories on the returned sample match the push we just did.
        self.build_sample()
    }

    fn end_task(&mut self, pid: u32) -> EndTaskOutcome {
        self.end_tasks(&[pid])
    }

    fn end_tasks(&mut self, pids: &[u32]) -> EndTaskOutcome {
        if pids.is_empty() {
            return EndTaskOutcome::Ok;
        }
        let mut outcome = EndTaskOutcome::Ok;
        let mut dropped = Vec::new();
        for pid in pids {
            if let Some((_, failure)) = self.end_failures.iter().find(|(marked, _)| marked == pid) {
                outcome = outcome.worse(*failure);
                continue;
            }
            if self.processes.iter().any(|row| row.pid == *pid) {
                dropped.push(*pid);
            }
        }
        self.processes.retain(|row| !dropped.contains(&row.pid));
        for pid in &dropped {
            self.process_histories.remove(*pid);
        }
        outcome
    }

    fn start_service(&mut self, name: &str) -> ServiceActionOutcome {
        if let Some(svc) = self.services.iter_mut().find(|s| s.name == name)
            && (svc.status == ServiceStatus::Stopped || svc.status == ServiceStatus::Paused)
        {
            svc.status = ServiceStatus::Running;
            svc.pid = Some(9_000 + (self.tick as u32 % 1_000));
            return ServiceActionOutcome::Ok;
        }
        ServiceActionOutcome::Failed
    }

    fn stop_service(&mut self, name: &str) -> ServiceActionOutcome {
        if let Some(svc) = self.services.iter_mut().find(|s| s.name == name)
            && (svc.status == ServiceStatus::Running || svc.status == ServiceStatus::Paused)
        {
            svc.status = ServiceStatus::Stopped;
            svc.pid = None;
            return ServiceActionOutcome::Ok;
        }
        ServiceActionOutcome::Failed
    }

    fn restart_service(&mut self, name: &str) -> ServiceActionOutcome {
        let Some(status) = self.services.iter().find(|s| s.name == name).map(|s| s.status) else {
            return ServiceActionOutcome::Failed;
        };
        match status {
            ServiceStatus::Stopped => {
                self.pending_restart = None;
                self.start_service(name)
            }
            ServiceStatus::Running | ServiceStatus::Paused => {
                if let Some(svc) = self.services.iter_mut().find(|s| s.name == name) {
                    svc.status = ServiceStatus::StopPending;
                }
                self.pending_restart = Some(name.to_string());
                ServiceActionOutcome::Pending
            }
            ServiceStatus::StopPending if self.pending_restart.as_deref() == Some(name) => ServiceActionOutcome::Pending,
            _ => ServiceActionOutcome::Failed,
        }
    }

    fn poll_service_restart(&mut self) -> Option<ServiceActionOutcome> {
        let name = self.pending_restart.clone()?;
        let Some(svc) = self.services.iter_mut().find(|s| s.name == name) else {
            self.pending_restart = None;
            return Some(ServiceActionOutcome::Failed);
        };
        svc.status = ServiceStatus::Stopped;
        svc.pid = None;
        self.pending_restart = None;
        Some(self.start_service(&name))
    }

    fn set_service_start_type(&mut self, name: &str, start_type: ServiceStartType) -> ServiceActionOutcome {
        if let Some(outcome) = self.start_type_failure.take() {
            return outcome;
        }
        if !matches!(start_type, ServiceStartType::Automatic | ServiceStartType::Manual | ServiceStartType::Disabled) {
            return ServiceActionOutcome::Failed;
        }
        if let Some(svc) = self.services.iter_mut().find(|s| s.name == name) {
            svc.start_type = start_type;
            return ServiceActionOutcome::Ok;
        }
        ServiceActionOutcome::Failed
    }

    fn enable_service(&mut self, name: &str, enabled: bool) -> ServiceActionOutcome {
        let kind = if enabled { ServiceStartType::Automatic } else { ServiceStartType::Disabled };
        self.set_service_start_type(name, kind)
    }

    fn set_process_priority(&mut self, pid: u32, priority: ProcessPriority) -> ServiceActionOutcome {
        if let Some(outcome) = self.priority_failure.take() {
            return outcome;
        }
        if priority == ProcessPriority::Realtime {
            return ServiceActionOutcome::ElevationRequired;
        }
        if let Some(row) = self.processes.iter_mut().find(|row| row.pid == pid) {
            row.priority = Some(priority);
            return ServiceActionOutcome::Ok;
        }
        ServiceActionOutcome::Failed
    }

    fn set_process_efficiency_mode(&mut self, pid: u32, enabled: bool) -> ServiceActionOutcome {
        if let Some(outcome) = self.efficiency_failure.take() {
            return outcome;
        }
        if let Some(row) = self.processes.iter_mut().find(|row| row.pid == pid) {
            row.efficiency_mode = Some(enabled);
            return ServiceActionOutcome::Ok;
        }
        ServiceActionOutcome::Failed
    }

    fn set_process_affinity(&mut self, pid: u32, mask: u64) -> ServiceActionOutcome {
        if let Some(outcome) = self.affinity_failure.take() {
            return outcome;
        }
        if mask == 0 {
            return ServiceActionOutcome::Failed;
        }
        if let Some(row) = self.processes.iter_mut().find(|row| row.pid == pid) {
            row.affinity = Some(mask);
            return ServiceActionOutcome::Ok;
        }
        ServiceActionOutcome::Failed
    }

    fn create_process_dump(&mut self, pid: u32, process_name: &str) -> Result<std::path::PathBuf, ServiceActionOutcome> {
        if let Some(outcome) = self.dump_failure.take() {
            return Err(outcome);
        }
        if self.processes.iter().any(|row| row.pid == pid) {
            let path = dump_path(process_name, pid);
            self.dumped.push(path.clone());
            return Ok(path);
        }
        Err(ServiceActionOutcome::Failed)
    }

    fn set_startup_enabled(&mut self, id: &str, enabled: bool) -> ServiceActionOutcome {
        if let Some(outcome) = self.startup_failure.take() {
            return outcome;
        }
        let Some(app) = self.startup_apps.iter_mut().find(|app| app.id == id) else {
            return ServiceActionOutcome::Failed;
        };
        if !app.origin.writable() {
            return ServiceActionOutcome::ElevationRequired;
        }
        app.enabled = enabled;
        ServiceActionOutcome::Ok
    }

    fn run_task(&mut self, command: &str) -> ServiceActionOutcome {
        if let Some(outcome) = self.run_task_failure.take() {
            return outcome;
        }
        let parsed = match crate::parse_run_command(command) {
            Ok(parsed) => parsed,
            Err(_) => return ServiceActionOutcome::Failed,
        };
        let pid = self.next_run_pid;
        self.next_run_pid = self.next_run_pid.saturating_add(1);
        let name = crate::run_command_name(&parsed.program);
        self.processes.push(ProcessRow {
            pid,
            name: name.clone(),
            user: "dev".into(),
            class: ProcessClass::App,
            cpu: 0.1,
            ram_bytes: 8_000_000,
            gpu: 0.0,
            network_bps: 0,
            disk_bps: 0,
            cmd: command.trim().to_string(),
            cwd: "/".into(),
            exe: parsed.program,
            parent_pid: 0,
            threads: 1,
            fds: None,
            priority: None,
            efficiency_mode: Some(false),
            affinity: Some(all_cpus_mask(8)),
        });
        ServiceActionOutcome::Ok
    }

    fn who_has_file_open(&mut self, path: &str) -> FileLockLookup {
        mock_who_has_file_open(path)
    }

    fn close_tcp_connection(&mut self, pid: u32, local: &str, remote: &str) -> ServiceActionOutcome {
        if let Some(outcome) = self.close_failure.take() {
            return outcome;
        }
        let Some(index) = self.sockets.iter().position(|sock| sock.pid == pid && sock.local_addr == local && sock.remote_addr == remote)
        else {
            return ServiceActionOutcome::Ok;
        };
        if !self.sockets[index].closable() {
            return ServiceActionOutcome::Failed;
        }
        self.sockets.remove(index);
        self.closed_sockets.push((local.to_string(), remote.to_string()));
        ServiceActionOutcome::Ok
    }
}

pub(crate) fn shift_push(buf: &mut [f32; HISTORY_LEN], value: f32) {
    buf.copy_within(1.., 0);
    buf[HISTORY_LEN - 1] = value;
}

fn seed_disks() -> Vec<DiskRow> {
    vec![
        DiskRow {
            name: "Local Disk".into(),
            mount_point: "C:\\".into(),
            file_system: "NTFS".into(),
            kind: "SSD".into(),
            total_space: 512 * 1024 * 1024 * 1024,
            available_space: 210 * 1024 * 1024 * 1024,
            read_bps: 14_000_000,
            written_bps: 3_200_000,
            is_removable: false,
        },
        DiskRow {
            name: "Data".into(),
            mount_point: "D:\\".into(),
            file_system: "NTFS".into(),
            kind: "HDD".into(),
            total_space: 2 * 1024 * 1024 * 1024 * 1024,
            available_space: 1_200 * 1024 * 1024 * 1024,
            read_bps: 4_000_000,
            written_bps: 1_000_000,
            is_removable: false,
        },
    ]
}

fn seed_gpu_engines() -> Vec<GpuEngineRow> {
    vec![
        GpuEngineRow { key: "mock:3D".into(), label: "3D".into(), util_pct: 18.0 },
        GpuEngineRow { key: "mock:Copy".into(), label: "Copy".into(), util_pct: 4.0 },
        GpuEngineRow { key: "mock:Compute".into(), label: "Compute".into(), util_pct: 2.0 },
    ]
}

fn seed_interfaces() -> Vec<NetIface> {
    vec![
        NetIface {
            name: "enp5s0".into(),
            received_bps: 10_800_000,
            transmitted_bps: 1_600_000,
            total_received: 14_200_000_000,
            total_transmitted: 2_100_000_000,
            ips: vec!["192.168.1.42/24".into()],
        },
        NetIface {
            name: "wlan0".into(),
            received_bps: 320_000,
            transmitted_bps: 80_000,
            total_received: 840_000_000,
            total_transmitted: 120_000_000,
            ips: vec!["10.0.4.18/24".into()],
        },
        NetIface {
            name: "docker0".into(),
            received_bps: 1_400_000,
            transmitted_bps: 400_000,
            total_received: 2_400_000_000,
            total_transmitted: 610_000_000,
            ips: vec!["172.17.0.1/16".into()],
        },
        NetIface {
            name: "lo".into(),
            received_bps: 500_000,
            transmitted_bps: 500_000,
            total_received: 90_000_000,
            total_transmitted: 90_000_000,
            ips: vec!["127.0.0.1/8".into()],
        },
    ]
}

fn seed_processes() -> Vec<ProcessRow> {
    let mut rows = vec![
        ProcessRow {
            pid: 48210,
            name: "cursor".into(),
            user: "dev".into(),
            class: ProcessClass::App,
            cpu: 14.2,
            ram_bytes: 1_845_000_000,
            gpu: 8.4,
            network_bps: 420_000,
            disk_bps: 2_400_000,
            cmd: "/usr/lib/cursor/cursor --type=renderer --no-sandbox".into(),
            cwd: "/home/dev/repos/rektor".into(),
            parent_pid: 48100,
            threads: 42,
            exe: String::new(),
            fds: Some(186),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 1204,
            name: "systemd".into(),
            user: "root".into(),
            class: ProcessClass::System,
            cpu: 0.3,
            ram_bytes: 28_000_000,
            gpu: 0.0,
            network_bps: 0,
            disk_bps: 12_000,
            cmd: "/sbin/init".into(),
            cwd: "/".into(),
            parent_pid: 0,
            threads: 1,
            exe: String::new(),
            fds: Some(64),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 3340,
            name: "firefox".into(),
            user: "dev".into(),
            class: ProcessClass::App,
            cpu: 6.8,
            ram_bytes: 980_000_000,
            gpu: 12.1,
            network_bps: 1_250_000,
            disk_bps: 890_000,
            cmd: "/usr/lib/firefox/firefox -P default".into(),
            cwd: "/home/dev".into(),
            parent_pid: 2100,
            threads: 68,
            exe: String::new(),
            fds: Some(240),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 5512,
            name: "code".into(),
            user: "dev".into(),
            class: ProcessClass::App,
            cpu: 3.1,
            ram_bytes: 640_000_000,
            gpu: 2.0,
            network_bps: 85_000,
            disk_bps: 120_000,
            cmd: "/usr/share/code/code --unity-launch".into(),
            cwd: "/home/dev/work".into(),
            parent_pid: 2100,
            threads: 31,
            exe: String::new(),
            fds: Some(120),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 882,
            name: "pipewire".into(),
            user: "dev".into(),
            class: ProcessClass::Background,
            cpu: 0.4,
            ram_bytes: 42_000_000,
            gpu: 0.0,
            network_bps: 0,
            disk_bps: 0,
            cmd: "/usr/bin/pipewire".into(),
            cwd: "/run/user/1000".into(),
            parent_pid: 810,
            threads: 6,
            exe: String::new(),
            fds: Some(48),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 910,
            name: "wireplumber".into(),
            user: "dev".into(),
            class: ProcessClass::Background,
            cpu: 0.2,
            ram_bytes: 18_000_000,
            gpu: 0.0,
            network_bps: 0,
            disk_bps: 0,
            cmd: "/usr/bin/wireplumber".into(),
            cwd: "/run/user/1000".into(),
            parent_pid: 810,
            threads: 4,
            exe: String::new(),
            fds: Some(32),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 2048,
            name: "dockerd".into(),
            user: "root".into(),
            class: ProcessClass::System,
            cpu: 1.6,
            ram_bytes: 210_000_000,
            gpu: 0.0,
            network_bps: 55_000,
            disk_bps: 340_000,
            cmd: "/usr/bin/dockerd -H fd://".into(),
            cwd: "/".into(),
            parent_pid: 1,
            threads: 22,
            exe: String::new(),
            fds: Some(96),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 7781,
            name: "node".into(),
            user: "dev".into(),
            class: ProcessClass::Background,
            cpu: 2.4,
            ram_bytes: 310_000_000,
            gpu: 0.0,
            network_bps: 210_000,
            disk_bps: 95_000,
            cmd: "node /home/dev/.local/share/pnpm/store/server.js".into(),
            cwd: "/home/dev".into(),
            parent_pid: 2100,
            threads: 12,
            exe: String::new(),
            fds: Some(78),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 9901,
            name: "cargo".into(),
            user: "dev".into(),
            class: ProcessClass::App,
            cpu: 22.5,
            ram_bytes: 520_000_000,
            gpu: 0.0,
            network_bps: 12_000,
            disk_bps: 4_800_000,
            cmd: "cargo test -p app".into(),
            cwd: "/home/dev/repos/rektor".into(),
            parent_pid: 48210,
            threads: 16,
            exe: String::new(),
            fds: Some(54),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
        ProcessRow {
            pid: 441,
            name: "NetworkManager".into(),
            user: "root".into(),
            class: ProcessClass::System,
            cpu: 0.1,
            ram_bytes: 22_000_000,
            gpu: 0.0,
            network_bps: 8_000,
            disk_bps: 15_000,
            cmd: "/usr/sbin/NetworkManager --no-daemon".into(),
            cwd: "/".into(),
            parent_pid: 1,
            threads: 5,
            exe: String::new(),
            fds: Some(40),
            priority: None,
            efficiency_mode: None,
            affinity: None,
        },
    ];
    for row in &mut rows {
        row.priority = Some(ProcessPriority::Normal);
        row.efficiency_mode = Some(false);
        row.affinity = Some(all_cpus_mask(8));
        if row.exe.is_empty()
            && let Some(token) = row.cmd.split_whitespace().next().map(|token| token.trim_matches('"'))
            && (token.contains('/') || token.contains('\\'))
        {
            row.exe = token.to_string();
        }
    }
    rows
}

fn row_matches(p: &ProcessRow, query: &str, filter: ClassFilter) -> bool {
    let class_ok = match filter {
        ClassFilter::All => true,
        ClassFilter::Only(c) => p.class == c,
    };
    if !class_ok {
        return false;
    }
    if query.is_empty() {
        return true;
    }
    p.name.to_ascii_lowercase().contains(query) || p.cmd.to_ascii_lowercase().contains(query) || p.pid.to_string().contains(query)
}

fn process_ord(a: &ProcessRow, b: &ProcessRow, sort: SortColumn, dir: SortDir) -> std::cmp::Ordering {
    let ord = match sort {
        SortColumn::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
        SortColumn::Pid => a.pid.cmp(&b.pid),
        SortColumn::Cpu => a.cpu.partial_cmp(&b.cpu).unwrap_or(std::cmp::Ordering::Equal),
        SortColumn::Ram => a.ram_bytes.cmp(&b.ram_bytes),
        SortColumn::Gpu => a.gpu.partial_cmp(&b.gpu).unwrap_or(std::cmp::Ordering::Equal),
        SortColumn::Network => a.network_bps.cmp(&b.network_bps),
        SortColumn::Disk => a.disk_bps.cmp(&b.disk_bps),
        SortColumn::Cmd => a.cmd.to_ascii_lowercase().cmp(&b.cmd.to_ascii_lowercase()),
    };
    match dir {
        SortDir::Asc => ord,
        SortDir::Desc => ord.reverse(),
    }
}

/// First index of each pid. Later duplicates are ignored by the tree walk.
fn pid_index(rows: &[ProcessRow]) -> std::collections::HashMap<u32, usize> {
    let mut by_pid = std::collections::HashMap::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        by_pid.entry(row.pid).or_insert(i);
    }
    by_pid
}

/// Children keyed by parent pid. A row is a child only when its parent exists
/// in `by_pid` and is not itself. Cycles are broken by the caller.
fn child_pids(rows: &[ProcessRow], by_pid: &std::collections::HashMap<u32, usize>) -> std::collections::HashMap<u32, Vec<u32>> {
    let mut children: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for row in rows {
        if row.parent_pid == 0 || row.parent_pid == row.pid {
            continue;
        }
        if by_pid.contains_key(&row.parent_pid) && by_pid.contains_key(&row.pid) {
            children.entry(row.parent_pid).or_default().push(row.pid);
        }
    }
    children
}

/// Pids to end for `root`, children before the parent. Empty when `root` is absent.
///
/// Each pid is emitted once. A parent cycle does not loop.
pub fn subtree_pids(rows: &[ProcessRow], root: u32) -> Vec<u32> {
    let by_pid = pid_index(rows);
    if !by_pid.contains_key(&root) {
        return Vec::new();
    }
    let children = child_pids(rows, &by_pid);
    let mut out = Vec::new();
    let mut stack = vec![(root, false)];
    let mut seen = std::collections::HashSet::new();
    seen.insert(root);
    while let Some((pid, children_done)) = stack.pop() {
        if children_done {
            out.push(pid);
            continue;
        }
        stack.push((pid, true));
        if let Some(kids) = children.get(&pid) {
            for &kid in kids.iter().rev() {
                if seen.insert(kid) {
                    stack.push((kid, false));
                }
            }
        }
    }
    out
}

/// Filter + sort for the Processes table. Pure; does not mutate `rows`.
pub fn visible_rows<'a>(rows: &'a [ProcessRow], query: &str, filter: ClassFilter, sort: SortColumn, dir: SortDir) -> Vec<&'a ProcessRow> {
    let q = query.trim().to_ascii_lowercase();
    let mut out: Vec<&ProcessRow> = rows.iter().filter(|p| row_matches(p, &q, filter)).collect();
    out.sort_by(|a, b| process_ord(a, b, sort, dir));
    out
}

/// Flatten a parent/child tree.
///
/// A row that fails the query or class filter stays visible when one of its
/// descendants matches, so the branch does not detach. Siblings use the same
/// sort as [`visible_rows`]. `collapsed` hides descendants but keeps the parent.
/// Cycles and missing parents become roots. Duplicate pids keep the first row.
pub fn visible_tree<'a>(
    rows: &'a [ProcessRow],
    query: &str,
    filter: ClassFilter,
    sort: SortColumn,
    dir: SortDir,
    collapsed: &[u32],
) -> Vec<TreeRow<'a>> {
    let q = query.trim().to_ascii_lowercase();
    let by_pid = pid_index(rows);
    let mut included: std::collections::HashSet<u32> = std::collections::HashSet::new();
    for row in rows {
        if !row_matches(row, &q, filter) || !by_pid.contains_key(&row.pid) {
            continue;
        }
        let mut cursor = row.pid;
        let mut guard = std::collections::HashSet::new();
        loop {
            if !guard.insert(cursor) {
                break;
            }
            included.insert(cursor);
            let Some(parent) = by_pid.get(&cursor).and_then(|&i| rows.get(i)).map(|p| p.parent_pid) else {
                break;
            };
            if parent == 0 || parent == cursor || !by_pid.contains_key(&parent) {
                break;
            }
            cursor = parent;
        }
    }

    let children = child_pids(rows, &by_pid);
    let mut kids_of = std::collections::HashMap::<u32, Vec<u32>>::new();
    for (&parent, kids) in &children {
        if !included.contains(&parent) {
            continue;
        }
        let mut kept: Vec<u32> = kids.iter().copied().filter(|pid| included.contains(pid)).collect();
        kept.sort_by(|&a, &b| {
            let left = &rows[by_pid[&a]];
            let right = &rows[by_pid[&b]];
            process_ord(left, right, sort, dir)
        });
        kept.dedup();
        if !kept.is_empty() {
            kids_of.insert(parent, kept);
        }
    }

    let mut roots: Vec<u32> = included
        .iter()
        .copied()
        .filter(|&pid| {
            let parent = rows[by_pid[&pid]].parent_pid;
            parent == 0 || parent == pid || !included.contains(&parent)
        })
        .collect();
    // A parent cycle has no node with a missing parent. Elect the lowest pid
    // in each leftover component so the walk still terminates.
    let mut reachable = std::collections::HashSet::new();
    let mut mark = roots.clone();
    while let Some(pid) = mark.pop() {
        if !reachable.insert(pid) {
            continue;
        }
        if let Some(kids) = kids_of.get(&pid) {
            mark.extend(kids.iter().copied());
        }
    }
    let mut leftover: Vec<u32> = included.iter().copied().filter(|pid| !reachable.contains(pid)).collect();
    while !leftover.is_empty() {
        let start = leftover.iter().copied().min().unwrap_or(0);
        roots.push(start);
        let mut mark = vec![start];
        while let Some(pid) = mark.pop() {
            if !reachable.insert(pid) {
                continue;
            }
            if let Some(kids) = kids_of.get(&pid) {
                mark.extend(kids.iter().copied());
            }
        }
        leftover.retain(|pid| !reachable.contains(pid));
    }
    roots.sort_by(|&a, &b| process_ord(&rows[by_pid[&a]], &rows[by_pid[&b]], sort, dir));
    roots.dedup();

    let collapsed: std::collections::HashSet<u32> = collapsed.iter().copied().collect();
    let mut out = Vec::new();
    let mut stack: Vec<(u32, u16)> = roots.into_iter().rev().map(|pid| (pid, 0u16)).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some((pid, depth)) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        let Some(&index) = by_pid.get(&pid) else {
            continue;
        };
        let kids = kids_of.get(&pid).map(Vec::as_slice).unwrap_or(&[]);
        out.push(TreeRow { process: &rows[index], depth, has_children: !kids.is_empty() });
        if collapsed.contains(&pid) {
            continue;
        }
        let next_depth = depth.saturating_add(1);
        for &kid in kids.iter().rev() {
            stack.push((kid, next_depth));
        }
    }
    out
}

/// Filter + sort, then keep at most [`PROCESS_TABLE_CAP`] rows.
///
/// Returns `(shown_rows, total_after_filter)` so the UI can render a "Showing N of M" footer.
pub fn capped_visible_rows<'a>(
    rows: &'a [ProcessRow],
    query: &str,
    filter: ClassFilter,
    sort: SortColumn,
    dir: SortDir,
) -> (Vec<&'a ProcessRow>, usize) {
    let all = visible_rows(rows, query, filter, sort, dir);
    let total = all.len();
    let shown = if total > PROCESS_TABLE_CAP { all.into_iter().take(PROCESS_TABLE_CAP).collect() } else { all };
    (shown, total)
}

/// [`visible_tree`], then keep at most [`PROCESS_TABLE_CAP`] flattened rows.
///
/// `total` counts rows after collapse, before the cap, matching the list footer.
pub fn capped_visible_tree<'a>(
    rows: &'a [ProcessRow],
    query: &str,
    filter: ClassFilter,
    sort: SortColumn,
    dir: SortDir,
    collapsed: &[u32],
) -> (Vec<TreeRow<'a>>, usize) {
    let all = visible_tree(rows, query, filter, sort, dir, collapsed);
    let total = all.len();
    let shown = if total > PROCESS_TABLE_CAP { all.into_iter().take(PROCESS_TABLE_CAP).collect() } else { all };
    (shown, total)
}

/// Stable family id for Groups view.
///
/// Uses the executable basename when present, otherwise the process name. The
/// token is lowercased and a trailing `.exe` is stripped so `Cursor.exe` and
/// `cursor` land in the same family.
pub fn family_key(row: &ProcessRow) -> String {
    let raw = if !row.exe.trim().is_empty() {
        std::path::Path::new(row.exe.trim())
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| row.name.clone())
    } else {
        row.name.clone()
    };
    normalize_family_token(&raw)
}

fn normalize_family_token(raw: &str) -> String {
    let mut key = raw.trim().to_ascii_lowercase();
    if let Some(stripped) = key.strip_suffix(".exe") {
        key = stripped.to_string();
    }
    if key.is_empty() { "unknown".into() } else { key }
}

/// Aggregated totals for one executable family.
#[derive(Clone, Debug, PartialEq)]
pub struct FamilyHeader {
    pub key: String,
    pub name: String,
    pub count: usize,
    pub cpu: f32,
    pub ram_bytes: u64,
    pub gpu: f32,
    pub network_bps: u64,
    pub disk_bps: u64,
    min_pid: u32,
}

/// One Groups-view row: a family header or a process under it.
#[derive(Clone, Copy, Debug)]
pub enum GroupedRow<'list, 'a> {
    Family(&'list FamilyHeader),
    Process(&'a ProcessRow),
}

/// Owned Groups-view snapshot. Headers stay alive for [`GroupedRow`] borrows.
#[derive(Clone, Debug)]
pub struct GroupedList<'a> {
    headers: Vec<FamilyHeader>,
    entries: Vec<GroupedEntry>,
    processes: Vec<&'a ProcessRow>,
}

#[derive(Clone, Copy, Debug)]
enum GroupedEntry {
    Family(usize),
    Process(usize),
}

impl<'a> GroupedList<'a> {
    /// Flattened header + process rows in paint order.
    pub fn rows(&self) -> Vec<GroupedRow<'_, 'a>> {
        self.entries
            .iter()
            .map(|entry| match *entry {
                GroupedEntry::Family(i) => GroupedRow::Family(&self.headers[i]),
                GroupedEntry::Process(i) => GroupedRow::Process(self.processes[i]),
            })
            .collect()
    }

    /// Process rows in paint order (headers skipped; collapsed children skipped).
    pub fn processes(&self) -> &[&'a ProcessRow] {
        &self.processes
    }

    /// Family headers in paint order.
    pub fn headers(&self) -> &[FamilyHeader] {
        &self.headers
    }
}

struct FamilyBucket<'a> {
    header: FamilyHeader,
    children: Vec<&'a ProcessRow>,
}

fn family_header_ord(a: &FamilyHeader, b: &FamilyHeader, sort: SortColumn, dir: SortDir) -> std::cmp::Ordering {
    let ord = match sort {
        SortColumn::Name | SortColumn::Cmd => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
        SortColumn::Pid => a.min_pid.cmp(&b.min_pid),
        SortColumn::Cpu => a.cpu.partial_cmp(&b.cpu).unwrap_or(std::cmp::Ordering::Equal),
        SortColumn::Ram => a.ram_bytes.cmp(&b.ram_bytes),
        SortColumn::Gpu => a.gpu.partial_cmp(&b.gpu).unwrap_or(std::cmp::Ordering::Equal),
        SortColumn::Network => a.network_bps.cmp(&b.network_bps),
        SortColumn::Disk => a.disk_bps.cmp(&b.disk_bps),
    };
    let ordered = match dir {
        SortDir::Asc => ord,
        SortDir::Desc => ord.reverse(),
    };
    ordered.then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())).then_with(|| a.key.cmp(&b.key))
}

/// Filter, bucket by [`family_key`], and flatten family headers plus children.
///
/// Children inside a family use the same sort as [`visible_rows`]. Families sort
/// by the aggregate of the active metric (name/cmd use the family display name;
/// pid uses the lowest pid). `collapsed` hides children and keeps the header.
pub fn visible_grouped<'a>(
    rows: &'a [ProcessRow],
    query: &str,
    filter: ClassFilter,
    sort: SortColumn,
    dir: SortDir,
    collapsed: &[String],
) -> GroupedList<'a> {
    let q = query.trim().to_ascii_lowercase();
    let collapsed: std::collections::HashSet<&str> = collapsed.iter().map(String::as_str).collect();
    let mut buckets: std::collections::BTreeMap<String, FamilyBucket<'a>> = std::collections::BTreeMap::new();
    for row in rows.iter().filter(|p| row_matches(p, &q, filter)) {
        let key = family_key(row);
        let bucket = buckets.entry(key.clone()).or_insert_with(|| FamilyBucket {
            header: FamilyHeader {
                key,
                name: row.name.clone(),
                count: 0,
                cpu: 0.0,
                ram_bytes: 0,
                gpu: 0.0,
                network_bps: 0,
                disk_bps: 0,
                min_pid: row.pid,
            },
            children: Vec::new(),
        });
        bucket.header.count += 1;
        bucket.header.cpu += row.cpu;
        bucket.header.ram_bytes = bucket.header.ram_bytes.saturating_add(row.ram_bytes);
        bucket.header.gpu += row.gpu;
        bucket.header.network_bps = bucket.header.network_bps.saturating_add(row.network_bps);
        bucket.header.disk_bps = bucket.header.disk_bps.saturating_add(row.disk_bps);
        bucket.header.min_pid = bucket.header.min_pid.min(row.pid);
        bucket.children.push(row);
    }

    let mut families: Vec<FamilyBucket<'a>> = buckets.into_values().collect();
    for family in &mut families {
        family.children.sort_by(|a, b| process_ord(a, b, sort, dir));
        if let Some(first) = family.children.first() {
            family.header.name = first.name.clone();
        }
    }
    families.sort_by(|a, b| family_header_ord(&a.header, &b.header, sort, dir));

    let mut headers = Vec::with_capacity(families.len());
    let mut entries = Vec::new();
    let mut processes = Vec::new();
    for family in families {
        let header_index = headers.len();
        let hide_children = collapsed.contains(family.header.key.as_str());
        headers.push(family.header);
        entries.push(GroupedEntry::Family(header_index));
        if hide_children {
            continue;
        }
        for child in family.children {
            let process_index = processes.len();
            processes.push(child);
            entries.push(GroupedEntry::Process(process_index));
        }
    }
    GroupedList { headers, entries, processes }
}

/// [`visible_grouped`], then keep at most [`PROCESS_TABLE_CAP`] process rows.
///
/// Headers do not count toward the cap. Collapsed children are omitted from
/// both `shown_processes` and `total_processes`, matching the tree footer.
pub fn capped_visible_grouped<'a>(
    rows: &'a [ProcessRow],
    query: &str,
    filter: ClassFilter,
    sort: SortColumn,
    dir: SortDir,
    collapsed: &[String],
) -> (GroupedList<'a>, usize, usize) {
    let all = visible_grouped(rows, query, filter, sort, dir, collapsed);
    let total = all.processes.len();
    if total <= PROCESS_TABLE_CAP {
        return (all, total, total);
    }

    let mut headers = Vec::new();
    let mut entries = Vec::new();
    let mut processes = Vec::new();
    let mut shown = 0usize;
    let mut current_header: Option<FamilyHeader> = None;
    for row in all.rows() {
        match row {
            GroupedRow::Family(header) => {
                if shown >= PROCESS_TABLE_CAP {
                    break;
                }
                current_header = Some(header.clone());
                // Collapsed families emit a header and no processes. Keep those
                // headers while the process cap still has room.
                if collapsed.iter().any(|key| key == &header.key) {
                    let index = headers.len();
                    headers.push(header.clone());
                    entries.push(GroupedEntry::Family(index));
                    current_header = None;
                }
            }
            GroupedRow::Process(process) => {
                if shown >= PROCESS_TABLE_CAP {
                    break;
                }
                if let Some(header) = current_header.take() {
                    let index = headers.len();
                    headers.push(header);
                    entries.push(GroupedEntry::Family(index));
                }
                let index = processes.len();
                processes.push(process);
                entries.push(GroupedEntry::Process(index));
                shown += 1;
            }
        }
    }
    (GroupedList { headers, entries, processes }, shown, total)
}

/// Tab-separated process table (header + rows) for clipboard export.
///
/// Uses the same columns as the Processes table. `cmd` is normalized and tabs/newlines stripped
/// so each process stays on one TSV line.
pub fn processes_tsv(rows: &[&ProcessRow]) -> String {
    let mut out = String::from("Process\tPID\tCPU\tRAM\tGPU\tNetwork\tDisk\tCommand\n");
    for p in rows {
        let cmd = tsv_cell(&normalize_cmd(&p.cmd));
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            tsv_cell(&p.name),
            p.pid,
            format_pct(p.cpu),
            format_bytes(p.ram_bytes),
            format_pct(p.gpu),
            format_rate(p.network_bps),
            format_rate(p.disk_bps),
            cmd
        ));
    }
    out
}

fn tsv_cell(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

/// Comma-separated process table (header + rows) for clipboard export.
///
/// Uses the same columns as the Processes table. `cmd` is normalized. Cells that
/// contain a comma, quote, or newline are quoted, and internal quotes are doubled
/// (RFC 4180).
pub fn processes_csv(rows: &[&ProcessRow]) -> String {
    let mut out = String::from("Process,PID,CPU,RAM,GPU,Network,Disk,Command\n");
    for p in rows {
        let cmd = csv_cell(&normalize_cmd(&p.cmd));
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            csv_cell(&p.name),
            p.pid,
            csv_cell(&format_pct(p.cpu)),
            csv_cell(&format_bytes(p.ram_bytes)),
            csv_cell(&format_pct(p.gpu)),
            csv_cell(&format_rate(p.network_bps)),
            csv_cell(&format_rate(p.disk_bps)),
            cmd
        ));
    }
    out
}

fn csv_cell(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) { format!("\"{}\"", value.replace('"', "\"\"")) } else { value.to_string() }
}

/// Format bytes as a short human string (`3.84 GB`).
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let n = bytes as f64;
    if n >= GIB {
        format!("{:.2} GB", n / GIB)
    } else if n >= MIB {
        format!("{:.1} MB", n / MIB)
    } else if n >= KIB {
        format!("{:.0} KB", n / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// Format a throughput rate (`12.4 MB/s`).
pub fn format_rate(bps: u64) -> String {
    format!("{}/s", format_bytes(bps))
}

/// Format a percent with one decimal (`14.2%`).
pub fn format_pct(v: f32) -> String {
    format!("{v:.1}%")
}

/// Wall-clock span covered by one sparkline buffer at the given sample interval.
///
/// With [`HISTORY_LEN`] = 32 and Settings chips 0.5 / 1.0 / 2.0 this is 16s / 32s / 64s.
pub fn history_window_secs(sample_secs: f64) -> u64 {
    (HISTORY_LEN as f64 * sample_secs).round() as u64
}

/// Axis label for the oldest sample in a sparkline (`16s ago`).
pub fn history_ago_label(sample_secs: f64) -> String {
    format!("{}s ago", history_window_secs(sample_secs))
}

/// Flatten control characters / newlines so cmd cells stay single-line.
pub fn normalize_cmd(cmd: &str) -> String {
    let mut out = String::with_capacity(cmd.len().min(1024));
    let mut prev_space = false;
    for ch in cmd.chars() {
        if out.len() >= 1000 {
            out.push('…');
            break;
        }
        let c = if ch.is_control() { ' ' } else { ch };
        if c.is_whitespace() {
            if prev_space {
                continue;
            }
            prev_space = true;
            out.push(' ');
        } else {
            prev_space = false;
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn sort_column_all_ids_round_trip_and_labels() {
        assert_eq!(
            SortColumn::ALL,
            [
                SortColumn::Name,
                SortColumn::Pid,
                SortColumn::Cpu,
                SortColumn::Ram,
                SortColumn::Gpu,
                SortColumn::Network,
                SortColumn::Disk,
                SortColumn::Cmd,
            ]
        );
        assert_eq!(default_process_columns(), SortColumn::ALL);
        for col in SortColumn::ALL {
            assert_eq!(SortColumn::from_file_id(col.file_id()), Some(col));
            assert!(!col.label().is_empty());
        }
        assert_eq!(SortColumn::Name.label(), "Process");
        assert_eq!(SortColumn::Cmd.label(), "Command");
        assert_eq!(SortColumn::from_file_id("CMD"), None);
        assert_eq!(SortColumn::from_file_id(""), None);
    }

    #[test]
    fn normalize_process_columns_pins_name_and_cmd() {
        assert_eq!(normalize_process_columns(Vec::new()), vec![SortColumn::Name]);
        assert_eq!(
            normalize_process_columns(vec![SortColumn::Cpu, SortColumn::Pid, SortColumn::Cpu]),
            vec![SortColumn::Name, SortColumn::Cpu, SortColumn::Pid]
        );
        assert_eq!(
            normalize_process_columns(vec![SortColumn::Cmd, SortColumn::Gpu, SortColumn::Name]),
            vec![SortColumn::Name, SortColumn::Gpu, SortColumn::Cmd]
        );
        assert_eq!(normalize_process_columns(default_process_columns()), default_process_columns());
    }

    #[test]
    fn insert_visible_position_follows_all_predecessors() {
        let hidden_gpu = vec![
            SortColumn::Name,
            SortColumn::Pid,
            SortColumn::Cpu,
            SortColumn::Ram,
            SortColumn::Network,
            SortColumn::Disk,
            SortColumn::Cmd,
        ];
        assert_eq!(insert_visible_position(&hidden_gpu, SortColumn::Gpu), default_process_columns());

        let name_and_cmd = vec![SortColumn::Name, SortColumn::Cmd];
        assert_eq!(insert_visible_position(&name_and_cmd, SortColumn::Disk), vec![SortColumn::Name, SortColumn::Disk, SortColumn::Cmd]);

        let custom = vec![SortColumn::Name, SortColumn::Gpu, SortColumn::Pid, SortColumn::Cmd];
        assert_eq!(
            insert_visible_position(&custom, SortColumn::Cpu),
            vec![SortColumn::Name, SortColumn::Gpu, SortColumn::Pid, SortColumn::Cpu, SortColumn::Cmd]
        );

        let no_cmd = vec![SortColumn::Name, SortColumn::Cpu];
        assert_eq!(insert_visible_position(&no_cmd, SortColumn::Cmd), vec![SortColumn::Name, SortColumn::Cpu, SortColumn::Cmd]);
        assert_eq!(insert_visible_position(&no_cmd, SortColumn::Name), vec![SortColumn::Name, SortColumn::Cpu]);
    }

    #[test]
    fn filter_by_class_and_query() {
        let rows = seed_processes();
        let apps = visible_rows(&rows, "", ClassFilter::Only(ProcessClass::App), SortColumn::Name, SortDir::Asc);
        assert!(apps.iter().all(|p| p.class == ProcessClass::App));
        assert!(apps.iter().any(|p| p.pid == 48210));

        let by_pid = visible_rows(&rows, "48210", ClassFilter::All, SortColumn::Pid, SortDir::Asc);
        assert_eq!(by_pid.len(), 1);
        assert_eq!(by_pid[0].name, "cursor");

        let by_cmd = visible_rows(&rows, "pipewire", ClassFilter::All, SortColumn::Name, SortDir::Asc);
        assert!(by_cmd.iter().any(|p| p.name == "pipewire"));
    }

    #[test]
    fn file_location_command_selects_the_parent_or_reports_a_missing_path() {
        assert!(file_location_command("").is_err());
        assert!(file_location_command("   ").is_err());
        let command = file_location_command("/usr/bin/cursor").expect("plan");
        #[cfg(windows)]
        {
            assert_eq!(command.program, r"C:\Windows\explorer.exe");
            assert_eq!(command.arg, "/select,/usr/bin/cursor");
        }
        #[cfg(target_os = "macos")]
        {
            assert_eq!(command.program, "/usr/bin/open");
            assert_eq!(command.arg, "/usr/bin");
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            assert_eq!(command.program, "/usr/bin/xdg-open");
            assert_eq!(command.arg, "/usr/bin");
        }
        let kept = file_location_command("  /usr/bin/cursor").expect("non-blank path is not trimmed");
        assert!(kept.arg.contains("  /usr/bin/cursor") || kept.arg.starts_with("  /usr/bin"));
    }

    #[test]
    fn seed_exe_copies_path_tokens_only() {
        let rows = seed_processes();
        assert_eq!(rows.iter().find(|row| row.name == "cursor").map(|row| row.exe.as_str()), Some("/usr/lib/cursor/cursor"));
        assert_eq!(rows.iter().find(|row| row.name == "node").map(|row| row.exe.as_str()), Some(""));
        assert_eq!(rows.iter().find(|row| row.name == "cargo").map(|row| row.exe.as_str()), Some(""));
    }

    #[test]
    fn sort_cpu_desc_puts_cargo_first() {
        let rows = seed_processes();
        let sorted = visible_rows(&rows, "", ClassFilter::All, SortColumn::Cpu, SortDir::Desc);
        assert_eq!(sorted[0].pid, 9901);
    }

    #[test]
    fn sort_disk_desc_puts_cargo_first() {
        let rows = seed_processes();
        let sorted = visible_rows(&rows, "", ClassFilter::All, SortColumn::Disk, SortDir::Desc);
        assert_eq!(sorted[0].pid, 9901);
        assert!(sorted[0].disk_bps >= sorted[1].disk_bps);
    }

    #[test]
    fn cpu_gpu_bar_fill_stays_on_a_fixed_percent_scale() {
        assert!((bar_fill(50.0, 100.0) - 0.5).abs() < 1e-5);
        assert!((bar_fill(2.0, 100.0) - 0.02).abs() < 1e-5);
        assert_eq!(bar_fill(140.0, 100.0), 1.0);
        assert_eq!(bar_fill(0.0, 100.0), 0.0);
        assert_eq!(bar_fill(-3.0, 100.0), 0.0);
        assert_eq!(bar_fill(f32::NAN, 100.0), 0.0);
        // A quiet series would fill the track if the scale were the sample max.
        let quiet_max = [2.0_f32, 1.5, 2.0].into_iter().fold(0.01_f32, f32::max);
        assert!(bar_fill(2.0, quiet_max) > 0.9);
        assert!(bar_fill(2.0, 100.0) < 0.05);
    }

    #[test]
    fn vram_history_tracks_commitment_not_ram() {
        let sample = MockSource::new().peek();
        let commit = vram_commit_pct(sample.gpu_memory_used, sample.gpu_memory_total);
        assert!((sample.vram_history[HISTORY_LEN - 1] - commit).abs() < 1e-3);
        assert!((sample.memory_history[HISTORY_LEN - 1] - sample.memory_ratio()).abs() < 1e-3);
        assert_ne!(sample.vram_history[HISTORY_LEN - 1].to_bits(), sample.memory_history[HISTORY_LEN - 1].to_bits());
        assert_eq!(vram_commit_pct(1, 0), 0.0);
    }

    #[test]
    fn mock_exposes_disk_rates_and_measured_provenance() {
        let sample = MockSource::new().peek();
        assert!(sample.disk_total_bps() > 0);
        assert_eq!(sample.process_disk_provenance, Provenance::Measured);
        assert_eq!(sample.process_disk_provenance.disk_detail(), "sysinfo process I/O counters");
        assert!(sample.processes.iter().any(|p| p.disk_bps > 0));
        let read: u64 = sample.disks.iter().map(|d| d.read_bps).sum();
        let write: u64 = sample.disks.iter().map(|d| d.written_bps).sum();
        assert_eq!(read, sample.disk_read_bps);
        assert_eq!(write, sample.disk_write_bps);
        assert_eq!(sample.disk_histories.len(), sample.disks.len());
    }

    #[test]
    fn keep_last_nonempty_holds_a_transient_empty_collect() {
        let (kept, stale) = keep_last_nonempty(vec!["spooler"], Vec::<&str>::new());
        assert!(stale);
        assert_eq!(kept, vec!["spooler"]);
        let (kept, stale) = keep_last_nonempty(vec!["spooler"], vec!["fax"]);
        assert!(!stale);
        assert_eq!(kept, vec!["fax"]);
        let (kept, stale) = keep_last_nonempty(Vec::<&str>::new(), Vec::new());
        assert!(!stale);
        assert!(kept.is_empty());
    }

    #[test]
    fn failed_sysinfo_init_keeps_mock_sample_and_reason() {
        let err = SysinfoInitError { component: "Gpus", message: "no adapter".into() };
        assert_eq!(err.to_string(), "Gpus: no adapter");
        let src = LiveSource::recover(Err(err));
        assert_eq!(src.backend_label(), "Mock");
        assert_eq!(src.fallback_reason(), Some("Gpus: no adapter"));
        assert_eq!(src.peek().hostname, "workstation-01");
        assert!(LiveSource::mock().fallback_reason().is_none());
    }

    #[test]
    fn end_task_removes_row() {
        let mut src = MockSource::new();
        assert!(src.peek().process(48210).is_some());
        assert_eq!(src.end_task(48210), EndTaskOutcome::Ok);
        let sample = src.peek();
        assert!(sample.process(48210).is_none());
        assert!(!sample.processes.is_empty());
    }

    #[test]
    fn end_task_simulated_failure_keeps_row() {
        let mut src = MockSource::new();
        src.fail_end(48210, EndTaskOutcome::ElevationRequired);
        assert_eq!(src.end_task(48210), EndTaskOutcome::ElevationRequired);
        assert!(src.peek().process(48210).is_some());

        src.fail_end(48210, EndTaskOutcome::Failed);
        assert_eq!(src.end_task(48210), EndTaskOutcome::Failed);
        assert!(src.peek().process(48210).is_some());

        src.fail_end(48210, EndTaskOutcome::Ok);
        assert_eq!(src.end_task(48210), EndTaskOutcome::Ok);
        assert!(src.peek().process(48210).is_none());
    }

    #[test]
    fn mock_service_start_stop_enable() {
        let mut src = MockSource::new();
        assert_eq!(src.start_service("Fax"), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().service("Fax").map(|s| s.status), Some(ServiceStatus::Running));
        assert_eq!(src.start_service("Fax"), ServiceActionOutcome::Failed);
        assert_eq!(src.stop_service("Fax"), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().service("Fax").map(|s| s.status), Some(ServiceStatus::Stopped));
        assert_eq!(src.stop_service("Fax"), ServiceActionOutcome::Failed);
        assert_eq!(src.enable_service("RemoteRegistry", true), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().service("RemoteRegistry").map(|s| s.start_type), Some(ServiceStartType::Automatic));
        assert_eq!(src.enable_service("missing-svc", true), ServiceActionOutcome::Failed);
    }

    #[test]
    fn set_service_start_type_manual_disabled_and_elevation() {
        let mut src = MockSource::new();
        assert_eq!(src.set_service_start_type("Spooler", ServiceStartType::Manual), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().service("Spooler").map(|s| s.start_type), Some(ServiceStartType::Manual));
        assert_eq!(src.enable_service("Spooler", true), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().service("Spooler").map(|s| s.start_type), Some(ServiceStartType::Automatic));
        assert_eq!(src.set_service_start_type("Spooler", ServiceStartType::Boot), ServiceActionOutcome::Failed);
        assert_eq!(src.peek().service("Spooler").map(|s| s.start_type), Some(ServiceStartType::Automatic));
        src.fail_start_type(ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.set_service_start_type("Spooler", ServiceStartType::Disabled), ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.peek().service("Spooler").map(|s| s.start_type), Some(ServiceStartType::Automatic));
        assert_eq!(src.set_service_start_type("Spooler", ServiceStartType::Disabled), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().service("Spooler").map(|s| s.start_type), Some(ServiceStartType::Disabled));
    }

    #[test]
    fn mock_priority_is_stored_and_a_failure_is_one_shot() {
        let mut src = MockSource::new();
        let pid = src.peek().processes[0].pid;
        assert_eq!(src.peek().process(pid).and_then(|row| row.priority), Some(ProcessPriority::Normal));
        assert_eq!(src.set_process_priority(pid, ProcessPriority::High), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().process(pid).and_then(|row| row.priority), Some(ProcessPriority::High));
        assert_eq!(src.set_process_priority(pid, ProcessPriority::Realtime), ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.peek().process(pid).and_then(|row| row.priority), Some(ProcessPriority::High));
        src.fail_priority(ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.set_process_priority(pid, ProcessPriority::Idle), ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.peek().process(pid).and_then(|row| row.priority), Some(ProcessPriority::High));
        assert_eq!(src.set_process_priority(pid, ProcessPriority::Idle), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().process(pid).and_then(|row| row.priority), Some(ProcessPriority::Idle));
        assert_eq!(src.set_process_priority(9_999_999, ProcessPriority::Normal), ServiceActionOutcome::Failed);
    }

    #[test]
    fn mock_efficiency_mode_is_stored_per_pid_and_a_failure_is_one_shot() {
        let mut src = MockSource::new();
        let pid = src.peek().processes[0].pid;
        let other = src.peek().processes[1].pid;
        assert_eq!(src.peek().process(pid).and_then(|row| row.efficiency_mode), Some(false));
        assert_eq!(src.set_process_efficiency_mode(pid, true), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().process(pid).and_then(|row| row.efficiency_mode), Some(true));
        assert_eq!(src.peek().process(other).and_then(|row| row.efficiency_mode), Some(false));
        assert_eq!(src.set_process_efficiency_mode(pid, false), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().process(pid).and_then(|row| row.efficiency_mode), Some(false));

        src.fail_efficiency_mode(ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.set_process_efficiency_mode(pid, true), ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.peek().process(pid).and_then(|row| row.efficiency_mode), Some(false));
        assert_eq!(src.set_process_efficiency_mode(pid, true), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().process(pid).and_then(|row| row.efficiency_mode), Some(true));
        assert_eq!(src.set_process_efficiency_mode(9_999_999, true), ServiceActionOutcome::Failed);
    }

    #[test]
    fn mock_affinity_is_stored_per_pid_and_a_failure_is_one_shot() {
        let mut src = MockSource::new();
        let pid = src.peek().processes[0].pid;
        let other = src.peek().processes[1].pid;
        assert_eq!(src.peek().process(pid).and_then(|row| row.affinity), Some(all_cpus_mask(8)));
        assert_eq!(src.set_process_affinity(pid, 0b0011), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().process(pid).and_then(|row| row.affinity), Some(0b0011));
        assert_eq!(src.peek().process(other).and_then(|row| row.affinity), Some(all_cpus_mask(8)));

        src.fail_affinity(ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.set_process_affinity(pid, 0b0001), ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.peek().process(pid).and_then(|row| row.affinity), Some(0b0011));
        assert_eq!(src.set_process_affinity(pid, 0b0001), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().process(pid).and_then(|row| row.affinity), Some(0b0001));
        assert_eq!(src.set_process_affinity(pid, 0), ServiceActionOutcome::Failed);
        assert_eq!(src.set_process_affinity(9_999_999, 1), ServiceActionOutcome::Failed);
    }

    #[test]
    fn mock_dump_records_a_path_and_a_failure_is_one_shot() {
        let mut src = MockSource::new();
        let pid = src.peek().processes[0].pid;
        let path = src.create_process_dump(pid, "cursor").expect("mock dump");
        assert!(path.ends_with("cursor-48210.dmp"));
        assert_eq!(src.dumped_paths(), &[path]);

        src.fail_dump(ServiceActionOutcome::ElevationRequired);
        assert_eq!(src.create_process_dump(pid, "cursor"), Err(ServiceActionOutcome::ElevationRequired));
        assert_eq!(src.dumped_paths().len(), 1);
        assert!(src.create_process_dump(pid, "cursor").is_ok());
        assert_eq!(src.create_process_dump(9_999_999, "missing"), Err(ServiceActionOutcome::Failed));
    }

    #[test]
    fn mock_close_tcp_drops_an_established_row_and_a_failure_keeps_it() {
        let mut src = MockSource::new();
        let cursor = src.peek().sockets.iter().find(|sock| sock.process_name == "cursor").cloned().expect("cursor");
        assert!(cursor.closable());
        assert_eq!(src.close_tcp_connection(cursor.pid, &cursor.local_addr, &cursor.remote_addr), ServiceActionOutcome::Ok);
        assert!(src.peek().sockets.iter().all(|sock| sock.pid != cursor.pid));
        assert_eq!(src.closed_sockets(), &[(cursor.local_addr.clone(), cursor.remote_addr.clone())]);
        assert_eq!(
            src.close_tcp_connection(cursor.pid, &cursor.local_addr, &cursor.remote_addr),
            ServiceActionOutcome::Ok,
            "a missing row is already closed"
        );

        let firefox = src.peek().sockets.iter().find(|sock| sock.process_name == "firefox").cloned().expect("firefox");
        src.fail_close_tcp(ServiceActionOutcome::ElevationRequired);
        assert_eq!(
            src.close_tcp_connection(firefox.pid, &firefox.local_addr, &firefox.remote_addr),
            ServiceActionOutcome::ElevationRequired
        );
        assert!(src.peek().sockets.iter().any(|sock| sock.pid == firefox.pid));
        assert_eq!(src.close_tcp_connection(firefox.pid, &firefox.local_addr, &firefox.remote_addr), ServiceActionOutcome::Ok);
        assert!(src.peek().sockets.iter().all(|sock| sock.pid != firefox.pid));

        let listen = src.peek().sockets.iter().find(|sock| sock.process_name == "dockerd").cloned().expect("dockerd");
        assert_eq!(src.close_tcp_connection(listen.pid, &listen.local_addr, &listen.remote_addr), ServiceActionOutcome::Failed);
        assert!(src.peek().sockets.iter().any(|sock| sock.pid == listen.pid));
    }

    #[test]
    fn mock_service_restart_running_and_stopped() {
        let mut src = MockSource::new();
        let before_pid = src.peek().service("Spooler").and_then(|s| s.pid);
        assert_eq!(src.restart_service("Spooler"), ServiceActionOutcome::Pending);
        assert_eq!(src.peek().service("Spooler").map(|s| s.status), Some(ServiceStatus::StopPending));
        assert_ne!(src.peek().service("Spooler").and_then(|s| s.pid), None);
        assert_eq!(src.poll_service_restart(), Some(ServiceActionOutcome::Ok));
        let after = src.peek();
        let spooler = after.service("Spooler").expect("Spooler");
        assert_eq!(spooler.status, ServiceStatus::Running);
        assert!(spooler.pid.is_some());
        assert_ne!(spooler.pid, before_pid);
        assert!(src.poll_service_restart().is_none());

        assert_eq!(src.restart_service("Fax"), ServiceActionOutcome::Ok);
        assert_eq!(src.peek().service("Fax").map(|s| s.status), Some(ServiceStatus::Running));
        assert_eq!(src.restart_service("missing-svc"), ServiceActionOutcome::Failed);
    }

    #[test]
    fn sample_drifts_without_losing_pids() {
        let mut src = MockSource::new();
        let before = src.peek();
        let after = src.sample(1.0);
        assert_eq!(before.processes.len(), after.processes.len());
        assert_ne!(before.cpu, after.cpu);
    }

    #[test]
    fn mock_exposes_interfaces_and_cores() {
        let sample = MockSource::new().peek();
        assert!(!sample.interfaces.is_empty());
        assert_eq!(sample.cpu_cores, sample.per_core.len());
        assert!(sample.iface("enp5s0").is_some());
    }

    #[test]
    fn normalize_cmd_collapses_control_and_space() {
        let raw = "pwsh.exe\n-Command\t{ \"a\": 1 }";
        assert_eq!(normalize_cmd(raw), "pwsh.exe -Command { \"a\": 1 }");
    }

    #[test]
    fn machine_cpu_pct_divides_by_logical_cores() {
        assert!((machine_cpu_pct(103.2, 12) - 8.6).abs() < 0.001);
        assert_eq!(machine_cpu_pct(100.0, 1), 100.0);
        assert_eq!(machine_cpu_pct(50.0, 0), 50.0);
        assert_eq!(machine_cpu_pct(0.0, 12), 0.0);
        assert_eq!(machine_cpu_pct(f32::NAN, 12), 0.0);
        assert_eq!(machine_cpu_pct(2400.0, 12), 100.0);
    }

    #[test]
    fn history_window_follows_sample_interval() {
        assert_eq!(history_window_secs(0.5), 16);
        assert_eq!(history_window_secs(1.0), 32);
        assert_eq!(history_window_secs(2.0), 64);
        assert_eq!(history_ago_label(0.5), "16s ago");
        assert_eq!(history_ago_label(2.0), "64s ago");
    }

    #[test]
    fn processes_tsv_includes_header_and_normalized_cmd() {
        let rows = seed_processes();
        let visible = visible_rows(&rows, "cursor", ClassFilter::All, SortColumn::Name, SortDir::Asc);
        let tsv = processes_tsv(&visible);
        assert!(tsv.starts_with("Process\tPID\tCPU\tRAM\tGPU\tNetwork\tDisk\tCommand\n"));
        assert!(tsv.contains("cursor\t48210\t"));
        assert!(tsv.contains("/usr/lib/cursor/cursor --type=renderer --no-sandbox"));
        assert_eq!(tsv.lines().count(), 2);
    }

    #[test]
    fn processes_csv_quotes_comma_quote_and_normalized_cmd() {
        let mut rows = seed_processes();
        rows[0].name = r#"cursor, "dev""#.into();
        rows[0].cmd = "cursor\n--type=renderer, --no-sandbox".into();
        let visible: Vec<&ProcessRow> = rows.iter().take(1).collect();
        let csv = processes_csv(&visible);
        assert!(csv.starts_with("Process,PID,CPU,RAM,GPU,Network,Disk,Command\n"));
        assert!(csv.contains("\"cursor, \"\"dev\"\"\",48210,"));
        assert!(csv.contains("\"cursor --type=renderer, --no-sandbox\""));
        assert_eq!(csv.lines().count(), 2);
    }

    #[test]
    fn capped_visible_rows_under_exact_and_over_cap() {
        let base = seed_processes();
        let (shown, total) = capped_visible_rows(&base, "", ClassFilter::All, SortColumn::Pid, SortDir::Asc);
        assert_eq!(total, base.len());
        assert_eq!(shown.len(), base.len());
        assert!(total < PROCESS_TABLE_CAP);

        let mut many = Vec::with_capacity(PROCESS_TABLE_CAP);
        for i in 0..PROCESS_TABLE_CAP {
            let mut row = base[0].clone();
            row.pid = 10_000 + i as u32;
            row.name = format!("proc-{i}");
            many.push(row);
        }
        let (shown, total) = capped_visible_rows(&many, "", ClassFilter::All, SortColumn::Pid, SortDir::Asc);
        assert_eq!(total, PROCESS_TABLE_CAP);
        assert_eq!(shown.len(), PROCESS_TABLE_CAP);

        let mut over = many;
        for i in 0..25 {
            let mut row = base[0].clone();
            row.pid = 20_000 + i as u32;
            row.name = format!("extra-{i}");
            over.push(row);
        }
        let (shown, total) = capped_visible_rows(&over, "", ClassFilter::All, SortColumn::Pid, SortDir::Asc);
        assert_eq!(total, PROCESS_TABLE_CAP + 25);
        assert_eq!(shown.len(), PROCESS_TABLE_CAP);
        assert_eq!(shown[0].pid, 10_000);
        assert_eq!(shown.last().map(|p| p.pid), Some(10_000 + PROCESS_TABLE_CAP as u32 - 1));
    }

    #[test]
    fn mock_run_task_adds_a_row_without_spawning() {
        let mut src = MockSource::new();
        let before = src.peek().processes.len();
        assert_eq!(src.run_task("notepad.exe readme.txt"), ServiceActionOutcome::Ok);
        let sample = src.peek();
        assert_eq!(sample.processes.len(), before + 1);
        let row = sample.processes.iter().find(|p| p.pid == 90_000).expect("synthetic run-task row");
        assert_eq!(row.name, "notepad");
        assert_eq!(row.cmd, "notepad.exe readme.txt");
        src.fail_run_task(ServiceActionOutcome::Failed);
        assert_eq!(src.run_task("calc.exe"), ServiceActionOutcome::Failed);
        assert!(src.peek().process(90_001).is_none());
        assert_eq!(src.run_task("   "), ServiceActionOutcome::Failed);
    }

    #[test]
    fn mock_exposes_seeded_sockets() {
        let sample = MockSource::new().peek();
        assert!(!sample.sockets.is_empty());
        assert!(sample.sockets.iter().any(|s| s.pid == 48210));
    }

    fn row_at(pid: u32, parent: u32, name: &str, class: ProcessClass) -> ProcessRow {
        let mut row = seed_processes().into_iter().next().expect("seed");
        row.pid = pid;
        row.parent_pid = parent;
        row.name = name.into();
        row.class = class;
        row.cmd = name.into();
        row
    }

    #[test]
    fn tree_nests_cargo_under_cursor_and_keeps_ancestors_on_search() {
        let rows = seed_processes();
        let tree = visible_tree(&rows, "", ClassFilter::All, SortColumn::Name, SortDir::Asc, &[]);
        let cursor = tree.iter().find(|r| r.process.pid == 48210).expect("cursor");
        let cargo = tree.iter().find(|r| r.process.pid == 9901).expect("cargo");
        assert_eq!(cursor.depth, 0);
        assert!(cursor.has_children);
        assert_eq!(cargo.depth, 1);
        assert!(!cargo.has_children);
        let cursor_at = tree.iter().position(|r| r.process.pid == 48210).expect("cursor idx");
        let cargo_at = tree.iter().position(|r| r.process.pid == 9901).expect("cargo idx");
        assert!(cursor_at < cargo_at);

        let found = visible_tree(&rows, "cargo", ClassFilter::All, SortColumn::Name, SortDir::Asc, &[]);
        let pids: Vec<u32> = found.iter().map(|r| r.process.pid).collect();
        assert_eq!(pids, vec![48210, 9901]);

        let collapsed = visible_tree(&rows, "", ClassFilter::All, SortColumn::Name, SortDir::Asc, &[48210]);
        assert!(collapsed.iter().all(|r| r.process.pid != 9901));
        assert!(collapsed.iter().any(|r| r.process.pid == 48210 && r.has_children));
    }

    #[test]
    fn tree_keeps_parent_that_fails_the_class_filter() {
        let rows = vec![row_at(1, 0, "init", ProcessClass::System), row_at(2, 1, "worker", ProcessClass::Background)];
        let tree = visible_tree(&rows, "", ClassFilter::Only(ProcessClass::Background), SortColumn::Pid, SortDir::Asc, &[]);
        let pids: Vec<u32> = tree.iter().map(|r| r.process.pid).collect();
        assert_eq!(pids, vec![1, 2]);
        assert_eq!(tree[1].depth, 1);
    }

    #[test]
    fn tree_cycle_emits_each_pid_once() {
        let rows = vec![row_at(2, 1, "b", ProcessClass::App), row_at(1, 2, "a", ProcessClass::App)];
        let tree = visible_tree(&rows, "", ClassFilter::All, SortColumn::Pid, SortDir::Asc, &[]);
        let pids: Vec<u32> = tree.iter().map(|r| r.process.pid).collect();
        assert_eq!(pids, vec![1, 2]);
        assert_eq!(subtree_pids(&rows, 1), vec![2, 1]);
    }

    #[test]
    fn subtree_end_removes_parent_and_child_on_mock() {
        let mut src = MockSource::new();
        let pids = subtree_pids(&src.peek().processes, 48210);
        assert_eq!(pids, vec![9901, 48210]);
        assert_eq!(src.end_tasks(&pids), EndTaskOutcome::Ok);
        let sample = src.peek();
        assert!(sample.process(48210).is_none());
        assert!(sample.process(9901).is_none());
        assert!(sample.process(3340).is_some());
    }

    #[test]
    fn end_tree_keeps_refused_pid_and_drops_the_rest() {
        let mut src = MockSource::new();
        src.fail_end(48210, EndTaskOutcome::Failed);
        let pids = subtree_pids(&src.peek().processes, 48210);
        assert_eq!(src.end_tasks(&pids), EndTaskOutcome::Failed);
        let sample = src.peek();
        assert!(sample.process(48210).is_some());
        assert!(sample.process(9901).is_none());
    }

    #[test]
    fn capped_visible_tree_stops_at_cap() {
        let mut rows = Vec::new();
        rows.push(row_at(1, 0, "root", ProcessClass::App));
        for i in 0..PROCESS_TABLE_CAP {
            rows.push(row_at(10 + i as u32, 1, "child", ProcessClass::App));
        }
        let (shown, total) = capped_visible_tree(&rows, "", ClassFilter::All, SortColumn::Pid, SortDir::Asc, &[]);
        assert_eq!(total, PROCESS_TABLE_CAP + 1);
        assert_eq!(shown.len(), PROCESS_TABLE_CAP);
        assert_eq!(shown[0].process.pid, 1);
    }

    fn family_row(pid: u32, name: &str, exe: &str, cpu: f32, ram: u64) -> ProcessRow {
        let mut row = seed_processes().into_iter().next().expect("seed");
        row.pid = pid;
        row.name = name.into();
        row.exe = exe.into();
        row.cpu = cpu;
        row.ram_bytes = ram;
        row.gpu = 0.0;
        row.network_bps = 0;
        row.disk_bps = 0;
        row.cmd = name.into();
        row.parent_pid = 0;
        row.class = ProcessClass::App;
        row
    }

    #[test]
    fn family_key_uses_exe_basename_and_falls_back_to_name() {
        let with_exe = family_row(1, "Cursor.exe", r"C:\Apps\Cursor.exe", 1.0, 10);
        assert_eq!(family_key(&with_exe), "cursor");
        let no_exe = family_row(2, "Brave.exe", "", 1.0, 10);
        assert_eq!(family_key(&no_exe), "brave");
        let unix = family_row(3, "node", "/usr/bin/node", 1.0, 10);
        assert_eq!(family_key(&unix), "node");
    }

    #[test]
    fn grouped_view_buckets_same_exe_and_sums_metrics() {
        let rows = vec![
            family_row(10, "Cursor.exe", r"C:\Apps\Cursor.exe", 4.0, 100),
            family_row(11, "Cursor.exe", r"C:\Apps\Cursor.exe", 6.0, 50),
            family_row(20, "brave.exe", r"C:\Apps\brave.exe", 2.0, 20),
        ];
        let grouped = visible_grouped(&rows, "", ClassFilter::All, SortColumn::Cpu, SortDir::Desc, &[]);
        let painted = grouped.rows();
        assert_eq!(painted.len(), 5);
        match painted[0] {
            GroupedRow::Family(header) => {
                assert_eq!(header.key, "cursor");
                assert_eq!(header.count, 2);
                assert!((header.cpu - 10.0).abs() < f32::EPSILON);
                assert_eq!(header.ram_bytes, 150);
            }
            GroupedRow::Process(_) => panic!("expected cursor family first"),
        }
        match painted[3] {
            GroupedRow::Family(header) => {
                assert_eq!(header.key, "brave");
                assert_eq!(header.count, 1);
            }
            GroupedRow::Process(_) => panic!("expected brave family"),
        }
        let pids: Vec<u32> = grouped.processes().iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![11, 10, 20]);
    }

    #[test]
    fn grouped_view_collapses_children_and_keeps_totals() {
        let rows = vec![
            family_row(10, "node.exe", r"C:\node.exe", 3.0, 30),
            family_row(11, "node.exe", r"C:\node.exe", 1.0, 10),
            family_row(20, "code.exe", r"C:\code.exe", 2.0, 20),
        ];
        let grouped = visible_grouped(&rows, "", ClassFilter::All, SortColumn::Name, SortDir::Asc, &["node".into()]);
        assert_eq!(grouped.processes().iter().map(|p| p.pid).collect::<Vec<_>>(), vec![20]);
        let node = grouped.headers().iter().find(|h| h.key == "node").expect("node family");
        assert_eq!(node.count, 2);
        assert_eq!(node.ram_bytes, 40);
        assert!(grouped.rows().iter().any(|row| matches!(row, GroupedRow::Family(h) if h.key == "node")));
        assert!(grouped.rows().iter().all(|row| !matches!(row, GroupedRow::Process(p) if p.pid == 10 || p.pid == 11)));
    }

    #[test]
    fn grouped_filter_drops_families_with_no_match() {
        let rows = vec![family_row(10, "cursor", r"C:\Cursor.exe", 1.0, 10), family_row(20, "brave", r"C:\brave.exe", 1.0, 10)];
        let grouped = visible_grouped(&rows, "brave", ClassFilter::All, SortColumn::Name, SortDir::Asc, &[]);
        assert_eq!(grouped.headers().len(), 1);
        assert_eq!(grouped.headers()[0].key, "brave");
        assert_eq!(grouped.processes().len(), 1);
    }

    #[test]
    fn capped_visible_grouped_counts_processes_not_headers() {
        let mut rows = Vec::new();
        for i in 0..PROCESS_TABLE_CAP {
            rows.push(family_row(10_000 + i as u32, &format!("proc-{i}"), "", 1.0, 10));
        }
        rows.push(family_row(30_000, "extra", "", 1.0, 10));
        let (shown, shown_n, total) = capped_visible_grouped(&rows, "", ClassFilter::All, SortColumn::Pid, SortDir::Asc, &[]);
        assert_eq!(total, PROCESS_TABLE_CAP + 1);
        assert_eq!(shown_n, PROCESS_TABLE_CAP);
        assert_eq!(shown.processes().len(), PROCESS_TABLE_CAP);
        assert_eq!(shown.headers().len(), PROCESS_TABLE_CAP);
        assert!(shown.processes().iter().all(|p| p.pid != 30_000));
    }
}
