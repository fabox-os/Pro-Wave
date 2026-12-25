//! The control bar as a user drives it: every button, the LCD's display modes and values, the
//! synchronization menu, the master volume, and what a narrow window moves out of sight.

mod support;

use gpui::{px, size, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use prowave_document::i18n::tr;
use prowave_document::model::TrackKind;
use prowave_engine::SmpteRate;
use prowave_studio::control_bar::{editors_on, mixer_on, smart_controls_on, LcdMode};
use prowave_studio::file_browser::Tab;
use prowave_studio::session::Session;
use prowave_studio::sync_menu;
use prowave_ui_kit::Theme;
use support::*;

/// Every button of the bar.
const BUTTONS: [&str; 24] = [
    "view-library",
    "view-inspector",
    "view-help",
    "view-toolbar",
    "pane-smart",
    "pane-mixer",
    "pane-editors",
    "rewind",
    "forward",
    "to-start",
    "stop",
    "play",
    "record",
    "capture",
    "cycle",
    "low-latency",
    "tuner",
    "solo",
    "count-in",
    "metronome",
    "lists",
    "note-pad",
    "loops",
    "browsers",
];

fn resize(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.simulate_resize(size(px(width), px(height)));
    cx.run_until_parked();
}

/// Clicks `button` twice and checks that what `lit` reads follows each time.
fn toggles(
    shell: &gpui::Entity<prowave_app::shell::Shell>,
    cx: &mut VisualTestContext,
    button: &str,
    lit: impl Fn(&Session) -> bool + Copy,
) {
    let before = read(shell, cx, lit);
    click(cx, button);
    assert_eq!(read(shell, cx, lit), !before, "{button}");
    click(cx, button);
    assert_eq!(read(shell, cx, lit), before, "{button} again");
}

#[gpui::test]
fn a_wide_window_shows_every_control_side_by_side(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    resize(cx, 1920.0, 1080.0);
    let mut right = px(0.0);
    for button in BUTTONS {
        let at = bounds(cx, button);
        assert!(at.left() >= right, "{button} overlaps the one before it");
        right = at.right();
    }
    assert!(right <= px(1920.0));
    assert!(!drawn(cx, "bar-overflow"));
    for part in [
        "master-volume",
        "lcd-smpte",
        "lcd-position",
        "lcd-locators",
        "lcd-tempo",
        "lcd-signature",
        "lcd-midi",
        "lcd-cpu",
        "lcd-hd",
        "lcd-mode",
    ] {
        assert!(drawn(cx, part), "{part}");
    }
    // The display stands in the middle of the window.
    let lcd = bounds(cx, "lcd");
    assert!((lcd.center().x - px(960.0)).abs() < px(40.0), "{lcd:?}");
}

#[gpui::test]
fn the_smallest_window_keeps_the_bar_inside_and_lists_the_rest(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    resize(cx, 1024.0, 700.0);
    let hidden: Vec<&str> = BUTTONS
        .into_iter()
        .filter(|button| !drawn(cx, button))
        .collect();
    assert_eq!(hidden, ["to-start", "capture", "tuner", "solo"]);
    assert!(!drawn(cx, "master-volume"));
    let bar = bounds(cx, "control-bar");
    let mut right = px(0.0);
    for button in BUTTONS.into_iter().filter(|b| !hidden.contains(b)) {
        let at = bounds(cx, button);
        assert!(at.left() >= right && at.right() <= bar.right(), "{button}");
        right = at.right();
    }
    assert!(bounds(cx, "bar-overflow").right() <= bar.right());
    for button in ["play", "record", "cycle", "lcd-tempo", "lcd-mode"] {
        assert!(drawn(cx, button), "{button}");
    }

    // What has no room is in the menu and does the same from there.
    change(&shell, cx, |s| s.project.position_beats = 9.0);
    click(cx, "bar-overflow");
    choose(cx, &[tr("Go to Beginning")]);
    assert_eq!(read(&shell, cx, |s| s.project.position_beats), 0.0);
    click(cx, "bar-overflow");
    choose(cx, &[tr("Solo")]);
    assert!(status(&shell, cx).contains("Solo"));
}

#[gpui::test]
fn the_view_and_pane_buttons_open_and_close_their_panes(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    resize(cx, 1920.0, 1080.0);
    toggles(&shell, cx, "view-inspector", |s| s.ui.show_inspector);
    toggles(&shell, cx, "view-help", |s| s.ui.show_quick_help);
    toggles(&shell, cx, "view-toolbar", |s| s.ui.show_toolbar);
    toggles(&shell, cx, "pane-smart", |s| smart_controls_on(&s.ui));
    toggles(&shell, cx, "pane-mixer", |s| mixer_on(&s.ui));
    toggles(&shell, cx, "pane-editors", |s| editors_on(&s.ui));
    toggles(&shell, cx, "lists", |s| s.ui.show_lists);
    toggles(&shell, cx, "note-pad", |s| s.ui.show_notes);
    toggles(&shell, cx, "view-library", |s| s.ui.show_library);
    toggles(&shell, cx, "loops", |s| {
        s.ui.browser.open == Some(Tab::Loops)
    });
    toggles(&shell, cx, "browsers", |s| {
        s.ui.browser.open == Some(Tab::Files)
    });
}

#[gpui::test]
fn the_transport_and_the_modes_do_what_they_say(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    resize(cx, 1920.0, 1080.0);
    let position = |s: &Session| s.project.position_beats;
    click(cx, "forward");
    click(cx, "forward");
    assert_eq!(read(&shell, cx, position), 8.0);
    click(cx, "rewind");
    assert_eq!(read(&shell, cx, position), 4.0);
    click(cx, "to-start");
    assert_eq!(read(&shell, cx, position), 0.0);

    click(cx, "play");
    assert!(read(&shell, cx, |s| s.project.playing));
    pass(cx, 500);
    assert!(read(&shell, cx, position) > 0.0, "the playhead moves");
    click(cx, "stop");
    assert!(!read(&shell, cx, |s| s.project.playing));

    toggles(&shell, cx, "cycle", |s| s.project.cycle);
    toggles(&shell, cx, "count-in", |s| s.project.count_in);
    toggles(&shell, cx, "metronome", |s| s.project.metronome);
    toggles(&shell, cx, "low-latency", |s| s.ui.low_latency.on);

    // An instrument records with no audio input to open.
    change(&shell, cx, |s| {
        s.project.selected_track = s.project.add_track(TrackKind::Instrument);
        s.project.count_in = false;
    });
    toggles(&shell, cx, "record", |s| s.project.recording);

    click(cx, "capture");
    pass(cx, 100);
    assert_eq!(
        status(&shell, cx),
        tr("Capture Recording: nothing was played")
    );
    click(cx, "solo");
    assert!(status(&shell, cx).contains("Solo"));

    // The Tuner is dim and does nothing.
    let before = status(&shell, cx);
    click(cx, "tuner");
    assert_eq!(status(&shell, cx), before);
}

#[gpui::test]
fn option_click_on_smart_controls_turns_the_menus_light_and_back(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let option = Modifiers {
        alt: true,
        ..Modifiers::none()
    };
    let hot = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.global::<Theme>().menu);
    let dark = hot(cx);
    let at = center(cx, "pane-smart");
    cx.simulate_mouse_move(at, None, option);
    cx.simulate_click(at, option);
    assert!(read(&shell, cx, |s| s.ui.light_menus));
    assert_eq!(hot(cx), Theme::LOGIC.with_light_menus().menu);
    assert_ne!(hot(cx), dark);
    assert!(!read(&shell, cx, |s| smart_controls_on(&s.ui)));
    cx.simulate_click(at, option);
    assert_eq!(hot(cx), dark);
}

