//! Settings workspace: appearance, sample interval, pause, always-on-top, tray, taskbar monitor, session history, remappable shortcuts, and backend notes.

use rune::{El, ScrollSpec, Spring, col, row, text};
#[cfg(windows)]
use rune_kit::TextInput;
use rune_kit::{Button, ButtonVariant, Keybind, Kit, ScrollBar, ScrollBarStyle};
#[cfg(windows)]
use telemetry::FileLockLookup;

use crate::PageMenu;
use crate::State;
use crate::appearance::{AccentPreset, AppearanceMode, FontSize, MonoFont};
use crate::keymap::{HotkeyAction, visible_actions};
use crate::ui::fonts::{UiFonts, control_h};

const RADIUS: f32 = 6.0;
const CHIP_SPRING: Spring = Spring::new(0.16, 0.0);

fn settings_card(k: &Kit, fonts: &UiFonts, key: &str, title: &str, body: El) -> El {
    col()
        .key(key)
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .on_secondary_press(|s: &mut State, point, _tx| {
            s.open_page_menu(PageMenu::Settings, point);
        })
        .child(text(title).font(fonts.ui_semi).color(k.c.text_base))
        .child(body)
}

fn interval_chip(k: &Kit, fonts: &UiFonts, chip_h: f32, label: &str, key: &str, secs: f64, selected: bool) -> El {
    let bg = if selected { k.c.bg_accent } else { k.c.bg_deep };
    let fg = if selected { k.c.text_inverse } else { k.c.text_muted };
    row()
        .key(key)
        .h(chip_h)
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
        .child(text(label).font(fonts.label).color(fg))
}

fn choice_chip(
    k: &Kit,
    fonts: &UiFonts,
    chip_h: f32,
    label: &str,
    key: &str,
    selected: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let bg = if selected { k.c.bg_accent } else { k.c.bg_deep };
    let fg = if selected { k.c.text_inverse } else { k.c.text_muted };
    row()
        .key(key)
        .h(chip_h)
        .px(14.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(on_press)
        .role("radio")
        .checked(selected)
        .help(label)
        .child(text(label).font(fonts.label).color(fg))
}

fn accent_chip(k: &Kit, fonts: &UiFonts, chip_h: f32, accent: AccentPreset, selected: bool) -> El {
    // Ember keeps the shipping kit accent, which is not ember-scale step 9.
    let swatch = if accent == AccentPreset::Ember {
        rune_theme_opencode::kit(k.dark).c.bg_accent
    } else {
        rune_theme_opencode::scale(accent.scale_name(), k.dark, 9)
    };
    let bg = if selected { k.c.layer_01 } else { k.c.bg_deep };
    row()
        .key(format!("settings-accent-{}", accent.file_id()))
        .h(chip_h)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(move |s: &mut State| s.set_accent(accent))
        .role("radio")
        .checked(selected)
        .help(format!("Use the {} accent", accent.label()))
        .child(row().w(12.0).h(12.0).radius(6.0).fill(swatch))
        .child(text(accent.label()).font(fonts.label).color(if selected { k.c.text_base } else { k.c.text_muted }))
}

fn note(k: &Kit, fonts: &UiFonts, copy: &str) -> El {
    text(copy).font(fonts.ui).color(k.c.text_muted).w_full().min_w(0.0).max_lines(0)
}

fn toggle_row(label: El, control: El) -> El {
    row().w_full().min_w(0.0).gap(12.0).center_y().child(label.grow(1.0).min_w(0.0)).child(control)
}

fn settings_path_row(k: &Kit, fonts: &UiFonts, path: &str) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .min_w(0.0)
        .child(text("Settings file").font(fonts.ui).color(k.c.text_muted).w(120.0))
        .child(text(path).font(fonts.mono).color(k.c.text_base).grow(1.0).min_w(0.0).max_lines(1).truncate_fade())
}

fn info_row(k: &Kit, fonts: &UiFonts, label: &str, value: String) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(text(label).font(fonts.ui).color(k.c.text_muted).w(120.0))
        .child(text(value).font(fonts.mono).color(k.c.text_base))
}

