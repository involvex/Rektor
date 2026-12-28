# Settings

Settings owns sampling, window behavior, session history, shortcuts, and the telemetry backend notes. The cards scroll inside the pane.

![Settings](screenshots/settings.png)

## Sampling

Sample every **0.5s**, **1.0s**, or **2.0s**. Pause Telemetry stops live samples. The live badge on other sections reads the same interval.

## Window

Always on top keeps the window above other windows.

## Session history

Session history is off by default. When on, each live sample appends host CPU, memory, disk, and network plus the top few process names to a capped ring. Command lines, user names, and remote addresses are never written.

On Windows the file is `%APPDATA%\Rektor\session-history.txt`.

## Who has this file open

Windows Settings includes a read-only lookup. Type a path or drop a file. Restart Manager lists the locking processes. The lookup never shuts a process down.

![Who has this file open](screenshots/file-locks.png)

## Keyboard shortcuts

Click a shortcut row, press the new chord, and Escape cancels. A chord already used by another action is refused. Escape itself stays reserved for clearing the filter and closing dialogs. See [Keyboard shortcuts](shortcuts.md).

## Defaults and telemetry

**Reset defaults** restores the 1.0s interval, sampling, always on top off, session history off, and default shortcuts.

The Telemetry card shows the backend, interval, pause, provenance, and settings path. If live sampling cannot open, the session stays on sample data and the toolbar shows a **Sample data** badge.

On Windows, settings persist to `%APPDATA%\Rektor\settings.txt`. A missing or malformed file keeps 1.0s, not paused, not always on top, session history off, and default shortcuts.
