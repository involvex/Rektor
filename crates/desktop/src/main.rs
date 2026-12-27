#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    if let Some(code) = rektor::run_install_cli(std::env::args()) {
        std::process::exit(code);
    }
    // on_key_capture hears chords before focused fields (Ctrl/Cmd+K, Escape clear, …).
    let app = rune::App::new(rektor::desktop_spec()).on_key_capture(rektor::on_key_capture);
    let handle = app.handle();
    app.on_window(move |window| {
        let window = window.clone();
        handle.update(move |s, _| s.attach_window(window));
    })
    .run();
}
