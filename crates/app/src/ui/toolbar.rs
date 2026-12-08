//! Shell toolbars: Processes filters plus shared sampling controls.

use rune::{El, Spring, TextStyle, el, row, spacer, text};
use rune_kit::{Button, ButtonVariant, Kit, TextInput};
use telemetry::{ClassFilter, ProcessClass};

use crate::State;

const TOOLBAR_H: f32 = 50.0;
const CHIP_SPRING: Spring = Spring::new(0.16, 0.0);

const FONT_LABEL: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).tracking(0.2);
const FONT_UI_SEMI: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);

pub fn filter_chip(k: &Kit, label: &str, key: &str, selected: bool, filter: ClassFilter) -> El {
    let bg = if selected {
        k.c.bg_accent
    } else {
        k.c.bg_deep
    };
    let fg = if selected {
        k.c.text_inverse
    } else {
        k.c.text_muted
    };
    row()
        .key(key)
        .h(26.0)
        .px(12.0)
        .center_y()
        .radius(9999.0)
        .fill(bg)
        .border(1.0, if selected { k.c.bg_accent } else { k.c.border_muted })
        .motion(CHIP_SPRING)
        .on_press(move |s: &mut State| s.class_filter = filter)
        .child(text(label).font(FONT_LABEL).color(fg))
}

fn live_badge(s: &State, k: &Kit) -> El {
    let badge_label = if s.paused {
        "Paused"
    } else {
        "Live · 1.0s"
    };
    row()
        .key("live-badge")
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(9999.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(
            el()
                .size(6.0, 6.0)
                .radius(3.0)
                .fill(if s.paused {
                    k.c.text_muted
                } else {
                    rune_theme_opencode::scale("mint", true, 8)
                }),
        )
        .child(text(badge_label).font(FONT_LABEL).color(k.c.text_muted))
}

fn pause_button(s: &State, k: &Kit) -> El {
    Button::new(if s.paused { "Resume" } else { "Pause Telemetry" })
        .on_press(|s: &mut State| s.paused = !s.paused)
        .build(k)
        .key("pause")
}

pub fn processes_toolbar(s: &State, k: &Kit) -> El {
    let search = TextInput::new(&s.query)
        .placeholder("Filter by name, PID, or cmd")
        .label("Search processes")
        .leading_icon(k.glyph.search)
        .width(Some(280.0))
        .height(32.0)
        .on_edit(|s: &mut State| &mut s.query)
        .build(k)
        .key("search");

    let chips = row()
        .key("filter-chips")
        .gap(6.0)
        .center_y()
        .child(filter_chip(
            k,
            "All",
            "chip-all",
            s.class_filter == ClassFilter::All,
            ClassFilter::All,
        ))
        .child(filter_chip(
            k,
            "Apps",
            "chip-apps",
            s.class_filter == ClassFilter::Only(ProcessClass::App),
            ClassFilter::Only(ProcessClass::App),
        ))
        .child(filter_chip(
            k,
            "Background",
            "chip-background",
            s.class_filter == ClassFilter::Only(ProcessClass::Background),
            ClassFilter::Only(ProcessClass::Background),
        ))
        .child(filter_chip(
            k,
            "System",
            "chip-system",
            s.class_filter == ClassFilter::Only(ProcessClass::System),
            ClassFilter::Only(ProcessClass::System),
        ));

    let inspector_toggle = Button::new(if s.inspector_open {
        "Hide Inspector"
    } else {
        "Show Inspector"
    })
    .variant(ButtonVariant::Ghost)
    .on_press(|s: &mut State| s.inspector_open = !s.inspector_open)
    .build(k)
    .key("toggle-inspector");

    let end = Button::new("End Task")
        .variant(ButtonVariant::Danger)
        .disabled(s.selected_pid.is_none())
        .on_press(|s: &mut State| s.end_selected_task())
        .build(k)
        .key("end-task");

    row()
        .key("toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(search)
        .child(chips)
        .child(spacer())
        .child(live_badge(s, k))
        .child(pause_button(s, k))
        .child(inspector_toggle)
        .child(end)
}

/// Shared sampling toolbar for Performance / Network (and later sections).
pub fn section_toolbar(s: &State, k: &Kit, title: &str) -> El {
    row()
        .key("toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(text(title).font(FONT_UI_SEMI).color(k.c.text_base))
        .child(spacer())
        .child(live_badge(s, k))
        .child(pause_button(s, k))
}
