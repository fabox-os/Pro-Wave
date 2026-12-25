//! The plug-in windows of built-in effects, driven as a user drives them. The tests named as
//! the egui app's `fx_ui` tests check what those check there.

mod support;
mod windows;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};
use prowave_document::model::{AutoMode, AutoTarget, Insert};
use prowave_engine::FxKind;
use prowave_studio::mixer::MASTER_STRIP;
use support::*;
use windows::*;

#[gpui::test]
fn every_effect_window_draws_without_changing_its_insert(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let kinds = FxKind::ALL;
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = kinds.iter().copied().map(Insert::new).collect();
    });
    let steps = undo_steps(&shell, cx);
    for (slot, kind) in kinds.iter().enumerate() {
        let key = show(&shell, cx, 0, slot);
        assert!(drawn(cx, &format!("fx{key}-body")), "{}", kind.name());
        assert_eq!(
            read(&shell, cx, |s| s.project.tracks[0].inserts[slot]),
            Insert::new(*kind),
            "{} changed while it was only looked at",
            kind.name()
        );
        assert_eq!(window_at(&shell, cx), Some((0, slot)));
    }
    assert_eq!(undo_steps(&shell, cx), steps);
}

#[gpui::test]
fn the_window_edits_the_insert_and_closes_with_it(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let kinds = [
        FxKind::Compressor,
        FxKind::ChannelEq,
        FxKind::MultiEq,
        FxKind::Limiter,
        FxKind::Gate,
    ];
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = kinds.iter().copied().map(Insert::new).collect();
    });
    for slot in 0..kinds.len() {
        show(&shell, cx, 0, slot);
        assert_eq!(window_at(&shell, cx), Some((0, slot)));
    }
    let inserts = |s: &prowave_studio::session::Session| s.project.tracks[0].inserts.clone();
    assert_eq!(
        read(&shell, cx, inserts)[0],
        Insert::new(FxKind::Compressor)
    );
    assert_eq!(read(&shell, cx, inserts)[2], Insert::new(FxKind::MultiEq));

    // A knob moves its setting, as one step, and Undo takes it back.
    let key = show(&shell, cx, 0, 0);
    let steps = undo_steps(&shell, cx);
    drag_up(cx, &format!("fx{key}-knob0"), 40.0);
    let threshold = read(&shell, cx, |s| s.project.tracks[0].inserts[0].params[0]);
    assert!(threshold > -18.0, "{threshold}");
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    cx.simulate_keystrokes(UNDO);
    cx.run_until_parked();
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].inserts[0].params[0]),
        -18.0
    );

    // The insert goes away: the window closes.
    change(&shell, cx, |s| s.project.tracks[0].inserts.clear());
    assert_eq!(window_at(&shell, cx), None);
    assert!(!drawn(cx, &format!("fx{key}-body")));
}

#[gpui::test]
fn the_space_designer_window_draws_and_changes_nothing_by_looking(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![Insert::new(FxKind::Reverb)];
    });
    let key = show(&shell, cx, 0, 0);
    assert!(drawn(cx, &format!("fx{key}-response")), "its face");
    assert!(!drawn(cx, &format!("fx{key}-slider0")));
    assert_eq!(window_at(&shell, cx), Some((0, 0)));
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].inserts[0]),
        Insert::new(FxKind::Reverb)
    );
}

#[gpui::test]
fn a_knob_of_a_stereo_out_effect_moves_its_setting(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project.master_inserts = vec![Insert::new(FxKind::Compressor)];
    });
    let key = show(&shell, cx, MASTER_STRIP, 0);
    drag_up(cx, &format!("fx{key}-knob1"), 2000.0);
    let params = read(&shell, cx, |s| s.project.master_inserts[0].params);
    let info = &FxKind::Compressor.params()[1];
    assert_eq!(params[1], info.max, "it stops at the end of its range");
    assert_eq!(params[0], -18.0);
}

