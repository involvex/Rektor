//! Pure clipboard formatters for host summaries and process details.
//!
//! These functions allocate strings only. Callers pass them to `Tx::copy`.

use crate::{DiskRow, GpuEngineRow, HostSample, ProcessRow, SortColumn, format_bytes, format_pct, format_rate};

/// Full host summary: identity, CPU, memory, GPU, network, and per-volume disks.
pub fn host_summary_text(sample: &HostSample) -> String {
    let mut out = String::new();
    out.push_str(&format!("Host: {}\n", sample.hostname));
    out.push_str(&format!("OS: {}\n", sample.os_version));
    out.push_str(&cpu_block(sample));
    out.push_str(&memory_block(sample));
    out.push_str(&gpu_block(sample));
    out.push_str(&network_block(sample));
    out.push_str(&disk_block(sample));
    out
}

/// One Performance subsystem card, keyed by `"cpu" | "memory" | "gpu" | "network" | "disk"`.
pub fn subsystem_summary_text(sample: &HostSample, subsystem: &str) -> String {
    match subsystem {
        "cpu" => cpu_block(sample),
        "memory" => memory_block(sample),
        "gpu" => gpu_block(sample),
        "network" => network_block(sample),
        "disk" => disk_block(sample),
        _ => host_summary_text(sample),
    }
}

fn cpu_block(sample: &HostSample) -> String {
    let ghz = sample.cpu_freq_mhz as f32 / 1000.0;
    format!(
        "CPU: {} · {:.1}% · {} logical · {:.2} GHz · load {:.2} {:.2} {:.2}\n",
        sample.cpu_brand, sample.cpu, sample.cpu_cores, ghz, sample.load_avg[0], sample.load_avg[1], sample.load_avg[2]
    )
}

fn memory_block(sample: &HostSample) -> String {
    format!(
        "Memory: {} / {} ({:.1}%) · swap {} / {}\n",
        format_bytes(sample.memory_used),
        format_bytes(sample.memory_total),
        sample.memory_ratio(),
        format_bytes(sample.swap_used),
        format_bytes(sample.swap_total)
    )
}

fn gpu_block(sample: &HostSample) -> String {
    let mut out = format!(
        "GPU: {} · {:.1}% · VRAM {} / {}\n",
        sample.gpu_name,
        sample.gpu,
        format_bytes(sample.gpu_memory_used),
        format_bytes(sample.gpu_memory_total)
    );
    if sample.gpu_engines.is_empty() {
        out.push_str("GPU engines: Not sampled\n");
    } else {
        for engine in &sample.gpu_engines {
            out.push_str(&gpu_engine_line(engine));
        }
    }
    out
}

fn gpu_engine_line(engine: &GpuEngineRow) -> String {
    format!("  {}: {}\n", engine.label, format_pct(engine.util_pct))
}

fn network_block(sample: &HostSample) -> String {
    let mut out = format!("Network: down {} · up {}\n", format_rate(sample.network_down_bps), format_rate(sample.network_up_bps));
    for iface in &sample.interfaces {
        let ips = if iface.ips.is_empty() { "—".into() } else { iface.ips.join(", ") };
        out.push_str(&format!(
            "  {}: down {} · up {} · {}\n",
            iface.name,
            format_rate(iface.received_bps),
            format_rate(iface.transmitted_bps),
            ips
        ));
    }
    out
}

fn disk_block(sample: &HostSample) -> String {
    let mut out = format!(
        "Disk: {} total · R {} · W {}\n",
        format_rate(sample.disk_total_bps()),
        format_rate(sample.disk_read_bps),
        format_rate(sample.disk_write_bps)
    );
    if sample.disks.is_empty() {
        out.push_str("  (no volumes)\n");
    } else {
        for disk in &sample.disks {
            out.push_str(&disk_line(disk));
        }
    }
    out
}

/// One volume line for clipboard copy.
pub fn disk_line(disk: &DiskRow) -> String {
    format!(
        "  {} ({}) · {} · {} · used {} / {} · R {} · W {}\n",
        disk.mount_point,
        disk.name,
        disk.file_system,
        disk.kind,
        format_bytes(disk.used_space()),
        format_bytes(disk.total_space),
        format_rate(disk.read_bps),
        format_rate(disk.written_bps)
    )
}