fn shortcut_row(s: &State, k: &Kit, fonts: &UiFonts, row_h: f32, action: HotkeyAction, index: usize) -> El {
    let capturing = s.capturing_hotkey == Some(action);
    let caps = if capturing { vec!["Press a key".into()] } else { s.keymap.keycaps(action) };
    let bg = if capturing { k.c.layer_01 } else { k.c.bg_deep };
    row()
        .key(format!("settings-shortcut-{index}"))
        .w_full()
        .h(row_h)
        .px(8.0)
        .gap(12.0)
        .center_y()
        .radius(RADIUS)
        .fill(bg)
        .border(1.0, if capturing { k.c.bg_accent } else { k.c.border_muted })
        .on_press(move |s: &mut State| s.start_hotkey_capture(action))
        .role("button")
        .help(if capturing { "Press a new shortcut, or Escape to cancel" } else { "Click to change this shortcut" })
        .child(text(action.settings_label(cfg!(windows))).font(fonts.ui).color(k.c.text_muted).grow(1.0))
        .child(Keybind::new(&caps).build(k))
}

pub fn settings_workspace(s: &State, k: &Kit) -> El {
    let fonts = UiFonts::for_state(s);
    let chip_h = control_h(s.font_size, 28.0);
    let shortcut_h = control_h(s.font_size, 32.0);

    let appearance = row()
        .key("settings-appearance-modes")
        .role("radiogroup")
        .label("Appearance")
        .gap(8.0)
        .center_y()
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            AppearanceMode::Dark.label(),
            "settings-appearance-dark",
            s.appearance == AppearanceMode::Dark,
            |s: &mut State| s.set_appearance(AppearanceMode::Dark),
        ))
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            AppearanceMode::Light.label(),
            "settings-appearance-light",
            s.appearance == AppearanceMode::Light,
            |s: &mut State| s.set_appearance(AppearanceMode::Light),
        ))
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            AppearanceMode::System.label(),
            "settings-appearance-system",
            s.appearance == AppearanceMode::System,
            |s: &mut State| s.set_appearance(AppearanceMode::System),
        ));

    let mut accents = row().key("settings-accents").role("radiogroup").label("Accent").gap(8.0).center_y();
    for accent in AccentPreset::ALL {
        accents = accents.child(accent_chip(k, &fonts, chip_h, accent, s.accent == accent));
    }

    let font_size = row()
        .key("settings-font-sizes")
        .role("radiogroup")
        .label("Font size")
        .gap(8.0)
        .center_y()
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            FontSize::Compact.label(),
            "settings-font-size-compact",
            s.font_size == FontSize::Compact,
            |s: &mut State| s.set_font_size(FontSize::Compact),
        ))
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            FontSize::Default.label(),
            "settings-font-size-default",
            s.font_size == FontSize::Default,
            |s: &mut State| s.set_font_size(FontSize::Default),
        ))
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            FontSize::Large.label(),
            "settings-font-size-large",
            s.font_size == FontSize::Large,
            |s: &mut State| s.set_font_size(FontSize::Large),
        ));

    let mono = row()
        .key("settings-mono-fonts")
        .role("radiogroup")
        .label("Mono font")
        .gap(8.0)
        .center_y()
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            MonoFont::Bundled.label(),
            "settings-mono-bundled",
            s.mono_font == MonoFont::Bundled,
            |s: &mut State| s.set_mono_font(MonoFont::Bundled),
        ))
        .child(choice_chip(
            k,
            &fonts,
            chip_h,
            MonoFont::System.label(),
            "settings-mono-system",
            s.mono_font == MonoFont::System,
            |s: &mut State| s.set_mono_font(MonoFont::System),
        ));

    let appearance_body = col()
        .w_full()
        .gap(10.0)
        .child(note(k, &fonts, "Dark, Light, or follow the system appearance."))
        .child(appearance)
        .child(note(k, &fonts, "Accent colors buttons, selection, and focus rings. Chart colors stay semantic."))
        .child(accents)
        .child(note(k, &fonts, "Compact, Default, or Large scales app text and kit controls."))
        .child(font_size)
        .child(note(k, &fonts, "Mono text uses bundled IBM Plex Mono or the system monospace font."))
        .child(mono);

    let interval = row()
        .key("settings-intervals")
        .role("radiogroup")
        .label("Sample interval")
        .gap(8.0)
        .center_y()
        .child(interval_chip(k, &fonts, chip_h, "0.5s", "settings-interval-05", 0.5, (s.sample_secs - 0.5).abs() < 0.01))
        .child(interval_chip(k, &fonts, chip_h, "1.0s", "settings-interval-1", 1.0, (s.sample_secs - 1.0).abs() < 0.01))
        .child(interval_chip(k, &fonts, chip_h, "2.0s", "settings-interval-2", 2.0, (s.sample_secs - 2.0).abs() < 0.01));

    let pause = Button::new(if s.paused { "Resume Telemetry" } else { "Pause Telemetry" })
        .on_press(|s: &mut State| s.toggle_paused())
        .build(k)
        .key("settings-pause")
        .help(if s.paused { "Resume telemetry" } else { "Pause telemetry" })
        .help_keys(s.keymap.keycaps(HotkeyAction::Pause));

    let sampling_body = col()
        .w_full()
        .gap(10.0)
        .child(note(k, &fonts, "How often Rektor polls the telemetry source."))
        .child(interval)
        .child(toggle_row(note(k, &fonts, if s.paused { "Telemetry is paused." } else { "Telemetry is live." }), pause));

    let always_on_top = Button::new(if s.always_on_top { "Disable Always on Top" } else { "Enable Always on Top" })
        .on_press(|s: &mut State| s.toggle_always_on_top())
        .build(k)
        .key("settings-always-on-top")
        .role("switch")
        .checked(s.always_on_top)
        .help(if s.always_on_top { "Keep window in normal stacking order" } else { "Keep window above other windows" });

    let tray_icon = Button::new(if s.tray_icon { "Disable Tray Icon" } else { "Enable Tray Icon" })
        .on_press(|s: &mut State| s.toggle_tray_icon())
        .build(k)
        .key("settings-tray-icon")
        .role("switch")
        .checked(s.tray_icon)
        .help(if s.tray_icon { "Remove the tray icon and quit on close" } else { "Show a tray icon and hide on close" });

    let taskbar_monitor = Button::new(if s.taskbar_monitor { "Disable Taskbar Monitor" } else { "Enable Taskbar Monitor" })
        .on_press(|s: &mut State| s.toggle_taskbar_monitor())
        .build(k)
        .key("settings-taskbar-monitor")
        .role("switch")
        .checked(s.taskbar_monitor)
        .help(if s.taskbar_monitor {
            "Clear the taskbar Busy bar and badge"
        } else {
            "Show Busy after three samples at 80% host CPU and a badge for processes at 25% CPU"
        });

    let mut window_body = col()
        .w_full()
        .gap(10.0)
        .child(toggle_row(note(k, &fonts, "Keep this window above other windows."), always_on_top))
        .child(toggle_row(
            note(
                k,
                &fonts,
                "Tray icon is off by default. When on, closing the window hides it. Ctrl+Alt+R shows or hides Rektor from any app.",
            ),
            tray_icon,
        ))
        .child(toggle_row(
            note(
                k,
                &fonts,
                "Taskbar monitor is on by default. The taskbar button shows Busy after three samples at or above 80% host CPU, and a badge counts processes at or above 25% CPU. Pause clears both.",
            ),
            taskbar_monitor,
        ))
        .child(info_row(k, &fonts, "Show / hide", crate::SHOW_HIDE_LABEL.into()).key("settings-show-hide-chord"));
    if let Some(err) = &s.tray_error {
        window_body = window_body.child(text(err.clone()).font(fonts.ui).color(k.c.danger.fg).key("settings-tray-error"));
    }
    if let Some(err) = &s.shortcut_error {
        window_body = window_body.child(text(err.clone()).font(fonts.ui).color(k.c.danger.fg).key("settings-shortcut-error"));
    }

    let history_toggle = Button::new(if s.session_history { "Disable Session History" } else { "Enable Session History" })
        .on_press(|s: &mut State| s.toggle_session_history())
        .build(k)
        .key("settings-session-history")
        .role("switch")
        .checked(s.session_history)
        .help(if s.session_history { "Stop recording session history" } else { "Record a short host history" });

    let mut history_body = col().w_full().gap(10.0).child(toggle_row(
        note(
            k,
            &fonts,
            "Off by default. When on, Rektor keeps a short ring of host CPU, memory, disk, and network plus the top process names. Command lines, user names, and remote addresses are never written.",
        ),
        history_toggle,
    ));
    if s.session_history {
        let summary = match s.session_log.last() {
            Some(record) => format!("{} samples · last CPU {:.1}% · {}", s.session_log.len(), record.cpu, record.top_names.join(", ")),
            None => "No samples recorded yet.".into(),
        };
        history_body = history_body.child(text(summary).font(fonts.mono).color(k.c.text_base).key("settings-session-history-summary"));
        if let Some(path) = &s.history_path {
            history_body = history_body.child(settings_path_row(k, &fonts, &path.display().to_string()));
        }
    }

    let mut backend_body = col()
        .key("settings-provenance")
        .w_full()
        .gap(8.0)
        .child(info_row(k, &fonts, "Backend", s.source.backend_label().into()))
        .child(info_row(k, &fonts, "Sample interval", format!("{:.1}s", s.sample_secs)))
        .child(info_row(k, &fonts, "Paused", if s.paused { "Yes".into() } else { "No".into() }))
        .child(info_row(k, &fonts, "Always on top", if s.always_on_top { "Yes".into() } else { "No".into() }))
        .child(info_row(k, &fonts, "Tray icon", if s.tray_icon { "On".into() } else { "Off".into() }))
        .child(info_row(k, &fonts, "Taskbar monitor", if s.taskbar_monitor { "On".into() } else { "Off".into() }))
        .child(info_row(k, &fonts, "Session history", if s.session_history { "On".into() } else { "Off".into() }))
        .child(info_row(k, &fonts, "Appearance", s.appearance.label().into()))
        .child(info_row(k, &fonts, "Accent", s.accent.label().into()))
        .child(info_row(k, &fonts, "Font size", s.font_size.label().into()))
        .child(info_row(k, &fonts, "Mono font", s.mono_font.label().into()))
        .child(info_row(k, &fonts, "Process network", s.sample.process_network_provenance.as_str().into()))
        .child(info_row(k, &fonts, "Process GPU", s.sample.process_gpu_provenance.as_str().into()))
        .child(info_row(k, &fonts, "Process disk", s.sample.process_disk_provenance.as_str().into()));
    if let Some(reason) = s.source.fallback_reason() {
        backend_body = backend_body.child(info_row(k, &fonts, "Sampler", format!("Sample data — {reason}")).key("settings-fallback"));
    }
    if let Some(path) = &s.settings_path {
        backend_body = backend_body.child(settings_path_row(k, &fonts, &path.display().to_string()));
    }
    let backend_body = backend_body.child(note(
        k,
        &fonts,
        "Measured · Estats / PDH / WDI / sysinfo I/O · Estimated · share or PDH warm-up · Unavailable · no counter",
    ));

    let impact_body = col()
        .w_full()
        .gap(6.0)
        .child(note(k, &fonts, "High — more than 1s CPU or more than 3 MB disk at startup"))
        .child(note(k, &fonts, "Medium — 300 ms–1 s CPU or 300 KB–3 MB disk"))
        .child(note(k, &fonts, "Low — under 300 ms CPU and under 300 KB disk"))
        .child(
            text("When WDI StartupInfo is denied or missing, Startup Apps shows one unavailable banner and Impact, Provenance, and High impact as —. A readable file that does not match an entry still shows Unavailable on that row.")
                .font(fonts.ui)
                .color(k.c.text_muted)
                .w_full()
                .min_w(0.0)
                .max_lines(0),
        );

    let mut shortcuts_body = col().w_full().gap(8.0).child(note(
        k,
        &fonts,
        "Click a row, then press the new shortcut. Escape cancels. Escape itself stays reserved for clearing the filter and closing dialogs.",
    ));
    for (index, action) in visible_actions(cfg!(windows)).into_iter().enumerate() {
        shortcuts_body = shortcuts_body.child(shortcut_row(s, k, &fonts, shortcut_h, action, index));
    }
    shortcuts_body = shortcuts_body.child(
        row()
            .key("settings-shortcut-escape")
            .w_full()
            .gap(12.0)
            .center_y()
            .child(text("Clear filter / close dialog").font(fonts.ui).color(k.c.text_muted).grow(1.0))
            .child(Keybind::new(&["Esc"]).build(k)),
    );
    if s.capturing_hotkey.is_some() {
        shortcuts_body =
            shortcuts_body.child(text("Listening for a shortcut…").font(fonts.ui).color(k.c.text_accent).key("settings-hotkey-listen"));
    }
    if let Some(err) = &s.hotkey_error {
        shortcuts_body = shortcuts_body.child(text(err.clone()).font(fonts.ui).color(k.c.danger.fg).key("settings-hotkey-error"));
    }

    let reset = Button::new("Reset defaults")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.reset_defaults())
        .build(k)
        .key("settings-reset")
        .help("Restore sample interval, pause, always on top, tray, taskbar monitor, session history, appearance, and shortcuts");

    let reset_body = col()
        .w_full()
        .gap(10.0)
        .child(note(
            k,
            &fonts,
            "Restore the 1.0s interval, resume sampling, clear always on top, turn the tray off, turn the taskbar monitor on, turn session history off, restore Dark / Ember / Default / IBM Plex Mono, and put shortcuts back.",
        ))
        .child(reset);

    let cards = col()
        .w_full()
        .gap(12.0)
        .child(settings_card(k, &fonts, "settings-appearance", "Appearance", appearance_body))
        .child(settings_card(k, &fonts, "settings-sampling", "Sampling", sampling_body))
        .child(settings_card(k, &fonts, "settings-window", "Window", window_body))
        .child(settings_card(k, &fonts, "settings-history", "Session history", history_body));
    let cards = {
        #[cfg(windows)]
        {
            cards.child(settings_card(k, &fonts, "settings-file-locks", "Who has this file open", file_lock_card(s, k, &fonts)))
        }
        #[cfg(not(windows))]
        {
            cards
        }
    };
    let cards = cards
        .child(settings_card(k, &fonts, "settings-shortcuts", "Keyboard shortcuts", shortcuts_body))
        .child(settings_card(k, &fonts, "settings-reset-card", "Defaults", reset_body))
        .child(settings_card(k, &fonts, "settings-backend", "Telemetry", backend_body))
        .child(settings_card(k, &fonts, "settings-impact", "Startup impact bands", impact_body));

    // The cards are taller than the pane. The toolbar already titles the section.
    col().key("content").grow(1.0).h_full().min_h(0.0).padding(12.0).gap(12.0).min_w(0.0).fill(k.c.layer_01).child(
        col()
            .key("settings-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(cards)
            .scroll_bar_styled(ScrollBarStyle::from_kit(k).always_visible()),
    )
}