#[gpui::test]
fn every_button_says_what_it_is_when_the_pointer_rests_on_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    resize(cx, 1920.0, 1080.0);
    let parts = ["lcd-smpte", "lcd-cpu", "lcd-hd", "lcd-signature"];
    for button in BUTTONS.into_iter().chain(parts) {
        // The egui app gives these two none; the Tuner is dim.
        if ["stop", "solo", "tuner"].contains(&button) {
            continue;
        }
        hover(cx, button);
        pass(cx, 1200);
        assert!(drawn(cx, "tooltip"), "{button}");
        cx.simulate_mouse_move(gpui::point(px(900.0), px(600.0)), None, Modifiers::none());
        pass(cx, 100);
    }
}

#[gpui::test]
fn the_display_menu_chooses_what_the_lcd_shows(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let mode = |s: &Session| s.ui.lcd_mode;
    let shows = |cx: &mut VisualTestContext| {
        [
            "lcd-smpte",
            "lcd-position",
            "lcd-locators",
            "lcd-tempo",
            "lcd-midi",
        ]
        .map(|part| drawn(cx, part))
    };
    assert_eq!(read(&shell, cx, mode), LcdMode::Custom);
    let cases = [
        (LcdMode::BeatsAndProject, [false, true, false, true, false]),
        (LcdMode::BeatsAndTime, [true, true, false, false, false]),
        (LcdMode::Beats, [false, true, false, false, false]),
        (LcdMode::Time, [true, false, false, false, false]),
        (LcdMode::Custom, [true, true, true, true, true]),
    ];
    for (wanted, parts) in cases {
        click(cx, "lcd-mode");
        choose(cx, &[tr(wanted.name())]);
        assert_eq!(read(&shell, cx, mode), wanted);
        assert_eq!(shows(cx), parts, "{wanted:?}");
    }
    assert_eq!(undo_steps(&shell, cx), 0, "what is shown is not undone");

    // A narrower window drops columns but keeps the time, the tempo and the menu.
    resize(cx, 1024.0, 700.0);
    assert!(drawn(cx, "lcd-smpte") && drawn(cx, "lcd-tempo") && drawn(cx, "lcd-mode"));
    assert!(!drawn(cx, "lcd-locators") && !drawn(cx, "lcd-midi") && !drawn(cx, "lcd-cpu"));
}

