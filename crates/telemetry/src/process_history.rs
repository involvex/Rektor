//! Per-process CPU / RAM ring buffers for the inspector sparklines.
//!
//! One fixed-size ring per live pid, kept next to the host histories.
//! [`ProcessHistoryTracker::push_sample`] records one sample for every
//! process in the sample and drops pids that are no longer present, so a
//! recycled pid starts fresh and ended processes do not leak memory.

use std::collections::{HashMap, HashSet};

use crate::{HISTORY_LEN, ProcessRow, shift_push};

/// One process's recent CPU (machine-wide percent) and RAM (bytes) samples.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProcessHistory {
    /// Machine-wide CPU percent per sample, oldest first.
    pub cpu: [f32; HISTORY_LEN],
    /// RAM bytes per sample as `f32` (sparkline shape only), oldest first.
    pub ram_bytes: [f32; HISTORY_LEN],
    /// Samples recorded so far, capped at `HISTORY_LEN`. Slots before the
    /// first sample are zero.
    pub len: u32,
}

impl ProcessHistory {
    pub fn new() -> Self {
        Self { cpu: [0.0; HISTORY_LEN], ram_bytes: [0.0; HISTORY_LEN], len: 0 }
    }

    fn push(&mut self, cpu: f32, ram_bytes: u64) {
        let cpu = if cpu.is_finite() && cpu > 0.0 { cpu.clamp(0.0, 100.0) } else { 0.0 };
        shift_push(&mut self.cpu, cpu);
        shift_push(&mut self.ram_bytes, ram_bytes as f32);
        self.len = (self.len + 1).min(HISTORY_LEN as u32);
    }

    /// Latest recorded CPU sample, or `None` before the first push.
    pub fn latest_cpu(&self) -> Option<f32> {
        if self.len == 0 { None } else { Some(self.cpu[HISTORY_LEN - 1]) }
    }

    /// Latest recorded RAM sample in bytes, or `None` before the first push.
    pub fn latest_ram_bytes(&self) -> Option<u64> {
        if self.len == 0 { None } else { Some(self.ram_bytes[HISTORY_LEN - 1] as u64) }
    }
}

impl Default for ProcessHistory {
    fn default() -> Self {
        Self::new()
    }
}

/// Ring buffers keyed by pid. Push one sample at a time; dead pids are
/// pruned by [`Self::push_sample`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProcessHistoryTracker {
    histories: HashMap<u32, ProcessHistory>,
}

