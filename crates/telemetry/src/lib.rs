//! Process and host telemetry models for Rektor.
//!
//! No Rune dependency. Live UI talks to a [`TelemetrySource`]; desktop uses
//! [`SysinfoSource`] and falls back to [`MockSource`] when that sampler cannot
//! open. Headless tests keep [`MockSource`] directly.

#![deny(unsafe_code)]

mod process_gpu;
mod process_net;
mod services;
mod sockets;
mod startup;
mod sysinfo_source;

pub use services::{
    ServiceActionOutcome, ServiceFilter, ServiceRow, ServiceSortColumn, ServiceStartType, ServiceStatus, collect_services, filter_services,
    map_scm_error_code, parse_service_description_config, seed_services, set_service_enabled, start_service, stop_service,
    visible_services,
};
pub use sockets::{SocketRow, attach_socket_process_names, collect_sockets, filter_sockets, seed_sockets};
pub use startup::{
    StartupApp, StartupFilter, StartupImpact, StartupMeasure, StartupSortColumn, apply_startup_impact, classify_startup_impact,
    collect_startup_apps, filter_startup, parse_startup_info_xml, seed_startup_apps, visible_startup,
};
pub use sysinfo_source::{SysinfoInitError, SysinfoSource};

/// Number of sparkline samples kept for each host metric card.
pub const HISTORY_LEN: usize = 32;

/// Max process rows rendered after filter/sort (footer shows the uncapped total).
pub const PROCESS_TABLE_CAP: usize = 200;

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
    /// CPU percent of one logical core (0–100+).
    pub cpu: f32,
    pub ram_bytes: u64,
    pub gpu: f32,
    pub network_bps: u64,
    pub cmd: String,
    pub cwd: String,
    pub parent_pid: u32,
    pub threads: u32,
    /// Open file descriptors / handles when the platform exposes them.
    pub fds: Option<u32>,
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
    pub cpu_history: [f32; HISTORY_LEN],
    pub memory_history: [f32; HISTORY_LEN],
    pub gpu_history: [f32; HISTORY_LEN],
    pub network_history: [f32; HISTORY_LEN],
    pub processes: Vec<ProcessRow>,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub cpu_freq_mhz: u64,
    pub load_avg: [f32; 3],
    pub swap_used: u64,
    pub swap_total: u64,
    pub per_core: Vec<f32>,
    pub interfaces: Vec<NetIface>,
    pub hostname: String,
    pub os_version: String,
    pub gpu_name: String,
    pub gpu_memory_used: u64,
    pub gpu_memory_total: u64,
    pub startup_apps: Vec<StartupApp>,
    pub services: Vec<ServiceRow>,
    /// Live TCP/UDP sockets (empty when collection fails).
    pub sockets: Vec<SocketRow>,
    /// Provenance of per-process `ProcessRow::network_bps` for this sample.
    pub process_network_provenance: Provenance,
    /// Provenance of per-process `ProcessRow::gpu` for this sample.
    pub process_gpu_provenance: Provenance,
}

impl HostSample {
    pub fn memory_ratio(&self) -> f32 {
        if self.memory_total == 0 { 0.0 } else { (self.memory_used as f32 / self.memory_total as f32) * 100.0 }
    }

    pub fn network_total_bps(&self) -> u64 {
        self.network_up_bps.saturating_add(self.network_down_bps)
    }

    pub fn process(&self, pid: u32) -> Option<&ProcessRow> {
        self.processes.iter().find(|p| p.pid == pid)
    }

