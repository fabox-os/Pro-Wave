//! The shell's controls through GPUI's test context: the pointer and the keys on the real window
//! layout change the shell's state, and each gesture is one undo step.

mod support;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};
use prowave_gpui::shell::{Demo, Pane, Param, Step, AUDIO, STEREO_OUT};
use prowave_ui_kit::SILENCE_DB;
use support::*;

#[gpui::test]
fn a_fader_drag_in_the_mixer_is_one_undo_step(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    drag_up(cx, "mixer-audio-fader", -40.0);
    let volume = demo(&shell, cx, |d| d.channels[AUDIO].volume_db);
    assert!(volume < -3.0, "{volume}");
    assert_eq!(
        demo(&shell, cx, |d| d.history.clone()),
        [Step {
            param: Param::Volume(AUDIO),
            before: 0.0,
            after: volume,
        }]
    );

    // A double click is one more, back to unity; the inspector's fader is the same level.
    let at = center(cx, "inspector-audio-fader");
    cx.simulate_event(MouseDownEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
    });
    assert_eq!(demo(&shell, cx, |d| d.channels[AUDIO].volume_db), 0.0);
    assert_eq!(demo(&shell, cx, |d| d.history.len()), 2);
}

#[gpui::test]
fn knobs_and_lcd_values_drag_as_in_the_egui_app(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    drag_up(cx, "mixer-audio-pan", 30.0);
    let pan = demo(&shell, cx, |d| d.channels[AUDIO].pan);
    assert!((pan - 0.3).abs() < 1e-4, "{pan}");
    drag_up(cx, "lcd-tempo", 40.0);
    assert_eq!(demo(&shell, cx, |d| d.tempo), 140.0);
    drag_up(cx, "lcd-beats", -20.0);
    assert_eq!(demo(&shell, cx, |d| d.beats), 2.0);
    assert_eq!(demo(&shell, cx, |d| d.history.len()), 3);
}

#[gpui::test]
fn a_track_header_and_its_strips_share_one_mute(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    click(cx, "track-M");
    assert!(demo(&shell, cx, |d| d.channels[AUDIO].mute));
    click(cx, "mixer-audio-M");
    assert!(!demo(&shell, cx, |d| d.channels[AUDIO].mute));
    click(cx, "inspector-audio-S");
    assert!(demo(&shell, cx, |d| d.channels[AUDIO].solo));
    click(cx, "mixer-out-M");
    assert!(demo(&shell, cx, |d| d.channels[STEREO_OUT].mute));
}

#[gpui::test]
fn an_insert_slot_takes_bypasses_and_drops_an_effect(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let inserts = |d: &Demo| d.channels[AUDIO].inserts.clone();
    click(cx, "mixer-audio-fx0");
    choose(cx, &["EQ", "Channel EQ", "Stereo"]);
    assert_eq!(demo(&shell, cx, inserts)[0].name, "Channel EQ");
    click(cx, "mixer-audio-fx0-bypass");
    assert!(demo(&shell, cx, inserts)[0].bypass);
    click(cx, "mixer-audio-fx0-menu");
    choose(cx, &["Dynamics", "Compressor", "Stereo"]);
    assert_eq!(demo(&shell, cx, inserts)[0].name, "Compressor");
    right_click(cx, "mixer-audio-fx0-open");
    choose(cx, &["Remove"]);
    assert!(demo(&shell, cx, inserts).is_empty());
}

#[gpui::test]
fn play_moves_the_meters_and_stop_lets_them_fall_silent(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let peak = |d: &Demo| d.channels[AUDIO].meter.peak();
    assert_eq!(demo(&shell, cx, peak), SILENCE_DB);
    click(cx, "play");
    run_for(cx, 10);
    assert!(demo(&shell, cx, peak) > -40.0);
    click(cx, "stop");
    run_for(cx, 200);
    assert!(!demo(&shell, cx, Demo::animating));
    // The held peak stays until it is clicked.
    assert!(demo(&shell, cx, peak) > -40.0);
    click(cx, "mixer-audio-peak");
    assert_eq!(demo(&shell, cx, peak), SILENCE_DB);
}

#[gpui::test]
fn the_control_bar_switches_panes_and_hides_the_inspector(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    click(cx, "pane-editors");
    assert_eq!(demo(&shell, cx, |d| d.pane), Pane::Editor);
    assert!(cx.debug_bounds("velocity").is_some());
    click(cx, "view-inspector");
    assert!(!demo(&shell, cx, |d| d.inspector));
    assert!(cx.debug_bounds("inspector-audio-fader").is_none());
}

#[gpui::test]
fn tab_reaches_the_controls_and_space_works_them(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    key(cx, "tab");
    key(cx, "space");
    assert!(demo(&shell, cx, |d| d.is_lit("library")));
    key(cx, "shift-tab");
    key(cx, "tab");
    key(cx, "enter");
    assert!(demo(&shell, cx, |d| !d.is_lit("library")));
}
