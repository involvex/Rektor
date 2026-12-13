---
name: rune-cli
description: >-
  Run and keep Rune pins healthy with rune dev, rune check, rune doctor, and
  rune.toml. Use when developing a create-rune-app project, bumping the Rune
  revision, debugging hot reload, or explaining why create-rune-app replaced rune new.
---

# Rune CLI

Upstream `rune-cli` owns the dev loop. This scaffolder (`create-rune-app`) replaces `rune new` for desktop + Android workspaces.

## Commands

```sh
rune dev          # hot patch (dx 0.7.10) or watch-and-restart
rune check        # pins + cargo check
rune doctor       # toolchain / platform prerequisites
```

On Windows, stock `dx` 0.7.10 often falls back to watch-and-restart. Prefer that unless a patched `dx` is available via `RUNE_DX`.

## Pins

`rune`, `rune-kit`, `rune-theme-opencode`, and every `[patch.crates-io]` entry must share one git URL and one `rev`. Cargo treats each pair as a different source.

When bumping:

1. Prefer `rune pins sync --rev <sha>` (updates every `rev`, refreshes `[patch.crates-io]`, refreshes `Cargo.lock`, writes `.rune-pin.json`).
2. Or change every `rev` together and refresh the patch crate list from that revision's root `Cargo.toml`.
3. Run `rune check --pins-only` (offline via `.rune-pin.json` when present).
4. Keep the installed `rune` CLI on the same rev as the workspace pin when possible.

## Config

`rune.toml` `[dev]` sets `patch` globs, `features`, and `bin` (desktop package name). The workspace `Cargo.toml` must keep `[features] hot = ["rune/hot"]` and `[profile.rune-hot]`.
