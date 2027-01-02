//! Live desktop telemetry via [`sysinfo`].

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, DiskKind, Disks, Gpus, MemoryRefreshKind, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System,
    UpdateKind, Users,
};

use crate::process_gpu::ProcessGpuTracker;
use crate::process_net::ProcessNetTracker;
use crate::services::{
    ServiceActionOutcome, ServiceRow, ServiceStartType, collect_services, poll_restart_service as scm_poll_restart_service,
    restart_service as scm_restart_service, set_service_start_type as scm_set_service_start_type, start_service as scm_start_service,
    stop_service as scm_stop_service,
};
use crate::sockets::{SocketRow, attach_socket_process_names, collect_socket_snapshot};
use crate::startup::{StartupApp, StartupImpactAvailability, collect_startup_apps};
use crate::{
    DiskHistoryTracker, DiskRow, EndTaskOutcome, GpuEngineHistoryTracker, HISTORY_LEN, HostSample, NetIface, ProcessClass,
    ProcessHistoryTracker, ProcessRow, Provenance, TelemetrySource, keep_last_nonempty, machine_cpu_pct, normalize_cmd, shift_push,
    vram_commit_pct,
};

#[derive(Clone, Debug, Default)]
struct GpuSnapshot {
    usage: f32,
    name: String,
    memory_used: u64,
    memory_total: u64,
}

/// Real OS sampler for CPU, RAM, cmd lines, GPU, interfaces, disk, and per-process network.
pub struct SysinfoSource {
    system: System,
    networks: Networks,
    /// Soft-fail: a disks open error does not force the whole session onto Mock.
    disks: Option<Disks>,
    users: Users,
    gpus: Gpus,
    process_net: ProcessNetTracker,
    process_gpu: ProcessGpuTracker,
    last_net_rates: HashMap<u32, u64>,
    last_gpu_rates: HashMap<u32, f32>,
    last_net_provenance: Provenance,
    last_gpu_provenance: Provenance,
    last_disk_provenance: Provenance,
    last_gpu: GpuSnapshot,
    last_gpu_engines: Vec<crate::GpuEngineRow>,
    startup_apps: Vec<StartupApp>,
    services: Vec<ServiceRow>,
    sockets: Vec<SocketRow>,
    socket_weights: HashMap<u32, u64>,
    startup_stale: bool,
    services_stale: bool,
    sockets_stale: bool,
    startup_impact: StartupImpactAvailability,
    /// Name and deadline for a restart that returned [`ServiceActionOutcome::Pending`].
    pending_restart: Option<(String, Instant)>,
    last_lists_refresh: Instant,
    cpu_history: [f32; HISTORY_LEN],
    memory_history: [f32; HISTORY_LEN],
    gpu_history: [f32; HISTORY_LEN],
    vram_history: [f32; HISTORY_LEN],
    network_history: [f32; HISTORY_LEN],
    disk_history: [f32; HISTORY_LEN],
    /// Per-pid CPU / RAM rings pushed on each sample; dead pids are pruned.
    process_histories: ProcessHistoryTracker,
    disk_histories: DiskHistoryTracker,
    gpu_engine_histories: GpuEngineHistoryTracker,
    last_refresh: Instant,
}

/// Why [`SysinfoSource::try_new`] could not open a live sampler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SysinfoInitError {
    pub component: &'static str,
    pub message: String,
}

impl std::fmt::Display for SysinfoInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.component, self.message)
    }
}

fn open_component<T, E: std::fmt::Display>(
    component: &'static str,
    primary: Result<T, E>,
    fallback: impl FnOnce() -> Result<T, E>,
) -> Result<T, SysinfoInitError> {
    primary.or_else(|_| fallback()).map_err(|err| SysinfoInitError { component, message: err.to_string() })
}

