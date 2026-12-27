//! `ShellExecuteW` launch for Run new task.

#![allow(unsafe_code)]

use std::os::windows::ffi::OsStrExt;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

fn wide(value: &str) -> Vec<u16> {
    std::ffi::OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

fn quote_windows_arg(arg: &str) -> String {
    if arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

/// Launch `program` with `args`. Does not wait for the child.
pub fn shell_execute(program: &str, args: &[String]) -> std::io::Result<()> {
    let file = wide(program);
    let params =
        if args.is_empty() { Vec::new() } else { wide(&args.iter().map(|arg| quote_windows_arg(arg)).collect::<Vec<_>>().join(" ")) };
    let verb = wide("open");
    let params_ptr = if params.is_empty() { PCWSTR::null() } else { PCWSTR(params.as_ptr()) };
    // SAFETY: verb/file/params stay alive for the call. hwnd and directory are unused.
    let launched = unsafe { ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(file.as_ptr()), params_ptr, PCWSTR::null(), SW_SHOWNORMAL) };
    if launched.0 as isize > 32 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}