/// Clipboard text for one volume.
pub fn disk_copy_text(disk: &DiskRow) -> String {
    disk_line(disk).trim_start().to_string()
}

/// One Processes column value, matching the table formatting.
pub fn process_field_text(row: &ProcessRow, col: SortColumn) -> String {
    match col {
        SortColumn::Name => row.name.clone(),
        SortColumn::Pid => row.pid.to_string(),
        SortColumn::Cpu => format_pct(row.cpu),
        SortColumn::Ram => format_bytes(row.ram_bytes),
        SortColumn::Gpu => format_pct(row.gpu),
        SortColumn::Network => format_rate(row.network_bps),
        SortColumn::Disk => format_rate(row.disk_bps),
        SortColumn::Cmd => crate::normalize_cmd(&row.cmd),
    }
}

/// Full process row for "Copy details" / "All fields".
pub fn process_details_text(row: &ProcessRow) -> String {
    let mut out = String::new();
    for col in SortColumn::ALL {
        out.push_str(&format!("{}: {}\n", col.label(), process_field_text(row, col)));
    }
    out.push_str(&format!("User: {}\n", row.user));
    out.push_str(&format!("Exe: {}\n", if row.exe.is_empty() { "—" } else { &row.exe }));
    out.push_str(&format!("Cwd: {}\n", if row.cwd.is_empty() { "—" } else { &row.cwd }));
    out.push_str(&format!("Parent PID: {}\n", row.parent_pid));
    out.push_str(&format!("Threads: {}\n", row.threads));
    out
}

/// Hardware & Kernel panel text.
pub fn hardware_summary_text(sample: &HostSample) -> String {
    format!(
        "Host: {}\nOS: {}\nCPU: {} · {} logical · {} MHz\nLoad avg: {:.2} {:.2} {:.2}\nSwap: {} / {}\nProcesses: {}\n",
        sample.hostname,
        sample.os_version,
        sample.cpu_brand,
        sample.cpu_cores,
        sample.cpu_freq_mhz,
        sample.load_avg[0],
        sample.load_avg[1],
        sample.load_avg[2],
        format_bytes(sample.swap_used),
        format_bytes(sample.swap_total),
        sample.processes.len()
    )
}

/// GPU adapter details panel text.
pub fn gpu_adapter_text(sample: &HostSample) -> String {
    format!(
        "GPU: {}\nUtilization: {}\nVRAM: {} / {}\nHost: {}\nProvenance: {}\n",
        sample.gpu_name,
        format_pct(sample.gpu),
        format_bytes(sample.gpu_memory_used),
        format_bytes(sample.gpu_memory_total),
        sample.hostname,
        sample.process_gpu_provenance.as_str()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MockSource, SortColumn};

    #[test]
    fn host_summary_covers_identity_cpu_memory_gpu_network_disks() {
        let sample = MockSource::new().peek();
        let text = host_summary_text(&sample);
        assert!(text.contains("workstation-01"));
        assert!(text.contains("Mock Ryzen 9 7900X"));
        assert!(text.contains("Memory:"));
        assert!(text.contains("Mock GPU"));
        assert!(text.contains("enp5s0"));
        assert!(text.contains("C:\\"));
        assert!(text.contains("D:\\"));
        assert!(text.contains("3D"));
    }

    #[test]
    fn subsystem_and_process_field_formatters_match_table_columns() {
        let sample = MockSource::new().peek();
        let cpu = subsystem_summary_text(&sample, "cpu");
        assert!(cpu.starts_with("CPU:"));
        let disk = subsystem_summary_text(&sample, "disk");
        assert!(disk.contains("C:\\"));
        let row = sample.process(48210);
        assert!(row.is_some(), "cursor");
        if let Some(row) = row {
            assert_eq!(process_field_text(row, SortColumn::Name), "cursor");
            assert_eq!(process_field_text(row, SortColumn::Pid), "48210");
            let details = process_details_text(row);
            assert!(details.contains("Process: cursor"));
            assert!(details.contains("PID: 48210"));
            assert!(details.contains("Command:"));
        }
    }
}
