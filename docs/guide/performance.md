# Performance

Performance shows host CPU, memory, GPU, network, and disk.

![Performance](screenshots/performance.png)

The top cards are live subsystem summaries. Selecting a card opens that series in the detail panel.

- **CPU utilization** is a history chart. Axis labels follow the sample interval: 32 samples × 0.5s / 1.0s / 2.0s is 16s / 32s / 64s.
- **Memory allocation** shows used RAM against installed RAM.
- **CPU and GPU bars** use a fixed 0–100% scale.
- **VRAM history** is commitment percent, not RAM.
- **Per-core CPU** shows every logical CPU, eight columns per row. A short last row is padded so those cores stay the same width.
- **Hardware** lists clock, logical CPU count, load average, OS, swap, and process count.
- **Host disk** read/write bytes per second come from volume counters when those counters open.

**Pause** and the live interval badge match Settings. Space pauses or resumes sampling.
