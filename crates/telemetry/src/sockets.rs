//! Host socket table rows from `netstat2` (PID, addresses, state).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};

use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, get_sockets_info};

use crate::ProcessRow;

/// One TCP/UDP socket shown on the Network section table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SocketRow {
    pub pid: u32,
    pub process_name: String,
    pub protocol: &'static str,
    pub local_addr: String,
    pub remote_addr: String,
    pub state: String,
}

impl SocketRow {
    /// True when this row is an established IPv4 TCP connection that
    /// [`crate::close_tcp_connection`] can target. UDP, IPv6, and non-established
    /// TCP rows stay view-only.
    pub fn closable(&self) -> bool {
        socket_closable(self)
    }
}

/// Parse an IPv4 `a.b.c.d:port` endpoint. IPv6 (`[::1]:port`), a missing port,
/// and a non-numeric port return `None`.
pub fn parse_ipv4_endpoint(endpoint: &str) -> Option<(Ipv4Addr, u16)> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() || endpoint.starts_with('[') {
        return None;
    }
    let (host, port) = endpoint.rsplit_once(':')?;
    if host.is_empty() || host.contains(':') {
        return None;
    }
    let ip: Ipv4Addr = host.parse().ok()?;
    let port: u16 = port.parse().ok()?;
    Some((ip, port))
}

/// Established IPv4 TCP rows are the only sockets `SetTcpEntry` can close.
pub fn socket_closable(sock: &SocketRow) -> bool {
    sock.protocol == "TCP"
        && sock.state.eq_ignore_ascii_case("ESTABLISHED")
        && parse_ipv4_endpoint(&sock.local_addr).is_some()
        && parse_ipv4_endpoint(&sock.remote_addr).is_some()
}

/// Sortable Network socket table columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketSortColumn {
    Process,
    Pid,
    Protocol,
    Local,
    Remote,
    State,
}

/// Seeded sockets for headless tests / MockSource.
pub fn seed_sockets() -> Vec<SocketRow> {
    vec![
        SocketRow {
            pid: 48210,
            process_name: "cursor".into(),
            protocol: "TCP",
            local_addr: "127.0.0.1:53122".into(),
            remote_addr: "127.0.0.1:7890".into(),
            state: "ESTABLISHED".into(),
        },
        SocketRow {
            pid: 3340,
            process_name: "firefox".into(),
            protocol: "TCP",
            local_addr: "192.168.1.20:51244".into(),
            remote_addr: "93.184.216.34:443".into(),
            state: "ESTABLISHED".into(),
        },
        SocketRow {
            pid: 2048,
            process_name: "dockerd".into(),
            protocol: "TCP",
            local_addr: "0.0.0.0:2375".into(),
            remote_addr: "0.0.0.0:0".into(),
            state: "LISTEN".into(),
        },
        SocketRow {
            pid: 441,
            process_name: "NetworkManager".into(),
            protocol: "UDP",
            local_addr: "0.0.0.0:68".into(),
            remote_addr: "—".into(),
            state: "UDP".into(),
        },
        SocketRow {
            pid: 7781,
            process_name: "node".into(),
            protocol: "TCP",
            local_addr: "[::1]:3000".into(),
            remote_addr: "[::]:0".into(),
            state: "LISTEN".into(),
        },
    ]
}

/// One `netstat2` collect: table rows plus per-PID connection weights.
#[derive(Clone, Debug, Default)]
pub struct SocketSnapshot {
    pub rows: Vec<SocketRow>,
    pub weights: HashMap<u32, u64>,
}

