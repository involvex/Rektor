# Rektor

System process and telemetry monitor built with [Rune](https://github.com/anomalyco/rune) (`create-rune-app` scaffold + `rune-kit` / OpenCode theme). Desktop-first dark mode. Processes is the start screen; Performance and Network reuse the same shell chrome. Desktop sampling uses `sysinfo` (`SysinfoSource`) for CPU/RAM/cmd/GPU plus `netstat2` / TCP Estats for per-process network; headless tests stay on `MockSource`.

## Develop (desktop)

```sh
rune dev
```

Edit `crates/app/src/view.rs` and `crates/app/src/ui/**/*.rs` for hot patch. Struct / `State` or signature changes rebuild and relaunch.

## Verify

```sh
cargo test -p telemetry
cargo test -p app
rune check
```

GitHub Actions (`.github/workflows/ci.yml`) runs `cargo fmt --all -- --check`, the same two `cargo test` commands, then `cargo clippy --workspace --all-targets -- -D warnings` on `windows-latest` for pull requests and pushes to `main`.

On this machine prefer `C:\Users\lukas\.cargo\bin\rune.exe` if the Bun-global `rune` fails to start.

## Release

Bump every crate version from the workspace root (PowerShell on Windows, bash elsewhere), commit, then push a `v*` tag (or run the Release workflow with that tag) to build `desktop` and attach `rektor-windows-x64.exe` to a GitHub Release:

```powershell
.\scripts\bump-version.ps1 0.1.4
```

```sh
./scripts/bump-version.sh 0.1.4
git add Cargo.toml crates/*/Cargo.toml
git commit -m "chore: release 0.1.4"
git tag v0.1.4
git push origin HEAD v0.1.4
```

## Layout

- `crates/app` — shell + Processes / Performance / Network UI
- `crates/telemetry` — `HostSample` / `MockSource` / `SysinfoSource` / filter+sort (no Rune)
- `crates/desktop` — thin package; binary name `rektor` (`rektor::desktop_spec()`)

## Rune pin

Pinned to Rune `dev` revision `a75c68af4d2d` (see `.rune-pin.json`). Update with `rune pins sync --rev <sha>` (or bump every `rev` together), then `rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`