#[gpui::test]
fn the_stereo_out_effect_window_opens_edits_and_closes(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project.master_inserts =
            vec![Insert::new(FxKind::Reverb), Insert::new(FxKind::Compressor)];
    });
    for slot in 0..2 {
        let key = show(&shell, cx, MASTER_STRIP, slot);
        assert!(drawn(cx, &format!("fx{key}-body")));
        assert_eq!(window_at(&shell, cx), Some((MASTER_STRIP, slot)));
    }
    assert_eq!(
        read(&shell, cx, |s| s.project.master_inserts[0]),
        Insert::new(FxKind::Reverb),
        "looking changes nothing"
    );
    change(&shell, cx, |s| s.project.master_inserts.clear());
    assert_eq!(window_at(&shell, cx), None);
}

#[gpui::test]
fn a_ladspa_effect_window_draws_a_missing_plugin_and_a_real_one(cx: &mut TestAppContext) {
    use prowave_document::plugins;
    let (shell, cx) = open(cx);
    let gone = plugins::intern(&plugins::PluginRef {
        library: "/nowhere/ui.so".into(),
        label: "gone".into(),
        unique_id: 1,
        name: "Gone Plugin".into(),
    });
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![Insert::new_plugin(gone)];
    });
    let key = show(&shell, cx, 0, 0);
    assert!(drawn(cx, &format!("fx{key}-body")));
    assert_eq!(window_at(&shell, cx), Some((0, 0)), "it stays open");
    assert!(!drawn(cx, &format!("fx{key}-knob0")));

    let known = plugins::PluginInfo {
        library: "/plugins/ui_known.so".into(),
        index: 0,
        unique_id: 2,
        label: "known".into(),
        name: "Known Plugin".into(),
        maker: "m".into(),
        audio_in: 1,
        audio_out: 1,
        controls: vec![plugins::ControlInfo {
            name: "Drive".into(),
            port: 0,
            min: 0.0,
            max: 10.0,
            default: 5.0,
            toggled: false,
            integer: false,
            log: false,
        }],
        latency_port: None,
    };
    let id = plugins::intern(&known.plugin_ref());
    plugins::set_catalog(plugins::Catalog {
        plugins: vec![known],
        scanned: true,
        ..Default::default()
    });
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![Insert::new_plugin(id)];
    });
    let key = show(&shell, cx, 0, 0);
    let norm = |s: &prowave_studio::session::Session| s.project.tracks[0].inserts[0].params[0];
    assert_eq!(read(&shell, cx, norm), 0.5, "the default is half way");
    drag_up(cx, &format!("fx{key}-knob0"), 30.0);
    assert!(read(&shell, cx, norm) > 0.5);
    // Its Controls name its own settings, not the insert's generic ones.
    click(cx, &format!("fx{key}-view"));
    choose(cx, &["Controls"]);
    assert!(drawn(cx, &format!("fx{key}-slider0")));
    assert!(!drawn(cx, &format!("fx{key}-slider1")), "one control");
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].inserts[0]
            .label()
            .to_string()),
        "Known Plugin"
    );
}

/// Opens the window of a new effect of `kind` and returns its key.
fn one(
    shell: &gpui::Entity<prowave_app::shell::Shell>,
    cx: &mut VisualTestContext,
    insert: Insert,
) -> u32 {
    change(shell, cx, |s| s.project.tracks[0].inserts = vec![insert]);
    show(shell, cx, 0, 0)
}

/// What a project keeps of the inserts of `p`, read back.
fn saved_and_read(
    shell: &gpui::Entity<prowave_app::shell::Shell>,
    cx: &mut VisualTestContext,
) -> Vec<Insert> {
    use prowave_document::project_io;
    read(shell, cx, |s| {
        let (doc, _) = project_io::to_doc(&s.project);
        let waker = prowave_document::waker::Waker::default();
        let (back, _) = project_io::from_doc(&doc, std::path::Path::new("."), &waker);
        back.tracks[0].inserts.clone()
    })
}

