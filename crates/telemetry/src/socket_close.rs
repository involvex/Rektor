//! Close one established IPv4 TCP connection.
//!
//! Windows uses `SetTcpEntry` with `MIB_TCP_STATE_DELETE_TCB` after looking the
//! live row up in `GetExtendedTcpTable`. IPv6 and UDP have no public equivalent,
//! so those endpoints stay view-only. Access denied maps to
//! [`ServiceActionOutcome::ElevationRequired`]. No driver.

use crate::services::ServiceActionOutcome;
use crate::sockets::{SocketRow, parse_ipv4_endpoint, socket_closable};

/// Close the established IPv4 TCP connection for `pid` between `local` and `remote`.
///
/// A missing row returns [`ServiceActionOutcome::Ok`] (already gone). An endpoint
/// that is not established IPv4 TCP returns [`ServiceActionOutcome::Failed`].
/// Non-Windows hosts return [`ServiceActionOutcome::Unsupported`].
pub fn close_tcp_connection(pid: u32, local: &str, remote: &str) -> ServiceActionOutcome {
    let row = SocketRow {
        pid,
        process_name: String::new(),
        protocol: "TCP",
        local_addr: local.to_string(),
        remote_addr: remote.to_string(),
        state: "ESTABLISHED".into(),
    };
    if !socket_closable(&row) {
        return ServiceActionOutcome::Failed;
    }
    let Some((local_ip, local_port)) = parse_ipv4_endpoint(local) else {
        return ServiceActionOutcome::Failed;
    };
    let Some((remote_ip, remote_port)) = parse_ipv4_endpoint(remote) else {
        return ServiceActionOutcome::Failed;
    };
    #[cfg(windows)]
    {
        windows::close(pid, local_ip, local_port, remote_ip, remote_port)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, local_ip, local_port, remote_ip, remote_port);
        ServiceActionOutcome::Unsupported
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::mem::size_of;
    use std::net::Ipv4Addr;

    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP_STATE_DELETE_TCB, MIB_TCP_STATE_ESTAB, MIB_TCPROW_LH, MIB_TCPROW_LH_0, MIB_TCPROW_OWNER_PID,
        MIB_TCPTABLE_OWNER_PID, SetTcpEntry, TCP_TABLE_OWNER_PID_ALL,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    use crate::services::{ServiceActionOutcome, map_scm_error_code};

    pub(super) fn close(pid: u32, local_ip: Ipv4Addr, local_port: u16, remote_ip: Ipv4Addr, remote_port: u16) -> ServiceActionOutcome {
        let Some(rows) = tcp_owner_rows() else {
            return ServiceActionOutcome::Failed;
        };
        let Some(row) = rows.into_iter().find(|row| row_matches(row, pid, local_ip, local_port, remote_ip, remote_port)) else {
            return ServiceActionOutcome::Ok;
        };
        let mut entry = MIB_TCPROW_LH {
            Anonymous: MIB_TCPROW_LH_0 { dwState: row.dwState },
            dwLocalAddr: row.dwLocalAddr,
            dwLocalPort: row.dwLocalPort,
            dwRemoteAddr: row.dwRemoteAddr,
            dwRemotePort: row.dwRemotePort,
        };
        entry.Anonymous.dwState = MIB_TCP_STATE_DELETE_TCB.0 as u32;
        // SAFETY: entry is a fully initialized MIB_TCPROW_LH copied from a live
        // table row; SetTcpEntry only reads that row for the duration of the call.
        let status = unsafe { SetTcpEntry(std::ptr::from_ref(&entry)) };
        if status == 0 { ServiceActionOutcome::Ok } else { map_set_tcp_entry_status(status) }
    }

    /// `SetTcpEntry` returns 317 when the process is not elevated, plus the
    /// usual access-denied codes. Map those to elevation so the toast matches
    /// End Task and Efficiency mode.
    fn map_set_tcp_entry_status(status: u32) -> ServiceActionOutcome {
        const ERROR_MR_MID_NOT_FOUND: u32 = 317;
        if status == ERROR_MR_MID_NOT_FOUND { ServiceActionOutcome::ElevationRequired } else { map_scm_error_code(status) }
    }

    fn row_matches(
        row: &MIB_TCPROW_OWNER_PID,
        pid: u32,
        local_ip: Ipv4Addr,
        local_port: u16,
        remote_ip: Ipv4Addr,
        remote_port: u16,
    ) -> bool {
        (pid == 0 || row.dwOwningPid == pid)
            && row.dwState == MIB_TCP_STATE_ESTAB.0 as u32
            && ipv4_from_dword(row.dwLocalAddr) == local_ip
            && port_from_dword(row.dwLocalPort) == local_port
            && ipv4_from_dword(row.dwRemoteAddr) == remote_ip
            && port_from_dword(row.dwRemotePort) == remote_port
    }

    fn ipv4_from_dword(raw: u32) -> Ipv4Addr {
        Ipv4Addr::from(u32::from_be(raw))
    }

    fn port_from_dword(raw: u32) -> u16 {
        u16::from_be(raw as u16)
    }

    fn tcp_owner_rows() -> Option<Vec<MIB_TCPROW_OWNER_PID>> {
        // SAFETY: size-query then fill buffer is the documented GetExtendedTcpTable pattern; table pointer stays in `buf`.
        unsafe {
            let mut size = 0u32;
            let _ = GetExtendedTcpTable(None, &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_ALL, 0);
            if size == 0 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            let err = GetExtendedTcpTable(Some(buf.as_mut_ptr().cast()), &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_ALL, 0);
            if err != 0 || (size as usize) < size_of::<u32>() {
                return None;
            }
            let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
            let count = table.dwNumEntries as usize;
            let first = std::ptr::addr_of!(table.table).cast::<MIB_TCPROW_OWNER_PID>();
            let mut rows = Vec::with_capacity(count);
            for i in 0..count {
                rows.push(std::ptr::read_unaligned(first.add(i)));
            }
            Some(rows)
        }
    }

    #[cfg(test)]
    pub(super) fn map_set_tcp_entry_status_for_test(status: u32) -> ServiceActionOutcome {
        map_set_tcp_entry_status(status)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::services::map_scm_error_code;

    #[test]
    fn ineligible_endpoints_fail_without_touching_the_host() {
        assert_eq!(close_tcp_connection(1, "[::1]:3000", "[::]:0"), ServiceActionOutcome::Failed);
        assert_eq!(close_tcp_connection(1, "0.0.0.0:68", "—"), ServiceActionOutcome::Failed);
        assert_eq!(close_tcp_connection(1, "127.0.0.1", "127.0.0.1:2"), ServiceActionOutcome::Failed);
    }

    #[test]
    fn access_denied_maps_to_elevation() {
        assert_eq!(map_scm_error_code(5), ServiceActionOutcome::ElevationRequired);
        assert_eq!(map_scm_error_code(1314), ServiceActionOutcome::ElevationRequired);
        assert_eq!(map_scm_error_code(87), ServiceActionOutcome::Failed);
        #[cfg(windows)]
        {
            assert_eq!(windows::map_set_tcp_entry_status_for_test(317), ServiceActionOutcome::ElevationRequired);
            assert_eq!(windows::map_set_tcp_entry_status_for_test(5), ServiceActionOutcome::ElevationRequired);
        }
    }

    #[test]
    fn missing_or_unsupported_close_does_not_panic() {
        let outcome = close_tcp_connection(u32::MAX, "127.0.0.1:1", "127.0.0.1:2");
        #[cfg(not(windows))]
        {
            assert_eq!(outcome, ServiceActionOutcome::Unsupported);
        }
        #[cfg(windows)]
        {
            assert_eq!(outcome, ServiceActionOutcome::Ok, "a connection that is already gone is success");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_loopback_close_drops_or_asks_for_elevation() {
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("listener addr");
        let mut client = TcpStream::connect(addr).expect("connect loopback");
        let (mut server, _) = listener.accept().expect("accept loopback");
        client.set_read_timeout(Some(Duration::from_millis(500))).expect("read timeout");
        let local = client.local_addr().expect("client addr");
        let remote = client.peer_addr().expect("peer addr");
        let outcome = close_tcp_connection(std::process::id(), &local.to_string(), &remote.to_string());
        match outcome {
            ServiceActionOutcome::Ok => {
                let _written = server.write_all(b"x");
                let mut buf = [0u8; 1];
                match client.read(&mut buf) {
                    Ok(0) | Err(_) => {}
                    Ok(_) => panic!("closed loopback should drop the client stream"),
                }
            }
            ServiceActionOutcome::ElevationRequired => {}
            other => panic!("unexpected loopback close outcome: {other:?}"),
        }
    }
}
