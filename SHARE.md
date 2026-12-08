# Share draft — Rektor service controls

Status: draft only. Do not post publicly from this file.

## One-liner

Rektor can start, stop, and enable Windows services from the Services pane — same dark shell as Processes/Performance.

## Try it

```bash
git clone https://github.com/involvex/Rektor
cd Rektor
rune dev
```

Open **Services**, select a row, use **Start** / **Stop** / **Enable** in the detail panel. Live SCM changes may need elevation; headless mock rows update immediately.

## Notes

- Enable sets startup type to Automatic via `ChangeServiceConfigW`.
- Lists refresh every 5s (forced after an action).
