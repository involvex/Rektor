//! Per-process GPU utilization.
//!
//! On Windows, samples `\GPU Engine(*)\Utilization Percentage` via PDH (same
//! counters Task Manager uses). Elsewhere returns an empty map.

use std::collections::HashMap;

use crate::Provenance;

#[cfg(windows)]
mod windows_pdh;

/// Per-process GPU rates plus how they were derived.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessGpuRates {
    pub rates: HashMap<u32, f32>,
    pub provenance: Provenance,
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
                let rates = probe.sample().unwrap_or_default();
                if !rates.is_empty() {
                    self.ever_measured = true;
                }
                let provenance = if self.ever_measured {
                    Provenance::Measured
                } else {
                    // Probe is up but no engines yet — PDH warm-up.
                    Provenance::Estimated
                };
                return ProcessGpuRates { rates, provenance };
            }
        }
        ProcessGpuRates { rates: HashMap::new(), provenance: Provenance::Unavailable }
    }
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
            assert_eq!(out.provenance, Provenance::Unavailable);
        }
    }
}