impl SysinfoSource {
    /// Opens CPU, memory, network, user, and GPU samplers.
    ///
    /// Returns the first component that fails both its refreshed constructor and
    /// the plain constructor. Callers that must keep running use [`crate::LiveSource::sysinfo`].
    pub fn try_new() -> Result<Self, SysinfoInitError> {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything())
            .with_processes(ProcessRefreshKind::nothing());
        let system = open_component("System", System::new_with_specifics(refresh), System::new)?;
        let networks = open_component("Networks", Networks::new_with_refreshed_list(), Networks::new)?;
        let disks = Disks::new_with_refreshed_list().or_else(|_| Disks::new()).ok();
        let users = open_component("Users", Users::new_with_refreshed_list(), Users::new)?;
        let gpus = open_component("Gpus", Gpus::new_with_refreshed_list(), Gpus::new)?;
        let mut src = Self {
            system,
            networks,
            disks,
            users,
            gpus,
            process_net: ProcessNetTracker::new(),
            process_gpu: ProcessGpuTracker::new(),
            last_net_rates: HashMap::new(),
            last_gpu_rates: HashMap::new(),
            last_net_provenance: Provenance::Unavailable,
            last_gpu_provenance: Provenance::Unavailable,
            last_disk_provenance: Provenance::Measured,
            last_gpu: GpuSnapshot::default(),
            last_gpu_engines: Vec::new(),
            startup_apps: Vec::new(),
            services: Vec::new(),
            sockets: Vec::new(),
            socket_weights: HashMap::new(),
            startup_stale: false,
            services_stale: false,
            sockets_stale: false,
            startup_impact: StartupImpactAvailability::Missing,
            pending_restart: None,
            last_lists_refresh: Instant::now(),
            cpu_history: [0.0; HISTORY_LEN],
            memory_history: [0.0; HISTORY_LEN],
            gpu_history: [0.0; HISTORY_LEN],
            vram_history: [0.0; HISTORY_LEN],
            network_history: [0.0; HISTORY_LEN],
            disk_history: [0.0; HISTORY_LEN],
            process_histories: ProcessHistoryTracker::new(),
            disk_histories: DiskHistoryTracker::new(),
            gpu_engine_histories: GpuEngineHistoryTracker::new(),
            last_refresh: Instant::now(),
        };
        src.refresh_inner(true);
        src.refresh_lists(true);
        src.refresh_sockets();
        Ok(src)
    }

    pub fn peek(&self) -> HostSample {
        self.build_sample()
    }

    fn refresh_inner(&mut self, remove_dead: bool) {
        self.system.refresh_cpu_all();
        self.system.refresh_memory();
        let kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cwd(UpdateKind::OnlyIfNotSet)
            .with_user(UpdateKind::OnlyIfNotSet);
        self.system.refresh_processes_specifics(ProcessesToUpdate::All, remove_dead, kind);
        self.networks.refresh(true);
        if let Some(disks) = self.disks.as_mut() {
            disks.refresh(true);
        }
        self.refresh_process_users_if_needed();
        self.gpus.refresh(true);
        self.last_gpu = read_gpu(&self.gpus);
        self.last_disk_provenance = Provenance::Measured;
        self.last_refresh = Instant::now();
    }

    /// `Users::refresh` enumerates every local account. Names stay cached until a
    /// process shows up with a user id the last list does not contain.
    fn refresh_process_users_if_needed(&mut self) {
        let missing =
            self.system.processes().values().any(|proc| proc.user_id().is_some_and(|uid| self.users.get_user_by_id(uid).is_none()));
        if missing {
            self.users.refresh();
        }
    }

    fn refresh_lists(&mut self, force: bool) {
        let due = self.last_lists_refresh.elapsed() >= std::time::Duration::from_secs(5);
        if !force && !due {
            return;
        }
        let (fresh_startup, fresh_impact) = collect_startup_apps();
        let previous_impact = self.startup_impact;
        let (startup, startup_stale) = keep_last_nonempty(std::mem::take(&mut self.startup_apps), fresh_startup);
        let (services, services_stale) = keep_last_nonempty(std::mem::take(&mut self.services), collect_services());
        self.startup_apps = startup;
        self.services = services;
        self.startup_stale = startup_stale;
        self.services_stale = services_stale;
        // A stale list was collected under the previous availability. Keep that
        // classification with the rows instead of replacing it with this failed collect.
        self.startup_impact = if startup_stale { previous_impact } else { fresh_impact };
        self.last_lists_refresh = Instant::now();
    }

    fn refresh_sockets(&mut self) {
        let snapshot = collect_socket_snapshot();
        let (sockets, stale) = keep_last_nonempty(std::mem::take(&mut self.sockets), snapshot.rows);
        if !stale {
            self.socket_weights = snapshot.weights;
        }
        self.sockets = sockets;
        self.sockets_stale = stale;
    }

    fn host_network_total_bps(&self) -> u64 {
        let mut total = 0u64;
        for (name, data) in self.networks.iter() {
            if name.is_empty() {
                continue;
            }
            total = total.saturating_add(data.received()).saturating_add(data.transmitted());
        }
        total
    }

    fn build_sample(&self) -> HostSample {
        let cpu = self.system.global_cpu_usage().clamp(0.0, 100.0);
        let memory_used = self.system.used_memory();
        let memory_total = self.system.total_memory().max(1);
        let swap_used = self.system.used_swap();
        let swap_total = self.system.total_swap();

        let per_core: Vec<f32> = self.system.cpus().iter().map(|c| c.usage().clamp(0.0, 100.0)).collect();
        let cpu_cores = per_core.len();
        let cpu_brand =
            self.system.cpus().first().map(|c| c.brand().trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "CPU".into());
        let cpu_freq_mhz = self.system.cpus().first().map(|c| c.frequency()).unwrap_or(0);

        let mut network_down_bps = 0u64;
        let mut network_up_bps = 0u64;
        let mut interfaces = Vec::new();
        for (name, data) in self.networks.iter() {
            let name = name.to_string_lossy().into_owned();
            if name.is_empty() {
                continue;
            }
            let rx = data.received();
            let tx = data.transmitted();
            network_down_bps = network_down_bps.saturating_add(rx);
            network_up_bps = network_up_bps.saturating_add(tx);
            let ips: Vec<String> = data.ip_networks().iter().map(|ip| ip.to_string()).collect();
            interfaces.push(NetIface {
                name,
                received_bps: rx,
                transmitted_bps: tx,
                total_received: data.total_received(),
                total_transmitted: data.total_transmitted(),
                ips,
            });
        }
        interfaces.sort_by(|a, b| b.total_bps().cmp(&a.total_bps()).then_with(|| a.name.cmp(&b.name)));

        let mut disks = Vec::new();
        if let Some(list) = self.disks.as_ref() {
            for disk in list.iter() {
                let usage = disk.usage();
                disks.push(DiskRow {
                    name: disk.name().to_string_lossy().into_owned(),
                    mount_point: disk.mount_point().to_string_lossy().into_owned(),
                    file_system: disk.file_system().to_string_lossy().into_owned(),
                    kind: disk_kind_label(disk.kind()),
                    total_space: disk.total_space(),
                    available_space: disk.available_space(),
                    read_bps: usage.read_bytes,
                    written_bps: usage.written_bytes,
                    is_removable: disk.is_removable(),
                });
            }
        }
        disks.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
        let disk_read_bps: u64 = disks.iter().map(|d| d.read_bps).sum();
        let disk_write_bps: u64 = disks.iter().map(|d| d.written_bps).sum();

        let mut user_cache: HashMap<String, String> = HashMap::new();
        let mut processes: Vec<ProcessRow> = self
            .system
            .processes()
            .iter()
            .filter_map(|(pid, proc)| {
                let name = os_to_string(proc.name());
                if name.is_empty() {
                    return None;
                }
                let exe = proc.exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                let cmd = normalize_cmd(&if proc.cmd().is_empty() {
                    if exe.is_empty() { name.clone() } else { exe.clone() }
                } else {
                    proc.cmd().iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join(" ")
                });
                let cwd = proc.cwd().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                let user = match proc.user_id() {
                    Some(uid) => {
                        let key = format!("{uid:?}");
                        user_cache
                            .entry(key)
                            .or_insert_with(|| {
                                self.users.get_user_by_id(uid).map(|u| u.name().to_string()).unwrap_or_else(|| format!("{uid:?}"))
                            })
                            .clone()
                    }
                    None => String::new(),
                };
                let pid_u = pid.as_u32();
                let class = classify_process(&name, &user, &exe);
                let du = proc.disk_usage();
                let disk_bps = du.read_bytes.saturating_add(du.written_bytes);
                Some(ProcessRow {
                    pid: pid_u,
                    name,
                    user,
                    class,
                    cpu: machine_cpu_pct(proc.cpu_usage(), cpu_cores),
                    ram_bytes: proc.memory(),
                    gpu: self.last_gpu_rates.get(&pid_u).copied().unwrap_or(0.0).clamp(0.0, 400.0),
                    network_bps: self.last_net_rates.get(&pid_u).copied().unwrap_or(0),
                    disk_bps,
                    cmd,
                    cwd,
                    exe,
                    parent_pid: proc.parent().map(|p| p.as_u32()).unwrap_or(0),
                    threads: proc.tasks().map(|t| t.len() as u32).unwrap_or(0),
                    fds: None,
                    // Inspector queries the selected PID. Opening every process here is
                    // thousands of syscalls on a busy host and the table never shows this.
                    priority: None,
                    efficiency_mode: None,
                    affinity: None,
                })
            })
            .collect();
        processes.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.pid.cmp(&b.pid)));

        let mut sockets = self.sockets.clone();
        // A stale list keeps the process name captured on the last fresh collect.
        // Rebinding by PID would name a recycled process.
        if !self.sockets_stale {
            attach_socket_process_names(&mut sockets, &processes);
        }

        let load = System::load_average().unwrap_or_default();
        HostSample {
            cpu,
            memory_used,
            memory_total,
            gpu: self.last_gpu.usage,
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
            processes,
            cpu_brand,
            cpu_cores,
            cpu_freq_mhz,
            load_avg: [load.one as f32, load.five as f32, load.fifteen as f32],
            swap_used,
            swap_total,
            per_core,
            interfaces,
            disks,
            disk_histories: self.disk_histories.snapshot(),
            gpu_engines: self.last_gpu_engines.clone(),
            gpu_engine_histories: self.gpu_engine_histories.snapshot(),
            hostname: System::host_name().unwrap_or_else(|_| "localhost".into()),
            os_version: System::long_os_version().or_else(|_| System::os_version()).unwrap_or_else(|_| "unknown".into()),
            gpu_name: self.last_gpu.name.clone(),
            gpu_memory_used: self.last_gpu.memory_used,
            gpu_memory_total: self.last_gpu.memory_total,
            startup_apps: self.startup_apps.clone(),
            services: self.services.clone(),
            sockets,
            sockets_stale: self.sockets_stale,
            startup_stale: self.startup_stale,
            services_stale: self.services_stale,
            startup_impact: self.startup_impact,
            process_network_provenance: self.last_net_provenance,
            process_gpu_provenance: self.last_gpu_provenance,
            process_disk_provenance: self.last_disk_provenance,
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
}

