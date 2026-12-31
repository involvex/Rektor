# Share draft

Status: the `v0.1.7` tag and both Windows assets are live. Unreleased work after that tag includes Efficiency mode, inspector sparklines, single-instance launch, window placement, and Close connection for established IPv4 TCP sockets. Human posts this after the next tag; do not automate outbound posts from agents.

## Audience

Windows users who want a dark, Rune-based process/telemetry monitor, and people following the Rektor GitHub Releases.

## Announcement

Rektor v0.1.7: Processes can hide and reorder columns, copy the visible table as CSV, and open a row context menu from right-click or Menu / Shift+F10. Settings can change appearance, accent, and font, record a short session history, show a tray icon, and remember the last section plus Processes sort, filter, view, and inspector state. Grab `rektor-setup-windows-x64.exe` or the portable `rektor-windows-x64.exe` from the [v0.1.7 release](https://github.com/involvex/Rektor/releases/tag/v0.1.7), or clone and run `rune dev`. Repo: https://github.com/involvex/Rektor

## What works

- Processes: filter/sort, list, tree, or groups, keyboard row navigation, Run, End Task / End tree confirm, Copy as TSV or CSV, Disk column, machine-wide CPU `0–100%`, a Columns chooser with persisted order, a row context menu from right-click or Menu / Shift+F10, and a toast when a kill is refused
- Inspector: command, executable path, Open file location, priority (Idle, Below normal, Normal, Above normal, High), Efficiency mode, and per-process CPU/RAM sparklines
- Performance / GPU cards with a fixed 0–100% bar scale, VRAM commitment history, every logical CPU in the per-core grid, and host Disk read/write
- Network: host throughput charts, top talkers, a sortable, capped, virtualized socket table from `netstat2`, a socket row menu, and Close connection for one established IPv4 TCP socket after confirm
- Startup Apps and Services (Windows): sortable tables, HKCU StartupApproved toggles, service Start/Stop/Restart, Manual / Automatic / Disabled, and row menus
- Settings: sample interval (0.5 / 1.0 / 2.0), pause, Always on top, opt-in tray icon, taskbar monitor, appearance, accent, font size, mono font, opt-in session history, remappable in-app shortcuts, Reset defaults, and a read-only file-lock lookup on Windows. Ctrl+Alt+R shows or hides the window. The last section and Processes sort, filter, view, and inspector state persist
- Windows installer: Program Files install, optional Task Manager replace through Image File Execution Options, Start Menu restore, uninstall restore. The desktop binary is a GUI app, so launch does not flash a console.

## Caveats (say these plainly)

- **Elevation:** Setup, Task Manager replace/restore, End Task, priority, Efficiency mode, Close connection, HKLM startup entries, and some service actions need an elevated process; the toast reports elevation / unsupported / failed. Realtime priority is not offered. The installer does not rewrite System32 `taskmgr.exe`. Close connection is IPv4 TCP only.
- **Estimated rates:** Per-process Network may be Measured (TCP Estats) or Estimated (connection-weighted host share). GPU may show Estimated during PDH warm-up. Startup impact is Measured from WDI StartupInfo when readable, otherwise “—” / NotMeasured.
- **Disk / I/O:** Per-process Disk is Measured from sysinfo process I/O counters; on Windows those counters include non-disk I/O. Host Disk uses volume counters when `Disks` opens.
- **Stale lists:** An empty socket, startup, or service collect keeps the last non-empty list and shows a Stale badge.
- **Sockets / FDs / NPU:** Socket collection can be empty without permission or off-platform. The socket table shows at most 200 rows after filter/sort. Live FDs stay “—”. NPU stays “Not sampled”.
- **Run:** The command dialog launches what you type. It does not add elevation.
- **CSV:** Copy and CSV write every Processes column, including columns hidden in the chooser. CSV quotes a cell that contains a comma, quote, or newline.

## Free channels (pick one)

- GitHub README / Discussions / release notes
- Relevant Discord or forum (no spam)
- Personal social post (human posts this)

## Do not

- Paid ads, boosts, or new SaaS accounts
- Cold-message strangers at scale
