# Rektor

System process and telemetry monitor built with [Rune](https://github.com/anomalyco/rune) (`create-rune-app` scaffold + `rune-kit` / OpenCode theme). Desktop-first dark mode. Processes is the start screen; Performance and Network reuse the same shell chrome. Desktop sampling uses `sysinfo` (`SysinfoSource`) for CPU/RAM/cmd/GPU plus `netstat2` / TCP Estats for per-process network; headless tests stay on `MockSource`.

## Features

- Processes: filter, sort, list, tree, or groups, a capped virtualized table, Columns, resizable columns, Run, Copy as TSV or CSV, End Task / End tree, and a row context menu from right-click or Menu / Shift+F10, including affinity, dump files, and copy details. Live process CPU is machine-wide `0–100%`. A refused kill stays in the list and shows a toast.
- Performance: CPU, memory, disk, and network, plus volume cards with paired read and write history. CPU and GPU bars use a fixed 0–100% scale. VRAM history is commitment percent. The per-core grid shows every logical CPU. Context menus copy host and card summaries.
- GPU: adapter utilization, a single-engine chart, and top consumers.
- Network: host throughput and a filterable, capped, virtualized socket table with resizable columns. Close connection ends one established IPv4 TCP socket after a confirm dialog.
- Inspector: command, executable path, open file location, priority (Idle through High), Efficiency mode, and per-process CPU/RAM sparklines.
- Windows only: Startup Apps (StartupApproved for HKCU; HKLM stays read-only), Services (start, stop, restart, and Manual / Automatic / Disabled), and a read-only "Who has this file open" lookup.
- Settings: sample interval, pause, always on top, opt-in tray icon, taskbar monitor, appearance, accent, font size, mono font, opt-in session history, remappable in-app shortcuts, and Reset defaults. Ctrl+Alt+R shows or hides the window. The last section and Processes sort, filter, view, and inspector state persist.

Startup Apps and Services are hidden off Windows.

Full guide: [https://involvex.github.io/Rektor/](https://involvex.github.io/Rektor/). Sources live in [`docs/guide`](docs/guide). Build locally with `mdbook build`.

![Processes](docs/guide/screenshots/processes.png)

![Performance](docs/guide/screenshots/performance.png)

![Network](docs/guide/screenshots/network.png)

## Develop (desktop)

```sh
rune dev
```

Edit `crates/app/src/view.rs` and `crates/app/src/ui/**/*.rs` for hot patch. Struct / `State` or signature changes rebuild and relaunch.

Build the documentation site with [mdBook](https://rust-lang.github.io/mdBook/):

```sh
mdbook build
```

That writes static HTML to `docs/book`. `.github/workflows/pages.yml` builds the book on pull requests and deploys it to GitHub Pages on `main`.

## Verify

```sh
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions (`.github/workflows/ci.yml`) runs those on `windows-latest`: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, then `cargo fmt --all -- --check`.

On this machine prefer `C:\Users\lukas\.cargo\bin\rune.exe` if the Bun-global `rune` fails to start.

## Release

Bump every crate version from the workspace root (PowerShell on Windows, bash elsewhere), commit, then push a `v*` tag (or run the Release workflow with that tag) to build `desktop` and attach `rektor-windows-x64.exe` plus `rektor-setup-windows-x64.exe` to a GitHub Release:

The installer copies Rektor to Program Files, adds a Start Menu shortcut, and by default registers Rektor as the Task Manager (Ctrl+Shift+Esc / `taskmgr.exe`) through Image File Execution Options. It does not replace `C:\Windows\System32\taskmgr.exe`. **Restore Windows Task Manager** in the Start Menu, `rektor.exe --restore-task-manager`, and uninstall all remove that registration when it still points at this install. Setup and restore need elevation.

```powershell
.\scripts\bump-version.ps1 0.1.8
```

```sh
./scripts/bump-version.sh 0.1.8
git add Cargo.toml crates/*/Cargo.toml CHANGELOG.md
git commit -m "chore: release 0.1.8"
git tag v0.1.8
git push origin HEAD v0.1.8
```

The last published release is [v0.1.7](https://github.com/involvex/Rektor/releases/tag/v0.1.7). Tagging remains a separate step from the version bump; the Release workflow then attaches `rektor-windows-x64.exe` and `rektor-setup-windows-x64.exe`.

Local installer build (Inno Setup 6 `iscc` on PATH, after a release binary exists). `iscc` reads `%CARGO_TARGET_DIR%\release\rektor.exe` when that variable is set, otherwise `target\release\rektor.exe`:

```powershell
cargo build --release -p rektor --bin rektor
iscc /DMyAppVersion=0.1.8 installers\rektor.iss
```

## Layout

- `crates/app` — shell + Processes / Performance / Network UI
- `crates/telemetry` — `HostSample` / `MockSource` / `SysinfoSource` / filter+sort (no Rune)
- `crates/desktop` — thin package; binary name `rektor` (`rektor::desktop_spec()`)
- `installers/rektor.iss` — Windows Inno Setup script (Program Files, Task Manager replace, restore)

## Rune pin

Pinned to Rune `dev` revision `a75c68af4d2d` (see `.rune-pin.json`). Update with `rune pins sync --rev <sha>` (or bump every `rev` together), then `rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`