impl TelemetrySource for SysinfoSource {
    fn sample(&mut self, _dt_secs: f32) -> HostSample {
        self.refresh_inner(true);
        self.refresh_lists(false);
        self.refresh_sockets();
        // Host interface rates first so process share can use them.
        let net = self.process_net.rates(self.host_network_total_bps(), &self.socket_weights);
        self.last_net_rates = net.rates;
        self.last_net_provenance = net.provenance;
        let gpu = self.process_gpu.rates();
        self.last_gpu_rates = gpu.rates;
        self.last_gpu_provenance = gpu.provenance;
        self.last_gpu_engines = gpu.engines;
        let mut sample = self.build_sample();
        self.push_histories(&sample);
        sample.cpu_history = self.cpu_history;
        sample.memory_history = self.memory_history;
        sample.gpu_history = self.gpu_history;
        sample.vram_history = self.vram_history;
        sample.network_history = self.network_history;
        sample.disk_history = self.disk_history;
        sample.process_histories = self.process_histories.clone();
        sample.disk_histories = self.disk_histories.snapshot();
        sample.gpu_engines = self.last_gpu_engines.clone();
        sample.gpu_engine_histories = self.gpu_engine_histories.snapshot();
        if !self.sockets_stale {
            for (stored, shown) in self.sockets.iter_mut().zip(sample.sockets.iter()) {
                stored.process_name.clone_from(&shown.process_name);
            }
        }
        sample
    }

