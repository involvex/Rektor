//! HKLM IFEO read/write for Task Manager replace and restore.

#![allow(unsafe_code)]

use std::io;

use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};

use super::{IFEO_TASKMGR_KEY, IFEO_TASKMGR_WOW_KEY, IfeoStore};
use crate::services::{ERROR_ACCESS_DENIED, ERROR_PRIVILEGE_NOT_HELD, ServiceActionOutcome};

const DEBUGGER: &str = "Debugger";

pub struct RegistryStore;

impl IfeoStore for RegistryStore {
    fn read_debugger(&self, wow: bool) -> Result<Option<String>, ServiceActionOutcome> {
        read_debugger(key_for(wow)).map_err(|err| map_reg_error(&err))
    }

    fn write_debugger(&mut self, wow: bool, debugger: &str) -> Result<(), ServiceActionOutcome> {
        match write_debugger(key_for(wow), debugger) {
            ServiceActionOutcome::Ok => Ok(()),
            other => Err(other),
        }
    }

    fn clear_debugger(&mut self, wow: bool) -> Result<(), ServiceActionOutcome> {
        match delete_debugger(key_for(wow)) {
            ServiceActionOutcome::Ok => Ok(()),
            other => Err(other),
        }
    }
}

fn key_for(wow: bool) -> &'static str {
    if wow { IFEO_TASKMGR_WOW_KEY } else { IFEO_TASKMGR_KEY }
}

pub fn relaunch_elevated(replace: bool) -> i32 {
    if is_elevated() {
        return 1;
    }
    shell_runas(replace).unwrap_or(1)
}

pub fn wow64_ifeo() -> bool {
    cfg!(target_pointer_width = "64") && std::env::var_os("ProgramFiles(x86)").is_some()
}

fn write_debugger(subkey: &str, debugger: &str) -> ServiceActionOutcome {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = match hklm.create_subkey(subkey) {
        Ok((key, _)) => key,
        Err(err) => return map_reg_error(&err),
    };
    match key.set_value(DEBUGGER, &debugger) {
        Ok(()) => ServiceActionOutcome::Ok,
        Err(err) => map_reg_error(&err),
    }
}

fn read_debugger(subkey: &str) -> io::Result<Option<String>> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = match hklm.open_subkey_with_flags(subkey, KEY_READ) {
        Ok(key) => key,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    match key.get_value::<String, _>(DEBUGGER) {
        Ok(value) => Ok(Some(value)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn delete_debugger(subkey: &str) -> ServiceActionOutcome {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = match hklm.open_subkey_with_flags(subkey, KEY_READ | KEY_WRITE) {
        Ok(key) => key,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return ServiceActionOutcome::Ok,
        Err(err) => return map_reg_error(&err),
    };
    match key.delete_value(DEBUGGER) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return map_reg_error(&err),
    }
    let leftover_values = key.enum_values().count();
    let leftover_keys = key.enum_keys().count();
    drop(key);
    if leftover_values == 0 && leftover_keys == 0 {
        match hklm.delete_subkey(subkey) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return map_reg_error(&err),
        }
    }
    ServiceActionOutcome::Ok
}

fn map_reg_error(err: &io::Error) -> ServiceActionOutcome {
    match err.raw_os_error().map(|code| code as u32) {
        Some(ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD) => ServiceActionOutcome::ElevationRequired,
        _ if err.kind() == io::ErrorKind::PermissionDenied => ServiceActionOutcome::ElevationRequired,
        _ => ServiceActionOutcome::Failed,
    }
}

fn is_elevated() -> bool {
    use windows::Win32::UI::Shell::IsUserAnAdmin;
    // SAFETY: IsUserAnAdmin takes no pointers and only reads the current process token.
    unsafe { IsUserAnAdmin().as_bool() }
}

fn shell_runas(replace: bool) -> io::Result<i32> {
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::PCWSTR;

    let exe = std::env::current_exe()?;
    let flag = if replace { "--replace-task-manager" } else { "--restore-task-manager" };
    let exe_wide: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let params: Vec<u16> = flag.encode_utf16().chain(std::iter::once(0)).collect();

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(exe_wide.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    // SAFETY: verb/file/params stay alive for the call; SEE_MASK_NOCLOSEPROCESS fills hProcess.
    let launched = unsafe { ShellExecuteExW(&mut info) };
    if launched.is_err() || info.hProcess.is_invalid() {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: hProcess is owned by this call until CloseHandle.
    let wait = unsafe { WaitForSingleObject(info.hProcess, INFINITE) };
    let mut code = 1u32;
    if wait == WAIT_OBJECT_0 {
        // SAFETY: process has exited; exit code is written to `code`.
        if unsafe { GetExitCodeProcess(info.hProcess, &mut code) }.is_err() {
            code = 1;
        }
    }
    // SAFETY: matching CloseHandle for the handle ShellExecuteExW returned.
    if unsafe { CloseHandle(info.hProcess) }.is_err() {
        return Ok(code as i32);
    }
    Ok(code as i32)
}
