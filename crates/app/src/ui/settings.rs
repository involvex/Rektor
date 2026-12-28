//! Settings workspace: sample interval, pause, always-on-top, session history, remappable shortcuts, and backend notes.

use rune::{El, ScrollSpec, Spring, TextStyle, col, row, text};
#[cfg(windows)]
use rune_kit::TextInput;
use rune_kit::{Button, ButtonVariant, Keybind, Kit};
#[cfg(windows)]
use telemetry::FileLockLookup;

use crate::State;
use crate::keymap::{HotkeyAction, visible_actions};

const RADIUS: f32 = 6.0;
const CHIP_SPRING: Spring = Spring::new(0.16, 0.0);

const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_UI: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
const FONT_UI_SEMI: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).mono().features("'tnum' 1");

fn settings_card(k: &Kit, key: &str, title: &str, body: El) -> El {
    col()
        .key(key)
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .child(text(title).font(FONT_UI_SEMI).color(k.c.text_base))
        .child(body)
}

fn interval_chip(k: &Kit, label: &str, key: &str, secs: f64, selected: bool) -> El {
    let bg = if selected { k.c.bg_accent } else { k.c.bg_deep };
    let fg = if selected { k.c.text_inverse } else { k.c.text_muted };
    row()
        .key(key)
        .h(28.0)
        .px(14.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(move |s: &mut State| s.set_sample_secs(secs))
        .role("radio")
        .checked(selected)
        .help(format!("Sample every {label}"))
        .child(text(label).font(FONT_LABEL).color(fg))
}

fn settings_path_row(k: &Kit, path: &str) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .min_w(0.0)
        .child(text("Settings file").font(FONT_UI).color(k.c.text_muted).w(120.0))
        .child(text(path).font(FONT_MONO).color(k.c.text_base).grow(1.0).min_w(0.0).max_lines(1).truncate_fade())
}

fn info_row(k: &Kit, label: &str, value: String) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(text(label).font(FONT_UI).color(k.c.text_muted).w(120.0))
        .child(text(value).font(FONT_MONO).color(k.c.text_base))
}

fn shortcut_row(s: &State, k: &Kit, action: HotkeyAction, index: usize) -> El {
    let capturing = s.capturing_hotkey == Some(action);
    let caps = if capturing { vec!["Press a key".into()] } else { s.keymap.keycaps(action) };
    let bg = if capturing { k.c.layer_01 } else { k.c.bg_deep };
    row()
        .key(format!("settings-shortcut-{index}"))
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(12.0)
        .center_y()
        .radius(RADIUS)
        .fill(bg)
        .border(1.0, if capturing { k.c.bg_accent } else { k.c.border_muted })
        .on_press(move |s: &mut State| s.start_hotkey_capture(action))
        .role("button")
        .help(if capturing { "Press a new shortcut, or Escape to cancel" } else { "Click to change this shortcut" })
        .child(text(action.settings_label(cfg!(windows))).font(FONT_UI).color(k.c.text_muted).grow(1.0))
        .child(Keybind::new(&caps).build(k))
}