#[cfg(windows)]
fn file_lock_card(s: &State, k: &Kit, fonts: &UiFonts) -> El {
    let lookup = Button::new("Lookup")
        .on_press(|s: &mut State| s.lookup_file_locks())
        .build(k)
        .key("settings-file-lock-lookup")
        .help("List processes that have this path open");

    let mut body = col()
        .w_full()
        .gap(10.0)
        .child(note(k, fonts, "Type a path or drop a file. Restart Manager lists the locking processes. This lookup is read-only."))
        .child(
            TextInput::new(&s.file_lock_query)
                .placeholder(r"C:\path\to\file.txt")
                .label("File path")
                .width(Some(360.0))
                .height(control_h(s.font_size, 32.0).max(32.0))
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
            body.child(text("No processes have that file open.").font(fonts.ui).color(k.c.text_muted).key("settings-file-lock-empty"))
        }
        Some(FileLockLookup::Lockers(lockers)) => {
            for (index, locker) in lockers.iter().enumerate() {
                body = body.child(
                    row()
                        .key(format!("settings-file-lock-row-{index}"))
                        .w_full()
                        .h(28.0)
                        .px(4.0)
                        .center_y()
                        .on_press({
                            let pid = locker.pid;
                            move |s: &mut State| s.view_file_lock_process(pid)
                        })
                        .help(format!("View {} in Processes", locker.name))
                        .child(text(format!("{}  PID {}", locker.name, locker.pid)).font(fonts.mono).color(k.c.text_base)),
                );
            }
            body
        }
        Some(FileLockLookup::Failed(err)) => {
            body.child(text(err.clone()).font(fonts.ui).color(k.c.danger.fg).key("settings-file-lock-error"))
        }
        Some(FileLockLookup::Unsupported) => body.child(
            text("Who has this file open is available on Windows.")
                .font(fonts.ui)
                .color(k.c.text_muted)
                .key("settings-file-lock-unsupported"),
        ),
    }
}
