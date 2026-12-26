# Share note — Rektor v0.1.5

Status: ready to post. Human posts this; do not automate outbound posts from agents.

## Audience

Windows users who want a dark, Rune-based process/telemetry monitor, and people following the Rektor GitHub Releases.

## Announcement

Rektor v0.1.5: End Task keeps a refused kill and shows a toast, the inspector can open the executable folder and set priority (Idle through High), HKCU startup entries can be enabled or disabled, and services can restart or change Manual / Automatic / Disabled. Grab `rektor-windows-x64.exe` from the [v0.1.5 release](https://github.com/involvex/Rektor/releases/tag/v0.1.5), or clone and run `rune dev`. Repo: https://github.com/involvex/Rektor

## What works

- Processes: filter/sort, list or tree, keyboard row navigation, End Task / End tree confirm, Copy as TSV, Disk column, and a toast when a kill is refused
- Inspector: command, executable path, Open file location, and priority (Idle, Below normal, Normal, Above normal, High)
- Performance / GPU cards with a fixed 0–100% bar scale, VRAM commitment history, every logical CPU in the per-core grid, and host Disk read/write
- Network: host throughput charts, top talkers, and a sortable socket table from `netstat2`
- Startup Apps and Services (Windows): sortable tables, HKCU StartupApproved toggles, service Start/Stop/Restart, and Manual / Automatic / Disabled
- Settings: sample interval (0.5 / 1.0 / 2.0), pause, and Always on top; keyboard shortcuts listed there

## Caveats (say these plainly)

- **Elevation:** End Task, priority, HKLM startup entries, and some service actions need an elevated process; the toast reports elevation / unsupported / failed. Realtime priority is not offered.
- **Estimated rates:** Per-process Network may be Measured (TCP Estats) or Estimated (connection-weighted host share). GPU may show Estimated during PDH warm-up. Startup impact is Measured from WDI StartupInfo when readable, otherwise “—” / NotMeasured.
- **Disk / I/O:** Per-process Disk is Measured from sysinfo process I/O counters; on Windows those counters include non-disk I/O. Host Disk uses volume counters when `Disks` opens.
- **Stale lists:** An empty socket, startup, or service collect keeps the last non-empty list and shows a Stale badge.
- **Sockets / FDs / NPU:** Socket collection can be empty without permission or off-platform. Live FDs stay “—”. NPU stays “Not sampled”.

## Free channels (pick one)

- GitHub README / Discussions / release notes
- Relevant Discord or forum (no spam)
- Personal social post (human posts this)

## Do not

- Paid ads, boosts, or new SaaS accounts
- Cold-message strangers at scale
