# Share note — Rektor v0.1.3

Status: ready to post. Human posts this; do not automate outbound posts from agents.

## Audience

Windows users who want a dark, Rune-based process/telemetry monitor, and people following the Rektor GitHub Releases.

## Announcement

Rektor v0.1.3: copy the visible Processes table as TSV, cap huge lists with a “Showing N of M” footer, and browse a live socket table (PID, local/remote, state) filtered by process, IP, or port on Network. Grab `rektor-windows-x64.exe` from the [latest release](https://github.com/involvex/Rektor/releases), or clone and run `rune dev`. Repo: https://github.com/involvex/Rektor

## What works

- Processes: filter/sort, End Task confirm, Copy as TSV (header + visible capped rows, normalized cmd), Disk column
- Performance / GPU cards with honest sparkline windows (HISTORY_LEN × sample interval); host Disk read/write throughput card
- Network: host throughput charts, top talkers, socket table from `netstat2`
- Startup Apps and Services (Windows): sortable tables, service Start/Stop/Enable with toasts, live service descriptions
- Settings: sample interval (0.5 / 1.0 / 2.0), pause, and Always on top (Rune window stacking); keyboard shortcuts listed there

## Caveats (say these plainly)

- **Elevation:** Start/Stop/Enable on some services needs an elevated process; the toast reports elevation / unsupported / failed.
- **Estimated rates:** Per-process Network may be Measured (TCP Estats) or Estimated (connection-weighted host share). GPU may show Estimated during PDH warm-up. Startup impact is Measured from WDI StartupInfo when readable, otherwise “—” / NotMeasured.
- **Disk / I/O:** Per-process Disk is Measured from sysinfo process I/O counters; on Windows those counters include non-disk I/O. Host Disk uses volume counters when `Disks` opens.
- **Sockets / FDs / NPU:** Socket collection can be empty without permission or off-platform. Live FDs stay “—”. NPU stays “Not sampled”.

## Free channels (pick one)

- GitHub README / Discussions / release notes
- Relevant Discord or forum (no spam)
- Personal social post (human posts this)

## Do not

- Paid ads, boosts, or new SaaS accounts
- Cold-message strangers at scale
