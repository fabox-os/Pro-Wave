//! MIDI Transform, the MIDI FX with Scripter's editor, and the Performers pane through GPUI's
//! test context.

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::midi_fx::{FxSlot, MidiFx, MAX_FX};
use prowave_document::model::{Project, TrackKind};
use prowave_document::scripter::DEFAULT_SCRIPT;
use prowave_document::transform::{PitchOp, Preset, Transform};
use prowave_gpui::shell::{Pane, Shell};
use prowave_studio::session::Session;
use prowave_studio::transform_fields::Field;
use prowave_studio::transform_ui;
use support::*;

/// The demo song with the first region of the first track selected.
fn open_demo(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let mut session = prowave_gpui::scenes::session();
    session.replace(Project::demo(), None);
    session.ui.tracks.selected = Some((0, 0));
    session.project.selected_track = 0;
    let (shell, cx) = open_session(cx, session, true);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (shell, cx)
}

fn pitches(s: &Session) -> Vec<u8> {
    let notes = &s.project.tracks[0].regions[0].notes;
    notes.iter().map(|n| n.pitch).collect()
}

fn enter(cx: &mut VisualTestContext, text: &str) {
    cx.run_until_parked();
    cx.simulate_input(text);
    cx.simulate_keystrokes("enter");
}

#[gpui::test]
fn the_transform_window_draws_for_every_operation_and_applies(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    change(&shell, cx, |s| s.ui.transform.open_with(None));
    assert!(drawn(cx, "tf-apply"));
    let before = read(&shell, cx, pitches);
    for preset in Preset::ALL {
        change(&shell, cx, |s| s.ui.transform.open_with(Some(preset)));
    }
    let count = Field::ALL.map(|f| f.operations().len());
    for (field, count) in Field::ALL.into_iter().zip(count) {
        for i in 0..count {
            change(&shell, cx, |s| field.choose(&mut s.ui.transform.t, i));
            assert!(drawn(cx, &format!("tf-op-{field:?}")));
        }
    }
    assert_eq!(read(&shell, cx, pitches), before, "drawing changes nothing");

    // A preset from the pop-up.
    change(&shell, cx, |s| s.ui.transform.t = Transform::default());
    click(cx, "tf-presets");
    choose(cx, &[transform_ui::preset_name(Preset::Transpose)]);
    assert_eq!(
        read(&shell, cx, |s| s.ui.transform.t),
        Preset::Transpose.transform()
    );
    // A figure is typed and dragged; neither is an edit of the song.
    let steps = undo_steps(&shell, cx);
    change(&shell, cx, |s| s.ui.transform.t = Transform::default());
    change(&shell, cx, |s| {
        Field::Pitch.choose(&mut s.ui.transform.t, 1);
    });
    let id = read(&shell, cx, |s| {
        format!(
            "tf-figure-Pitch-{}-0",
            Field::Pitch.operation(&s.ui.transform.t)
        )
    });
    click(cx, &id);
    enter(cx, "5");
    assert_eq!(
        read(&shell, cx, |s| s.ui.transform.t.pitch_op),
        PitchOp::Add(5)
    );
    drag_up(cx, &id, 8.0);
    let PitchOp::Add(by) = read(&shell, cx, |s| s.ui.transform.t.pitch_op) else {
        panic!("still adding");
    };
    let by = i32::from(by);
    assert!(by > 5, "{by}");
    click(cx, "tf-range-Pitch-false");
    enter(cx, "60");
    assert_eq!(read(&shell, cx, |s| s.ui.transform.t.pitch.0), 60);
    assert_eq!(undo_steps(&shell, cx), steps);

    click(cx, "tf-apply");
    let after = read(&shell, cx, pitches);
    for (i, (a, b)) in before.iter().zip(&after).enumerate() {
        let want = i32::from(*a) + if *a >= 60 { by } else { 0 };
        assert_eq!(i32::from(*b), want.min(127), "note {i}");
    }
    assert_eq!(undo_steps(&shell, cx), steps + 1);

    // A generated region is not transformed.
    change(&shell, cx, |s| {
        let t = s.project.add_track(TrackKind::Drummer);
        let r = s.project.add_generated_region(t, true, 1.0);
        s.ui.tracks.selected = r.map(|r| (t, r));
        s.project.selected_track = t;
    });
    assert!(drawn(cx, "tf-none") && !drawn(cx, "tf-apply"));
    change(&shell, cx, |s| s.ui.transform.open = false);
    assert!(!drawn(cx, "tf-none"));
}

