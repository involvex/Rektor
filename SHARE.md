# Share note — Rektor v0.1.6

Status: draft until the `v0.1.6` tag and both Windows assets are live. Human posts this; do not automate outbound posts from agents.

## Audience

Windows users who want a dark, Rune-based process/telemetry monitor, and people following the Rektor GitHub Releases.

## Announcement

Rektor v0.1.6: a Windows installer can register Rektor as Task Manager, the Network socket table is virtualized and capped, Processes can Run a new task, live process CPU is machine-wide, and Settings can remap in-app shortcuts. Grab `rektor-setup-windows-x64.exe` or the portable `rektor-windows-x64.exe` from the [v0.1.6 release](https://github.com/involvex/Rektor/releases/tag/v0.1.6), or clone and run `rune dev`. Repo: https://github.com/involvex/Rektor

## What works

- Processes: filter/sort, list or tree, keyboard row navigation, Run, End Task / End tree confirm, Copy as TSV, Disk column, machine-wide CPU `0–100%`, and a toast when a kill is refused
- Inspector: command, executable path, Open file location, and priority (Idle, Below normal, Normal, Above normal, High)
- Performance / GPU cards with a fixed 0–100% bar scale, VRAM commitment history, every logical CPU in the per-core grid, and host Disk read/write
- Network: host throughput charts, top talkers, and a sortable, capped, virtualized socket table from `netstat2`
- Startup Apps and Services (Windows): sortable tables, HKCU StartupApproved toggles, service Start/Stop/Restart, and Manual / Automatic / Disabled
- Settings: sample interval (0.5 / 1.0 / 2.0), pause, Always on top, remappable in-app shortcuts, and Reset defaults
- Windows installer: Program Files install, optional Task Manager replace through Image File Execution Options, Start Menu restore, uninstall restore. The desktop binary is a GUI app, so launch does not flash a console.

## Caveats (say these plainly)

- **Elevation:** Setup, Task Manager replace/restore, End Task, priority, HKLM startup entries, and some service actions need an elevated process; the toast reports elevation / unsupported / failed. Realtime priority is not offered. The installer does not rewrite System32 `taskmgr.exe`.
- **Estimated rates:** Per-process Network may be Measured (TCP Estats) or Estimated (connection-weighted host share). GPU may show Estimated during PDH warm-up. Startup impact is Measured from WDI StartupInfo when readable, otherwise “—” / NotMeasured.
- **Disk / I/O:** Per-process Disk is Measured from sysinfo process I/O counters; on Windows those counters include non-disk I/O. Host Disk uses volume counters when `Disks` opens.
- **Stale lists:** An empty socket, startup, or service collect keeps the last non-empty list and shows a Stale badge.
- **Sockets / FDs / NPU:** Socket collection can be empty without permission or off-platform. The socket table shows at most 200 rows after filter/sort. Live FDs stay “—”. NPU stays “Not sampled”.
- **Run:** The command dialog launches what you type. It does not add elevation.

## Free channels (pick one)

- GitHub README / Discussions / release notes
- Relevant Discord or forum (no spam)
- Personal social post (human posts this)

## Do not

- Paid ads, boosts, or new SaaS accounts
- Cold-message strangers at scale
