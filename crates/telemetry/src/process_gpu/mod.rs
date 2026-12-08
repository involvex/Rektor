//! Per-process GPU utilization.
//!
//! On Windows, samples `\GPU Engine(*)\Utilization Percentage` via PDH (same
//! counters Task Manager uses). Elsewhere returns an empty map.

use std::collections::HashMap;

#[cfg(windows)]
mod windows_pdh;

/// Tracks per-PID GPU engine utilization (% of one engine, Task Manager style).
#[derive(Default)]
pub struct ProcessGpuTracker {
    #[cfg(windows)]
    probe: Option<windows_pdh::Probe>,
}

impl ProcessGpuTracker {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            probe: windows_pdh::Probe::new(),
        }
    }

    /// Busiest engine utilization per PID (0–100+).
    pub fn rates(&mut self) -> HashMap<u32, f32> {
        #[cfg(windows)]
        {
            if let Some(probe) = self.probe.as_mut() {
                return probe.sample().unwrap_or_default();
            }
        }
        HashMap::new()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn tracker_constructs() {
        let mut t = ProcessGpuTracker::new();
        let _ = t.rates();
    }
}
