//! Opt-in short session history.
//!
//! Each record keeps host CPU / memory / disk / network and the top few process
//! names. Command lines, user names, and remote addresses are never written.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::Path;

use crate::HostSample;

/// Samples kept in the on-disk ring. At the 1.0s Settings interval this is about one minute.
pub const SESSION_HISTORY_CAP: usize = 64;

/// Process names stored per sample, highest CPU first.
pub const SESSION_TOP_NAMES: usize = 5;

const HEADER: &str = "rektor-session-history";

/// One persisted sample. Names only — never `cmd`, `user`, or socket remotes.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionRecord {
    pub unix_secs: u64,
    pub cpu: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub network_up_bps: u64,
    pub network_down_bps: u64,
    pub top_names: Vec<String>,
}

/// Capped ring of [`SessionRecord`] values, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionHistory {
    records: VecDeque<SessionRecord>,
}

impl SessionHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn records(&self) -> impl Iterator<Item = &SessionRecord> {
        self.records.iter()
    }

    pub fn last(&self) -> Option<&SessionRecord> {
        self.records.back()
    }

    /// Append one host sample. Drops the oldest record when the ring is full.
    pub fn push_sample(&mut self, sample: &HostSample, unix_secs: u64) {
        if self.records.len() >= SESSION_HISTORY_CAP {
            self.records.pop_front();
        }
        self.records.push_back(record_from_sample(sample, unix_secs));
    }
}

/// Build a record from a live or mock sample. Only the allow-listed fields are copied.
pub fn record_from_sample(sample: &HostSample, unix_secs: u64) -> SessionRecord {
    let mut ranked: Vec<&crate::ProcessRow> = sample.processes.iter().collect();
    ranked.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal).then(a.pid.cmp(&b.pid)));
    let mut top_names = Vec::new();
    for row in ranked {
        let name = sanitize_name(&row.name);
        if name.is_empty() || top_names.iter().any(|seen| seen == &name) {
            continue;
        }
        top_names.push(name);
        if top_names.len() >= SESSION_TOP_NAMES {
            break;
        }
    }
    SessionRecord {
        unix_secs,
        cpu: sample.cpu,
        memory_used: sample.memory_used,
        memory_total: sample.memory_total,
        disk_read_bps: sample.disk_read_bps,
        disk_write_bps: sample.disk_write_bps,
        network_up_bps: sample.network_up_bps,
        network_down_bps: sample.network_down_bps,
        top_names,
    }
}

fn sanitize_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if out.len() >= 64 {
            break;
        }
        if ch.is_control() || ch.is_whitespace() || matches!(ch, '|' | '=') {
            continue;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

pub fn format_session_history(history: &SessionHistory) -> String {
    let mut out = String::from(HEADER);
    out.push('\n');
    for record in history.records() {
        out.push_str(&format_record(record));
        out.push('\n');
    }
    out
}

fn format_record(record: &SessionRecord) -> String {
    format!(
        "unix={} cpu={:.1} mem_used={} mem_total={} disk_read={} disk_write={} net_up={} net_down={} names={}",
        record.unix_secs,
        record.cpu,
        record.memory_used,
        record.memory_total,
        record.disk_read_bps,
        record.disk_write_bps,
        record.network_up_bps,
        record.network_down_bps,
        record.top_names.join("|")
    )
}

/// `None` when the header is missing, a required field is absent, or a forbidden key appears.
pub fn parse_session_history(text: &str) -> Option<SessionHistory> {
    let mut lines = text.lines();
    let header = lines.next()?.trim();
    if header != HEADER {
        return None;
    }
    let mut history = SessionHistory::new();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let record = parse_record(line)?;
        if history.records.len() >= SESSION_HISTORY_CAP {
            history.records.pop_front();
        }
        history.records.push_back(record);
    }
    Some(history)
}

fn parse_record(line: &str) -> Option<SessionRecord> {
    let mut unix_secs = None;
    let mut cpu = None;
    let mut memory_used = None;
    let mut memory_total = None;
    let mut disk_read_bps = None;
    let mut disk_write_bps = None;
    let mut network_up_bps = None;
    let mut network_down_bps = None;
    let mut top_names = None;
    for token in line.split_whitespace() {
        let (key, value) = token.split_once('=')?;
        match key {
            "unix" if unix_secs.is_none() => unix_secs = Some(value.parse().ok()?),
            "cpu" if cpu.is_none() => cpu = Some(value.parse().ok()?),
            "mem_used" if memory_used.is_none() => memory_used = Some(value.parse().ok()?),
            "mem_total" if memory_total.is_none() => memory_total = Some(value.parse().ok()?),
            "disk_read" if disk_read_bps.is_none() => disk_read_bps = Some(value.parse().ok()?),
            "disk_write" if disk_write_bps.is_none() => disk_write_bps = Some(value.parse().ok()?),
            "net_up" if network_up_bps.is_none() => network_up_bps = Some(value.parse().ok()?),
            "net_down" if network_down_bps.is_none() => network_down_bps = Some(value.parse().ok()?),
            "names" if top_names.is_none() => {
                let names = if value.is_empty() {
                    Vec::new()
                } else {
                    value.split('|').map(sanitize_name).filter(|name| !name.is_empty()).take(SESSION_TOP_NAMES).collect()
                };
                top_names = Some(names);
            }
            "cmd" | "user" | "remote" | "exe" | "cwd" => return None,
            _ => return None,
        }
    }
    Some(SessionRecord {
        unix_secs: unix_secs?,
        cpu: cpu?,
        memory_used: memory_used?,
        memory_total: memory_total?,
        disk_read_bps: disk_read_bps?,
        disk_write_bps: disk_write_bps?,
        network_up_bps: network_up_bps?,
        network_down_bps: network_down_bps?,
        top_names: top_names?,
    })
}