    pub fn iface(&self, name: &str) -> Option<&NetIface> {
        self.interfaces.iter().find(|i| i.name == name)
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

/// Sortable table columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Pid,
    Cpu,
    Ram,
    Gpu,
    Network,
    Cmd,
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

/// Provider of host + process samples.
pub trait TelemetrySource {
    fn sample(&mut self, dt_secs: f32) -> HostSample;
    fn end_task(&mut self, pid: u32);
    fn start_service(&mut self, name: &str) -> ServiceActionOutcome;
    fn stop_service(&mut self, name: &str) -> ServiceActionOutcome;
    fn enable_service(&mut self, name: &str, enabled: bool) -> ServiceActionOutcome;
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

    fn end_task(&mut self, pid: u32) {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.end_task(pid),
            Self::Sysinfo(s) => s.end_task(pid),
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

    fn enable_service(&mut self, name: &str, enabled: bool) -> ServiceActionOutcome {
        match self {
            Self::Mock(s) | Self::Fallback { source: s, .. } => s.enable_service(name, enabled),
            Self::Sysinfo(s) => s.enable_service(name, enabled),
        }
    }
}

/// Seeded mock provider with gentle drift. `end_task` only drops the row from the list.
#[derive(Clone, Debug)]
pub struct MockSource {
    tick: u64,
    processes: Vec<ProcessRow>,
    services: Vec<ServiceRow>,
    sockets: Vec<SocketRow>,
    cpu_history: [f32; HISTORY_LEN],
    memory_history: [f32; HISTORY_LEN],
    gpu_history: [f32; HISTORY_LEN],
    network_history: [f32; HISTORY_LEN],
    memory_total: u64,
    interfaces: Vec<NetIface>,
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
            sockets: seed_sockets(),
            cpu_history: [0.0; HISTORY_LEN],
            memory_history: [0.0; HISTORY_LEN],
            gpu_history: [0.0; HISTORY_LEN],
            network_history: [0.0; HISTORY_LEN],
            memory_total: 32 * 1024 * 1024 * 1024,
            interfaces: seed_interfaces(),
        };
        let first = src.build_sample();
        src.push_histories(&first);
        src
    }

    /// Snapshot without advancing drift (used for `State::default`).
    pub fn peek(&self) -> HostSample {
        self.build_sample()
    }

    fn build_sample(&self) -> HostSample {
        let cpu = self.processes.iter().map(|p| p.cpu).sum::<f32>().clamp(0.0, 100.0);
        let memory_used: u64 = self.processes.iter().map(|p| p.ram_bytes).sum();
        let gpu = self.processes.iter().map(|p| p.gpu).sum::<f32>().clamp(0.0, 100.0);
        let network_down_bps: u64 = self.interfaces.iter().map(|i| i.received_bps).sum();
        let network_up_bps: u64 = self.interfaces.iter().map(|i| i.transmitted_bps).sum();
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
            cpu_history: self.cpu_history,
            memory_history: self.memory_history,
            gpu_history: self.gpu_history,
            network_history: self.network_history,
            processes: self.processes.clone(),
            cpu_brand: "Mock Ryzen 9 7900X".into(),
            cpu_cores: per_core.len(),
            cpu_freq_mhz: 4_120,
            load_avg: [2.14, 1.98, 1.72],
            swap_used: 512 * 1024 * 1024,
            swap_total: 8 * 1024 * 1024 * 1024,
            per_core,
            interfaces: self.interfaces.clone(),
            hostname: "workstation-01".into(),
            os_version: "Mock OS".into(),
            gpu_name: "Mock GPU".into(),
            gpu_memory_used: 2_100_000_000,
            gpu_memory_total: 16_000_000_000,
            startup_apps: seed_startup_apps(),
            services: self.services.clone(),
            sockets: self.sockets.clone(),
            process_network_provenance: Provenance::Measured,
            process_gpu_provenance: Provenance::Measured,
        }
    }

