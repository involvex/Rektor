### Kurzfassung

Empfohlener Name: **Rektor** (`rektor` / `Rektor Task Monitor`) – klar, technisch, plattformübergreifend für Desktop (macOS, Windows, Linux) im Dark Mode auf Basis von `create-rune-app` + `rune-theme-opencode`. Unten findest du den Namen, den Design- & Architekturplan (Startscreen mit Prozess-Tabelle inkl. CPU, RAM, GPU, Network & `cmd`, Desktop-First) sowie einen direkten Agent-Prompt für die Umsetzung.

---

### Namensvorschlag: **Rektor**

- **Produktname:** **Rektor** (Untertitel: _System Process & Telemetry Monitor_)
- **Binary / Crate:** `rektor` (`crates/app`, `crates/telemetry`)
- **Warum passend:** Kurz, prägnant, kein „Windows-only“-Begriff trotz Task-Manager-Fokus, passt zu 1px-Hairline- und Monospace-Ästhetik.

---

### Design- & Architekturplan (Desktop-First, Dark Mode Default)

#### 1. Shell & Visuelles System (`rune-ui` + `rune-kit` + `rune-theme-opencode`)

- **Dark Mode als Standard:** Tonal gestufte Flächen (`#0C0E16` / `#11131B` / `#1A1B23`), `1px` Hairlines (`#434655`), keine Schatten oder Blur-Effekte.

- **Akzente & Typografie:** Primär Kobalt (`#B7C4FF`), Sekundär/Live-Telemetrie Teal (`#6BD8CB`), Destruktiv (`#FFB4AB`); `tabular-nums` für alle live aktualisierten Metriken und PIDs, `IBM Plex Mono` für PIDs, Raten und `cmd`-Strings.

- **Motion:** Kritisch gedämpfte Springs (`Spring::new(duration, 0.0)`, `bounce = 0.0`), schnelle State-Transitions (`100ms`–`180ms`), keine Layout-Sprünge bei Live-Updates.

- **Desktop Shell Chrome:** ~28px Title-Strip, 50px Toolbar, ~200px Sidebar (`Processes`, `Performance`, `GPU & NPU`, `Network`, `Startup Apps`, `Services`, `Settings`) mit `rune_theme_opencode::kit(true)` als Default.

#### 2. Startscreen (`Processes`) — Was sofort möglich sein muss

- **4-Karten-Telemetrie-Strip:** Live-Sparklines und Kennzahlen für **CPU**, **Memory**, **GPU** und **Network** oben im Workspace.

- **Sortierbare Prozess-Tabelle:** Spalten für **Process**, **PID**, **CPU**, **RAM**, **GPU**, **Network** und **Command (`cmd`)** mit Klick-Sortierung und `34px`-Row-Density.

- **Filter & Suche:** Live-Suche nach Name, PID oder `cmd` sowie Filter-Chips (`All`, `Apps`, `Background`, `System`).

- **Rechter `cmd` & Process Inspector:** Zeigt vollständigen `cmd`-String mit **Copy Command**, CPU/RAM/GPU/Network-Breakdown, Working Dir, Parent PID, Threads/FDs sowie **End Task**.

- **Sampling-Steuerung:** `Pause` / `Resume` und Live-Intervall-Badge (`Live · 1.0s`) ohne Tabellenflackern.

#### 3. Desktop-First & Hot-Patch-Workflow (`rune-cli`)

- **Plattform-Fokus:** Zuerst Desktop (Linux, macOS, Windows); `Cx::safe_area()` und `bottom.max(cx.keyboard_inset())` dennoch sauber einbauen, damit zukünftige Ports keine Layout-Brüche erzeugen.

- **Hot-Patch-Disziplin:** View-Logik in `crates/app/src/view.rs` und `crates/app/src/ui/**/*.rs` halten, damit `rune dev` Funktionskörper-Änderungen schnell hot-patchen kann; `State`-Änderungen und `cargo test -p app` mit headless `Runtime` absichern.