    fn end_task(&mut self, pid: u32) -> EndTaskOutcome {
        self.end_tasks(&[pid])
    }

    fn end_tasks(&mut self, pids: &[u32]) -> EndTaskOutcome {
        if pids.is_empty() {
            return EndTaskOutcome::Ok;
        }
        let mut outcome = EndTaskOutcome::Ok;
        let sys_pids: Vec<Pid> = pids.iter().copied().map(Pid::from_u32).collect();
        for pid in &sys_pids {
            let Some(proc) = self.system.process(*pid) else {
                continue;
            };
            if proc.kill() {
                continue;
            }
            // Classify immediately: a later syscall would overwrite errno.
            outcome = outcome.worse(classify_kill_failure());
        }
        self.system.refresh_processes_specifics(ProcessesToUpdate::Some(&sys_pids), true, ProcessRefreshKind::nothing());
        for pid in &sys_pids {
            if self.system.process(*pid).is_none() {
                self.process_histories.remove(pid.as_u32());
            }
        }
        outcome
    }

    fn start_service(&mut self, name: &str) -> ServiceActionOutcome {
        let outcome = scm_start_service(name);
        if outcome == ServiceActionOutcome::Ok {
            self.refresh_lists(true);
        }
        outcome
    }

    fn stop_service(&mut self, name: &str) -> ServiceActionOutcome {
        let outcome = scm_stop_service(name);
        if outcome == ServiceActionOutcome::Ok {
            self.refresh_lists(true);
        }
        outcome
    }

