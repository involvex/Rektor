# Performance

Performance shows host CPU, memory, GPU, network, and disk.

![Performance](screenshots/performance.png)

The top cards are live subsystem summaries. Selecting a card opens that series in the detail panel.

- **CPU utilization** is a history chart. Axis labels follow the sample interval: 32 samples × 0.5s / 1.0s / 2.0s is 16s / 32s / 64s. Right-click the chart and choose **Change graph to** for overall utilization or logical processors. Logical processors shows the current per-core tick on the fixed 0–100% scale.
- **Memory allocation** shows used RAM against installed RAM.
- **CPU and GPU bars** use a fixed 0–100% scale.
- **VRAM history** is commitment percent, not RAM.
- **Per-core CPU** shows every logical CPU, eight columns per row. A short last row is padded so those cores stay the same width. Right-click the grid to switch the CPU chart back to overall utilization.
- **Hardware** lists clock, logical CPU count, load average, OS, swap, process count, and up to four volumes. Disk rows are volumes and mount points, not physical drives.
- **Host disk** read/write bytes per second come from volume counters when those counters open. The Disk chart sums those rows, so the host total matches the volume rates.

Selecting Disk shows an **All disks** card and one card per volume inside the chart panel. Each volume card names the mount, filesystem, kind, used/free capacity, and current read and write rates. Click a card, or right-click it and choose **View this disk**, to drive the chart with paired read and write bars for that volume. **All disks** keeps the summed host series. A vanished volume falls back to All disks.

**Copy summary** on the chart header copies hostname, OS, CPU, memory, GPU, network, and per-volume disks. Right-click a subsystem card to copy that subsystem. Right-click a volume card for **Copy disk info**. Right-click the chart for **Change graph to**, **Update speed**, and **Copy summary**. Right-click Hardware & Kernel for **Copy hardware summary**. Menu or Shift+F10 opens the chart menu.

**Pause** and the live interval badge match Settings. Space pauses or resumes sampling.
