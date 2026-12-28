# GPU and NPU

GPU and NPU lists adapters from the host GPU sampler. Each card shows utilization history on a 0–100% scale.

![GPU and NPU](screenshots/gpu.png)

The detail panel shows the selected adapter and VRAM commitment. Top GPU consumers list process name, PID, and GPU percent. Selecting a consumer jumps to Processes with the inspector open.

Per-process GPU on Windows uses PDH `\GPU Engine(*)\Utilization Percentage`. During PDH warm-up the badge can read Estimated. When no GPU counter is available, the UI shows Unavailable.

NPU stays **Not sampled**. There is no NPU data source.
