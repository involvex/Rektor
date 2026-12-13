---
name: "Rune Task Manager — Design System"
description: "Clinical dark-mode-default desktop design system for a Rust Rune UI system process monitor with OpenCode shell chrome, 1px hairlines, and critically damped motion."
---

# Overview

A crisp, engineering-grade dark-mode-default design system built for a native Rust Rune UI system process and resource monitor. Designed for developers, systems engineers, and power users who need instant readability across dense telemetry tables, sparklines, and full command-line (`cmd`) strings without visual noise or neon-dark clichés.

The visual language pairs **Corporate / Modern** clarity with **Low-contrast outlines** (flat 1px hairlines, zero drop shadows, tonal surface steps) and Rune's native OpenCode shell chrome: a ~28px window title strip, 50px top toolbar, and ~200px left navigation sidebar.

## Colors

The palette defaults to a deep neutral dark mode (`#0C0E16`–`#1A1B23` surfaces, `#E2E1ED` text) with a **Crisp Cobalt** primary (`#B7C4FF` on dark, `#0037B0` on light) for active navigation, focus rings, and primary actions, paired with a **Teal** telemetry accent (`#6BD8CB` on dark, `#0D9488` on light) for network/GPU throughput and live sampling indicators.

- **Primary:** High-contrast cobalt for active states, primary buttons, and focus indicators.
- **Secondary / Accent:** Deep teal for secondary telemetry series (GPU, Network) and active live-sampling badges.
- **Semantic Status:** Green (`#15803D`) for healthy/low load, Amber (`#B45309`) for elevated resource usage, and Crimson (`#BA1A1A`) for critical thresholds and End Task destructive actions.

```yaml
colors:
  accent: "#0D9488"
  success: "#15803D"
  warning: "#B45309"
  light:
    primary: "#0037B0"
    on-primary: "#FFFFFF"
    primary-container: "#1D4ED8"
    on-primary-container: "#CAD3FF"
    secondary: "#006A61"
    on-secondary: "#FFFFFF"
    secondary-container: "#86F2E4"
    on-secondary-container: "#006F66"
    tertiary: "#7F2500"
    on-tertiary: "#FFFFFF"
    tertiary-container: "#A73400"
    on-tertiary-container: "#FFC9B7"
    error: "#BA1A1A"
    on-error: "#FFFFFF"
    error-container: "#FFDAD6"
    on-error-container: "#93000A"
    background: "#FAF8FF"
    on-background: "#1A1B23"
    surface: "#FAF8FF"
    surface-dim: "#D9D9E5"
    surface-bright: "#FAF8FF"
    surface-container-lowest: "#FFFFFF"
    surface-container-low: "#F3F2FE"
    surface-container: "#EDEDF9"
    surface-container-high: "#E8E7F3"
    surface-container-highest: "#E2E1ED"
    on-surface: "#1A1B23"
    surface-variant: "#E0E1F4"
    on-surface-variant: "#434655"
    outline: "#747686"
    outline-variant: "#C4C5D7"
    inverse-surface: "#2E3039"
    inverse-on-surface: "#F0F0FB"
    inverse-primary: "#B7C4FF"
  dark:
    primary: "#B7C4FF"
    on-primary: "#002682"
    primary-container: "#1D4ED8"
    on-primary-container: "#CAD3FF"
    secondary: "#6BD8CB"
    on-secondary: "#003732"
    secondary-container: "#29A195"
    on-secondary-container: "#001D1A"
    tertiary: "#FFB59C"
    on-tertiary: "#5C1900"
    tertiary-container: "#A73400"
    on-tertiary-container: "#FFC9B7"
    error: "#FFB4AB"
    on-error: "#690005"
    error-container: "#93000A"
    on-error-container: "#FFDAD6"
    background: "#11131B"
    on-background: "#E2E1ED"
    surface: "#11131B"
    surface-dim: "#11131B"
    surface-bright: "#373942"
    surface-container-lowest: "#0C0E16"
    surface-container-low: "#1A1B23"
    surface-container: "#1E1F27"
    surface-container-high: "#282932"
    surface-container-highest: "#33343D"
    on-surface: "#E2E1ED"
    surface-variant: "#434655"
    on-surface-variant: "#C4C5D7"
    outline: "#8E90A0"
    outline-variant: "#434655"
    inverse-surface: "#E2E1ED"
    inverse-on-surface: "#2E3039"
    inverse-primary: "#2151DA"
```

## Typography

A three-role technical type system: **Plus Jakarta Sans** for section headings and metric KPIs, **Inter** for Rune's 12px–13px UI chrome and table labels, and **IBM Plex Mono** for PIDs, percentages, memory/network rates, and full `cmd` command-line arguments. All numeric telemetry uses `tabular-nums` so live updates never jitter horizontally.

