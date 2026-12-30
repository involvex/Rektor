//! Hot-patchable Processes workspace pieces (`rune.toml` watches `ui/**/*.rs`).

pub mod fonts;
mod gpu;
mod inspector;
mod metrics;
mod network;
mod performance;
mod provenance;
mod services;
mod settings;
mod startup;
mod table;
mod toolbar;

pub use gpu::gpu_workspace;
pub use inspector::inspector_panel;
pub use metrics::metric_strip;
pub use network::network_workspace;
pub use performance::performance_workspace;
pub use services::services_workspace;
pub use settings::settings_workspace;
pub use startup::startup_workspace;
pub use table::process_table;
pub use toolbar::{network_toolbar, processes_toolbar, section_toolbar, services_toolbar, startup_toolbar};