#[gpui::test]
fn the_pult_eq_window_draws_names_its_selectors_and_survives_a_save(cx: &mut TestAppContext) {
    use prowave_engine::pult_eq::idx;
    let (shell, cx) = open(cx);
    let mut insert = Insert::new(FxKind::PultEq);
    insert.params[idx::LOW_BOOST] = 6.0;
    insert.params[idx::HIGH_FREQ] = 6.0;
    let key = one(&shell, cx, insert);
    assert!(drawn(cx, &format!("fx{key}-knob{}", idx::HIGH_FREQ)));
    let kept = read(&shell, cx, |s| s.project.tracks[0].inserts.clone());
    assert_eq!(saved_and_read(&shell, cx), kept);
}

#[gpui::test]
fn the_kestrel_eq_window_draws_names_its_selectors_and_survives_a_save(cx: &mut TestAppContext) {
    use prowave_engine::kestrel_eq::idx;
    let (shell, cx) = open(cx);
    let mut insert = Insert::new(FxKind::KestrelEq);
    insert.params[idx::MID_GAIN] = 9.0;
    insert.params[idx::HPF] = 2.0;
    let key = one(&shell, cx, insert);
    assert!(drawn(cx, &format!("fx{key}-knob{}", idx::HPF)));
    let kept = read(&shell, cx, |s| s.project.tracks[0].inserts.clone());
    assert_eq!(saved_and_read(&shell, cx), kept);
}

#[gpui::test]
fn the_hornet_window_draws_names_its_dials_and_survives_a_save(cx: &mut TestAppContext) {
    use prowave_engine::hornet::idx;
    let (shell, cx) = open(cx);
    let mut insert = Insert::new(FxKind::FetComp);
    insert.params[idx::RATIO] = 4.0;
    insert.params[idx::INPUT] = 12.0;
    let key = one(&shell, cx, insert);
    assert!(drawn(cx, &format!("fx{key}-plate")), "its faceplate");
    assert!(drawn(cx, &format!("fx{key}-knob{}", idx::INPUT)));
    let kept = read(&shell, cx, |s| s.project.tracks[0].inserts.clone());
    assert_eq!(saved_and_read(&shell, cx), kept);
}

#[gpui::test]
fn the_mosaic_and_dustbowl_windows_draw_show_their_values_and_survive_a_save(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open(cx);
    let mut mosaic = Insert::new(FxKind::Decimator);
    mosaic.params[prowave_engine::mosaic::idx::BITS] = 8.0;
    let mut dust = Insert::new(FxKind::LoFi);
    dust.params[prowave_engine::dustbowl::idx::CRACKLE] = 40.0;
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![mosaic, dust];
    });
    for slot in 0..2 {
        let key = show(&shell, cx, 0, slot);
        assert!(drawn(cx, &format!("fx{key}-knob0")));
    }
    let kept = read(&shell, cx, |s| s.project.tracks[0].inserts.clone());
    assert_eq!(saved_and_read(&shell, cx), kept);
}

#[gpui::test]
fn the_amp_designer_window_draws_and_locks_its_automated_knobs(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let key = one(&shell, cx, Insert::new(FxKind::Amp));
    assert!(drawn(cx, &format!("fx{key}-plate")));
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].inserts[0]),
        Insert::new(FxKind::Amp)
    );
    // A played Gain lane locks the knob in Read mode.
    let gain = AutoTarget::Fx { slot: 0, param: 1 };
    change(&shell, cx, |s| {
        s.project.tracks[0].auto.mode = AutoMode::Read;
        s.project.tracks[0].auto.set_point(gain, 0.0, 0.25);
    });
    drag_up(cx, &format!("fx{key}-knob1"), 40.0);
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].inserts[0].params[1]),
        12.0
    );
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].auto.lane(gain).len()),
        1
    );
}

#[gpui::test]
fn a_played_lane_moves_the_slider_and_locks_it_in_read_mode(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let threshold = AutoTarget::Fx { slot: 0, param: 0 };
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![Insert::new(FxKind::Compressor)];
        s.project.tracks[0].auto.mode = AutoMode::Read;
        s.project.tracks[0].auto.set_point(threshold, 0.0, 0.25);
    });
    let key = show(&shell, cx, 0, 0);
    drag_up(cx, &format!("fx{key}-knob0"), 40.0);
    let look = |s: &prowave_studio::session::Session| {
        let track = &s.project.tracks[0];
        (
            track.inserts[0].params[0],
            track.auto.lane(threshold).len(),
            track.auto.held,
        )
    };
    assert_eq!(read(&shell, cx, look), (-18.0, 1, None));
}