/// Live socket snapshot. Returns empty rows and weights when `netstat2` fails.
pub fn collect_socket_snapshot() -> SocketSnapshot {
    let Ok(sockets) = get_sockets_info(AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6, ProtocolFlags::TCP | ProtocolFlags::UDP) else {
        return SocketSnapshot::default();
    };

    let mut rows = Vec::with_capacity(sockets.len());
    let mut weights = HashMap::new();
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
        for pid in &sock.associated_pids {
            *weights.entry(*pid).or_default() += weight;
        }
        let pid = sock.associated_pids.first().copied().unwrap_or(0);
        let row = match &sock.protocol_socket_info {
            ProtocolSocketInfo::Tcp(tcp) => SocketRow {
                pid,
                process_name: String::new(),
                protocol: "TCP",
                local_addr: format_endpoint(tcp.local_addr, tcp.local_port),
                remote_addr: format_endpoint(tcp.remote_addr, tcp.remote_port),
                state: tcp.state.to_string(),
            },
            ProtocolSocketInfo::Udp(udp) => SocketRow {
                pid,
                process_name: String::new(),
                protocol: "UDP",
                local_addr: format_endpoint(udp.local_addr, udp.local_port),
                remote_addr: "—".into(),
                state: "UDP".into(),
            },
        };
        rows.push(row);
    }
    rows.sort_by(|a, b| a.pid.cmp(&b.pid).then_with(|| a.local_addr.cmp(&b.local_addr)).then_with(|| a.remote_addr.cmp(&b.remote_addr)));
    SocketSnapshot { rows, weights }
}

/// Live socket snapshot. Returns an empty list when `netstat2` fails.
pub fn collect_sockets() -> Vec<SocketRow> {
    collect_socket_snapshot().rows
}

/// Fill `process_name` from the current process list (best-effort).
pub fn attach_socket_process_names(sockets: &mut [SocketRow], processes: &[ProcessRow]) {
    let names: HashMap<u32, &str> = processes.iter().map(|p| (p.pid, p.name.as_str())).collect();
    for sock in sockets {
        if sock.process_name.is_empty()
            && let Some(name) = names.get(&sock.pid)
        {
            sock.process_name = (*name).to_string();
        }
    }
}

/// Filter sockets by process name/PID, IP, or port (case-insensitive substring).
pub fn filter_sockets<'a>(sockets: &'a [SocketRow], query: &str) -> Vec<&'a SocketRow> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return sockets.iter().collect();
    }
    sockets
        .iter()
        .filter(|s| {
            s.process_name.to_ascii_lowercase().contains(&q)
                || s.pid.to_string().contains(&q)
                || s.local_addr.to_ascii_lowercase().contains(&q)
                || s.remote_addr.to_ascii_lowercase().contains(&q)
                || s.state.to_ascii_lowercase().contains(&q)
                || s.protocol.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Filter + sort, then keep at most [`crate::SOCKET_TABLE_CAP`] rows.
///
/// Returns `(shown_rows, total_after_filter)` so the UI can render a "Showing N of M" footer.
pub fn capped_visible_sockets<'a>(
    sockets: &'a [SocketRow],
    query: &str,
    sort: SocketSortColumn,
    dir: crate::SortDir,
) -> (Vec<&'a SocketRow>, usize) {
    let all = visible_sockets(sockets, query, sort, dir);
    let total = all.len();
    let shown = if total > crate::SOCKET_TABLE_CAP { all.into_iter().take(crate::SOCKET_TABLE_CAP).collect() } else { all };
    (shown, total)
}

/// Filter + sort for the Network socket table. Pure; does not mutate `sockets`.
pub fn visible_sockets<'a>(sockets: &'a [SocketRow], query: &str, sort: SocketSortColumn, dir: crate::SortDir) -> Vec<&'a SocketRow> {
    let mut out = filter_sockets(sockets, query);
    out.sort_by(|a, b| {
        let ord = match sort {
            SocketSortColumn::Process => a.process_name.to_ascii_lowercase().cmp(&b.process_name.to_ascii_lowercase()),
            SocketSortColumn::Pid => a.pid.cmp(&b.pid),
            SocketSortColumn::Protocol => a.protocol.to_ascii_lowercase().cmp(&b.protocol.to_ascii_lowercase()),
            SocketSortColumn::Local => a.local_addr.to_ascii_lowercase().cmp(&b.local_addr.to_ascii_lowercase()),
            SocketSortColumn::Remote => a.remote_addr.to_ascii_lowercase().cmp(&b.remote_addr.to_ascii_lowercase()),
            SocketSortColumn::State => a.state.to_ascii_lowercase().cmp(&b.state.to_ascii_lowercase()),
        };
        match dir {
            crate::SortDir::Asc => ord,
            crate::SortDir::Desc => ord.reverse(),
        }
        .then_with(|| a.pid.cmp(&b.pid))
        .then_with(|| a.local_addr.cmp(&b.local_addr))
        .then_with(|| a.remote_addr.cmp(&b.remote_addr))
        .then_with(|| a.protocol.cmp(b.protocol))
    });
    out
}

