//! Per-process GPU utilization.
//!
//! On Windows, samples `\GPU Engine(*)\Utilization Percentage` via PDH (same
//! counters Task Manager uses). Elsewhere returns an empty map.

use std::collections::HashMap;

use crate::{GpuEngineRow, Provenance};

#[cfg(windows)]
mod windows_pdh;

/// Per-process GPU rates plus how they were derived.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessGpuRates {
    pub rates: HashMap<u32, f32>,
    pub provenance: Provenance,
    /// Host-wide engines aggregated from the same PDH collect. Empty when PDH is down.
    pub engines: Vec<GpuEngineRow>,
}

/// Tracks per-PID GPU engine utilization (% of one engine, Task Manager style).
#[derive(Default)]
pub struct ProcessGpuTracker {
    #[cfg(windows)]
    probe: Option<windows_pdh::Probe>,
    /// Once PDH has reported any engine, later empty maps stay Measured (idle).
    #[cfg(windows)]
    ever_measured: bool,
}

impl ProcessGpuTracker {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            probe: windows_pdh::Probe::new(),
            #[cfg(windows)]
            ever_measured: false,
        }
    }

    /// Busiest engine utilization per PID (0–100+) and provenance.
    pub fn rates(&mut self) -> ProcessGpuRates {
        #[cfg(windows)]
        {
            if let Some(probe) = self.probe.as_mut() {
                let instances = probe.sample_engines().unwrap_or_default();
                let mut rates: HashMap<u32, f32> = HashMap::new();
                for inst in &instances {
                    let entry = rates.entry(inst.pid).or_insert(0.0);
                    *entry = entry.max(inst.value);
                }
                if !instances.is_empty() {
                    self.ever_measured = true;
                }
                let provenance = if self.ever_measured { Provenance::Measured } else { Provenance::Estimated };
                let engines = aggregate_gpu_engines(instances.iter().map(|i| (i.luid.as_str(), i.engtype.as_str(), i.value)));
                return ProcessGpuRates { rates, provenance, engines };
            }
        }
        ProcessGpuRates { rates: HashMap::new(), provenance: Provenance::Unavailable, engines: Vec::new() }
    }
}

/// Stable host engine key: `"<luid>:<engtype>"`.
pub fn gpu_engine_key(luid: &str, engtype: &str) -> String {
    format!("{luid}:{engtype}")
}

/// Human label for a PDH `engtype` token.
pub fn gpu_engine_label(engtype: &str) -> String {
    match engtype {
        "3D" => "3D".into(),
        "Copy" => "Copy".into(),
        "VideoDecode" => "Video Decode".into(),
        "VideoEncode" => "Video Encode".into(),
        "Compute" => "Compute".into(),
        other => other.to_string(),
    }
}

/// Sum per-process engine samples into host engines, clamp 0–100, sort by key.
pub fn aggregate_gpu_engines<'a>(samples: impl IntoIterator<Item = (&'a str, &'a str, f32)>) -> Vec<GpuEngineRow> {
    let mut sums: HashMap<String, (String, f32)> = HashMap::new();
    for (luid, engtype, value) in samples {
        if !value.is_finite() || value <= 0.0 {
            continue;
        }
        let key = gpu_engine_key(luid, engtype);
        let label = gpu_engine_label(engtype);
        let entry = sums.entry(key).or_insert((label, 0.0));
        entry.1 += value;
    }
    let mut rows: Vec<GpuEngineRow> =
        sums.into_iter().map(|(key, (label, util))| GpuEngineRow { key, label, util_pct: util.clamp(0.0, 100.0) }).collect();
    rows.sort_by(|a, b| a.key.cmp(&b.key));
    rows
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn tracker_constructs() {
        let mut t = ProcessGpuTracker::new();
        let out = t.rates();
        // Non-Windows (or failed PDH) is Unavailable; Windows warm-up is Estimated/Measured.
        assert!(matches!(out.provenance, Provenance::Unavailable | Provenance::Estimated | Provenance::Measured));
    }

    #[test]
    fn unavailable_without_probe_on_non_windows() {
        #[cfg(not(windows))]
        {
            let mut t = ProcessGpuTracker::new();
            let out = t.rates();
            assert!(out.rates.is_empty());
            assert!(out.engines.is_empty());
            assert_eq!(out.provenance, Provenance::Unavailable);
        }
    }

    #[test]
    fn aggregate_sums_and_clamps_and_labels() {
        let rows = aggregate_gpu_engines([
            ("0x0_0x1", "3D", 40.0),
            ("0x0_0x1", "3D", 70.0),
            ("0x0_0x1", "Copy", 5.0),
            ("0x0_0x1", "VideoDecode", 12.5),
            ("0x0_0x1", "WeirdEng", 3.0),
        ]);
        assert_eq!(rows.len(), 4);
        let three_d = rows.iter().find(|r| r.key == "0x0_0x1:3D").expect("3D");
        assert_eq!(three_d.label, "3D");
        assert_eq!(three_d.util_pct, 100.0);
        let decode = rows.iter().find(|r| r.label == "Video Decode").expect("decode");
        assert_eq!(decode.util_pct, 12.5);
        let weird = rows.iter().find(|r| r.label == "WeirdEng").expect("raw");
        assert_eq!(weird.key, "0x0_0x1:WeirdEng");
    }
}