    fn push_histories(&mut self, sample: &HostSample) {
        shift_push(&mut self.cpu_history, sample.cpu);
        shift_push(&mut self.memory_history, sample.memory_ratio());
        shift_push(&mut self.gpu_history, sample.gpu);
        let net_mbps = sample.network_total_bps() as f32 / (1024.0 * 1024.0);
        shift_push(&mut self.network_history, net_mbps);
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

    fn end_task(&mut self, pid: u32) {
        self.processes.retain(|p| p.pid != pid);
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

    fn enable_service(&mut self, name: &str, enabled: bool) -> ServiceActionOutcome {
        if let Some(svc) = self.services.iter_mut().find(|s| s.name == name) {
            svc.start_type = if enabled { ServiceStartType::Automatic } else { ServiceStartType::Disabled };
            return ServiceActionOutcome::Ok;
        }
        ServiceActionOutcome::Failed
    }
}

pub(crate) fn shift_push(buf: &mut [f32; HISTORY_LEN], value: f32) {
    buf.copy_within(1.., 0);
    buf[HISTORY_LEN - 1] = value;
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
    vec![
        ProcessRow {
            pid: 48210,
            name: "cursor".into(),
            user: "dev".into(),
            class: ProcessClass::App,
            cpu: 14.2,
            ram_bytes: 1_845_000_000,
            gpu: 8.4,
            network_bps: 420_000,
            cmd: "/usr/lib/cursor/cursor --type=renderer --no-sandbox".into(),
            cwd: "/home/dev/repos/rektor".into(),
            parent_pid: 48100,
            threads: 42,
            fds: Some(186),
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
            cmd: "/sbin/init".into(),
            cwd: "/".into(),
            parent_pid: 0,
            threads: 1,
            fds: Some(64),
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
            cmd: "/usr/lib/firefox/firefox -P default".into(),
            cwd: "/home/dev".into(),
            parent_pid: 2100,
            threads: 68,
            fds: Some(240),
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
            cmd: "/usr/share/code/code --unity-launch".into(),
            cwd: "/home/dev/work".into(),
            parent_pid: 2100,
            threads: 31,
            fds: Some(120),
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
            cmd: "/usr/bin/pipewire".into(),
            cwd: "/run/user/1000".into(),
            parent_pid: 810,
            threads: 6,
            fds: Some(48),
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
            cmd: "/usr/bin/wireplumber".into(),
            cwd: "/run/user/1000".into(),
            parent_pid: 810,
            threads: 4,
            fds: Some(32),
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
            cmd: "/usr/bin/dockerd -H fd://".into(),
            cwd: "/".into(),
            parent_pid: 1,
            threads: 22,
            fds: Some(96),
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
            cmd: "node /home/dev/.local/share/pnpm/store/server.js".into(),
            cwd: "/home/dev".into(),
            parent_pid: 2100,
            threads: 12,
            fds: Some(78),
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
            cmd: "cargo test -p app".into(),
            cwd: "/home/dev/repos/rektor".into(),
            parent_pid: 48210,
            threads: 16,
            fds: Some(54),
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
            cmd: "/usr/sbin/NetworkManager --no-daemon".into(),
            cwd: "/".into(),
            parent_pid: 1,
            threads: 5,
            fds: Some(40),
        },
    ]
}

/// Filter + sort for the Processes table. Pure; does not mutate `rows`.
pub fn visible_rows<'a>(rows: &'a [ProcessRow], query: &str, filter: ClassFilter, sort: SortColumn, dir: SortDir) -> Vec<&'a ProcessRow> {
    let q = query.trim().to_ascii_lowercase();
    let mut out: Vec<&ProcessRow> = rows
        .iter()
        .filter(|p| match filter {
            ClassFilter::All => true,
            ClassFilter::Only(c) => p.class == c,
        })
        .filter(|p| {
            if q.is_empty() {
                return true;
            }
            p.name.to_ascii_lowercase().contains(&q) || p.cmd.to_ascii_lowercase().contains(&q) || p.pid.to_string().contains(&q)
        })
        .collect();

    out.sort_by(|a, b| {
        let ord = match sort {
            SortColumn::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
            SortColumn::Pid => a.pid.cmp(&b.pid),
            SortColumn::Cpu => a.cpu.partial_cmp(&b.cpu).unwrap_or(std::cmp::Ordering::Equal),
            SortColumn::Ram => a.ram_bytes.cmp(&b.ram_bytes),
            SortColumn::Gpu => a.gpu.partial_cmp(&b.gpu).unwrap_or(std::cmp::Ordering::Equal),
            SortColumn::Network => a.network_bps.cmp(&b.network_bps),
            SortColumn::Cmd => a.cmd.to_ascii_lowercase().cmp(&b.cmd.to_ascii_lowercase()),
        };
        match dir {
            SortDir::Asc => ord,
            SortDir::Desc => ord.reverse(),
        }
    });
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

/// Tab-separated process table (header + rows) for clipboard export.
///
/// Uses the same columns as the Processes table. `cmd` is normalized and tabs/newlines stripped
/// so each process stays on one TSV line.
pub fn processes_tsv(rows: &[&ProcessRow]) -> String {
    let mut out = String::from("Process\tPID\tCPU\tRAM\tGPU\tNetwork\tCommand\n");
    for p in rows {
        let cmd = tsv_cell(&normalize_cmd(&p.cmd));
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            tsv_cell(&p.name),
            p.pid,
            format_pct(p.cpu),
            format_bytes(p.ram_bytes),
            format_pct(p.gpu),
            format_rate(p.network_bps),
            cmd
        ));
    }
    out
}

fn tsv_cell(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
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
    fn sort_cpu_desc_puts_cargo_first() {
        let rows = seed_processes();
        let sorted = visible_rows(&rows, "", ClassFilter::All, SortColumn::Cpu, SortDir::Desc);
        assert_eq!(sorted[0].pid, 9901);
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
        src.end_task(48210);
        let sample = src.peek();
        assert!(sample.process(48210).is_none());
        assert!(!sample.processes.is_empty());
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
        assert!(tsv.starts_with("Process\tPID\tCPU\tRAM\tGPU\tNetwork\tCommand\n"));
        assert!(tsv.contains("cursor\t48210\t"));
        assert!(tsv.contains("/usr/lib/cursor/cursor --type=renderer --no-sandbox"));
        assert_eq!(tsv.lines().count(), 2);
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
    fn mock_exposes_seeded_sockets() {
        let sample = MockSource::new().peek();
        assert!(!sample.sockets.is_empty());
        assert!(sample.sockets.iter().any(|s| s.pid == 48210));
    }
}