fn format_endpoint(addr: IpAddr, port: u16) -> String {
    match addr {
        IpAddr::V4(v4) => format!("{v4}:{port}"),
        IpAddr::V6(v6) => format!("[{v6}]:{port}"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn filter_sockets_matches_pid_ip_and_process() {
        let rows = seed_sockets();
        assert_eq!(filter_sockets(&rows, "48210").len(), 1);
        assert!(filter_sockets(&rows, "firefox").iter().any(|s| s.pid == 3340));
        assert!(filter_sockets(&rows, "93.184.216.34").iter().any(|s| s.pid == 3340));
        assert!(filter_sockets(&rows, "2375").iter().any(|s| s.pid == 2048));
        assert!(filter_sockets(&rows, "udp").iter().all(|s| s.protocol == "UDP"));
    }

    #[test]
    fn sort_process_asc_is_alphabetical() {
        let rows = seed_sockets();
        let sorted = visible_sockets(&rows, "", SocketSortColumn::Process, crate::SortDir::Asc);
        let names: Vec<_> = sorted.iter().map(|s| s.process_name.as_str()).collect();
        assert_eq!(names, ["cursor", "dockerd", "firefox", "NetworkManager", "node"]);
    }

    #[test]
    fn sort_pid_desc_puts_cursor_first() {
        let rows = seed_sockets();
        let sorted = visible_sockets(&rows, "", SocketSortColumn::Pid, crate::SortDir::Desc);
        assert_eq!(sorted[0].pid, 48210);
        assert_eq!(sorted.last().map(|s| s.pid), Some(441));
    }

    #[test]
    fn sort_protocol_asc_puts_tcp_before_udp() {
        let rows = seed_sockets();
        let sorted = visible_sockets(&rows, "", SocketSortColumn::Protocol, crate::SortDir::Asc);
        assert!(sorted.iter().position(|s| s.protocol == "TCP").unwrap() < sorted.iter().position(|s| s.protocol == "UDP").unwrap());
    }

    #[test]
    fn visible_sockets_applies_filter_before_sort() {
        let rows = seed_sockets();
        let sorted = visible_sockets(&rows, "tcp", SocketSortColumn::Pid, crate::SortDir::Asc);
        assert!(!sorted.is_empty());
        assert!(sorted.iter().all(|s| s.protocol == "TCP"));
        assert!(sorted.windows(2).all(|w| w[0].pid <= w[1].pid));
    }

    #[test]
    fn capped_visible_sockets_under_exact_and_over_cap() {
        let seed = seed_sockets();
        let (shown, total) = capped_visible_sockets(&seed, "", SocketSortColumn::Pid, crate::SortDir::Asc);
        assert_eq!(total, seed.len());
        assert_eq!(shown.len(), seed.len());
        assert!(total < crate::SOCKET_TABLE_CAP);

        let mut many = Vec::with_capacity(crate::SOCKET_TABLE_CAP);
        for i in 0..crate::SOCKET_TABLE_CAP {
            many.push(SocketRow {
                pid: 10_000 + i as u32,
                process_name: format!("sock-{i}"),
                protocol: "TCP",
                local_addr: format!("127.0.0.1:{}", 10_000 + i),
                remote_addr: "127.0.0.1:443".into(),
                state: "ESTABLISHED".into(),
            });
        }
        let (shown, total) = capped_visible_sockets(&many, "", SocketSortColumn::Pid, crate::SortDir::Asc);
        assert_eq!(total, crate::SOCKET_TABLE_CAP);
        assert_eq!(shown.len(), crate::SOCKET_TABLE_CAP);

        let mut over = many;
        for i in 0..25 {
            over.push(SocketRow {
                pid: 20_000 + i as u32,
                process_name: format!("extra-{i}"),
                protocol: "TCP",
                local_addr: format!("127.0.0.1:{}", 20_000 + i),
                remote_addr: "127.0.0.1:443".into(),
                state: "ESTABLISHED".into(),
            });
        }
        let (shown, total) = capped_visible_sockets(&over, "", SocketSortColumn::Pid, crate::SortDir::Asc);
        assert_eq!(total, crate::SOCKET_TABLE_CAP + 25);
        assert_eq!(shown.len(), crate::SOCKET_TABLE_CAP);
        assert_eq!(shown[0].pid, 10_000);
        assert_eq!(shown.last().map(|s| s.pid), Some(10_000 + crate::SOCKET_TABLE_CAP as u32 - 1));
    }

    #[test]
    fn collect_sockets_does_not_panic() {
        let _ = collect_sockets();
        let _ = collect_socket_snapshot();
    }

    #[test]
    fn attach_names_fills_empty() {
        let processes = vec![ProcessRow {
            pid: 99,
            name: "demo".into(),
            user: "dev".into(),
            class: crate::ProcessClass::App,
            cpu: 1.0,
            ram_bytes: 1,
            gpu: 0.0,
            network_bps: 0,
            disk_bps: 0,
            cmd: "demo".into(),
            cwd: "/".into(),
            parent_pid: 1,
            threads: 1,
            exe: String::new(),
            fds: None,
            priority: None,
            efficiency_mode: None,
            affinity: None,
        }];
        let mut sockets = vec![SocketRow {
            pid: 99,
            process_name: String::new(),
            protocol: "TCP",
            local_addr: "127.0.0.1:1".into(),
            remote_addr: "127.0.0.1:2".into(),
            state: "ESTABLISHED".into(),
        }];
        attach_socket_process_names(&mut sockets, &processes);
        assert_eq!(sockets[0].process_name, "demo");
    }

    #[test]
    fn parse_ipv4_endpoint_accepts_dotted_quads_and_rejects_ipv6() {
        assert_eq!(parse_ipv4_endpoint("127.0.0.1:53122"), Some((Ipv4Addr::new(127, 0, 0, 1), 53122)));
        assert_eq!(parse_ipv4_endpoint(" 192.168.1.20:51244 "), Some((Ipv4Addr::new(192, 168, 1, 20), 51244)));
        assert_eq!(parse_ipv4_endpoint("[::1]:3000"), None);
        assert_eq!(parse_ipv4_endpoint("[::]:0"), None);
        assert_eq!(parse_ipv4_endpoint("127.0.0.1"), None);
        assert_eq!(parse_ipv4_endpoint("—"), None);
        assert_eq!(parse_ipv4_endpoint(""), None);
        assert_eq!(parse_ipv4_endpoint("not-an-ip:80"), None);
    }

    #[test]
    fn seed_sockets_closable_only_for_established_ipv4_tcp() {
        let rows = seed_sockets();
        let by_name = |name: &str| rows.iter().find(|row| row.process_name == name).expect(name);
        assert!(by_name("cursor").closable());
        assert!(by_name("firefox").closable());
        assert!(!by_name("dockerd").closable(), "LISTEN is not closable");
        assert!(!by_name("NetworkManager").closable(), "UDP is not closable");
        assert!(!by_name("node").closable(), "IPv6 is not closable");
    }

    #[test]
    fn attach_names_keeps_a_name_already_stored() {
        let processes = vec![ProcessRow {
            pid: 99,
            name: "recycled".into(),
            user: "dev".into(),
            class: crate::ProcessClass::App,
            cpu: 1.0,
            ram_bytes: 1,
            gpu: 0.0,
            network_bps: 0,
            disk_bps: 0,
            cmd: "recycled".into(),
            cwd: "/".into(),
            parent_pid: 1,
            threads: 1,
            exe: String::new(),
            fds: None,
            priority: None,
            efficiency_mode: None,
            affinity: None,
        }];
        let mut sockets = vec![SocketRow {
            pid: 99,
            process_name: "original".into(),
            protocol: "TCP",
            local_addr: "127.0.0.1:1".into(),
            remote_addr: "127.0.0.1:2".into(),
            state: "ESTABLISHED".into(),
        }];
        attach_socket_process_names(&mut sockets, &processes);
        assert_eq!(sockets[0].process_name, "original");
    }
}
