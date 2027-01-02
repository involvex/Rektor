# Roadmap

## Now

No further items are queued beyond Now.

## Later

Ideas below are adapted from [Argus](https://github.com/Ray-lea/Argus) onto this telemetry model.

- Post SHARE.md for v0.1.7 — the GitHub Release assets are live (human posts; do not automate outbound)
- Measure Processes table frame cost on a 500+ process host (eager vs `El::virtual_rows`) before raising or removing `PROCESS_TABLE_CAP`; apply the same measurement to the socket table after it is virtualized
- Narrow-window layout pass below ~1000px, re-checking the inspector and performance detail panels with headless `Runtime` frames
- Share configurable Processes columns: free announcement draft in SHARE.md
- Remap the global Ctrl+Alt+R show/hide chord from Settings (today the chord is fixed; in-app shortcuts stay remappable)
- Live tray tooltip with host CPU while the icon is shown

## Explicitly out of scope for now

- Export PCAP / Export Trace (design mocks only; needs capture infrastructure and elevation)
- NPU counters (no data source exists; keep the card explicitly "Not sampled")
- Cross-platform service/startup control (SCM and Run keys are Windows-only)
- Kernel sensors (PawnIO, CPU temperature and power, SMART / disk health) and a privileged helper service
- Closing sockets through an NDIS filter or any kernel driver; editing another process's command line
- Remote host monitoring / agent
- Binding Ctrl+Shift+Esc with a global hotkey hook (the installer uses IFEO on `taskmgr.exe` instead)
- In-app updater, Mica, and a multi-locale UI
- An MCP server, including a read-only one

## Done

- [x] Task Manager parity menus, copy, per-volume disks, GPU engines, affinity, dump files, and resizable table columns. Context menus cover page surfaces as well as the four row menus. Disk rows are volumes. Copy names the first GPU adapter and has no MAC. Dump and affinity access denied toasts **Needs elevation**
- [x] Prepare v0.1.8: workspace version bump, changelog, README, SHARE.md, and installer default version. The `v0.1.8` tag is not created in this change
- [x] Close one TCP connection from the socket table behind the existing confirm dialog, using `SetTcpEntry(MIB_TCP_STATE_DELETE_TCB)` from the already-enabled IpHelper feature. **IPv4 TCP only** — there is no public IPv6 or UDP equivalent, so those rows stay view-only. Mock records the closed endpoint
- [x] Efficiency mode (EcoQoS) — inspector switch and row-menu toggle via `PROCESS_POWER_THROTTLING_STATE` (`Get/SetProcessInformation`, execution-speed mask). Mock stores the flag per pid; access denied toasts "Needs elevation". No driver
- [x] Per-process CPU / RAM history sparkline in the inspector — a per-pid ring (`ProcessHistoryTracker`, `HISTORY_LEN` samples) next to the host histories, pruned when a pid ends. CPU keeps the fixed 0–100% scale; RAM scales to the window max and the caption states the sample count
- [x] Cut v0.1.7 — session history, file-lock lookup, Groups and letter-jump, appearance settings, row context menus, resizable panels, Processes columns, CSV copy, tray/taskbar, keyboard row menus, and persisted UI state; tag `v0.1.7` and both Windows assets
- [x] Keyboard row menus — Menu / Shift+F10 open the selected Processes, Network, Startup Apps, or Services row menu. Rows stay unfocusable; the keyboard path stores a synthetic pointer anchor. Typing in search does not open a menu
- [x] Persist last-used section, Processes sort/filter/view, and inspector open/closed as optional `settings.txt` keys. Older files keep Processes, CPU descending, an empty filter, List view, and the inspector open. A stale Windows-only section falls back to Settings
- [x] Persist window position, size, and maximized state, and keep one process per executable so a second launch cannot keep the taskbar Busy bar after the monitor is off
- [x] Tray icon, taskbar monitor, and a global show/hide hotkey. Tray is opt-in; close hides while the icon is live; Ctrl+Alt+R toggles visibility; taskbar Busy at 80% host CPU with a badge for processes at or above 25% CPU
- [x] Prepare v0.1.7: workspace version bump, changelog, README, SHARE.md, and installer default version. The `v0.1.7` tag is not created in this change
- [x] Export processes as CSV alongside TSV (pure formatter + a second toolbar button)
- [x] Configurable Processes columns — a column chooser and persisted order, built on the existing sortable header model
- [x] Resizable sidebar and right-hand detail panels — drag `splitter-<panel>` handles, clamp widths, persist `panel.*` in `settings.txt`, double-click restores defaults
- [x] Context menus on Network, Startup Apps, and Services rows, using the same confirm-dialog pattern as Processes
- [x] Processes row context menu — right-click a process for View details, End Task / End tree (confirm dialog), Set priority, Open file location, and Copy path / command
- [x] Appearance presets (Dark / Light / System), accent presets, font-size presets, and a mono-font choice, persisted in `settings.txt`
- [x] Processes letter-jump, Groups family rows, always-visible table scrollbar, and row color/chip polish
- [x] "Who has this file open" — a path field using Windows Restart Manager (user-mode, no driver) listing the locking processes read-only. Add `Win32_System_RestartManager` to the Windows features. Rune already accepts file drops, so the Settings card takes a typed path or a dropped file.
- [x] Opt-in short session history — capped on-disk ring of host CPU / memory / disk / network and the top few process names, default off, Settings toggle. Never write command lines, user names, or remote addresses. Pure telemetry module + file tests, same atomic-write pattern as `settings_file.rs`
- [x] Cut v0.1.6 — installer, virtualized sockets, Run new task, machine-wide process CPU, remappable Settings shortcuts; tag `v0.1.6` and both Windows assets
- [x] Virtualize the socket table with `El::virtual_rows` (the Processes pattern) plus a "Showing N of M" footer; sockets cap at `SOCKET_TABLE_CAP` (200) after filter/sort
- [x] Run new task from the toolbar — a small Dialog with a command `TextEdit`; `ShellExecuteW` on Windows, `std::process::Command` elsewhere; Mock adds a synthetic row so headless tests can assert it
- [x] Prepare v0.1.6: workspace version bump, changelog, README, SHARE.md, and installer default version. The `v0.1.6` tag is not created in this change
- [x] Windows installer with Task Manager replace and restore — Inno Setup to Program Files, default-on IFEO Debugger for `taskmgr.exe`, Start Menu restore, uninstall restore, CLI `--replace-task-manager` / `--restore-task-manager`. Portable exe stays. No System32 rewrite and no driver
- [x] Keep the last non-empty socket / startup / service list when a collector transiently returns nothing, and mark it with a `Stale` provenance badge
- [x] Cut v0.1.5 — End Task failure toasts, inspector file location and priority, HKCU StartupApproved, service Restart and start type, sortable sockets, keyboard row navigation, full per-core grid; tag `v0.1.5` and Windows asset
- [x] Prepare v0.1.5: README screenshots, changelog, and CI commands. The `v0.1.5` tag is not created in this change
- [x] Set process priority on the selected process (Idle, Below normal, Normal, Above normal, High) via `SetPriorityClass`. Realtime is not offered. Mock stores the class; access denied toasts "Needs elevation"
- [x] Startup enable/disable through StartupApproved for HKCU Run and the user Startup folder. Disabled entries stay listed. HKLM and the common Startup folder are read-only and toast "Needs elevation"
- [x] Service startup type as Manual / Automatic / Disabled instead of Enable-only — `set_service_start_type` covers the three types, `enable_service` stays a thin wrapper, access denied toasts "Needs elevation"
- [x] Service Restart on the selected service (stop → start, or start when stopped) through the existing SCM seam; reuse `ServiceActionOutcome` and the service Toast
- [x] Keyboard row navigation — Up/Down move the Processes selection through the same capped window used by Copy TSV / End Task, including Tree view (skip collapsed descendants). Enter opens the inspector, Delete keeps its current behavior
- [x] Sortable Network socket table — pure `SocketSortColumn` + `visible_sockets` helper in telemetry, clickable headers in `ui/network.rs`, headless tests. Same UX as the Processes table; filter query still applies first
- [x] Cut v0.1.4 — host Disk on Performance, per-process Disk column, Always on top Settings toggle, toolbar polish, SHARE.md retitled for the cut; workspace version bump via `scripts/bump-version.*`
- [x] Always on top setting (Rune `WindowHandle::set_always_on_top`), persisted with sample interval / pause. Tray / taskbar / global hotkey stay Later spikes
- [x] Host disk bytes/sec on Performance, plus a per-process disk column with a Measured / Unavailable badge. Use `sysinfo` disk counters where they exist
- [x] Polish header / filter bar: content-column toolbar (not over sidebar), denser Processes actions (`Pause` / `Copy TSV` / `Inspector`), lighter toolbar surface
- [x] Cut v0.1.3 — TSV copy, process list cap + Showing N of M, network socket table, SHARE.md, Rune pin `a75c68af4d2d`, virtualized Processes, a11y pass, process tree / End tree, Windows-only nav gate, graceful Mock fallback, persisted Settings; workspace version bump via `scripts/bump-version.*`
- [x] Refresh the Rune pin to `a75c68af4d2d` across rune / rune-kit / rune-theme-opencode and `[patch.crates-io]` (drop AccessKit patches; keep naga / parley_engine / sctk-adwaita / wgpu-hal / winit); add `.rune-pin.json`; `Button::on_press` now takes optional `&mut Tx` instead of `on_press_tx`
- [x] Virtualize Processes table body with `El::virtual_rows` (rune-kit sortable backend) inside the existing 200-row cap; reveal selected row while scrolling
- [x] Accessibility pass: roles/help text on nav, chips, headers and rows; headless rt.key(...) coverage for every shortcut and dialog state
- [x] Process tree beside the flat list, built from `parent_pid` (list stays the default). End Task offers "End tree" through the existing confirm dialog; Mock drops the subtree, live Windows kills children first
- [x] Gate Windows-only sections (Startup Apps, Services) behind cfg!(windows) instead of showing empty tables elsewhere
- [x] Graceful telemetry fallback: `SysinfoSource::try_new` returns an error instead of panicking; `LiveSource::sysinfo` keeps MockSource and shows a Sample data badge
- [x] Persist Settings (sample interval, paused) to a user config file with load/save tests and malformed-file fallback
- [x] Copy processes as TSV via Tx::copy (capped visible rows, normalized cmd)
- [x] Cap process lists at 200 with a "Showing N of M" footer; End Task next-row stays inside the window
- [x] Network socket table from netstat2 with MockSource seeds and process/IP/port filter
- [x] SHARE.md rewritten for v0.1.3 (what works + elevation / estimated-rate caveats)
- [x] Cut v0.1.2 — provenance badges, live service descriptions (QueryServiceConfig2W), sortable Startup/Services tables; workspace version bump via `scripts/bump-version.*`
- [x] Per-section search queries so switching Processes → Startup → Services does not carry stale text
- [x] CI/docs parity: add cargo fmt --all -- --check to ci.yml, correct README CI description, fix DESIGN.md links to the missing components/ folder
- [x] Provenance badges for estimated data: Measured / Estimated / Unavailable for per-process network (Estats vs connection share), GPU (PDH warm-up), startup impact (WDI XML)
- [x] Fill live service descriptions via QueryServiceConfig2W(SERVICE_CONFIG_DESCRIPTION) with a pure parser helper + tests
- [x] Sortable Startup Apps and Services tables (pure sort helpers in telemetry, clickable headers, tests) using the Processes sort UX as the model
- [x] Keyboard shortcuts via App::on_key_capture: 1–7 sections, / or Ctrl/Cmd+K focus search, Space pause, Escape clear filter/close dialog, Delete = end-task confirm; list them in Settings and annotate controls with help_keys
- [x] Surface service action results: return an outcome from TelemetrySource service methods and show Toast success/failure (elevation, unsupported platform); refresh lists only on success
- [x] Confirm destructive actions: End Task (toolbar + inspector) behind a rune-kit Dialog, Escape cancels, reselect next row immediately on confirm
- [x] Honest telemetry labels: derive sparkline window from HISTORY_LEN × sample_secs (16s/32s/64s), label the Network chart as host throughput, show NPU "Not sampled" and FDs "—" when no counter exists
- [x] Cut v0.1.1 from HEAD — tag v0.1.0 is at 375688a, two commits behind; the CI/release + clipping fixes are not shipped yet
- [x] Add CI and GitHub Release workflows (Windows)
- [x] Build the Settings section
- [x] Tune impact scoring for startup entries
- [x] Add start/stop/enable actions on selected services
- [x] Startup Apps and Services shell sections (read-only)
