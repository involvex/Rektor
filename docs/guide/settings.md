# Settings

Settings owns appearance, sampling, window behavior, tray, taskbar monitor, session history, shortcuts, and the telemetry backend notes. The cards scroll inside the pane.

![Settings](screenshots/settings.png)

## Appearance

**Dark**, **Light**, or **System** sets the window appearance. System follows the OS.

Accent presets — **Ember**, **Blue**, **Cobalt**, **Lilac**, **Mint**, **Amber** — recolor buttons, selection, and focus rings. Chart colors stay semantic (mint for measured / running, coral for heat).

**Compact**, **Default**, or **Large** scales app text and kit controls. Mono text uses bundled **IBM Plex Mono** or the **System** monospace font.

The default look is Dark, Ember, Default, and IBM Plex Mono.

## Sampling

Sample every **0.5s**, **1.0s**, or **2.0s**. Pause Telemetry stops live samples. The live badge on other sections reads the same interval.

## Window

Always on top keeps the window above other windows.

The tray icon is off by default. When it is on, closing the window hides it. The tray menu shows or hides Rektor, or quits. Ctrl+Alt+R shows or hides the window from any app.

The taskbar monitor is on by default. The taskbar button shows Busy after three samples at or above 80% host CPU, and a badge counts processes at or above 25% CPU. Pause clears both.

The desktop window remembers its position, size, and maximized state in the settings file. Launching the same executable again brings the existing window forward instead of opening a second process. An installed build and a development build can still run at the same time.

Right-click the custom title bar for **Always on top** and **Close**.

## Session history

Session history is off by default. When on, each live sample appends host CPU, memory, disk, and network plus the top few process names to a capped ring. Command lines, user names, and remote addresses are never written.

On Windows the file is `%APPDATA%\Rektor\session-history.txt`.

## Who has this file open

Windows Settings includes a read-only lookup. Type a path or drop a file. Restart Manager lists the locking processes. The lookup never shuts a process down. Click a lock row to jump to that process on Processes with the inspector open. If that PID is not in the current sample, a toast says so. The Settings screenshot above shows a live lookup.

## Keyboard shortcuts

Click a shortcut row, press the new chord, and Escape cancels. A chord already used by another action is refused. Escape itself stays reserved for clearing the filter and closing dialogs. See [Keyboard shortcuts](shortcuts.md).

Right-click the Settings pane, or press Menu or Shift+F10, to copy the settings path or the backend summary.

## Defaults and telemetry

**Reset defaults** restores the 1.0s interval, sampling, always on top off, tray off, taskbar monitor on, session history off, Dark / Ember / Default / IBM Plex Mono, default panel widths, the default Processes columns, default table column widths, and default shortcuts.

The Telemetry card shows the backend, interval, pause, appearance, provenance, and settings path. If live sampling cannot open, the session stays on sample data and the toolbar shows a **Sample data** badge.

On Windows, settings persist to `%APPDATA%\Rektor\settings.txt`. A missing or malformed file keeps 1.0s, not paused, not always on top, tray off, taskbar monitor on, session history off, Dark / Ember / Default / IBM Plex Mono, 200px sidebar and 280px detail panels, the default Processes columns, default table column widths, default shortcuts, Processes, CPU descending, an empty filter, List view, and the inspector open. Older files without `process_columns` keep Process, PID, CPU, RAM, GPU, Network, Disk, and Command. Older files without `column_width.*` keep the default column widths. The last section, Processes sort, filter, view, and inspector open state also persist; older files keep those defaults. Window position, size, and maximized state persist too; older files keep the default 1280×800 window. A stale Windows-only section falls back to Settings off Windows.

Drag the hairline between the sidebar and the content, or between a table and its detail panel, to resize that panel. Double-click the handle to restore the default width. Table headers use the same drag and double-click pattern for column widths.
