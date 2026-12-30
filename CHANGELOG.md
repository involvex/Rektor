# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Right-click a Network socket, Startup Apps, or Services row for the same kind of context menu as Processes. Stop, Restart, and disabling a writable startup entry ask for confirmation.
- Settings can turn on a short session history. It is off by default. When on, Rektor keeps a capped ring of host CPU, memory, disk, and network plus the top process names. Command lines, user names, and remote addresses are never written.
- Windows Settings can look up who has a file open. Type a path or drop a file. Restart Manager lists the locking processes. The lookup is read-only.
- Processes letter keys cycle the selection to the next visible name starting with that letter. A remapped shortcut on the same letter still wins.
- Processes Groups view buckets rows that share an executable, shows summed CPU, RAM, GPU, network, and disk on the family header, and collapses children from the twisty.
- The Processes table shows an always-visible scrollbar, letter chips, a selected-row accent, and heat-tinted CPU, RAM, and GPU values.
- A user guide with Windows screenshots, published to GitHub Pages from `docs/guide`.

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

[0.1.6]: https://github.com/involvex/Rektor/releases/tag/v0.1.6
[0.1.5]: https://github.com/involvex/Rektor/releases/tag/v0.1.5
[0.1.4]: https://github.com/involvex/Rektor/releases/tag/v0.1.4
