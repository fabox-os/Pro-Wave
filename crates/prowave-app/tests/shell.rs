//! The shell's controls and key commands through GPUI's test context, against a real session:
//! the pointer and the keys on the real window layout change the project, and each gesture is
//! one undo step.

mod support;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};
use prowave_app::shell::Pane;
use prowave_studio::session::Session;
use support::*;

fn volume(s: &Session) -> f32 {
    s.project.tracks[0].volume_db
}

#[gpui::test]
fn a_fader_drag_in_the_mixer_is_one_undo_step(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    drag_up(cx, "mixer-t0-fader", -40.0);
    let dragged = read(&shell, cx, volume);
    assert!(dragged < -3.0, "{dragged}");
    assert_eq!(undo_steps(&shell, cx), 1);

    // A double click is one more, back to unity; the inspector's fader is the same level.
    let at = center(cx, "inspector-t0-fader");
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
    assert_eq!(read(&shell, cx, volume), 0.0);
    assert_eq!(undo_steps(&shell, cx), 2);

    // The application's Undo and Redo take the gestures back one at a time.
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, volume), dragged);
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, volume), 0.0);
    assert_eq!(undo_steps(&shell, cx), 0);
    key(cx, REDO);
    assert_eq!(read(&shell, cx, volume), dragged);
}

#[gpui::test]
fn knobs_and_lcd_values_drag_as_in_the_egui_app(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    drag_up(cx, "mixer-t0-pan", 30.0);
    let pan = read(&shell, cx, |s| s.project.tracks[0].pan);
    assert!((pan - 0.3).abs() < 1e-4, "{pan}");
    let tempo = read(&shell, cx, |s| s.project.tempo_at(0.0));
    drag_up(cx, "lcd-tempo", 40.0);
    assert_eq!(read(&shell, cx, |s| s.project.tempo_at(0.0)), tempo + 20.0);
    drag_up(cx, "lcd-beats", -20.0);
    let beats = read(&shell, cx, |s| s.project.signature_of_bar(0).0);
    assert_eq!(beats, 2);
    assert_eq!(undo_steps(&shell, cx), 3);
}

#[gpui::test]
fn a_track_header_and_its_strips_share_one_mute(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let strip = |s: &Session| (s.project.tracks[0].mute, s.project.tracks[0].solo);
    click(cx, "track-M");
    assert_eq!(read(&shell, cx, strip), (true, false));
    click(cx, "mixer-t0-M");
    assert_eq!(read(&shell, cx, strip), (false, false));
    click(cx, "inspector-t0-S");
    assert_eq!(read(&shell, cx, strip), (false, true));
    assert_eq!(undo_steps(&shell, cx), 3);
}

#[gpui::test]
fn an_insert_slot_takes_bypasses_and_drops_an_effect(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let effects = |s: &Session| {
        let inserts = &s.project.tracks[0].inserts;
        inserts
            .iter()
            .map(|i| (i.name().to_string(), i.bypass))
            .collect::<Vec<_>>()
    };
    let one = |name: &str, bypass| vec![(name.to_string(), bypass)];
    click(cx, "mixer-t0-fx0");
    choose(cx, &["EQ", "Channel EQ", "Stereo"]);
    assert_eq!(read(&shell, cx, effects), one("Channel EQ", false));
    // Its window opens, as in the egui app.
    let window = |s: &Session| s.ui.mixer.fx_window;
    assert_eq!(read(&shell, cx, window), Some((0, 0)));
    close_plugin(&shell, cx);
    click(cx, "mixer-t0-fx0-bypass");
    assert_eq!(read(&shell, cx, effects), one("Channel EQ", true));
    click(cx, "mixer-t0-fx0-menu");
    choose(cx, &["Dynamics", "Compressor", "Stereo"]);
    assert_eq!(read(&shell, cx, effects)[0].0, "Compressor");
    close_plugin(&shell, cx);
    right_click(cx, "mixer-t0-fx0-open");
    choose(cx, &["Remove"]);
    assert!(read(&shell, cx, effects).is_empty());
    assert_eq!(undo_steps(&shell, cx), 4);
}