impl ProcessHistoryTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, pid: u32) -> Option<&ProcessHistory> {
        self.histories.get(&pid)
    }

    /// Number of pids currently tracked.
    pub fn len(&self) -> usize {
        self.histories.len()
    }

    pub fn is_empty(&self) -> bool {
        self.histories.is_empty()
    }

    pub fn contains(&self, pid: u32) -> bool {
        self.histories.contains_key(&pid)
    }

    /// Record one sample for a single process without pruning others.
    pub fn push_process(&mut self, row: &ProcessRow) {
        self.histories.entry(row.pid).or_default().push(row.cpu, row.ram_bytes);
    }

    /// Record one sample for every process in `processes`, then drop every
    /// tracked pid that is absent from the list. Duplicate pids in one
    /// sample are recorded once (first row wins).
    pub fn push_sample(&mut self, processes: &[ProcessRow]) {
        let mut seen: HashSet<u32> = HashSet::with_capacity(processes.len());
        for row in processes {
            if seen.insert(row.pid) {
                self.push_process(row);
            }
        }
        self.histories.retain(|pid, _| seen.contains(pid));
    }

    /// Drop one pid (for example after it was ended). No-op when absent.
    pub fn remove(&mut self, pid: u32) {
        self.histories.remove(&pid);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::{HISTORY_LEN, MockSource, TelemetrySource, seed_processes};

    #[test]
    fn ring_shifts_and_len_caps_at_history_len() {
        let mut tracker = ProcessHistoryTracker::new();
        let mut rows = seed_processes();
        rows.truncate(1);
        rows[0].pid = 42;
        for i in 0..(HISTORY_LEN as u32 + 5) {
            rows[0].cpu = i as f32;
            rows[0].ram_bytes = (i as u64) * 1_000;
            tracker.push_sample(&rows);
        }
        let history = tracker.get(42).expect("tracked pid");
        assert_eq!(history.len as usize, HISTORY_LEN);
        // Oldest retained sample is i=5, newest is i=HISTORY_LEN+4.
        assert_eq!(history.cpu[0], 5.0);
        assert_eq!(history.latest_cpu(), Some((HISTORY_LEN as u32 + 4) as f32));
        assert_eq!(history.latest_ram_bytes(), Some((HISTORY_LEN as u64 + 4) * 1_000));
    }

    #[test]
    fn push_sample_prunes_dead_pids_and_keeps_live_ones() {
        let rows = seed_processes();
        let mut tracker = ProcessHistoryTracker::new();
        tracker.push_sample(&rows);
        assert_eq!(tracker.len(), rows.len());

        // Only cursor (48210) survives the next sample.
        let survivors = vec![rows.iter().find(|row| row.pid == 48210).expect("cursor").clone()];
        tracker.push_sample(&survivors);
        assert_eq!(tracker.len(), 1);
        assert!(tracker.contains(48210));
        assert!(!tracker.contains(9901));
        assert_eq!(tracker.get(48210).expect("cursor history").len, 2);
    }

    #[test]
    fn pid_switch_reads_each_history_independently() {
        let rows = seed_processes();
        let cursor = rows.iter().find(|row| row.pid == 48210).expect("cursor");
        let cargo = rows.iter().find(|row| row.pid == 9901).expect("cargo");
        let mut tracker = ProcessHistoryTracker::new();
        tracker.push_process(cursor);
        let mut cargo_row = cargo.clone();
        cargo_row.cpu = 77.0;
        tracker.push_process(&cargo_row);

        assert_eq!(tracker.get(48210).and_then(ProcessHistory::latest_cpu), Some(cursor.cpu));
        assert_eq!(tracker.get(9901).and_then(ProcessHistory::latest_cpu), Some(77.0));
        // RAM rides in f32 slots, so ~1.8 GB comes back rounded to the f32 step.
        let ram = tracker.get(48210).and_then(ProcessHistory::latest_ram_bytes).expect("cursor ram");
        assert!((ram as i64 - cursor.ram_bytes as i64).abs() < 1_000_000, "cursor ram {ram} vs {}", cursor.ram_bytes);
    }

    #[test]
    fn duplicate_pid_in_one_sample_pushes_once_and_nan_cpu_is_zero() {
        let mut row = seed_processes().into_iter().next().expect("seed");
        row.pid = 7;
        row.cpu = f32::NAN;
        let mut tracker = ProcessHistoryTracker::new();
        tracker.push_sample(&[row.clone(), row]);
        let history = tracker.get(7).expect("tracked pid");
        assert_eq!(history.len, 1);
        assert_eq!(history.latest_cpu(), Some(0.0));
    }

    #[test]
    fn remove_drops_one_pid() {
        let mut tracker = ProcessHistoryTracker::new();
        tracker.push_sample(&seed_processes());
        tracker.remove(48210);
        assert!(!tracker.contains(48210));
        assert!(tracker.contains(9901));
        tracker.remove(48210);
        assert_eq!(tracker.len(), seed_processes().len() - 1);
    }

    #[test]
    fn mock_samples_track_then_prune_an_ended_pid() {
        let mut src = MockSource::new();
        let sample = src.peek();
        assert_eq!(sample.process_histories.len(), sample.processes.len());
        assert_eq!(sample.process_histories.get(48210).and_then(ProcessHistory::latest_cpu), sample.process(48210).map(|row| row.cpu));

        assert_eq!(src.end_task(48210), crate::EndTaskOutcome::Ok);
        let after = src.sample(1.0);
        assert!(!after.process_histories.contains(48210));
        assert!(after.process_histories.contains(9901));
    }
}