pub fn settings_workspace(s: &State, k: &Kit) -> El {
    let interval = row()
        .key("settings-intervals")
        .role("radiogroup")
        .label("Sample interval")
        .gap(8.0)
        .center_y()
        .child(interval_chip(k, "0.5s", "settings-interval-05", 0.5, (s.sample_secs - 0.5).abs() < 0.01))
        .child(interval_chip(k, "1.0s", "settings-interval-1", 1.0, (s.sample_secs - 1.0).abs() < 0.01))
        .child(interval_chip(k, "2.0s", "settings-interval-2", 2.0, (s.sample_secs - 2.0).abs() < 0.01));

    let pause = Button::new(if s.paused { "Resume Telemetry" } else { "Pause Telemetry" })
        .on_press(|s: &mut State| s.toggle_paused())
        .build(k)
        .key("settings-pause")
        .help(if s.paused { "Resume telemetry" } else { "Pause telemetry" })
        .help_keys(s.keymap.keycaps(HotkeyAction::Pause));

    let sampling_body = col()
        .w_full()
        .gap(10.0)
        .child(text("How often Rektor polls the telemetry source.").font(FONT_UI).color(k.c.text_muted))
        .child(interval)
        .child(pause);

    let always_on_top = Button::new(if s.always_on_top { "Disable Always on Top" } else { "Enable Always on Top" })
        .on_press(|s: &mut State| s.toggle_always_on_top())
        .build(k)
        .key("settings-always-on-top")
        .role("switch")
        .checked(s.always_on_top)
        .help(if s.always_on_top { "Keep window in normal stacking order" } else { "Keep window above other windows" });

    let window_body = col()
        .w_full()
        .gap(10.0)
        .child(text("Keep this window above other windows.").font(FONT_UI).color(k.c.text_muted))
        .child(always_on_top);

    let history_toggle = Button::new(if s.session_history { "Disable Session History" } else { "Enable Session History" })
        .on_press(|s: &mut State| s.toggle_session_history())
        .build(k)
        .key("settings-session-history")
        .role("switch")
        .checked(s.session_history)
        .help(if s.session_history { "Stop recording session history" } else { "Record a short host history" });

    let mut history_body = col()
        .w_full()
        .gap(10.0)
        .child(
            text("Off by default. When on, Rektor keeps a short ring of host CPU, memory, disk, and network plus the top process names. Command lines, user names, and remote addresses are never written.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(history_toggle);
    if s.session_history {
        let summary = match s.session_log.last() {
            Some(record) => format!("{} samples · last CPU {:.1}% · {}", s.session_log.len(), record.cpu, record.top_names.join(", ")),
            None => "No samples recorded yet.".into(),
        };
        history_body = history_body.child(text(summary).font(FONT_MONO).color(k.c.text_base).key("settings-session-history-summary"));
        if let Some(path) = &s.history_path {
            history_body = history_body.child(settings_path_row(k, &path.display().to_string()));
        }
    }

    let mut backend_body = col()
        .key("settings-provenance")
        .w_full()
        .gap(8.0)
        .child(info_row(k, "Backend", s.source.backend_label().into()))
        .child(info_row(k, "Sample interval", format!("{:.1}s", s.sample_secs)))
        .child(info_row(k, "Paused", if s.paused { "Yes".into() } else { "No".into() }))
        .child(info_row(k, "Always on top", if s.always_on_top { "Yes".into() } else { "No".into() }))
        .child(info_row(k, "Session history", if s.session_history { "On".into() } else { "Off".into() }))
        .child(info_row(k, "Process network", s.sample.process_network_provenance.as_str().into()))
        .child(info_row(k, "Process GPU", s.sample.process_gpu_provenance.as_str().into()))
        .child(info_row(k, "Process disk", s.sample.process_disk_provenance.as_str().into()));
    if let Some(reason) = s.source.fallback_reason() {
        backend_body = backend_body.child(info_row(k, "Sampler", format!("Sample data — {reason}")).key("settings-fallback"));
    }
    if let Some(path) = &s.settings_path {
        backend_body = backend_body.child(settings_path_row(k, &path.display().to_string()));
    }
    let backend_body = backend_body.child(
        text("Measured · Estats / PDH / WDI / sysinfo I/O · Estimated · share or PDH warm-up · Unavailable · no counter")
            .font(FONT_UI)
            .color(k.c.text_muted),
    );

    let impact_body = col()
        .w_full()
        .gap(6.0)
        .child(text("High — more than 1s CPU or more than 3 MB disk at startup").font(FONT_UI).color(k.c.text_muted))
        .child(text("Medium — 300 ms–1 s CPU or 300 KB–3 MB disk").font(FONT_UI).color(k.c.text_muted))
        .child(text("Low — under 300 ms CPU and under 300 KB disk").font(FONT_UI).color(k.c.text_muted))
        .child(
            text("Not measured (—) / Unavailable when StartupInfo is unread or the entry has not run yet.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        );

    let mut shortcuts_body = col().w_full().gap(8.0).child(
        text("Click a row, then press the new shortcut. Escape cancels. Escape itself stays reserved for clearing the filter and closing dialogs.")
            .font(FONT_UI)
            .color(k.c.text_muted),
    );
    for (index, action) in visible_actions(cfg!(windows)).into_iter().enumerate() {
        shortcuts_body = shortcuts_body.child(shortcut_row(s, k, action, index));
    }
    shortcuts_body = shortcuts_body.child(
        row()
            .key("settings-shortcut-escape")
            .w_full()
            .gap(12.0)
            .center_y()
            .child(text("Clear filter / close dialog").font(FONT_UI).color(k.c.text_muted).grow(1.0))
            .child(Keybind::new(&["Esc"]).build(k)),
    );
    if s.capturing_hotkey.is_some() {
        shortcuts_body =
            shortcuts_body.child(text("Listening for a shortcut…").font(FONT_UI).color(k.c.text_accent).key("settings-hotkey-listen"));
    }
    if let Some(err) = &s.hotkey_error {
        shortcuts_body = shortcuts_body.child(text(err.clone()).font(FONT_UI).color(k.c.danger.fg).key("settings-hotkey-error"));
    }

    let reset = Button::new("Reset defaults")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.reset_defaults())
        .build(k)
        .key("settings-reset")
        .help("Restore sample interval, pause, always on top, session history, and shortcuts");

    let reset_body = col()
        .w_full()
        .gap(10.0)
        .child(
            text("Restore the 1.0s interval, resume sampling, clear always on top, turn session history off, and put shortcuts back.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(reset);

    let cards = col()
        .w_full()
        .gap(12.0)
        .child(settings_card(k, "settings-sampling", "Sampling", sampling_body))
        .child(settings_card(k, "settings-window", "Window", window_body))
        .child(settings_card(k, "settings-history", "Session history", history_body));
    let cards = {
        #[cfg(windows)]
        {
            cards.child(settings_card(k, "settings-file-locks", "Who has this file open", file_lock_card(s, k)))
        }
        #[cfg(not(windows))]
        {
            cards
        }
    };
    let cards = cards
        .child(settings_card(k, "settings-shortcuts", "Keyboard shortcuts", shortcuts_body))
        .child(settings_card(k, "settings-reset-card", "Defaults", reset_body))
        .child(settings_card(k, "settings-backend", "Telemetry", backend_body))
        .child(settings_card(k, "settings-impact", "Startup impact bands", impact_body));

    // The cards are taller than the pane. Scroll the stack; keep the title fixed.
    col()
        .key("content")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .padding(16.0)
        .gap(12.0)
        .min_w(0.0)
        .fill(k.c.layer_01)
        .child(text("Settings").font(FONT_UI_SEMI).color(k.c.text_base))
        .child(col().key("settings-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(cards))
}

#[cfg(windows)]
fn file_lock_card(s: &State, k: &Kit) -> El {
    let lookup = Button::new("Lookup")
        .on_press(|s: &mut State| s.lookup_file_locks())
        .build(k)
        .key("settings-file-lock-lookup")
        .help("List processes that have this path open");

    let mut body = col()
        .w_full()
        .gap(10.0)
        .child(
            text("Type a path or drop a file. Restart Manager lists the locking processes. This lookup is read-only.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            TextInput::new(&s.file_lock_query)
                .placeholder(r"C:\path\to\file.txt")
                .label("File path")
                .width(Some(360.0))
                .height(32.0)
                .on_edit(|s: &mut State| &mut s.file_lock_query)
                .build(k)
                .key("settings-file-lock-path"),
        )
        .child(lookup)
        .on_drop_files(|s: &mut State, files, _| {
            if let Some(path) = files.first() {
                s.accept_dropped_lock_path(path);
            }
        });

    match &s.file_lock_result {
        None => body,
        Some(FileLockLookup::Lockers(lockers)) if lockers.is_empty() => {
            body.child(text("No processes have that file open.").font(FONT_UI).color(k.c.text_muted).key("settings-file-lock-empty"))
        }
        Some(FileLockLookup::Lockers(lockers)) => {
            for (index, locker) in lockers.iter().enumerate() {
                body = body.child(
                    text(format!("{}  PID {}", locker.name, locker.pid))
                        .font(FONT_MONO)
                        .color(k.c.text_base)
                        .key(format!("settings-file-lock-row-{index}")),
                );
            }
            body
        }
        Some(FileLockLookup::Failed(err)) => {
            body.child(text(err.clone()).font(FONT_UI).color(k.c.danger.fg).key("settings-file-lock-error"))
        }
        Some(FileLockLookup::Unsupported) => body.child(
            text("Who has this file open is available on Windows.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-file-lock-unsupported"),
        ),
    }
}
