//! Hot-patchable Processes workspace pieces (`rune.toml` watches `ui/**/*.rs`).

mod inspector;
mod metrics;
mod table;
mod toolbar;

pub use inspector::inspector_panel;
pub use metrics::metric_strip;
pub use table::process_table;
pub use toolbar::processes_toolbar;
