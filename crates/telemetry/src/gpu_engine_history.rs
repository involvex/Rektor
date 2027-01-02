//! Per-engine GPU utilization ring buffers for the GPU page chart.
//!
//! One ring per live engine key (`<luid>:<engtype>`). Absent engines are pruned
//! each sample, matching [`crate::DiskHistoryTracker`].

use std::collections::{HashMap, HashSet};

use crate::{GpuEngineRow, HISTORY_LEN, shift_push};

/// Recent utilization for one GPU engine, 0–100 percent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuEngineHistory {
    /// Utilization percent per sample, oldest first.
    pub util: [f32; HISTORY_LEN],
    /// Samples recorded so far, capped at [`HISTORY_LEN`].
    pub len: u32,
}

impl GpuEngineHistory {
    pub fn new() -> Self {
        Self { util: [0.0; HISTORY_LEN], len: 0 }
    }

    fn push(&mut self, util_pct: f32) {
        let util = if util_pct.is_finite() && util_pct > 0.0 { util_pct.clamp(0.0, 100.0) } else { 0.0 };
        shift_push(&mut self.util, util);
        self.len = (self.len + 1).min(HISTORY_LEN as u32);
    }

    /// Latest utilization, or `None` before the first push.
    pub fn latest(&self) -> Option<f32> {
        if self.len == 0 { None } else { Some(self.util[HISTORY_LEN - 1]) }
    }
}

impl Default for GpuEngineHistory {
    fn default() -> Self {
        Self::new()
    }
}

/// Ring buffers keyed by engine key. Absent engines are pruned each sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuEngineHistoryTracker {
    histories: HashMap<String, GpuEngineHistory>,
}

impl GpuEngineHistoryTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&GpuEngineHistory> {
        self.histories.get(key)
    }

    pub fn len(&self) -> usize {
        self.histories.len()
    }

    pub fn is_empty(&self) -> bool {
        self.histories.is_empty()
    }

    pub fn contains(&self, key: &str) -> bool {
        self.histories.contains_key(key)
    }

    pub fn snapshot(&self) -> HashMap<String, GpuEngineHistory> {
        self.histories.clone()
    }

    /// Record one sample for every engine, then drop keys absent from `engines`.
    pub fn push_sample(&mut self, engines: &[GpuEngineRow]) {
        let mut seen: HashSet<String> = HashSet::with_capacity(engines.len());
        for engine in engines {
            if seen.insert(engine.key.clone()) {
                self.histories.entry(engine.key.clone()).or_default().push(engine.util_pct);
            }
        }
        self.histories.retain(|key, _| seen.contains(key));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::MockSource;

    fn engine(key: &str, util: f32) -> GpuEngineRow {
        GpuEngineRow { key: key.into(), label: key.into(), util_pct: util }
    }

    #[test]
    fn push_sample_prunes_absent_engines() {
        let mut tracker = GpuEngineHistoryTracker::new();
        tracker.push_sample(&[engine("mock:3D", 12.0), engine("mock:Copy", 3.0)]);
        assert_eq!(tracker.len(), 2);
        tracker.push_sample(&[engine("mock:3D", 15.0)]);
        assert_eq!(tracker.len(), 1);
        assert!(tracker.contains("mock:3D"));
        assert!(!tracker.contains("mock:Copy"));
        assert_eq!(tracker.get("mock:3D").and_then(GpuEngineHistory::latest), Some(15.0));
    }

    #[test]
    fn mock_seeds_engines_and_histories() {
        let sample = MockSource::new().peek();
        assert!(sample.gpu_engines.len() >= 2);
        assert!(sample.gpu_engines.iter().any(|e| e.label == "3D"));
        assert_eq!(sample.gpu_engine_histories.len(), sample.gpu_engines.len());
        for engine in &sample.gpu_engines {
            assert!(sample.gpu_engine_histories.contains_key(&engine.key));
        }
    }
}
