//! Windows Service Control Manager enumeration.

#![allow(unsafe_code)]
#![allow(unsafe_op_in_unsafe_fn)]

use windows::Win32::System::Services::{
    ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
    QUERY_SERVICE_CONFIGW, QueryServiceConfigW, SC_ENUM_PROCESS_INFO, SC_MANAGER_CONNECT,
    SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_BOOT_START, SERVICE_CONTINUE_PENDING,
    SERVICE_DEMAND_START, SERVICE_DISABLED, SERVICE_PAUSED, SERVICE_PAUSE_PENDING,
    SERVICE_QUERY_CONFIG, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATE_ALL,
    SERVICE_STATUS_CURRENT_STATE, SERVICE_START_TYPE, SERVICE_STOPPED, SERVICE_STOP_PENDING,
    SERVICE_SYSTEM_START, SERVICE_WIN32, CloseServiceHandle,
};
use windows::core::PCWSTR;

use super::{ServiceRow, ServiceStartType, ServiceStatus};

pub fn collect() -> Vec<ServiceRow> {
    unsafe { collect_inner() }.unwrap_or_default()
}

unsafe fn collect_inner() -> Option<Vec<ServiceRow>> {
    let scm =
        OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)
            .ok()?;

    let mut bytes_needed = 0u32;
    let mut services_returned = 0u32;
    let mut resume = 0u32;
    let _ = EnumServicesStatusExW(
        scm,
        SC_ENUM_PROCESS_INFO,
        SERVICE_WIN32,
        SERVICE_STATE_ALL,
        None,
        &mut bytes_needed,
        &mut services_returned,
        Some(&mut resume as *mut u32),
        PCWSTR::null(),
    );
    if bytes_needed == 0 {
        let _ = CloseServiceHandle(scm);
        return Some(Vec::new());
    }

    let mut buf = vec![0u8; bytes_needed as usize];
    resume = 0;
    if EnumServicesStatusExW(
        scm,
        SC_ENUM_PROCESS_INFO,
        SERVICE_WIN32,
        SERVICE_STATE_ALL,
        Some(buf.as_mut_slice()),
        &mut bytes_needed,
        &mut services_returned,
        Some(&mut resume as *mut u32),
        PCWSTR::null(),
    )
    .is_err()
    {
        let _ = CloseServiceHandle(scm);
        return None;
    }

    let mut out = Vec::with_capacity(services_returned as usize);
    let base = buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW;
    for i in 0..services_returned as usize {
        let entry = &*base.add(i);
        let name = entry.lpServiceName.to_string().unwrap_or_default();
        let display_name = entry.lpDisplayName.to_string().unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let st = entry.ServiceStatusProcess;
        let status = map_status(st.dwCurrentState);
        let pid = if st.dwProcessId == 0 {
            None
        } else {
            Some(st.dwProcessId)
        };
        let start_type = query_start_type(scm, &name).unwrap_or(ServiceStartType::Unknown);
        out.push(ServiceRow {
            name,
            display_name,
            status,
            start_type,
            pid,
            description: String::new(),
        });
    }

    let _ = CloseServiceHandle(scm);
    out.sort_by(|a, b| {
        a.display_name
            .to_ascii_lowercase()
            .cmp(&b.display_name.to_ascii_lowercase())
    });
    Some(out)
}

unsafe fn query_start_type(
    scm: windows::Win32::System::Services::SC_HANDLE,
    name: &str,
) -> Option<ServiceStartType> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let service = OpenServiceW(scm, PCWSTR(wide.as_ptr()), SERVICE_QUERY_CONFIG).ok()?;

    let mut needed = 0u32;
    let _ = QueryServiceConfigW(service, None, 0, &mut needed);
    if needed == 0 {
        let _ = CloseServiceHandle(service);
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    let ok = QueryServiceConfigW(
        service,
        Some(buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
        needed,
        &mut needed,
    );
    let _ = CloseServiceHandle(service);
    if ok.is_err() {
        return None;
    }
    let cfg = &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW);
    Some(map_start_type(cfg.dwStartType))
}

fn map_status(state: SERVICE_STATUS_CURRENT_STATE) -> ServiceStatus {
    match state {
        SERVICE_RUNNING => ServiceStatus::Running,
        SERVICE_STOPPED => ServiceStatus::Stopped,
        SERVICE_START_PENDING => ServiceStatus::StartPending,
        SERVICE_STOP_PENDING => ServiceStatus::StopPending,
        SERVICE_PAUSED => ServiceStatus::Paused,
        SERVICE_CONTINUE_PENDING => ServiceStatus::ContinuePending,
        SERVICE_PAUSE_PENDING => ServiceStatus::PausePending,
        _ => ServiceStatus::Unknown,
    }
}

fn map_start_type(start: SERVICE_START_TYPE) -> ServiceStartType {
    match start {
        SERVICE_AUTO_START => ServiceStartType::Automatic,
        SERVICE_DEMAND_START => ServiceStartType::Manual,
        SERVICE_DISABLED => ServiceStartType::Disabled,
        SERVICE_BOOT_START => ServiceStartType::Boot,
        SERVICE_SYSTEM_START => ServiceStartType::System,
        _ => ServiceStartType::Unknown,
    }
}