/// Missing, unreadable, or malformed files return an empty ring.
pub fn load_session_history(path: &Path) -> SessionHistory {
    match fs::read_to_string(path) {
        Ok(text) => parse_session_history(&text).unwrap_or_default(),
        Err(_) => SessionHistory::default(),
    }
}

/// Creates the parent directory. Writes a sibling temp file, then replaces `path`.
pub fn save_session_history(path: &Path, history: &SessionHistory) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, format_session_history(history))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            if fs::remove_file(path).is_ok() && fs::rename(&tmp, path).is_ok() {
                Ok(())
            } else {
                drop(fs::remove_file(&tmp));
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::MockSource;

    fn temp_history_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rektor-history-{}-{name}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).expect("clear temp history dir");
        }
        dir.join("session-history.txt")
    }

    #[test]
    fn record_keeps_host_metrics_and_top_names_only() {
        let sample = MockSource::new().peek();
        let record = record_from_sample(&sample, 1_700_000_000);
        assert_eq!(record.unix_secs, 1_700_000_000);
        assert_eq!(record.cpu, sample.cpu);
        assert_eq!(record.memory_used, sample.memory_used);
        assert_eq!(record.disk_read_bps, sample.disk_read_bps);
        assert_eq!(record.network_up_bps, sample.network_up_bps);
        assert!(!record.top_names.is_empty());
        assert!(record.top_names.len() <= SESSION_TOP_NAMES);
        assert!(record.top_names.iter().any(|name| name == "cursor" || name == "firefox" || name == "code"));

        let text = format_session_history(&{
            let mut history = SessionHistory::new();
            history.push_sample(&sample, 1_700_000_000);
            history
        });
        assert!(text.starts_with(HEADER));
        assert!(!text.contains("cmd="), "command lines must not be written");
        assert!(!text.contains("user="), "user names must not be written");
        assert!(!text.contains("remote="), "remote addresses must not be written");
        assert!(!text.contains("--type=renderer"), "cursor command line must not leak");
        assert!(!text.contains("/usr/lib/cursor"), "executable paths must not leak");
        assert!(!text.contains(" user "), "user field must not leak");
        for row in &sample.processes {
            if !row.user.is_empty() {
                assert!(!text.contains(&format!(" {}", row.user)), "user {} must not be written", row.user);
            }
            if !row.cmd.is_empty() {
                assert!(!text.contains(&row.cmd), "cmd must not be written");
            }
        }
        for socket in &sample.sockets {
            if !socket.remote_addr.is_empty() {
                assert!(!text.contains(&socket.remote_addr), "remote address must not be written");
            }
        }
    }

    #[test]
    fn ring_drops_the_oldest_sample_at_the_cap() {
        let sample = MockSource::new().peek();
        let mut history = SessionHistory::new();
        for i in 0..(SESSION_HISTORY_CAP + 3) {
            history.push_sample(&sample, i as u64);
        }
        assert_eq!(history.len(), SESSION_HISTORY_CAP);
        assert_eq!(history.records().next().map(|r| r.unix_secs), Some(3));
        assert_eq!(history.last().map(|r| r.unix_secs), Some((SESSION_HISTORY_CAP + 2) as u64));
    }

    #[test]
    fn file_round_trip_missing_and_malformed() {
        let path = temp_history_path("round-trip");
        assert!(load_session_history(&path).is_empty());
        assert!(!path.exists(), "loading a missing file must not create it");

        let sample = MockSource::new().peek();
        let mut history = SessionHistory::new();
        history.push_sample(&sample, 42);
        save_session_history(&path, &history).expect("save");
        assert_eq!(load_session_history(&path), history);

        std::fs::write(&path, "not history\n").expect("write");
        assert!(load_session_history(&path).is_empty());

        std::fs::write(
            &path,
            format!(
                "{HEADER}\nunix=1 cpu=1.0 mem_used=1 mem_total=2 disk_read=0 disk_write=0 net_up=0 net_down=0 names=cursor cmd=secret\n"
            ),
        )
        .expect("write");
        assert!(load_session_history(&path).is_empty(), "a command-line field must reject the file");

        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleanup");
    }

    #[test]
    fn sanitize_drops_control_and_separator_chars() {
        assert_eq!(sanitize_name("fire\nfox|x=y"), "firefoxxy");
        assert_eq!(sanitize_name("  "), "");
    }
}
