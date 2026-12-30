# Develop

## Desktop

```sh
rune dev
```

Edit `crates/app/src/view.rs` and `crates/app/src/ui/**/*.rs` for hot patch. Struct, `State`, or signature changes rebuild and relaunch.

On Rune `a75c68af`, use `.padding(n)` and `.grow(1.0)`. View takes `Cx<State>`. Clipboard buttons use `Button::on_press(|s, tx: &mut Tx| …)`.

Prefer `%USERPROFILE%\.cargo\bin\rune.exe` if a Bun-global `rune` fails to start.

## Verify

```sh
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions runs those on `windows-latest`.

On Windows, a running `rektor.exe` locks the cargo output binary. Close the app before `cargo build` or `cargo test` if you see access-denied errors under `target\`. Avoid parallel `cargo` / `rune` invocations in the same checkout.

## Layout

- `crates/app` — shared UI. `view.rs` and `ui/**` are hot-patchable.
- `crates/telemetry` — process and host sample model, mock and live sources.
- `crates/desktop` — thin package. Binary name `rektor`.
- `installers/rektor.iss` — Windows Inno Setup script.

Desktop sampling uses `State::with_sysinfo()`. Headless tests keep `State::default()` and the mock source.

## Rune pin

`rune`, `rune-kit`, `rune-theme-opencode`, and every `[patch.crates-io]` entry stay on one URL and revision. Prefer `rune pins sync --rev <sha>` and keep `.rune-pin.json` committed. The current pin is `a75c68af4d2d`.

## Documentation site

The user guide lives in `docs/guide`. Build it with [mdBook](https://rust-lang.github.io/mdBook/):

```sh
mdbook build
```

That writes static HTML to `docs/book`. `.github/workflows/pages.yml` builds the book on pull requests and deploys `docs/book` to GitHub Pages on `main`. The project site is [https://involvex.github.io/Rektor/](https://involvex.github.io/Rektor/).

`book.toml` sets `output.html.site-url` to `/Rektor/` so links resolve on that project URL.

The first deploy needs GitHub Pages enabled with source **GitHub Actions** (repository Settings → Pages). After that, pushes to `main` publish the site.

## Release

Bump every crate version from the workspace root, commit, then push a `v*` tag or run the Release workflow with that tag.

```powershell
.\scripts\bump-version.ps1 0.1.7
```

```sh
./scripts/bump-version.sh 0.1.7
```

The Release workflow builds `rektor-windows-x64.exe` and `rektor-setup-windows-x64.exe`.