    fn restart_service(&mut self, name: &str) -> ServiceActionOutcome {
        let outcome = scm_restart_service(name);
        if outcome == ServiceActionOutcome::Pending {
            self.pending_restart = Some((name.to_string(), Instant::now() + Duration::from_secs(15)));
            self.refresh_lists(true);
        } else if outcome == ServiceActionOutcome::Ok {
            self.pending_restart = None;
            self.refresh_lists(true);
        }
        outcome
    }

    fn poll_service_restart(&mut self) -> Option<ServiceActionOutcome> {
        let (name, deadline) = self.pending_restart.clone()?;
        if Instant::now() >= deadline {
            self.pending_restart = None;
            return Some(ServiceActionOutcome::Failed);
        }
        match scm_poll_restart_service(&name) {
            ServiceActionOutcome::Pending => None,
            other => {
                self.pending_restart = None;
                if other == ServiceActionOutcome::Ok {
                    self.refresh_lists(true);
                }
                Some(other)
            }
        }
    }

    fn set_service_start_type(&mut self, name: &str, start_type: ServiceStartType) -> ServiceActionOutcome {
        let outcome = scm_set_service_start_type(name, start_type);
        if outcome == ServiceActionOutcome::Ok {
            self.refresh_lists(true);
        }
        outcome
    }

    fn enable_service(&mut self, name: &str, enabled: bool) -> ServiceActionOutcome {
        let kind = if enabled { ServiceStartType::Automatic } else { ServiceStartType::Disabled };
        self.set_service_start_type(name, kind)
    }

    fn set_process_priority(&mut self, pid: u32, priority: crate::ProcessPriority) -> ServiceActionOutcome {
        crate::set_process_priority(pid, priority)
    }

    fn set_process_efficiency_mode(&mut self, pid: u32, enabled: bool) -> ServiceActionOutcome {
        crate::set_process_efficiency_mode(pid, enabled)
    }

    fn set_process_affinity(&mut self, pid: u32, mask: u64) -> ServiceActionOutcome {
        crate::set_process_affinity(pid, mask)
    }

    fn create_process_dump(&mut self, pid: u32, process_name: &str) -> Result<std::path::PathBuf, ServiceActionOutcome> {
        crate::create_process_dump(pid, process_name)
    }

    fn set_startup_enabled(&mut self, id: &str, enabled: bool) -> ServiceActionOutcome {
        let Some(app) = self.startup_apps.iter().find(|app| app.id == id) else {
            return ServiceActionOutcome::Failed;
        };
        let outcome = crate::startup::apply_startup_enabled(app.origin, &app.approved_name, enabled);
        if outcome == ServiceActionOutcome::Ok {
            self.refresh_lists(true);
        }
        outcome
    }

    fn run_task(&mut self, command: &str) -> ServiceActionOutcome {
        crate::spawn_run_command(command)
    }

    fn who_has_file_open(&mut self, path: &str) -> crate::FileLockLookup {
        crate::who_has_file_open(path)
    }