```yaml
typography:
  display-lg:
    fontFamily: "Plus Jakarta Sans"
    fontSize: 28px
    fontWeight: 700
    lineHeight: 34px
    letterSpacing: -0.5px
  headline-lg:
    fontFamily: "Plus Jakarta Sans"
    fontSize: 20px
    fontWeight: 600
    lineHeight: 26px
    letterSpacing: -0.25px
  headline-md:
    fontFamily: "Plus Jakarta Sans"
    fontSize: 16px
    fontWeight: 600
    lineHeight: 22px
    letterSpacing: -0.1px
  title-md:
    fontFamily: "Inter"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 20px
    letterSpacing: 0px
  body-md:
    fontFamily: "Inter"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 18px
    letterSpacing: 0px
  body-sm:
    fontFamily: "Inter"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 16px
    letterSpacing: 0px
  label-lg:
    fontFamily: "Inter"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0.1px
  label-sm:
    fontFamily: "Inter"
    fontSize: 11px
    fontWeight: 500
    lineHeight: 14px
    letterSpacing: 0.2px
  mono-md:
    fontFamily: "IBM Plex Mono"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0px
  mono-sm:
    fontFamily: "IBM Plex Mono"
    fontSize: 11px
    fontWeight: 400
    lineHeight: 15px
    letterSpacing: 0px
```

## Layout & Spacing

Built on a **Fluid Desktop Grid** tailored to Rune's OpenCode desktop shell:

- **Title strip:** ~28px top window bar with window controls and app title.
- **Toolbar:** 50px fixed-height action bar with search, filter chips, sampling rate, and primary task actions.
- **Sidebar:** ~200px left navigation rail (`Processes`, `Performance`, `GPU & NPU`, `Network`, `Startup`, `Services`, `Settings`). Startup and Services are Windows-only; other hosts show the five remaining sections.
- **Workspace split:** Main content uses a compact 4-card telemetry summary bar (CPU, RAM, GPU, Network) above a split view: sortable process table on the left and a collapsible `cmd` & process inspector drawer on the right.
- **Row density:** Balanced workstation density with 34px table rows and 16px/20px panel padding.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 12px
  gutter-lg: 16px
  gutter-xl: 20px
  section: 24px
  page-margin: 16px
```

## Elevation & Depth

**Low-contrast outlines** and **Tonal layers** only—no drop shadows, no glassmorphism, no backdrop blurs. Hierarchy is established by stepping from `#F3F2FE` (`surface-container-low`) chrome/sidebar to `#FFFFFF` (`surface-container-lowest`) data tables and inspector panels, separated by crisp `1px` hairlines (`outline-variant`).

## Shapes

**Pill Controls** paired with **Crisp Technical Panels**: filter chips and status pills use full `9999px` radii so they read unmistakably as interactive filters, while buttons, inputs, table containers, and inspector panels use tight `4px`–`6px` radii with `1px` hairline borders.

```yaml
rounded:
  sm: 4px
  DEFAULT: 6px
  md: 8px
  lg: 12px
  xl: 16px
  full: 9999px
```

## Motion & Micro-interaction

Mirrors Rune's critically damped springs (`Spring::new(duration, 0.0)`): **zero bounce**, **zero overshoot**, and deterministic settling. Interactive hover/active state changes settle in `100ms`; inspector drawer open/close and panel transitions settle in `180ms` with a smooth decelerating curve. Live sparklines and telemetry numbers update in place without layout-shifting transitions.

```yaml
motion:
  state-change:
    duration: 100ms
    delay: 0ms
    timingFunction: ease-out
  surface-enter:
    duration: 180ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
  surface-exit:
    duration: 140ms
    delay: 0ms
    timingFunction: cubic-bezier(0.3, 0, 1, 1)
```

## Voice & Content Strategy

- **Tone:** Direct, technical, and unambiguous—written for engineers inspecting live system state.
- **Capitalisation:** Sentence case for toolbar actions and inspector labels; Title Case for sidebar navigation destinations; uppercase monospace for unit suffixes (`MB/s`, `GHz`, `PID`).
- **Action Labels:** Explicit verb + target (`End Task`, `Copy Command`, `Pause Telemetry`, `Filter Processes`)—never `OK` or `Submit`.
- **Numbers & Units:** Fixed decimal precision with `tabular-nums` (`14.2%`, `3.84 GB`, `12.4 MB/s`, `PID 48210`).

## Components

Canonical styled examples live as `<!-- COMPONENT: name -->` markers inside the
HTML mocks under `Design/` (there is no separate `components/` sticker-sheet
folder). Read the relevant mock before matching a control:

- **Processes** → [`Design/rune_task_manager_processes/code.html`](Design/rune_task_manager_processes/code.html) — search input, filter chips, process table, Pause / End Task
- **Performance** → [`Design/rune_task_manager_performance_metrics/code.html`](Design/rune_task_manager_performance_metrics/code.html) — subsystem cards and toolbar controls
- **Network** → [`Design/rune_task_manager_network_activity/code.html`](Design/rune_task_manager_network_activity/code.html) — interface cards and socket table

Look for these markers when matching UI:

- **Button** — `button-with-icon`, `button-icon`, `button-secondary`, `button-destructive`
- **Card** — `card-interactive-2`
- **Chip** — `chip-action`, `chip-with-icon`, `chip-filter-selected`
- **Input Field** — `input-field-icon`
- **Table** — `table-interactive`
