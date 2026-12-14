//! Windows Service Control Manager enumeration and control.

#![allow(unsafe_code)]
#![allow(unsafe_op_in_unsafe_fn)]

use windows::Win32::System::Services::{
    ChangeServiceConfigW, CloseServiceHandle, ControlService, ENUM_SERVICE_STATUS_PROCESSW, ENUM_SERVICE_TYPE, EnumServicesStatusExW,
    OpenSCManagerW, OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfig2W, QueryServiceConfigW, QueryServiceStatus,
    SC_ENUM_PROCESS_INFO, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_BOOT_START, SERVICE_CHANGE_CONFIG,
    SERVICE_CONFIG_DESCRIPTION, SERVICE_CONTINUE_PENDING, SERVICE_CONTROL_STOP, SERVICE_DEMAND_START, SERVICE_DESCRIPTIONW,
    SERVICE_DISABLED, SERVICE_ERROR, SERVICE_NO_CHANGE, SERVICE_PAUSE_PENDING, SERVICE_PAUSED, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_START_PENDING, SERVICE_START_TYPE, SERVICE_STATE_ALL, SERVICE_STATUS,
    SERVICE_STATUS_CURRENT_STATE, SERVICE_STOP, SERVICE_STOP_PENDING, SERVICE_STOPPED, SERVICE_SYSTEM_START, SERVICE_WIN32, StartServiceW,
};
use windows::core::PCWSTR;

use super::{ServiceActionOutcome, ServiceRow, ServiceStartType, ServiceStatus, map_scm_error_code, parse_service_description_config};

pub fn collect() -> Vec<ServiceRow> {
    // SAFETY: collect_inner only touches SCM handles it opens and closes itself.
    unsafe { collect_inner() }.unwrap_or_default()
}

/// SAFETY: Caller must ensure this runs on a thread that may call Win32 SCM APIs; all handles are closed before return.
unsafe fn collect_inner() -> Option<Vec<ServiceRow>> {
    let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE).ok()?;

    let mut bytes_needed = 0u32;
    let mut services_returned = 0u32;
    let mut resume = 0u32;
    // Size probe: first call fails with ERROR_MORE_DATA and fills bytes_needed.
    drop(EnumServicesStatusExW(
        scm,
        SC_ENUM_PROCESS_INFO,
        SERVICE_WIN32,
        SERVICE_STATE_ALL,
        None,
        &mut bytes_needed,
        &mut services_returned,
        Some(&mut resume as *mut u32),
        PCWSTR::null(),
    ));
    if bytes_needed == 0 {
        drop(CloseServiceHandle(scm));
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
        drop(CloseServiceHandle(scm));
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
        let pid = if st.dwProcessId == 0 { None } else { Some(st.dwProcessId) };
        let (start_type, description) = query_service_meta(scm, &name).unwrap_or((ServiceStartType::Unknown, String::new()));
        out.push(ServiceRow { name, display_name, status, start_type, pid, description });
    }

    drop(CloseServiceHandle(scm));
    out.sort_by_key(|a| a.display_name.to_ascii_lowercase());
    Some(out)
}

/// SAFETY: `scm` must be a valid open SCManager handle for the duration of this call.
unsafe fn query_service_meta(scm: windows::Win32::System::Services::SC_HANDLE, name: &str) -> Option<(ServiceStartType, String)> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let service = OpenServiceW(scm, PCWSTR(wide.as_ptr()), SERVICE_QUERY_CONFIG).ok()?;

    let start_type = query_start_type(service).unwrap_or(ServiceStartType::Unknown);
    let description = query_description(service);
    drop(CloseServiceHandle(service));
    Some((start_type, description))
}

/// SAFETY: `service` must be a valid open service handle with `SERVICE_QUERY_CONFIG`.
unsafe fn query_start_type(service: windows::Win32::System::Services::SC_HANDLE) -> Option<ServiceStartType> {
    let mut needed = 0u32;
    drop(QueryServiceConfigW(service, None, 0, &mut needed));
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    let ok = QueryServiceConfigW(service, Some(buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW), needed, &mut needed);
    if ok.is_err() {
        return None;
    }
    let cfg = &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW);
    Some(map_start_type(cfg.dwStartType))
}

