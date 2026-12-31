# Services

Services is a Windows section. It enumerates services from the Service Control Manager.

![Services](screenshots/services.png)

Summary cards count services, running, stopped, and automatic start. The table is sortable. Filter by name or status. Select a row to see the live description and actions. Right-click a row (Ctrl-click on macOS), or press Menu or Shift+F10, for Start, Stop, Restart, and Start type.

- **Start**, **Stop**, and **Restart** call the service controller. **Stop** and **Restart** ask for confirmation from the detail panel and the row menu.
- Restart of a running service stops it, then starts it after it reports stopped, or fails after 15 seconds. A stopped service starts immediately.
- Startup type can be set to Manual, Automatic, or Disabled.

Lists refresh after a successful action and when a stop is accepted. Access denied toasts **Needs elevation**. The toast reports Restarting, then success, elevation, or failure.

A later empty collect keeps the last non-empty list and shows a **Stale** badge.
