#![forbid(unsafe_code)]

mod ui;
mod view;

use std::time::Duration;

use rune::{AppSpec, TextEdit, Tx, WakeKey};
use telemetry::{
    ClassFilter, HostSample, LiveSource, ServiceFilter, SortColumn, SortDir, StartupFilter, TelemetrySource, visible_rows,
};

pub use view::view;

pub const TITLE: &str = "Rektor";
const SAMPLE_WAKE: WakeKey = WakeKey::new(1);

/// Selected Performance subsystem card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerfFocus {
    Cpu,
    Memory,
    Gpu,
    Network,
}

pub struct State {
    /// Sidebar section index (0 Processes … 4 Startup Apps, 5 Services, 6 Settings).
    pub section: usize,
    pub query: TextEdit,
    pub class_filter: ClassFilter,
    pub sort: SortColumn,
    pub sort_dir: SortDir,
    pub selected_pid: Option<u32>,
    /// When true, the End Task confirm dialog is open.
    pub end_task_confirm: bool,
    pub paused: bool,
    /// Live sample interval in seconds (Settings chips: 0.5 / 1.0 / 2.0).
    pub sample_secs: f64,
    pub inspector_open: bool,
    pub sample: HostSample,
    pub source: LiveSource,
    pub perf_focus: PerfFocus,
    pub selected_iface: Option<String>,
    pub startup_filter: StartupFilter,
    pub service_filter: ServiceFilter,
    pub selected_startup: Option<String>,
    pub selected_service: Option<String>,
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
            query: TextEdit::default(),
            class_filter: ClassFilter::All,
            sort: SortColumn::Cpu,
            sort_dir: SortDir::Desc,
            selected_pid,
            end_task_confirm: false,
            paused: false,
            sample_secs: 1.0,
            inspector_open: true,
            sample,
            source,
            perf_focus: PerfFocus::Cpu,
            selected_iface,
            startup_filter: StartupFilter::All,
            service_filter: ServiceFilter::All,
            selected_startup,
            selected_service,
        }
    }

    pub fn with_sysinfo() -> Self {
        Self::with_source(LiveSource::sysinfo())
    }

    pub fn request_end_selected_task(&mut self) {
        if self.selected_pid.is_some() {
            self.end_task_confirm = true;
        }
    }

    pub fn cancel_end_task(&mut self) {
        self.end_task_confirm = false;
    }

    /// Ends the selected process and selects the next visible table row (or the previous when
    /// ending the last row). Closes the confirm dialog.
    pub fn end_selected_task(&mut self) {
        let Some(pid) = self.selected_pid else {
            self.end_task_confirm = false;
            return;
        };
        let rows = visible_rows(&self.sample.processes, &self.query.text, self.class_filter, self.sort, self.sort_dir);
        let next_pid = rows.iter().position(|p| p.pid == pid).and_then(|i| {
            rows.get(i + 1).or_else(|| if i > 0 { rows.get(i - 1) } else { None }).map(|p| p.pid)
        });
        self.source.end_task(pid);
        self.sample = self.source.peek();
        self.selected_pid = next_pid.filter(|&p| self.sample.process(p).is_some()).or_else(|| self.sample.processes.first().map(|p| p.pid));
        self.end_task_confirm = false;
    }

    pub fn start_selected_service(&mut self) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        self.source.start_service(&name);
        self.sample = self.source.peek();
    }

    pub fn stop_selected_service(&mut self) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        self.source.stop_service(&name);
        self.sample = self.source.peek();
    }

    pub fn enable_selected_service(&mut self, enabled: bool) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        self.source.enable_service(&name, enabled);
        self.sample = self.source.peek();
    }

    pub fn set_sort(&mut self, col: SortColumn) {
        if self.sort == col {
            self.sort_dir = self.sort_dir.toggle();
        } else {
            self.sort = col;
            self.sort_dir = SortDir::Desc;
        }
    }
}

/// Live sampling poll: interval from Settings (`sample_secs`), skipped while paused.
pub fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    let secs = s.sample_secs.clamp(0.5, 2.0);
    tx.wake_after_key(SAMPLE_WAKE, Duration::from_secs_f64(secs));
    if s.paused {
        return false;
    }
    s.sample = s.source.sample(secs as f32);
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
    true
}

pub fn desktop_spec() -> AppSpec<State> {
    AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        poll: Some(poll),
        ..AppSpec::new(TITLE, (1280.0, 800.0), State::with_sysinfo, view::view)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use rune::{Env, Runtime};
    use telemetry::ProcessClass;

    fn runtime() -> Runtime<State> {
        Runtime::new(State::default(), view::view, (1280.0, 800.0), Env::new(true, 2.0))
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
            "search",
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
    }

    #[test]
    fn end_task_confirm_drops_pid_and_selects_next() {
        use telemetry::visible_rows;

        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        let before = visible_rows(
            &rt.state.sample.processes,
            &rt.state.query.text,
            rt.state.class_filter,
            rt.state.sort,
            rt.state.sort_dir,
        );
        let expected_next = before.iter().position(|p| p.pid == 48210).and_then(|i| {
            before.get(i + 1).or_else(|| if i > 0 { before.get(i - 1) } else { None }).map(|p| p.pid)
        });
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
    fn end_task_escape_cancels() {
        use rune::{Key, KeyEvent, Mods};

        let mut rt = runtime();
        rt.state.selected_pid = Some(48210);
        rt.frame(0.0);
        let (x, y) = rt.find("end-task").expect("end-task");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.end_task_confirm);
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.end_task_confirm);
        assert!(rt.state.sample.process(48210).is_some());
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
    fn performance_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 1;
        rt.frame(0.0);
        for key in ["nav-performance", "perf-card-cpu", "perf-chart", "perf-hardware", "live-badge", "pause"] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
    }

    #[test]
    fn network_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 3;
        rt.frame(0.0);
        for key in ["nav-network", "iface-enp5s0", "net-chart", "net-summary", "net-talkers"] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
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
    }

    #[test]
    fn gpu_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 2;
        rt.frame(0.0);
        for key in ["nav-gpu", "gpu-card-util", "gpu-card-npu", "gpu-chart", "gpu-details", "gpu-consumers"] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
    }

    #[test]
    fn startup_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 4;
        rt.frame(0.0);
        for key in ["nav-startup", "startup-cards", "startup-table", "startup-detail", "chip-startup-all", "search"] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
    }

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
    }

    #[test]
    fn services_section_keys_exist() {
        let mut rt = runtime();
        rt.state.section = 5;
        rt.frame(0.0);
        for key in ["nav-services", "services-cards", "services-table", "services-detail", "chip-service-all", "search"] {
            assert!(rt.find(key).is_some(), "missing key {key}");
        }
    }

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

        let (x, y) = rt.find("service-stop").expect("service-stop");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sample.service("Fax").map(|s| s.status), Some(ServiceStatus::Stopped));

        rt.state.selected_service = Some("RemoteRegistry".into());
        rt.frame(1.0 / 60.0);
        let (x, y) = rt.find("service-enable").expect("service-enable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sample.service("RemoteRegistry").map(|s| s.start_type), Some(ServiceStartType::Automatic));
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
        assert!(rt.find("settings-interval-1").is_some());
        assert_eq!(rt.state.sample_secs, 1.0);

        let (x, y) = rt.find("settings-interval-2").expect("settings-interval-2");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sample_secs, 2.0);
        assert_eq!(rt.state.source.backend_label(), "Mock");
    }
}
