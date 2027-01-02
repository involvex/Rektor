# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Right-click context menus cover Performance, GPU, Network, inspector, table headers, Groups family headers, detail panels, Settings, the sidebar, the title bar, and the metric strip. Menu or Shift+F10 opens the chart menu on Performance and GPU, and the settings menu on Settings. Escape still closes the menu and leaves the filter in place.
- Copy actions write host summaries, per-card values, process fields, socket details, and family summaries. Performance and GPU offer a **Copy summary** button. Copy names volumes, not physical drives, and the first GPU adapter only. Interface copy has no MAC address.
- Processes row menu adds **Set affinity**, **Create dump file**, and **Copy details**. Affinity is capped at 64 logical CPUs. Dump files write `%TEMP%\Rektor\<name>-<pid>.dmp` on Windows. Access denied toasts **Needs elevation**. No driver.
- Performance Disk focus lists volume cards with paired read and write history. Selecting a card drives that volume's chart. Host disk totals are the sum of those volume rows.
- The GPU chart can switch to a single engine from the chart menu. Engines come from PDH `\GPU Engine(*)` instances aggregated by adapter and engine type.
- Processes, Network sockets, Startup Apps, and Services columns resize from a header handle. Double-click restores the default width. Widths persist as optional `column_width.*` keys. Command and State stay flexible. Reset defaults and Columns Reset restore those widths.
- Network **Close connection** ends one established IPv4 TCP socket from the row menu after a confirm dialog. UDP, IPv6, and listening sockets stay view-only. Access denied toasts **Needs elevation**. Mock drops the row and records the closed endpoint. No driver.
- The inspector can toggle Windows Efficiency mode (EcoQoS) and shows per-process CPU and RAM history sparklines. The Processes row menu offers the same Efficiency mode toggle.
- The desktop window remembers its position, size, and maximized state in the settings file and restores them on the next launch.
- Launching the same executable again brings the existing Rektor window forward instead of opening a second process.

### Changed

- Socket, Startup Apps, Services, and GPU consumer tables keep an always-visible scrollbar, matching Processes. Selected rows on those tables use the same accent bar and semibold name as Processes.
- Empty tables share one 48px message, including a Processes filter-miss line and a talkers empty line when no process has network activity.
- The Stale badge sits in the table header so it no longer shifts the page down.
- The Network chart legend names the single host-throughput series.
- Startup Apps shows one unavailable banner when WDI `StartupInfo` is not readable, and Impact, Provenance, and High impact read `—`.

### Fixed

- A second Rektor process no longer keeps the taskbar Busy bar after the visible window turns the taskbar monitor off. The same executable now reuses the running process.
- The taskbar Busy bar waits for three consecutive samples at or above 80% host CPU, so a single spike no longer leaves the button animating as if Rektor were working.
- The desktop window, taskbar, Alt+Tab, Explorer, and the Windows installer use the Rektor icon instead of the blank default glyph.
- The Processes guide no longer claims table cells carry provenance badges.

## [0.1.7] - 2026-12-30

### Added