#[gpui::test]
fn play_moves_the_playhead_and_stop_lets_the_window_rest(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let transport = |s: &Session| (s.project.playing, s.project.position_beats);
    let moving = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.moving());
    assert!(!moving(cx));
    click(cx, "play");
    run_for(cx, 30);
    let (playing, at) = read(&shell, cx, transport);
    assert!(playing && moving(cx));
    // A second at 120 BPM is two beats.
    assert!((1.0..3.0).contains(&at), "{at}");
    click(cx, "stop");
    let stopped = read(&shell, cx, transport);
    assert!(!stopped.0);
    pass(cx, 2_000);
    assert_eq!(read(&shell, cx, transport), stopped);
    assert!(!moving(cx));
}

#[gpui::test]
fn the_application_s_key_commands_work_once_each(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let flags = |s: &Session| (s.project.playing, s.project.cycle, s.project.metronome);
    let before = read(&shell, cx, flags);
    key(cx, "space");
    assert_eq!(read(&shell, cx, flags).0, !before.0);
    key(cx, "space");
    assert_eq!(read(&shell, cx, flags).0, before.0);
    // A toggle that ran twice would look as if nothing had happened.
    key(cx, "c");
    assert_eq!(read(&shell, cx, flags).1, !before.1);
    key(cx, "k");
    assert_eq!(read(&shell, cx, flags).2, !before.2);
    key(cx, ".");
    assert_eq!(read(&shell, cx, |s| s.project.position_beats), 4.0);
    key(cx, ",");
    assert_eq!(read(&shell, cx, |s| s.project.position_beats), 0.0);
    // A menu entry's key command runs it: View > Show Mixer.
    assert!(read(&shell, cx, |s| s.ui.show_mixer));
    key(cx, "x");
    assert!(!read(&shell, cx, |s| s.ui.show_mixer));
}

#[gpui::test]
fn tracks_are_added_and_duplicated_above_the_headers(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let tracks = |s: &Session| s.project.tracks.len();
    click(cx, "add-track");
    click(cx, "sheet-create");
    assert_eq!(read(&shell, cx, tracks), 2);
    assert!(drawn(cx, "track-header-1"));
    click(cx, "duplicate-track");
    assert_eq!(read(&shell, cx, tracks), 3);
    assert_eq!(undo_steps(&shell, cx), 2);
    key(cx, UNDO);
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, tracks), 1);
}

#[gpui::test]
fn a_click_on_the_ruler_moves_the_playhead(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    click(cx, "ruler");
    let at = read(&shell, cx, |s| s.project.position_beats);
    assert!(at > 4.0, "{at}");
    assert_eq!(undo_steps(&shell, cx), 0, "the playhead is not an edit");
}

#[gpui::test]
fn the_control_bar_switches_panes_and_hides_the_inspector(cx: &mut TestAppContext) {
    let (shell, cx) = support::lanes::open_project(cx, support::lanes::project(&[&[(0.0, 2.0)]]));
    click(cx, "pane-editors");
    assert_eq!(shell.read_with(cx, |s, _| s.pane()), Pane::Editor);
    assert!(cx.debug_bounds("velocity").is_some());
    assert!(cx.debug_bounds("notes-hint").is_some());
    click(cx, "view-inspector");
    assert!(!read(&shell, cx, |s| s.ui.show_inspector));
    assert!(cx.debug_bounds("inspector-t0-fader").is_none());
}

#[gpui::test]
fn tab_reaches_the_controls_and_space_works_them(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    // The first control is the Library button.
    key(cx, "tab");
    key(cx, "space");
    assert!(read(&shell, cx, |s| s.ui.show_library));
    assert!(!read(&shell, cx, |s| s.project.playing), "not also Play");
    key(cx, "tab");
    key(cx, "enter");
    assert!(!read(&shell, cx, |s| s.ui.show_inspector));
}

#[gpui::test]
fn tracks_past_the_engines_limit_are_said_to_be_silent(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    assert!(!drawn(cx, "menubar-notice"));
    change(&shell, cx, |s| {
        while s.project.tracks.len() <= 1024 {
            s.project
                .add_track(prowave_document::model::TrackKind::Audio);
        }
    });
    assert!(drawn(cx, "menubar-notice"));
    hover(cx, "menubar-notice");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert!(drawn(cx, "tooltip"), "it says why");
    change(&shell, cx, |s| s.project.tracks.truncate(1024));
    assert!(!drawn(cx, "menubar-notice"));
}
