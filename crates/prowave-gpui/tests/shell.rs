//! The shell's controls through GPUI's test context: the pointer and the keys on the real window
//! layout change the shell's state, and each gesture is one undo step.

use std::time::Duration;

use gpui::{
    point, px, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point, TestAppContext, VisualTestContext,
};
use prowave_gpui::shell::{Demo, Pane, Param, Shell, Step, AUDIO, STEREO_OUT};
use prowave_ui_kit::SILENCE_DB;

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Shell>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let shell = Shell::new(Pane::Mixer, cx);
        shell.focus(window, cx);
        shell
    });
    cx.simulate_resize(gpui::size(px(1470.0), px(920.0)));
    cx.run_until_parked();
    (shell, cx)
}

fn demo<T>(
    shell: &gpui::Entity<Shell>,
    cx: &mut VisualTestContext,
    read: impl Fn(&Demo) -> T,
) -> T {
    shell.read_with(cx, |shell, _| read(shell.demo()))
}

fn center(cx: &mut VisualTestContext, name: &'static str) -> Point<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
        .center()
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = center(cx, name);
    cx.simulate_click(at, Modifiers::none());
}

/// Drags the control `name` upwards by `up` pixels, in a few moves.
fn drag_up(cx: &mut VisualTestContext, name: &'static str, up: f32) {
    let at = center(cx, name);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    let mut to = at;
    for part in 1..=4 {
        to = point(at.x, at.y - px(up * part as f32 / 4.0));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
}

fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.simulate_keystrokes(name);
    let keystroke = Keystroke::parse(name).expect("a key name");
    cx.simulate_event(KeyUpEvent { keystroke });
}

/// Lets `ticks` meter ticks pass.
fn run_for(cx: &mut VisualTestContext, ticks: usize) {
    for _ in 0..ticks {
        cx.executor().advance_clock(Duration::from_millis(33));
        cx.run_until_parked();
    }
}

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
    assert_eq!(demo(&shell, cx, inserts)[0].name, "Channel EQ");
    click(cx, "mixer-audio-fx0-bypass");
    assert!(demo(&shell, cx, inserts)[0].bypass);
    click(cx, "mixer-audio-fx0-menu");
    assert_eq!(demo(&shell, cx, inserts)[0].name, "Compressor");
    let at = center(cx, "mixer-audio-fx0-open");
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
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
