# GPU and NPU

GPU and NPU lists adapters from the host GPU sampler. Each card shows utilization history on a 0–100% scale. Copy output names the first adapter; Rektor does not enumerate extra GPUs.

![GPU and NPU](screenshots/gpu.png)

The detail panel shows the selected adapter and VRAM commitment. Top GPU consumers list process name, PID, and GPU percent. Selecting a consumer jumps to Processes with the inspector open. Right-click a consumer to open the same process menu as Processes.

The utilization chart starts on overall adapter history. Right-click the chart and choose **Change graph to** for overall utilization or a single engine. Engines come from Windows PDH `\GPU Engine(*)` instances aggregated by adapter and engine type (`3D`, `Copy`, `Video Decode`, `Video Encode`, `Compute`). When no engines are sampled, **Single engine** stays disabled. The chart stays on the first adapter.

**Copy summary** on the chart header copies adapter details. Right-click an adapter card to copy that card. Right-click the details panel for **Copy adapter details**. Menu or Shift+F10 opens the chart menu.

Per-process GPU on Windows uses PDH `\GPU Engine(*)\Utilization Percentage`. During PDH warm-up the badge can read Estimated. When no GPU counter is available, the UI shows Unavailable.

NPU stays **Not sampled**. There is no NPU data source.