    fn close_tcp_connection(&mut self, pid: u32, local: &str, remote: &str) -> ServiceActionOutcome {
        let outcome = crate::close_tcp_connection(pid, local, remote);
        if outcome == ServiceActionOutcome::Ok {
            self.refresh_sockets();
        }
        outcome
    }
}

fn disk_kind_label(kind: DiskKind) -> String {
    match kind {
        DiskKind::HDD => "HDD".into(),
        DiskKind::SSD => "SSD".into(),
        DiskKind::Unknown(_) => "Unknown".into(),
    }
}

fn read_gpu(gpus: &Gpus) -> GpuSnapshot {
    let Some(gpu) = gpus.iter().next() else {
        return GpuSnapshot { usage: 0.0, name: "No GPU".into(), memory_used: 0, memory_total: 0 };
    };
    let name = gpu.model().or_else(|| gpu.vendor()).unwrap_or("GPU").to_string();
    GpuSnapshot {
        usage: gpu.usage().unwrap_or(0.0).clamp(0.0, 100.0),
        name,
        memory_used: gpu.used_memory().unwrap_or(0),
        memory_total: gpu.total_memory().unwrap_or(0),
    }
}

/// Map a failed `process.kill()` to a toast outcome.
///
/// On Unix the bool is `libc::kill == 0`; `EPERM` (1) and `EACCES` (13) are
/// permission failures, `ESRCH` (3) means the pid is already gone. Windows
/// `taskkill` only returns success or failure, so a refusal stays [`EndTaskOutcome::Failed`]
/// and the toast says a protected process may need Administrator.
fn classify_kill_failure() -> EndTaskOutcome {
    #[cfg(unix)]
    {
        match std::io::Error::last_os_error().raw_os_error() {
            Some(1 | 13) => EndTaskOutcome::ElevationRequired,
            Some(3) => EndTaskOutcome::Ok,
            _ => EndTaskOutcome::Failed,
        }
    }
    #[cfg(not(unix))]
    {
        EndTaskOutcome::Failed
    }
}

fn os_to_string(name: &OsStr) -> String {
    let raw = name.to_string_lossy();
    Path::new(raw.as_ref()).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| raw.into_owned())
}

fn classify_process(name: &str, user: &str, exe: &str) -> ProcessClass {
    let name_l = name.to_ascii_lowercase();
    let user_l = user.to_ascii_lowercase();
    let exe_l = exe.to_ascii_lowercase();

    let system_user = user_l.is_empty()
        || user_l == "root"
        || user_l == "system"
        || user_l == "local service"
        || user_l == "network service"
        || user_l.starts_with("nt ");
    let system_path = exe_l.contains("\\windows\\system32")
        || exe_l.contains("/usr/lib")
        || exe_l.contains("/sbin")
        || exe_l.contains("\\windows\\syswow64");
    let system_name = matches!(
        name_l.as_str(),
        "system"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "svchost.exe"
            | "systemd"
            | "init"
            | "kthreadd"
            | "launchd"
    );

    if system_name || (system_user && system_path) || (system_user && exe.is_empty()) {
        return ProcessClass::System;
    }

    let background = name_l.contains("service")
        || name_l.contains("helper")
        || name_l.contains("agent")
        || name_l.ends_with('d')
        || exe_l.contains("\\windows\\systemapps");
    if background { ProcessClass::Background } else { ProcessClass::App }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn sysinfo_sample_returns_host_and_processes() {
        let mut src = SysinfoSource::try_new().expect("sysinfo");
        let sample = src.sample(1.0);
        assert!(sample.memory_total > 0);
        assert!(!sample.cpu_brand.is_empty());
        assert!(!sample.processes.is_empty());
        assert!(sample.cpu_cores >= 1);
        assert!(!sample.gpu_name.is_empty());
        for proc in &sample.processes {
            assert!((0.0..=100.0).contains(&proc.cpu), "pid {} cpu {}", proc.pid, proc.cpu);
        }
    }

    #[test]
    fn end_task_unknown_pid_is_noop() {
        let mut src = SysinfoSource::try_new().expect("sysinfo");
        let before = src.peek().processes.len();
        assert_eq!(src.end_task(u32::MAX), EndTaskOutcome::Ok);
        assert_eq!(src.peek().processes.len(), before);
    }
}
