# Install

Rektor ships Windows binaries on [GitHub Releases](https://github.com/involvex/Rektor/releases). The last published release is [v0.1.6](https://github.com/involvex/Rektor/releases/tag/v0.1.6).

## Portable binary

Download `rektor-windows-x64.exe` and run it. The desktop binary is a GUI app, so launch does not open a console.

## Windows installer

Download `rektor-setup-windows-x64.exe`. Setup copies Rektor to Program Files and adds a Start Menu shortcut. Setup needs elevation.

By default the installer also registers Rektor as Task Manager through Image File Execution Options on `taskmgr.exe` (native and Wow6432Node). Ctrl+Shift+Esc and `taskmgr.exe` then open Rektor. Setup leaves `C:\Windows\System32\taskmgr.exe` in place.

## Restore Windows Task Manager

Use any of these when the registration still points at this install:

- **Restore Windows Task Manager** in the Start Menu
- `rektor.exe --restore-task-manager`
- Uninstall Rektor

Restore needs elevation. It deletes the IFEO `Debugger` value only when that value still points at this `rektor.exe`.

## Task Manager replace from the binary

```powershell
rektor.exe --replace-task-manager
rektor.exe --restore-task-manager
```

IFEO launches append the original `taskmgr.exe` command line. The desktop binary ignores those extra arguments and opens the GUI.

## Build from source

See [Develop](develop.md). After a release build, the Inno Setup script packs the binary:

```powershell
cargo build --release -p rektor --bin rektor
iscc /DMyAppVersion=0.1.6 installers\rektor.iss
```

`iscc` reads `%CARGO_TARGET_DIR%\release\rektor.exe` when that variable is set, otherwise `target\release\rektor.exe`.