/// SAFETY: `service` must be a valid open service handle with `SERVICE_QUERY_CONFIG`.
unsafe fn query_description(service: windows::Win32::System::Services::SC_HANDLE) -> String {
    let mut needed = 0u32;
    drop(QueryServiceConfig2W(service, SERVICE_CONFIG_DESCRIPTION, None, &mut needed));
    if needed == 0 {
        return String::new();
    }
    let mut buf = vec![0u8; needed as usize];
    if QueryServiceConfig2W(service, SERVICE_CONFIG_DESCRIPTION, Some(buf.as_mut_slice()), &mut needed).is_err() {
        return String::new();
    }
    let desc = &*(buf.as_ptr() as *const SERVICE_DESCRIPTIONW);
    if desc.lpDescription.is_null() {
        return String::new();
    }
    let base = buf.as_ptr() as usize;
    let ptr = desc.lpDescription.as_ptr() as usize;
    if ptr < base || ptr >= base + buf.len() {
        return String::new();
    }
    parse_service_description_config(&buf, ptr - base)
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

fn to_wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn start(name: &str) -> ServiceActionOutcome {
    // SAFETY: control_with opens and closes SCM handles; StartServiceW needs a valid service handle.
    unsafe {
        control_with(name, SERVICE_START | SERVICE_QUERY_STATUS, |svc| match StartServiceW(svc, None) {
            Ok(()) => ServiceActionOutcome::Ok,
            Err(e) => map_win_error(e),
        })
    }
}

pub fn stop(name: &str) -> ServiceActionOutcome {
    // SAFETY: control_with opens and closes SCM handles; ControlService needs a valid service handle.
    unsafe {
        control_with(name, SERVICE_STOP | SERVICE_QUERY_STATUS, |svc| {
            let mut status = SERVICE_STATUS::default();
            match ControlService(svc, SERVICE_CONTROL_STOP, &mut status) {
                Ok(()) => ServiceActionOutcome::Ok,
                Err(e) => map_win_error(e),
            }
        })
    }
}

/// Win32 `ERROR_SERVICE_NOT_ACTIVE` — stop on an already-stopped service.
const ERROR_SERVICE_NOT_ACTIVE: u32 = 1062;

/// Ask a running service to stop, then return. The start happens in [`continue_restart`].
///
/// An already-stopped service is started here. This function does not sleep.
pub fn restart(name: &str) -> ServiceActionOutcome {
    // SAFETY: control_with opens and closes SCM handles; Query/Control/Start need a valid service handle.
    unsafe {
        control_with(name, SERVICE_START | SERVICE_STOP | SERVICE_QUERY_STATUS, |svc| {
            let mut status = SERVICE_STATUS::default();
            let known = QueryServiceStatus(svc, &mut status).is_ok();
            if !known || status.dwCurrentState != SERVICE_STOPPED {
                match ControlService(svc, SERVICE_CONTROL_STOP, &mut status) {
                    Ok(()) => return ServiceActionOutcome::Pending,
                    Err(e) => {
                        let code = win32_code(e);
                        if code != ERROR_SERVICE_NOT_ACTIVE {
                            return map_scm_error_code(code);
                        }
                    }
                }
            }
            match StartServiceW(svc, None) {
                Ok(()) => ServiceActionOutcome::Ok,
                Err(e) => map_win_error(e),
            }
        })
    }
}

/// Start the service once it reports `SERVICE_STOPPED`. Still-stopping returns [`ServiceActionOutcome::Pending`].
///
/// One query and, when stopped, one start. No sleep.
pub fn continue_restart(name: &str) -> ServiceActionOutcome {
    // SAFETY: control_with opens and closes SCM handles; Query/Start need a valid service handle.
    unsafe {
        control_with(name, SERVICE_START | SERVICE_QUERY_STATUS, |svc| {
            let mut status = SERVICE_STATUS::default();
            if QueryServiceStatus(svc, &mut status).is_err() {
                return ServiceActionOutcome::Failed;
            }
            if status.dwCurrentState != SERVICE_STOPPED {
                return ServiceActionOutcome::Pending;
            }
            match StartServiceW(svc, None) {
                Ok(()) => ServiceActionOutcome::Ok,
                Err(e) => map_win_error(e),
            }
        })
    }
}

/// Sets Manual, Automatic, or Disabled. Boot and System are refused.
///
/// `set_service_enabled` in the parent module is the Automatic/Disabled wrapper.
pub fn set_start_type(name: &str, kind: ServiceStartType) -> ServiceActionOutcome {
    let start_type = match kind {
        ServiceStartType::Automatic => SERVICE_AUTO_START,
        ServiceStartType::Manual => SERVICE_DEMAND_START,
        ServiceStartType::Disabled => SERVICE_DISABLED,
        ServiceStartType::Boot | ServiceStartType::System | ServiceStartType::Unknown => return ServiceActionOutcome::Failed,
    };
    // SAFETY: control_with opens and closes SCM handles; ChangeServiceConfigW needs a valid service handle.
    unsafe {
        control_with(name, SERVICE_CHANGE_CONFIG | SERVICE_QUERY_CONFIG, |svc| {
            match ChangeServiceConfigW(
                svc,
                ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                start_type,
                SERVICE_ERROR(SERVICE_NO_CHANGE),
                PCWSTR::null(),
                PCWSTR::null(),
                None,
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
            ) {
                Ok(()) => ServiceActionOutcome::Ok,
                Err(e) => map_win_error(e),
            }
        })
    }
}

fn win32_code(err: windows::core::Error) -> u32 {
    let hr = err.code().0 as u32;
    // HRESULT_FROM_WIN32 packs facility 7 into the high word.
    if (hr & 0xFFFF_0000) == 0x8007_0000 { hr & 0xFFFF } else { hr }
}

fn map_win_error(err: windows::core::Error) -> ServiceActionOutcome {
    map_scm_error_code(win32_code(err))
}

/// SAFETY: Opens SCM with `access`, runs `f` on the service handle, then closes both handles.
unsafe fn control_with(
    name: &str,
    access: u32,
    f: impl FnOnce(windows::Win32::System::Services::SC_HANDLE) -> ServiceActionOutcome,
) -> ServiceActionOutcome {
    let scm = match OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) {
        Ok(h) => h,
        Err(e) => return map_win_error(e),
    };
    let wide = to_wide(name);
    let service = match OpenServiceW(scm, PCWSTR(wide.as_ptr()), access) {
        Ok(h) => h,
        Err(e) => {
            drop(CloseServiceHandle(scm));
            return map_win_error(e);
        }
    };
    let outcome = f(service);
    drop(CloseServiceHandle(service));
    drop(CloseServiceHandle(scm));
    outcome
}
