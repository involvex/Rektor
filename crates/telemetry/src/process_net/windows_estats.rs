//! Windows TCP Estats byte counters (best-effort; may need elevation to enable).

#![allow(unsafe_code)]

use std::collections::HashMap;
use std::mem::size_of;

use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetPerTcpConnectionEStats, MIB_TCPROW_LH, MIB_TCPROW_LH_0, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
    SetPerTcpConnectionEStats, TCP_ESTATS_DATA_ROD_v0, TCP_ESTATS_DATA_RW_v0, TCP_TABLE_OWNER_PID_ALL, TcpConnectionEstatsData,
};
use windows::Win32::Networking::WinSock::AF_INET;

pub fn cumulative_bytes_by_pid() -> Option<HashMap<u32, u64>> {
    let rows = tcp_owner_rows()?;
    let mut totals: HashMap<u32, u64> = HashMap::new();
    let mut any = false;

    for row in rows {
        if row.dwOwningPid == 0 {
            continue;
        }
        let lh = MIB_TCPROW_LH {
            Anonymous: MIB_TCPROW_LH_0 { dwState: row.dwState },
            dwLocalAddr: row.dwLocalAddr,
            dwLocalPort: row.dwLocalPort,
            dwRemoteAddr: row.dwRemoteAddr,
            dwRemotePort: row.dwRemotePort,
        };

        let rw = TCP_ESTATS_DATA_RW_v0 { EnableCollection: true };
        // SAFETY: slice covers the stack RW struct for the duration of the Win32 call.
        let rw_bytes =
            unsafe { std::slice::from_raw_parts((&rw as *const TCP_ESTATS_DATA_RW_v0).cast::<u8>(), size_of::<TCP_ESTATS_DATA_RW_v0>()) };
        // SAFETY: lh mirrors a live TCP row; rw_bytes is a valid RW buffer for EstatsData.
        let _enable_status =
            unsafe { SetPerTcpConnectionEStats(&lh, TcpConnectionEstatsData, rw_bytes, 0, 0) };

        let mut rod = TCP_ESTATS_DATA_ROD_v0::default();
        // SAFETY: rod out-buffer is sized for TCP_ESTATS_DATA_ROD_v0 and lives for the call.
        let status = unsafe {
            GetPerTcpConnectionEStats(
                &lh,
                TcpConnectionEstatsData,
                None,
                0,
                None,
                0,
                Some(std::slice::from_raw_parts_mut(
                    (&mut rod as *mut TCP_ESTATS_DATA_ROD_v0).cast::<u8>(),
                    size_of::<TCP_ESTATS_DATA_ROD_v0>(),
                )),
                0,
            )
        };
        if status != 0 {
            continue;
        }
        let bytes = rod.DataBytesIn.saturating_add(rod.DataBytesOut);
        // Guard against unenabled Estats returning junk that overflows aggregates.
        if bytes == 0 || bytes > (1u64 << 50) {
            continue;
        }
        any = true;
        let entry = totals.entry(row.dwOwningPid).or_default();
        *entry = entry.saturating_add(bytes);
    }

    if any { Some(totals) } else { None }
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
