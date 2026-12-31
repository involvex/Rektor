# Rektor

Rektor is a desktop system process and telemetry monitor built with [Rune](https://github.com/anomalyco/rune). It opens on Processes. Performance, GPU and NPU, and Network share the same dark shell. On Windows the sidebar also lists Startup Apps and Services.

![Processes](screenshots/processes.png)

## What it shows

- **Processes.** Filter, sort, list, tree, or groups, a capped virtualized table, Run, and End Task. Live process CPU is machine-wide `0–100%`.
- **Inspector.** Command, executable path, open file location, priority from Idle through High, EcoQoS efficiency mode, and per-process CPU/RAM history sparklines.
- **Performance.** CPU, memory, disk, and network. CPU and GPU bars use a fixed 0–100% scale. The per-core grid shows every logical CPU.
- **GPU and NPU.** Adapter cards, utilization history, and top GPU consumers. NPU stays **Not sampled**.
- **Network.** Host throughput and a filterable, capped, virtualized socket table.
- **Startup Apps and Services.** Windows only. HKCU startup entries can be toggled. Services can start, stop, restart, and change start type.
- **Settings.** Sample interval, pause, always on top, opt-in tray icon, taskbar monitor, opt-in session history, remappable shortcuts, and a read-only file-lock lookup on Windows. Ctrl+Alt+R shows or hides the window.

Startup Apps and Services are hidden off Windows.

## Get started

1. [Install Rektor](install.md) from a GitHub Release, or build it from source.
2. Open Processes and select a row to inspect it.
3. Use the sidebar or the digit keys to move between sections.

The published guide lives at [https://involvex.github.io/Rektor/](https://involvex.github.io/Rektor/). Source is [github.com/involvex/Rektor](https://github.com/involvex/Rektor).
