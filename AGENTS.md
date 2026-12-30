# AGENTS.md

## Commands

- `rune dev` — desktop hot reload / watch-and-restart
- `rune check` — verify pins and `cargo check`
- `cargo fmt --all` — format the workspace
- `cargo test --workspace` — telemetry, app, and desktop tests (CI `test-args`)
- `cargo clippy --workspace --all-targets -- -D warnings` — CI clippy gate
- CI (`.github/workflows/ci.yml`) — `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, then `cargo fmt --all -- --check` on `windows-latest`
- Release (`.github/workflows/release.yml`) — `cargo build --release -p rektor --bin rektor` then `iscc /DMyAppVersion=<semver> installers\rektor.iss` on `v*` tag push or dispatch; assets `rektor-windows-x64.exe` and `rektor-setup-windows-x64.exe`. `iscc` packs `%CARGO_TARGET_DIR%\release\rektor.exe` when set, else `target\release\rektor.exe`
- `./scripts/bump-version.sh <semver>` / `.\scripts\bump-version.ps1 <semver>` — set `[workspace.package].version` and keep crate `version = { workspace = true }`
- `mdbook build` — render the user guide from `docs/guide` into `docs/book` (gitignored). Pages (`.github/workflows/pages.yml`) builds on pull requests and deploys `docs/book` on `main`. First deploy needs GitHub Pages source set to GitHub Actions.

## Layout

- `crates/app` — shared UI (`view.rs` and `ui/**` are hot-patchable)
- `crates/desktop` — thin package; binary name `rektor`
- `installers/rektor.iss` — Windows Inno Setup script
- `crates/telemetry` — process/host sample model + `MockSource` / `SysinfoSource` (no Rune)
- `docs/DESIGN.md` and `docs/Design/` — design system and HTML mocks for Processes / Performance / Network
- `docs/guide/` — mdBook user guide and Windows screenshots; `book.toml` publishes at `/Rektor/`
- `.agents/skills` — project agent skills (`rune-ui`, `rune-cli`, `rune-kit`)
- `rust-toolchain.toml` — stable channel (edition 2024)

## Conventions

- Keep `rune`, `rune-kit`, `rune-theme-opencode`, and every `[patch.crates-io]` entry on one URL + rev; prefer `rune pins sync --rev <sha>` and keep `.rune-pin.json` committed.
- Prefer `rune_theme_opencode::kit` semantic colors over raw hex. The shell resolves Dark / Light / System from Settings (`appearance::resolve`); Ember keeps the shipping kit accents.
- Pad with `Cx::safe_area()` and `bottom.max(cx.keyboard_inset())`.
- Springs stay critically damped (`Spring::new(duration, 0.0)`).
- Keep `State` field shapes stable under `rune dev`; edit function bodies in `view.rs` / `ui/**`.
- Desktop uses `State::with_sysinfo()`; headless tests keep `State::default()` → `MockSource`.

## Gotchas

- Stock `dx` 0.7.10 on Windows often falls back to watch-and-restart.
- On Rune `a75c68af`, use `.padding(n)` (not `.p(n)`) and `.grow(1.0)` (not `.grow()`); view takes `Cx<State>`. Clipboard buttons use `Button::on_press(|s, tx: &mut Tx| …)` (no `on_press_tx`).
- Lib crate is `rektor` (`[lib] name = "rektor"`); desktop calls `rektor::desktop_spec()`.
- Prefer `%USERPROFILE%\.cargo\bin\rune.exe` if the Bun-global `rune` fails (`core-js` missing).
- `End Task` opens a rune-kit confirm Dialog (toolbar + inspector); Escape / Cancel dismisses. Confirm ends the task and selects the next visible table row. Service Stop / Restart and disabling a writable enabled startup entry use the same confirm pattern from the detail panel and the row menu. `MockSource` drops rows unless `fail_end` simulates a refusal; `SysinfoSource` uses the bool from `process.kill()` (Unix `EPERM`/`EACCES` → elevation toast, other refusals → failure toast, row stays). When the selection has children, the dialog also offers End tree (children first, then the parent). Inspector `Open file location` uses `C:\Windows\explorer.exe /select,<exe>` on Windows, `/usr/bin/open` on macOS, and `/usr/bin/xdg-open` on the parent directory elsewhere. An empty path or a spawn error is a toast; the child is not waited on. No elevation and no driver.
- Inspector priority buttons set Idle, Below normal, Normal, Above normal, or High via `SetPriorityClass` (`Win32_System_Threading`). Realtime is not offered. `MockSource` stores the class; live rows leave `priority` empty and the inspector queries only the selected PID. `fail_priority` simulates one refusal. Access denied toasts "Needs elevation". No driver.
- Live `poll` samples only when `sample_secs` has elapsed. Input, hover, and spring frames must not resample or reset the remaining wake. Each live sample builds the process list once and enumerates sockets once for both the Network table and per-process weights. `Users::refresh` runs only when a process user id is missing from the cached account list.
- The Windows desktop binary uses `windows_subsystem = "windows"` so Start, installer, and Task Manager launch do not open a console.
- The ~50px filter/action toolbar sits in the content column (`pane`), not full-width over the sidebar; title strip stays window-wide. Toolbar fill is `layer_01` (lighter than the title strip). Processes uses a two-row toolbar so **Columns** plus the existing filters still leave End Task on screen at 1280px.
- Sidebar and every right-hand detail panel resize from a 12px `splitter-<panel>` handle (`splitter-sidebar`, `splitter-inspector`, `splitter-perf-hardware`, `splitter-gpu-details`, `splitter-net-summary`, `splitter-startup-detail`, `splitter-services-detail`). Drag uses `El::on_drag`; double-press restores the default. Sidebar clamps 140–320px (default 200). Detail panels clamp 220–480px (default 280). Large font still opens the inspector at 360 until the user resizes it. Widths persist as optional `panel.*` keys in `settings.txt` on drag end; missing keys keep the defaults. Hide the inspector to hide its splitter.
- Processes toolbar List / Tree / Groups: List is the flat sort. Tree nests by `parent_pid`, keeps ancestors of a filter match, and collapses on the row twisty. Groups buckets rows by executable family (`family_key`: exe basename, else name; `.exe` stripped), shows an unselectable header with summed CPU/RAM/GPU/Network/Disk, and collapses on the family twisty. The 200-row cap counts processes, not headers. Copy TSV, arrow keys, letter jump, and End Task next-row follow that same capped window and skip collapsed children.
- Right-click (macOS Ctrl-click) a Processes row to open the `process-row-menu` context menu. Family headers have no menu. The secondary press selects the pid without opening the inspector. Items reuse the existing selected-pid actions: View details, End Task / End tree (confirm Dialog, never a direct kill), Set priority (query only the menu pid), Open file location, Copy executable path, Copy command. Escape closes the menu before it clears the filter.
- Right-click a Network socket, Startup Apps, or Services row to open `socket-row-menu`, `startup-row-menu`, or `service-row-menu`. The secondary press selects the row. Socket items are View process, Copy local address, and Copy remote address (no Close connection). Startup items are Disable/Enable and Copy command. Services items are Start, Stop, Restart, and a Start type submenu. Stop, Restart, and disabling a writable enabled startup entry open a confirm Dialog from both the menu and the detail panel; Start, Enable, and start-type changes stay direct. Socket menus target `protocol-pid-local-remote`. Escape closes the open row menu before it clears the filter.
- GPU comes from `sysinfo::Gpus`. Per-process GPU uses Windows PDH `\GPU Engine(*)\Utilization Percentage`.
- Per-process network prefers Windows TCP Estats bytes, else connection-weighted host share via `netstat2`.
- Provenance badges (`Measured` / `Estimated` / `Unavailable`) tag per-process network (Estats vs share), GPU (PDH / warm-up), disk I/O (`sysinfo` process counters; Windows includes non-disk I/O), and startup impact (WDI vs NotMeasured).
- Host disk read/write bytes/sec come from soft-fail `sysinfo::Disks` on Performance; per-process Disk uses `Process::disk_usage` with `.with_disk_usage()`.
- Normalize process `cmd` (no control chars) and clip the Command column with `truncate_fade` so long PowerShell lines cannot paint over rows.
- Processes table caps at `PROCESS_TABLE_CAP` (200) after filter/sort; footer shows `Showing N of M`. The body uses `El::virtual_rows` (fixed `ROW_STRIDE`, reveal selected) so only the scroll window mounts. Copy as TSV / CSV and End Task next-row use the same capped window (`Tx::copy` via `on_press` with `&mut Tx`).
- Network socket table comes from `netstat2` on `HostSample::sockets` (Mock seeds). Caps at `SOCKET_TABLE_CAP` (200) after filter/sort; footer shows `Showing N of M`. The body uses `El::virtual_rows` (reveal selected) so only the scroll window mounts. A later empty collect of sockets, startup apps, or services keeps the last non-empty list and sets a Stale badge (`keep_last_nonempty`). Filter with `socket_query` (process / IP / port). Row keys include protocol and a `#N` suffix because two UDP sockets can share a PID and local address.
- Settings cards scroll inside `settings-scroll`. The stack is taller than the pane.
- Startup Apps come from HKCU/HKLM Run keys + Startup folders; Services from SCM (`EnumServicesStatusExW`). Both refresh every 5s in `SysinfoSource`. Enabled state is the StartupApproved flag (missing means on; byte `0x03` or `0x01` means off). HKCU Run and the user Startup folder can be toggled. HKLM and the common Startup folder stay read-only and toast "Needs elevation". No driver.
- Live service descriptions come from `QueryServiceConfig2W(SERVICE_CONFIG_DESCRIPTION)` via pure `parse_service_description_config`; MockSource keeps seeded description strings.
- Service Start/Stop/Restart/Enable call SCM (`StartServiceW` / `ControlService` / `ChangeServiceConfigW`) and return `ServiceActionOutcome`. Restart of a running service sends stop and returns `Pending`; the sample tick calls `poll_service_restart` (one status query, no `sleep`) and starts once `SERVICE_STOPPED`, or fails after 15s. Already-stopped services start immediately. Mock completes on the next poll. UI toasts Restarting, then success / elevation / failed. Lists refresh on `Ok` and when stop is accepted. Startup type buttons set Manual, Automatic, or Disabled via `set_service_start_type`; `enable_service` only forwards to Automatic or Disabled. Access denied toasts "Needs elevation" (may need elevation on live hosts; no driver).
- Settings owns appearance (Dark / Light / System), accent, font size, mono font, `sample_secs` (0.5 / 1.0 / 2.0), pause, always-on-top, opt-in tray icon, taskbar monitor, opt-in session history, remappable in-app hotkeys, and Reset defaults; the live badge reads the same interval. Desktop persists them to `%APPDATA%\Rektor\settings.txt` (XDG config dir elsewhere). A missing or malformed file keeps 1.0s, not paused, not always on top, tray off, taskbar monitor on, session history off, Dark / Ember / Default / bundled IBM Plex Mono, 200px sidebar / 280px detail panels, the default Processes columns, and default hotkeys. Legacy files without `always_on_top`, `tray_icon`, or `session_history` load as false; missing `taskbar_monitor` stays true; missing appearance keys keep those defaults; missing `panel.*` keys keep the default widths; missing `process_columns` keeps Process, PID, CPU, RAM, GPU, Network, Disk, Command; missing `hotkey.*` keys keep defaults. Headless `State::default()` does not read or write that file. Desktop `App::on_window` stores `WindowHandle` and applies `set_always_on_top`.
- Tray icon is opt-in. When it is live, close hides the window (`App::on_close_request` returns `Defer`) and the tray menu is Show/Hide plus Quit. Quit sets `force_quit` so close is not intercepted. `Ctrl+Alt+R` (`rektor.show-hide`) toggles visibility even while the window is hidden. Tray creation or global-shortcut registration failures stay in Settings; the Windows binary has no console. Headless tests never create a `Tray` or register the global chord. Taskbar monitor is on by default: `Busy` while host CPU is at least 80%, badge counts processes at or above 25% machine-wide CPU, and both clear when sampling is paused or the toggle is off. Apply taskbar state after a real sample, and again on pause/toggle so a paused session clears the button.
- Processes toolbar **Columns** opens a chooser Dialog. Process stays first and always visible; Command stays last when shown; middle columns hide and reorder. Hiding the active sort column sorts by Process ascending. The visible order persists as optional `process_columns=` in `settings.txt`. Copy TSV and CSV still write every column. **CSV** (`copy-processes-csv`) quotes a cell that contains a comma, quote, or newline.
- Session history is off by default. When on, each live sample appends host CPU / memory / disk / network and the top few process names to a capped ring and writes `%APPDATA%\Rektor\session-history.txt` (XDG config dir elsewhere) with the same atomic temp-and-replace pattern as settings. Never write command lines, user names, or remote addresses. Headless tests keep `history_path` unset so they do not touch the user file.
- `LiveSource::sysinfo()` calls `SysinfoSource::try_new()`. If System, Networks, Users, or Gpus cannot open, the session stays on `MockSource` and the toolbar shows a Sample data badge (`fallback-badge`). Settings lists the init error. Headless mock has no badge.
- Keyboard shortcuts use `App::on_key_capture` (`on_key_capture` in `crates/app`) and the live `Keymap`: default digits jump to visible sidebar sections (`1`–`7` on Windows; elsewhere Startup Apps and Services are omitted and Settings is `5`), `/` or Ctrl/Cmd+K focus search, Space pause, Escape clear filter / close End Task or Run dialog (Escape is not remappable), Up/Down move the Processes selection through the capped visible window (including tree collapse), Enter opens the inspector, Delete opens End Task confirm. Letter keys on Processes cycle the selection to the next visible name starting with that letter; a remapped hotkey on that letter wins, and typing in search or a dialog does not jump. Settings click-to-capture remaps those binds. While End Task, Run new task, or Columns is open, Escape closes it and mapped shortcuts are swallowed. While a row context menu is open, Escape closes the menu before it clears the filter, and mapped shortcuts plus letter jump wait. While a Stop, Restart, or Disable startup confirm dialog is open, Escape cancels it and mapped shortcuts wait. Enter in the Run dialog launches a non-empty command. Listed in Settings; nav / search / pause / table / inspector / End Task carry `help_keys` from the live map. Sidebar tabs, filter chips, column headers, and table rows expose roles and help text.
- The Processes table scroll viewport (`table-scroll`) uses rune-kit `ScrollBar` with `always_visible()`. Keep the `table-scroll` key so headless lookups still find it.
- Live `ProcessRow::cpu` is machine-wide `0–100`. `SysinfoSource` converts `sysinfo` per-core `cpu_usage` with `machine_cpu_pct`. Host CPU stays `global_cpu_usage` clamped to `0–100`.
- Processes toolbar Run opens a command Dialog. Empty input keeps Run disabled. Windows launches with `ShellExecuteW`; other hosts use `std::process::Command`. Mock adds a synthetic row and does not spawn. Failures toast. No elevation.
- Startup Apps and Services are Windows-only in the shell (`visible_nav` / `cfg!(windows)`). A stale section id falls back to Settings. Live collectors already return empty off Windows; the nav gate is what hides the empty tables.
- Windows Settings has a read-only "Who has this file open" card. Type a path or drop a file (`El::on_drop_files`). Live lookup uses Restart Manager (`Win32_System_RestartManager`); Mock seeds `rektor-locked-demo`. The lookup never shuts a process down. Off Windows the card is hidden and the live helper returns Unsupported.
- Sparkline axis labels use `history_ago_label(sample_secs)` (`HISTORY_LEN` × interval → 16s/32s/64s). CPU and GPU bars use a fixed 0–100% scale (`bar_fill`). VRAM history is commitment percent (`vram_history`), not RAM. The per-core grid shows every logical CPU, eight columns per row, and pads a short last row so those cores stay the same width. Network charts are host throughput and stay scaled to the series. Live `ProcessRow::fds` is `None` (UI shows `—`); NPU stays "Not sampled".
- Live startup impact uses Microsoft bands from WDI `StartupInfo` XML when that folder is readable; otherwise `—` / NotMeasured. Mock seeds keep High/Medium/Low for tests.
- Project skill `rune-ui` is the native UI skill; it is not the personal OpenCode ui-outline skill.
- On Windows, a running `rektor.exe` locks the cargo output binary — close the app (or stop `rune dev`) before `cargo build` / `cargo test` if you see "Access is denied" / file-locked errors under `target\`.
- Avoid parallel `cargo`/`rune` invocations in the same checkout; they contend on `target/` locks and feel like a "dir locked" hang.
- The Windows installer registers Rektor as Task Manager with IFEO `Debugger` on `taskmgr.exe` (native + Wow6432Node). `--replace-task-manager` / `--restore-task-manager` run before the GUI. Restore deletes `Debugger` only when it still points at this `rektor.exe`. IFEO launches append the original `taskmgr.exe` command line; the desktop binary ignores those extra args. Do not rewrite System32 `taskmgr.exe`. Setup and restore need elevation.

## Current work

- See [ROADMAP.md](ROADMAP.md).

## Skills

- `.agents/skills/rune-ui/SKILL.md`
- `.agents/skills/rune-cli/SKILL.md`
- `.agents/skills/rune-kit/SKILL.md`

## Learned preferences

## Learned workspace facts
