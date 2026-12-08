//! Per-process network rate estimation.
//!
//! Primary path: socket ownership via `netstat2`, then share host interface
//! throughput by connection weight (works without elevation).
//! On Windows, prefer TCP Estats byte counters when the OS returns them.

use std::collections::HashMap;
#[cfg(windows)]
use std::time::Instant;

use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, get_sockets_info};

use crate::Provenance;

#[cfg(windows)]
mod windows_estats;

/// Per-process rates plus how they were derived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessNetRates {
    pub rates: HashMap<u32, u64>,
    pub provenance: Provenance,
}

/// Tracks cumulative byte samples so consecutive polls yield bytes/sec.
#[derive(Debug, Default)]
pub struct ProcessNetTracker {
    #[cfg(windows)]
    prev_bytes: HashMap<u32, u64>,
    #[cfg(windows)]
    prev_at: Option<Instant>,
}

impl ProcessNetTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns approximate total (rx+tx) bytes/sec per PID and provenance.
    pub fn rates(&mut self, host_total_bps: u64) -> ProcessNetRates {
        let conn_weights = socket_weights();

        #[cfg(windows)]
        {
            let now = Instant::now();
            let estats = std::panic::catch_unwind(windows_estats::cumulative_bytes_by_pid).ok().flatten();
            if let Some(totals) = estats
                && totals.values().any(|v| *v > 0)
            {
                let rates = self.delta_rates(&totals, now);
                if rates.values().any(|v| *v > 0) {
                    return ProcessNetRates { rates, provenance: Provenance::Measured };
                }
            }
        }

        let rates = weighted_share(host_total_bps, &conn_weights);
        let provenance = if rates.is_empty() { Provenance::Unavailable } else { Provenance::Estimated };
        ProcessNetRates { rates, provenance }
    }

    #[cfg(windows)]
    fn delta_rates(&mut self, totals: &HashMap<u32, u64>, now: Instant) -> HashMap<u32, u64> {
        let mut out = HashMap::new();
        let dt = self.prev_at.map(|t| now.saturating_duration_since(t).as_secs_f32()).unwrap_or(0.0).max(0.001);

        if self.prev_at.is_some() {
            for (pid, bytes) in totals {
                let prev = self.prev_bytes.get(pid).copied().unwrap_or(*bytes);
                let delta = bytes.saturating_sub(prev);
                out.insert(*pid, (delta as f32 / dt) as u64);
            }
        }

        self.prev_bytes = totals.clone();
        self.prev_at = Some(now);
        out
    }
}

fn socket_weights() -> HashMap<u32, u64> {
    let mut weights = HashMap::new();
    let Ok(sockets) = get_sockets_info(AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6, ProtocolFlags::TCP | ProtocolFlags::UDP) else {
        return weights;
    };

    for sock in sockets {
        // Listening sockets barely move bytes; bias established TCP more.
        let weight = match &sock.protocol_socket_info {
            ProtocolSocketInfo::Tcp(tcp) => {
                use netstat2::TcpState;
                match tcp.state {
                    TcpState::Established => 4,
                    TcpState::Listen => 1,
                    _ => 2,
                }
            }
            ProtocolSocketInfo::Udp(_) => 2,
        };
        for pid in sock.associated_pids {
            *weights.entry(pid).or_default() += weight;
        }
    }
    weights
}

fn weighted_share(host_total_bps: u64, weights: &HashMap<u32, u64>) -> HashMap<u32, u64> {
    let total_weight: u64 = weights.values().sum();
    if host_total_bps == 0 || total_weight == 0 {
        return HashMap::new();
    }
    weights.iter().map(|(pid, w)| (*pid, host_total_bps.saturating_mul(*w) / total_weight)).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn weighted_share_splits_host_rate() {
        let mut weights = HashMap::new();
        weights.insert(1, 1);
        weights.insert(2, 3);
        let rates = weighted_share(1_000, &weights);
        assert_eq!(rates.get(&1), Some(&250));
        assert_eq!(rates.get(&2), Some(&750));
    }

    #[test]
    fn socket_weights_does_not_panic() {
        let _ = socket_weights();
    }

    #[test]
    fn rates_report_estimated_or_unavailable_without_estats() {
        let mut tracker = ProcessNetTracker::new();
        let out = tracker.rates(0);
        // With zero host throughput the share path yields an empty map.
        assert!(out.rates.is_empty());
        assert_eq!(out.provenance, Provenance::Unavailable);
    }
}