#[gpui::test]
fn your_own_presets_are_saved_used_and_deleted(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    change(&shell, cx, |s| {
        s.ui.transform.open_with(Some(Preset::Transpose));
    });
    click(cx, "transform-name");
    cx.simulate_input("Up");
    cx.run_until_parked();
    click(cx, "tf-save");
    assert_eq!(read(&shell, cx, |s| s.ui.transform.own.list.len()), 1);
    change(&shell, cx, |s| s.ui.transform.t = Transform::default());
    click(cx, "tf-own-0");
    assert_eq!(
        read(&shell, cx, |s| s.ui.transform.t),
        Preset::Transpose.transform()
    );
    click(cx, "tf-own-remove-0");
    assert_eq!(read(&shell, cx, |s| s.ui.transform.own.list.len()), 0);
}

fn chain(s: &Session) -> Vec<FxSlot> {
    s.project.tracks[0].midi_fx.clone()
}

#[gpui::test]
fn the_midi_fx_window_draws_every_effect_and_closes(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    change(&shell, cx, |s| {
        s.ui.show_midi_fx = true;
        s.project.tracks[0].midi_fx = MidiFx::all_defaults()
            .into_iter()
            .map(|fx| FxSlot { fx, on: true })
            .chain([FxSlot {
                fx: MidiFx::Transposer { semitones: 3 },
                on: false,
            }])
            .collect();
    });
    let count = read(&shell, cx, chain).len();
    let rev = read(&shell, cx, |s| s.project.song_rev);
    for i in 0..count {
        assert!(drawn(cx, &format!("fx-slot-{i}")), "slot {i}");
    }
    assert_eq!(
        read(&shell, cx, |s| s.project.song_rev),
        rev,
        "looking changes nothing"
    );
    change(&shell, cx, |s| s.ui.show_midi_fx = false);
    assert!(!drawn(cx, "fx-slot-0"));
}

#[gpui::test]
fn effects_are_added_reordered_bypassed_and_set(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    change(&shell, cx, |s| s.ui.show_midi_fx = true);
    assert!(drawn(cx, "fx-none"));
    click(cx, "fx-add");
    choose(cx, &["Transposer"]);
    click(cx, "fx-add");
    choose(cx, &["Velocity Processor"]);
    assert_eq!(read(&shell, cx, chain).len(), 2);
    let steps = undo_steps(&shell, cx);
    assert_eq!(steps, 2);

    let at = read(&shell, cx, |s| s.project.song_rev);
    click(cx, "fx-0-Semitones");
    enter(cx, "7");
    assert!(matches!(
        read(&shell, cx, chain)[0].fx,
        MidiFx::Transposer { semitones: 7 }
    ));
    assert!(read(&shell, cx, |s| s.project.song_rev) > at);
    drag_up(cx, "fx-0-Semitones", 12.0);
    let MidiFx::Transposer { semitones } = read(&shell, cx, chain)[0].fx else {
        panic!("still a Transposer");
    };
    assert!(semitones > 7);

    click(cx, "fx-on-0");
    assert!(!read(&shell, cx, chain)[0].on);
    click(cx, "fx-down-0");
    assert!(matches!(
        read(&shell, cx, chain)[1].fx,
        MidiFx::Transposer { .. }
    ));
    click(cx, "fx-up-1");
    assert!(matches!(
        read(&shell, cx, chain)[0].fx,
        MidiFx::Transposer { .. }
    ));
    click(cx, "fx-remove-0");
    assert_eq!(read(&shell, cx, chain).len(), 1);
    for _ in 0..MAX_FX {
        change(&shell, cx, |s| {
            let fx = MidiFx::Transposer { semitones: 0 };
            if s.project.tracks[0].midi_fx.len() < MAX_FX {
                s.project.tracks[0].midi_fx.push(FxSlot { fx, on: true });
            }
        });
    }
    click(cx, "fx-add");
    assert!(!drawn(cx, "menu:0:Transposer"), "the chain is full");
}

