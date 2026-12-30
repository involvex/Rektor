#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    if let Some(code) = rektor::run_install_cli(std::env::args()) {
        std::process::exit(code);
    }
    // on_key_capture hears chords before focused fields (Ctrl/Cmd+K, Escape clear, …).
    // Ctrl+Alt+R is registered as a system-wide shortcut; failures stay in Settings because
    // the Windows binary has no console.
    let app = rune::App::new(rektor::desktop_spec())
        .on_key_capture(rektor::on_key_capture)
        .on_close_request(rektor::on_close_request)
        .global_shortcut_named(rektor::SHOW_HIDE_ACCELERATOR, rektor::SHOW_HIDE_ID, "Show or hide Rektor", rektor::on_global_show_hide);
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