#[gpui::test]
fn dragging_the_lcd_values_changes_tempo_and_signature(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    drag_up(cx, "lcd-tempo", 40.0);
    assert_eq!(read(&shell, cx, |s| s.project.tempo_at(0.0)), 140.0);
    drag_up(cx, "lcd-beats", -20.0);
    drag_up(cx, "lcd-unit", 10.0);
    let signature = read(&shell, cx, |s| s.project.signature_of_bar(0));
    assert_eq!(signature, (2, 8));
    assert_eq!(undo_steps(&shell, cx), 3);
    key(cx, UNDO);
    key(cx, UNDO);
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, |s| s.project.signature_of_bar(0)), (4, 4));
    assert_eq!(read(&shell, cx, |s| s.project.tempo_at(0.0)), 120.0);

    // The large display drags the same values.
    change(&shell, cx, |s| s.ui.lcd_mode = LcdMode::BeatsAndProject);
    drag_up(cx, "lcd-tempo", -20.0);
    assert_eq!(read(&shell, cx, |s| s.project.tempo_at(0.0)), 110.0);
}

#[gpui::test]
fn a_right_click_on_the_time_opens_the_synchronization_menu(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for part in ["lcd-smpte", "lcd-position"] {
        right_click(cx, part);
        choose(
            cx,
            &[
                tr("Frame Rate"),
                &sync_menu::rate_label(SmpteRate::Fps29_97Drop),
            ],
        );
        let rate = read(&shell, cx, |s| s.project.smpte_rate);
        assert_eq!(rate, SmpteRate::Fps29_97Drop, "{part}");
        change(&shell, cx, |s| s.project.smpte_rate = SmpteRate::Fps30);
    }
    right_click(cx, "lcd-smpte");
    choose(cx, &[tr("Start Time"), "00:59:55:00"]);
    let start = read(&shell, cx, |s| s.project.smpte_start);
    assert_eq!(start, [0, 59, 55, 0]);
    right_click(cx, "lcd-smpte");
    for title in [
        "Follow MIDI Clock",
        "Send MIDI Clock",
        "Send MIDI Time Code",
        "Follow MIDI Time Code",
    ] {
        assert!(drawn(cx, &format!("menu:0:{}", tr(title))), "{title}");
    }
    // The time has a menu in the display modes that show it large, too.
    cx.simulate_keystrokes("escape");
    change(&shell, cx, |s| s.ui.lcd_mode = LcdMode::Time);
    right_click(cx, "lcd-smpte");
    assert!(drawn(cx, &format!("menu:0:{}", tr("Frame Rate"))));
}

#[gpui::test]
fn a_drag_on_the_master_volume_sets_the_output_level(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let volume = |s: &Session| s.project.master_vol;
    let slider = bounds(cx, "master-volume");
    let at = |x: f32| gpui::point(slider.left() + slider.size.width * x, slider.center().y);
    cx.simulate_mouse_move(at(0.5), None, Modifiers::none());
    cx.simulate_mouse_down(at(0.5), gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(0.25), gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(0.25), gpui::MouseButton::Left, Modifiers::none());
    let level = read(&shell, cx, volume);
    assert!(level > 0.15 && level < 0.35, "{level}");
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn at_no_width_does_a_control_of_the_bar_cover_another(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    resize(cx, 1920.0, 800.0);
    // Left to right as the widest bar has them: every button, the display and the volume.
    let mut parts: Vec<&str> = BUTTONS.to_vec();
    parts.extend(["lcd", "master-volume"]);
    parts.sort_by_key(|part| f32::from(bounds(cx, part).left()) as i32);
    for width in (1024..=1920).step_by(32) {
        resize(cx, width as f32, 800.0);
        let mut right = px(0.0);
        for part in &parts {
            if !drawn(cx, part) {
                continue;
            }
            let at = bounds(cx, part);
            assert!(at.left() >= right, "{width}: {part} covers its neighbour");
            right = at.right();
        }
        assert!(right <= px(width as f32), "{width}: the bar runs out");
    }
}

#[gpui::test]
fn a_slow_drag_of_the_signature_adds_up_to_whole_steps(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let beats = |s: &Session| s.project.signature_of_bar(0).0;
    let at = center(cx, "lcd-beats");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    // A point at a time, ten points a step: no move alone is worth anything.
    for moved in 1..=22 {
        let to = gpui::point(at.x, at.y - px(moved as f32));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    }
    let to = gpui::point(at.x, at.y - px(22.0));
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(read(&shell, cx, beats), 6);
}