#[gpui::test]
fn scripter_s_editor_writes_the_script_and_says_what_is_wrong(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    change(&shell, cx, |s| {
        s.ui.show_midi_fx = true;
        s.project.tracks[0].midi_fx = vec![FxSlot {
            fx: MidiFx::Scripter {
                source: DEFAULT_SCRIPT.into(),
            },
            on: true,
        }];
    });
    let source = |s: &Session| match &s.project.tracks[0].midi_fx[0].fx {
        MidiFx::Scripter { source } => source.clone(),
        _ => String::new(),
    };
    assert!(drawn(cx, "script-works"));
    let steps = undo_steps(&shell, cx);
    let rev = read(&shell, cx, |s| s.project.song_rev);
    click(cx, "script-0");
    cx.simulate_keystrokes(SELECT_ALL);
    cx.simulate_input("fn process_note(n) {");
    cx.simulate_keystrokes("enter tab");
    cx.simulate_input("n");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("}");
    cx.run_until_parked();
    let typed = "fn process_note(n) {\n\tn\n}";
    assert_eq!(read(&shell, cx, source), typed);
    assert!(read(&shell, cx, |s| s.project.song_rev) > rev);
    assert!(drawn(cx, "script-works"));
    // Typing is one undo step, once it rests.
    pass(cx, 700);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    cx.simulate_input("(");
    cx.run_until_parked();
    assert!(drawn(cx, "script-error") && !drawn(cx, "script-works"));
    cx.simulate_keystrokes("backspace up shift-tab");
    assert_eq!(read(&shell, cx, source), "fn process_note(n) {\nn\n}");
    // Escape leaves the editor, and keeps what was typed.
    cx.simulate_keystrokes("escape");
    assert_eq!(read(&shell, cx, source), "fn process_note(n) {\nn\n}");
    click(cx, "fx-start-over-0");
    assert_eq!(read(&shell, cx, source), DEFAULT_SCRIPT);
    assert!(drawn(cx, "script-works"));
    // The editor shows the script again after it was replaced.
    click(cx, "script-0");
    cx.simulate_keystrokes(SELECT_ALL);
    cx.simulate_keystrokes("cmd-c ctrl-c");
    let shown = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(shown.as_deref(), Some(DEFAULT_SCRIPT));
}

#[gpui::test]
fn a_filled_midi_fx_slot_opens_the_window_of_its_track(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    change(&shell, cx, |s| {
        s.project.tracks[0].midi_fx = vec![FxSlot {
            fx: MidiFx::Transposer { semitones: 1 },
            on: true,
        }];
    });
    assert!(!drawn(cx, "fx-slot-0"));
    click(cx, "mixer-t0-midi-fx");
    assert!(read(&shell, cx, |s| s.ui.show_midi_fx));
    assert!(drawn(cx, "fx-slot-0"));
}

#[gpui::test]
fn performers_are_listed_and_open_their_editor(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    change(&shell, cx, |s| {
        s.project.tracks.clear();
        s.ui.tracks.selected = None;
        s.project.add_track(TrackKind::Instrument);
        s.ui.bottom = prowave_studio::Bottom::Pane(prowave_studio::editor_pane::Pane::Performers);
    });
    assert_eq!(shell.read_with(cx, |s, _| s.pane()), Pane::Performers);
    assert!(drawn(cx, "editor-new-region"));
    let (d, r) = shell.update_in(cx, |shell, window, cx| {
        let mut made = (0, 0);
        shell.change(
            |s| {
                let d = s.project.add_track(TrackKind::Drummer);
                let r = s.project.add_generated_region(d, true, 1.0);
                made = (d, r.unwrap_or(0));
            },
            window,
            cx,
        );
        made
    });
    cx.run_until_parked();
    assert!(drawn(cx, "performer-row-0") && !drawn(cx, "performer-row-1"));
    click(cx, "performer-0");
    assert_eq!(read(&shell, cx, |s| s.ui.tracks.selected), Some((d, r)));
    assert_eq!(shell.read_with(cx, |s, _| s.pane()), Pane::Session);
}

#[gpui::test]
fn a_figure_is_typed_in_a_window_of_the_desktop(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let session = prowave_gpui::scenes::session();
        let shell = Shell::with_menu_bar(session, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    change(&shell, cx, |s| {
        s.project.add_track(TrackKind::Instrument);
        s.project.selected_track = 1;
        let fx = MidiFx::Transposer { semitones: 0 };
        s.project.tracks[1].midi_fx = vec![FxSlot { fx, on: true }];
        s.ui.show_midi_fx = true;
    });
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels
        .read_with(cx, |panels, _| panels.window("midi-fx"))
        .expect("a window of its own");
    let mut panel = VisualTestContext::from_window(handle, cx);
    panel.update(|window, _| window.activate_window());
    panel.run_until_parked();
    click(&mut panel, "fx-0-Semitones");
    enter(&mut panel, "7");
    let chain = read(&shell, cx, |s| s.project.tracks[1].midi_fx.clone());
    assert!(matches!(chain[0].fx, MidiFx::Transposer { semitones: 7 }));
}