#[gpui::test]
fn a_band_switch_turns_its_band_off(cx: &mut TestAppContext) {
    use prowave_fx::channel_eq::{index, ON};
    let (shell, cx) = open(cx);
    let key = one(&shell, cx, Insert::new(FxKind::ChannelEq));
    let steps = undo_steps(&shell, cx);
    click(cx, &format!("fx{key}-band3"));
    let params = read(&shell, cx, |s| s.project.tracks[0].inserts[0].params);
    assert!(params[index(3, ON)] < 0.5);
    assert!(params[index(2, ON)] >= 0.5, "only that one");
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    // Its node goes with it.
    assert!(!drawn(cx, &format!("fx{key}-node3")));
    assert!(drawn(cx, &format!("fx{key}-node2")));
}

#[gpui::test]
fn a_node_drag_moves_a_band_as_one_step_and_the_wheel_turns_its_q(cx: &mut TestAppContext) {
    use prowave_fx::channel_eq::{index, FREQ, GAIN, Q};
    let (shell, cx) = open(cx);
    let key = one(&shell, cx, Insert::new(FxKind::ChannelEq));
    let params = |shell: &gpui::Entity<prowave_app::shell::Shell>, cx: &mut VisualTestContext| {
        read(shell, cx, |s| s.project.tracks[0].inserts[0].params)
    };
    let before = params(&shell, cx);
    let steps = undo_steps(&shell, cx);
    let from = center(cx, &format!("fx{key}-node3"));
    let to = gpui::point(from.x + gpui::px(60.0), from.y - gpui::px(40.0));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let after = params(&shell, cx);
    assert!(after[index(3, FREQ)] > before[index(3, FREQ)]);
    assert!(after[index(3, GAIN)] > before[index(3, GAIN)]);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    // The node is where its band is now.
    let moved = center(cx, &format!("fx{key}-node3"));
    assert!((moved.x - to.x).abs() < gpui::px(2.0), "{moved:?} {to:?}");
    assert!((moved.y - to.y).abs() < gpui::px(2.0), "{moved:?} {to:?}");

    cx.simulate_mouse_move(moved, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollEvent {
        position: moved,
        delta: gpui::ScrollDelta::Lines(gpui::point(0.0, 1.0)),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(params(&shell, cx)[index(3, Q)] > after[index(3, Q)]);
}

#[gpui::test]
fn the_analyzer_asks_for_the_sound_and_keeps_the_window_live(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let key = one(&shell, cx, Insert::new(FxKind::ChannelEq));
    assert!(!shell.read_with(cx, |s, _| s.moving()));
    click(cx, &format!("fx{key}-analyzer"));
    assert!(shell.read_with(cx, |s, _| s.moving()));
    click(cx, &format!("fx{key}-source"));
    click(cx, &format!("fx{key}-analyzer"));
    assert!(!shell.read_with(cx, |s, _| s.moving()));
}

/// Rests the pointer on `name` long enough for its tooltip.
fn says_something(cx: &mut VisualTestContext, name: &str) -> bool {
    hover(cx, name);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    let shown = drawn(cx, "tooltip");
    cx.simulate_mouse_move(
        gpui::point(gpui::px(0.0), gpui::px(0.0)),
        None,
        Modifiers::none(),
    );
    cx.run_until_parked();
    shown
}

#[gpui::test]
fn the_dot_of_an_automated_parameter_and_the_mic_say_what_they_are(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let key = one(&shell, cx, Insert::new(FxKind::Amp));
    assert!(says_something(cx, &format!("fx{key}-mic")));

    let threshold = AutoTarget::Fx { slot: 0, param: 0 };
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![Insert::new(FxKind::Compressor)];
        s.project.tracks[0].auto.set_point(threshold, 0.0, 0.25);
    });
    let key = show(&shell, cx, 0, 0);
    assert!(says_something(cx, &format!("fx{key}-auto0")));
}
