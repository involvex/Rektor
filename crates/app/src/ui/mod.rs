//! Hot-patchable Processes workspace pieces (`rune.toml` watches `ui/**/*.rs`).

pub(crate) mod context_menu;
pub mod fonts;
mod gpu;
mod inspector;
mod metrics;
mod network;
mod performance;
mod provenance;
mod services;
mod settings;
mod splitter;
mod startup;
mod table;
mod toolbar;

pub use context_menu::{
    process_table_with_menu, push_page_menu, push_process_row_menu, push_service_row_menu, push_socket_row_menu, push_startup_row_menu,
};
pub use gpu::gpu_workspace;
pub use inspector::inspector_panel;
pub use metrics::metric_strip;
pub use network::network_workspace;
pub use performance::performance_workspace;
pub use services::services_workspace;
pub use settings::settings_workspace;
pub use splitter::panel_splitter;
pub use startup::startup_workspace;
pub use toolbar::{network_toolbar, processes_toolbar, section_toolbar, services_toolbar, startup_toolbar};

/// Identity shared by every socket on the same protocol and endpoints.
/// UDP listeners (mDNS 5353, WS-Discovery 3702) often open two sockets there.
pub(crate) fn socket_identity(sock: &telemetry::SocketRow) -> String {
    format!("{}-{}-{}-{}", sock.protocol, sock.pid, sock.local_addr, sock.remote_addr)
}
