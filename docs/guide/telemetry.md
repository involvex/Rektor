# Telemetry

Rektor labels how a number was obtained so estimated rates stay distinct from measured counters.

## Provenance badges

| Badge | Meaning |
| --- | --- |
| Measured | The counter was read from the host API named in Settings. |
| Estimated | The value is a share or a warm-up reading. |
| Unavailable | No counter exists for this cell. |
| Stale | A later empty collect kept the last non-empty list. |

- **Per-process network.** Measured from TCP statistics, otherwise a connection-weighted host share.
- **Per-process GPU.** Windows PDH utilization. Estimated during PDH warm-up.
- **Per-process disk.** Process I/O counters. On Windows those counters include non-disk I/O.
- **Startup impact.** Measured from WDI `StartupInfo` XML when that folder is readable. When Windows denies the folder or no measurements exist, Startup Apps shows one unavailable banner and the Impact and Provenance cells read `—`. A readable file that does not match an entry still shows Unavailable on that row.

## Honest empty values

- Live file descriptors show `—`.
- NPU stays **Not sampled**.
- Socket collection can be empty without permission. The table then stays empty or keeps the last non-empty list with Stale.

## Sample data fallback

If System, Networks, Users, or GPUs cannot open, the session stays on sample data and the toolbar shows a **Sample data** badge. Settings lists the init error.

## Elevation

End Task, priority, HKLM startup entries, some service actions, installer setup, and Task Manager replace/restore can need elevation. The toast reports elevation, unsupported, or failed. Rektor does not ship a driver.
