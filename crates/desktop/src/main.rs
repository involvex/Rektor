#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

/// FNV-1a 64-bit. Stable across processes, unlike `DefaultHasher`.
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Per-executable single-instance id so an installed build and a `rune dev` build can run side by side.
fn instance_id() -> String {
    let path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("rektor"));
    format!("rektor-{:016x}", fnv1a64(path.to_string_lossy().as_bytes()))
}

fn main() {
    if let Some(code) = rektor::run_install_cli(std::env::args()) {
        std::process::exit(code);
    }
    if !rune::single_instance(&instance_id()) {
        return;
    }
    // Windows shows this on the taskbar, title bar, and Alt+Tab. The PE icon
    // resource covers Explorer before the process starts; the PNG covers `rune dev`
    // and any launch whose resource failed to embed. Failures stay silent: the
    // Windows binary has no console.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    drop(rune::set_app_icon(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/rektor.png"))));
    // on_key_capture hears chords before focused fields (Ctrl/Cmd+K, Escape clear, …).
    // Ctrl+Alt+R is registered as a system-wide shortcut; failures stay in Settings because
    // the Windows binary has no console.
    // Hide the native Windows caption. With "show accent color on title bars" enabled,
    // DWM otherwise paints that caption in the system accent (this host's is #00FF41)
    // on top of the view's own title strip. The view already draws WindowTitlebar.
    let mut app = rune::App::new(rektor::desktop_spec())
        .titlebar(rune::Titlebar::new(28.0))
        .on_key_capture(rektor::on_key_capture)
        .on_close_request(rektor::on_close_request)
        .global_shortcut_named(rektor::SHOW_HIDE_ACCELERATOR, rektor::SHOW_HIDE_ID, "Show or hide Rektor", rektor::on_global_show_hide)
        .on_placement(rektor::on_window_placement)
        .on_reopen(rektor::on_reopen);
    if let Some(placement) = rektor::saved_window_placement() {
        app = app.window_placement(placement);
    }
    let handle = app.handle();
    app.on_window(move |window| {
        let window = window.clone();
        let shell = handle.clone();
        handle.update(move |s, _| {
            s.attach_window(window);
            s.attach_shell(shell.clone());
            s.note_shortcut_errors(&shell.take_shortcut_errors());
        });
    })
    .run();
}
