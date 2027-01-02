//! Per-volume disk read/write ring buffers for the Performance Disk chart.
//!
//! One pair of rings per live `mount_point`. [`DiskHistoryTracker::push_sample`]
//! records every disk in the sample and drops volumes that disappeared, so a
//! remounted drive starts fresh and detached volumes do not leak rings.

use std::collections::{HashMap, HashSet};

use crate::{DiskRow, HISTORY_LEN, shift_push};

/// Recent read and write throughput for one volume, in MB/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiskHistory {
    /// Read MB/s per sample, oldest first.
    pub read_mbs: [f32; HISTORY_LEN],
    /// Write MB/s per sample, oldest first.
    pub write_mbs: [f32; HISTORY_LEN],
    /// Samples recorded so far, capped at [`HISTORY_LEN`].
    pub len: u32,
}

impl DiskHistory {
    pub fn new() -> Self {
        Self { read_mbs: [0.0; HISTORY_LEN], write_mbs: [0.0; HISTORY_LEN], len: 0 }
    }

    fn push(&mut self, read_bps: u64, written_bps: u64) {
        shift_push(&mut self.read_mbs, bps_to_mbs(read_bps));
        shift_push(&mut self.write_mbs, bps_to_mbs(written_bps));
        self.len = (self.len + 1).min(HISTORY_LEN as u32);
    }

    /// Latest read MB/s, or `None` before the first push.
    pub fn latest_read(&self) -> Option<f32> {
        if self.len == 0 { None } else { Some(self.read_mbs[HISTORY_LEN - 1]) }
    }

    /// Latest write MB/s, or `None` before the first push.
    pub fn latest_write(&self) -> Option<f32> {
        if self.len == 0 { None } else { Some(self.write_mbs[HISTORY_LEN - 1]) }
    }
}

impl Default for DiskHistory {
    fn default() -> Self {
        Self::new()
    }
}

fn bps_to_mbs(bps: u64) -> f32 {
    bps as f32 / (1024.0 * 1024.0)
}

/// Ring buffers keyed by mount point. Absent volumes are pruned each sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiskHistoryTracker {
    histories: HashMap<String, DiskHistory>,
}

impl DiskHistoryTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, mount_point: &str) -> Option<&DiskHistory> {
        self.histories.get(mount_point)
    }

    pub fn len(&self) -> usize {
        self.histories.len()
    }

    pub fn is_empty(&self) -> bool {
        self.histories.is_empty()
    }

    pub fn contains(&self, mount_point: &str) -> bool {
        self.histories.contains_key(mount_point)
    }

    /// Snapshot of every tracked volume, for [`crate::HostSample`].
    pub fn snapshot(&self) -> HashMap<String, DiskHistory> {
        self.histories.clone()
    }

    /// Record one sample for every disk, then drop volumes absent from `disks`.
    /// Duplicate mount points in one sample are recorded once (first row wins).
    pub fn push_sample(&mut self, disks: &[DiskRow]) {
        let mut seen: HashSet<String> = HashSet::with_capacity(disks.len());
        for disk in disks {
            if seen.insert(disk.mount_point.clone()) {
                self.histories.entry(disk.mount_point.clone()).or_default().push(disk.read_bps, disk.written_bps);
            }
        }
        self.histories.retain(|mount, _| seen.contains(mount));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::{HISTORY_LEN, MockSource, TelemetrySource};

    fn row(mount: &str, read_bps: u64, written_bps: u64) -> DiskRow {
        DiskRow {
            name: mount.into(),
            mount_point: mount.into(),
            file_system: "NTFS".into(),
            kind: "SSD".into(),
            total_space: 512 * 1024 * 1024 * 1024,
            available_space: 210 * 1024 * 1024 * 1024,
            read_bps,
            written_bps,
            is_removable: false,
        }
    }

    #[test]
    fn ring_shifts_and_len_caps_at_history_len() {
        let mut tracker = DiskHistoryTracker::new();
        for i in 0..(HISTORY_LEN as u64 + 5) {
            tracker.push_sample(&[row("C:\\", i * 1024 * 1024, i * 512 * 1024)]);
        }
        let history = tracker.get("C:\\").expect("tracked volume");
        assert_eq!(history.len as usize, HISTORY_LEN);
        assert_eq!(history.read_mbs[0], 5.0);
        assert_eq!(history.latest_read(), Some((HISTORY_LEN as u64 + 4) as f32));
    }

    #[test]
    fn push_sample_prunes_absent_volumes() {
        let mut tracker = DiskHistoryTracker::new();
        tracker.push_sample(&[row("C:\\", 1_000_000, 500_000), row("D:\\", 100, 50)]);
        assert_eq!(tracker.len(), 2);
        tracker.push_sample(&[row("C:\\", 2_000_000, 600_000)]);
        assert_eq!(tracker.len(), 1);
        assert!(tracker.contains("C:\\"));
        assert!(!tracker.contains("D:\\"));
        assert_eq!(tracker.get("C:\\").expect("C:").len, 2);
    }

    #[test]
    fn mock_disk_rows_sum_to_the_aggregate_and_histories_follow() {
        let mut src = MockSource::new();
        let sample = src.peek();
        assert_eq!(sample.disks.len(), 2);
        let read: u64 = sample.disks.iter().map(|d| d.read_bps).sum();
        let write: u64 = sample.disks.iter().map(|d| d.written_bps).sum();
        assert_eq!(read, sample.disk_read_bps);
        assert_eq!(write, sample.disk_write_bps);
        assert_eq!(sample.disk_read_bps, 18_000_000);
        assert_eq!(sample.disk_write_bps, 4_200_000);
        assert_eq!(sample.disk_histories.len(), 2);
        assert!(sample.disk_histories.contains_key("C:\\"));
        assert!(sample.disk_histories.contains_key("D:\\"));

        let after = src.sample(1.0);
        let after_read: u64 = after.disks.iter().map(|d| d.read_bps).sum();
        assert_eq!(after_read, after.disk_read_bps);
        assert_eq!(after.disk_histories.get("C:\\").expect("C: history").len, 2);
    }
}