- Settings can show a tray icon (off by default). When the icon is live, closing the window hides it, the tray menu shows or hides Rektor or quits, and Ctrl+Alt+R toggles the window from any app.
- The taskbar button shows Busy while host CPU is at least 80% and a badge for processes at or above 25% CPU. Pause or turning the taskbar monitor off clears both.
- Menu or Shift+F10 opens the selected Processes, Network, Startup Apps, or Services row menu. Typing in search does not open a menu. Escape still closes the menu and leaves the filter in place.
- Desktop settings remember the last section, Processes sort, filter, List/Tree/Groups view, and whether the inspector is open. Older files keep Processes, CPU descending, an empty filter, List view, and the inspector open.
- Processes **CSV** copies the same capped visible window as Copy, with every column. Names and commands that contain a comma, quote, or newline are quoted.
- Processes **Columns** opens a chooser. Process stays first and always visible. Command stays last when shown. The middle columns hide and reorder, and the visible order persists in the settings file ([#59](https://github.com/involvex/Rektor/pull/59)).
- The sidebar and each right-hand detail panel resize from a drag handle. Double-click restores the default width. Widths persist in the settings file ([#57](https://github.com/involvex/Rektor/pull/57)).
- Right-click a Processes row for View details, End Task / End tree (confirm dialog), Set priority, Open file location, and Copy path / command ([#56](https://github.com/involvex/Rektor/pull/56)).
- Right-click a Network socket, Startup Apps, or Services row for the same kind of context menu as Processes. Stop, Restart, and disabling a writable startup entry ask for confirmation ([#58](https://github.com/involvex/Rektor/pull/58)).
- Settings can set Dark, Light, or System appearance, an accent preset, a font size, and a mono font. The choices persist in the settings file ([#55](https://github.com/involvex/Rektor/pull/55)).
- Settings can turn on a short session history. It is off by default. When on, Rektor keeps a capped ring of host CPU, memory, disk, and network plus the top process names. Command lines, user names, and remote addresses are never written ([#50](https://github.com/involvex/Rektor/pull/50)).
- Windows Settings can look up who has a file open. Type a path or drop a file. Restart Manager lists the locking processes. The lookup is read-only ([#52](https://github.com/involvex/Rektor/pull/52)).
- Processes letter keys cycle the selection to the next visible name starting with that letter. A remapped shortcut on the same letter still wins ([#53](https://github.com/involvex/Rektor/pull/53)).
- Processes Groups view buckets rows that share an executable, shows summed CPU, RAM, GPU, network, and disk on the family header, and collapses children from the twisty ([#53](https://github.com/involvex/Rektor/pull/53)).
- The Processes table shows an always-visible scrollbar, letter chips, a selected-row accent, and heat-tinted CPU, RAM, and GPU values ([#53](https://github.com/involvex/Rektor/pull/53)).
- A user guide with Windows screenshots, published to GitHub Pages from `docs/guide` ([#54](https://github.com/involvex/Rektor/pull/54)).

## [0.1.6] - 2026-12-28

### Added

- Windows installer (`rektor-setup-windows-x64.exe`) that installs Rektor under Program Files and, by default, registers it as the Task Manager via Image File Execution Options. Restore Windows Task Manager, `--restore-task-manager`, and uninstall remove that registration when it still points at this install. The portable `rektor-windows-x64.exe` stays available ([#44](https://github.com/involvex/Rektor/pull/44)).
- The Network socket table is capped at 200 rows after filter/sort, virtualized with `El::virtual_rows`, and shows `Showing N of M` when the cap hides rows ([#45](https://github.com/involvex/Rektor/pull/45)).
- Processes toolbar Run opens a dialog that launches a typed command. Windows uses `ShellExecuteW`; other hosts spawn with `std::process::Command`. Mock adds a synthetic process row. Empty input keeps Run disabled ([#45](https://github.com/involvex/Rektor/pull/45)).
- Settings can remap in-app shortcuts. Click a shortcut row, press the new chord, and Escape cancels. A chord already used by another action is refused. Overrides persist in the settings file; older files keep the defaults. Reset defaults restores the 1.0s interval, sampling, always on top, and shortcuts ([#47](https://github.com/involvex/Rektor/pull/47)).

### Changed

- The desktop package and binary are named `rektor`.
- The Processes copy action is labeled Copy so Run and End Task stay on the default window.

### Fixed

- Live process CPU is machine-wide (`0–100%`), matching the host card and Task Manager. sysinfo's per-core figure is divided by the logical CPU count ([#47](https://github.com/involvex/Rektor/pull/47)).
- Live sampling runs on the Settings interval instead of every input, hover, or spring frame. One sample builds the process list once, queries priority only for the inspected process, and enumerates sockets once ([#46](https://github.com/involvex/Rektor/pull/46)).
- The Windows desktop binary is a GUI subsystem app, so Start, the installer, and Task Manager launch no longer flash a console ([#46](https://github.com/involvex/Rektor/pull/46)).

## [0.1.5] - 2026-12-14

### Added

- The Network socket table is sortable by Process, PID, Protocol, Local, Remote, and State. The filter query still applies first ([#28](https://github.com/involvex/Rektor/pull/28)).
- Up and Down move the Processes selection through the same capped visible window used by Copy TSV and End Task, including collapsed tree branches. Enter opens the inspector ([#29](https://github.com/involvex/Rektor/pull/29)).
- Services can restart the selected service through SCM. A stopped service starts. Access denied toasts "Needs elevation" ([#30](https://github.com/involvex/Rektor/pull/30)).
- End Task and End tree keep a process that refuses `process.kill()` and show a toast, including when access is denied ([#31](https://github.com/involvex/Rektor/pull/31)).
- Service startup type can be set to Manual, Automatic, or Disabled. `enable_service` stays a wrapper. Access denied toasts "Needs elevation" ([#34](https://github.com/involvex/Rektor/pull/34)).
- An empty socket, startup, or service collect keeps the last non-empty list and shows a Stale badge ([#35](https://github.com/involvex/Rektor/pull/35)).
- The inspector stores the executable path and opens its folder (`explorer /select,` on Windows, `xdg-open` on Linux). A missing path or a failed spawn is a toast ([#36](https://github.com/involvex/Rektor/pull/36)).
- The inspector can set Idle, Below normal, Normal, Above normal, or High through `SetPriorityClass`. Realtime is not offered. Mock stores the class ([#37](https://github.com/involvex/Rektor/pull/37)).
- HKCU Run entries and the user Startup folder can be enabled or disabled through StartupApproved. Disabled entries stay listed. HKLM entries stay read-only and toast "Needs elevation" ([#38](https://github.com/involvex/Rektor/pull/38)).

### Fixed

- CPU and GPU bars use a fixed 0–100% scale. VRAM history is commitment percent, not RAM ([#32](https://github.com/involvex/Rektor/pull/32)).
- Service restart no longer sleeps on the UI thread. A running service returns Pending and the sample tick starts it after `SERVICE_STOPPED` ([#33](https://github.com/involvex/Rektor/pull/33)).
- The per-core grid shows every logical CPU, eight columns per row, instead of stopping at 16 ([#39](https://github.com/involvex/Rektor/pull/39)). A short last row is padded so those cores stay the same width ([#41](https://github.com/involvex/Rektor/pull/41)).

## [0.1.4] - 2026-12-13

### Added

- Host disk bytes/sec on Performance and a per-process disk column.
- Always on top, persisted with the sample interval and pause.
- Toolbar polish and the v0.1.4 Windows release asset.

[0.1.7]: https://github.com/involvex/Rektor/releases/tag/v0.1.7
[0.1.6]: https://github.com/involvex/Rektor/releases/tag/v0.1.6
[0.1.5]: https://github.com/involvex/Rektor/releases/tag/v0.1.5
[0.1.4]: https://github.com/involvex/Rektor/releases/tag/v0.1.4
