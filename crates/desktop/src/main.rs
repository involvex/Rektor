#![forbid(unsafe_code)]

fn main() {
    // on_key_capture hears chords before focused fields (Ctrl/Cmd+K, Escape clear, …).
    rune::App::new(rektor::desktop_spec()).on_key_capture(rektor::on_key_capture).run();
}
