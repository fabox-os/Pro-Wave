//! The faceplates that are drawn rather than built of rows, driven by the pointer: the Hornet
//! Compressor, Vortex Pulse and Plumbline. What the egui app's tests of their drawing checked.

mod support;
mod windows;

use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext,
};
use prowave_app::shell::Shell;
use prowave_document::model::{AutoMode, AutoTarget, Insert};
use prowave_engine::plumbline::key_scale;
use prowave_engine::{hornet, vortex_pulse, FxKind};
use support::*;
use windows::*;

/// The shell with `insert` in the first slot of the first track and its window open.
fn face(cx: &mut TestAppContext, insert: Insert) -> (Entity<Shell>, &mut VisualTestContext, u32) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| s.project.tracks[0].inserts = vec![insert]);
    let key = show(&shell, cx, 0, 0);
    (shell, cx, key)
}

fn params(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<f32> {
    read(shell, cx, |s| {
        s.project.tracks[0].inserts[0].params.to_vec()
    })
}

fn param(shell: &Entity<Shell>, cx: &mut VisualTestContext, i: usize) -> f32 {
    params(shell, cx)[i]
}

fn bypassed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    read(shell, cx, |s| s.project.tracks[0].inserts[0].bypass)
}

fn reset_to(shell: &Entity<Shell>, cx: &mut VisualTestContext, insert: Insert) {
    change(shell, cx, |s| s.project.tracks[0].inserts = vec![insert]);
}

fn double_click(cx: &mut VisualTestContext, name: &str) {
    let position = center(cx, name);
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
        });
    }
    cx.run_until_parked();
}

/// Closes the window by its title's cross.
fn close(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let id = panels.read_with(cx, |panels, _| panels.ids()[0].clone());
    click(cx, &format!("panel:{id}:close"));
}

/// Plays a lane that holds `param` at three quarters of its range.
fn held_by_a_lane(shell: &Entity<Shell>, cx: &mut VisualTestContext, param: usize) {
    let target = AutoTarget::Fx {
        slot: 0,
        param: param as u8,
    };
    change(shell, cx, |s| {
        s.project.tracks[0].auto.mode = AutoMode::Read;
        s.project.tracks[0].auto.set_point(target, 0.0, 0.75);
    });
}

#[gpui::test]
fn every_dial_of_the_hornet_turns_the_parameter_it_is_named_for(cx: &mut TestAppContext) {
    let fresh = Insert::new(FxKind::FetComp);
    let (shell, cx, key) = face(cx, fresh);
    for dial in 0..hornet::idx::COUNT {
        reset_to(&shell, cx, fresh);
        let before = param(&shell, cx, dial);
        // Mix and Stereo Link start at the top of their range, so they turn down.
        let info = &FxKind::FetComp.params()[dial];
        let down = before > 0.5 * (info.min + info.max);
        let up = if down { -60.0 } else { 60.0 };
        drag_up(cx, &format!("fx{key}-knob{dial}"), up);
        let after = param(&shell, cx, dial);
        assert!(
            if down { after < before } else { after > before },
            "{}: {before} -> {after}",
            info.name
        );
        for (other, default) in FxKind::FetComp.defaults().iter().enumerate() {
            if other != dial {
                assert_eq!(
                    param(&shell, cx, other),
                    *default,
                    "{} moved {other}",
                    info.name
                );
            }
        }
    }
}

#[gpui::test]
fn the_hornets_dials_follow_the_pointer_step_switch_and_reset(cx: &mut TestAppContext) {
    use hornet::idx;
    let fresh = Insert::new(FxKind::FetComp);
    let (shell, cx, key) = face(cx, fresh);
    let knob = |i: usize| format!("fx{key}-knob{i}");

    // 40 points at 0.006 of 48 dB a point: about 11.5 dB, and back down.
    drag_up(cx, &knob(idx::INPUT), 40.0);
    let up = param(&shell, cx, idx::INPUT);
    assert!((up - 11.5).abs() < 1.5, "{up}");
    drag_up(cx, &knob(idx::INPUT), -40.0);
    assert!(param(&shell, cx, idx::INPUT) < 0.5);

    drag_up(cx, &knob(idx::ATTACK), 50.0);
    assert_ne!(param(&shell, cx, idx::ATTACK), fresh.params[idx::ATTACK]);
    double_click(cx, &knob(idx::ATTACK));
    assert_eq!(param(&shell, cx, idx::ATTACK), fresh.params[idx::ATTACK]);

    // Ratio goes through its five settings, a fifth of its travel each.
    for (up, setting) in [
        (17.0, 1.0),
        (33.0, 2.0),
        (50.0, 3.0),
        (67.0, 4.0),
        (120.0, 4.0),
    ] {
        reset_to(&shell, cx, fresh);
        drag_up(cx, &knob(idx::RATIO), up);
        assert_eq!(param(&shell, cx, idx::RATIO), setting, "{up}");
    }

    // Stereo Link is a switch: a click flips it, a drag sets it.
    reset_to(&shell, cx, fresh);
    assert_eq!(param(&shell, cx, idx::LINK), 1.0);
    click(cx, &knob(idx::LINK));
    assert_eq!(param(&shell, cx, idx::LINK), 0.0);
    click(cx, &knob(idx::LINK));
    assert_eq!(param(&shell, cx, idx::LINK), 1.0);
    drag_up(cx, &knob(idx::LINK), -60.0);
    assert_eq!(param(&shell, cx, idx::LINK), 0.0);
    drag_up(cx, &knob(idx::LINK), 60.0);
    assert_eq!(param(&shell, cx, idx::LINK), 1.0);
}

#[gpui::test]
fn the_hornets_header_bypasses_resets_and_closes_and_its_chevron_folds(cx: &mut TestAppContext) {
    use hornet::idx;
    let (shell, cx, key) = face(cx, Insert::new(FxKind::FetComp));
    let knob = format!("fx{key}-knob{}", idx::INPUT);
    let plate = format!("fx{key}-plate");

    click(cx, &format!("fx{key}-power"));
    assert!(bypassed(&shell, cx));
    click(cx, &format!("fx{key}-power"));
    assert!(!bypassed(&shell, cx));

    drag_up(cx, &knob, 30.0);
    assert_ne!(
        params(&shell, cx),
        FxKind::FetComp.defaults().to_vec(),
        "turned"
    );
    click(cx, &format!("fx{key}-setting"));
    choose(cx, &["Reset Parameters"]);
    assert_eq!(params(&shell, cx), FxKind::FetComp.defaults().to_vec());

    let tall = bounds(cx, &plate).size.height;
    click(cx, &format!("fx{key}-fold"));
    assert!(bounds(cx, &plate).size.height < tall * 0.3);
    assert!(!drawn(cx, &knob), "folded, the dials are not there");
    click(cx, &format!("fx{key}-fold"));
    assert_eq!(bounds(cx, &plate).size.height, tall);
    assert!(drawn(cx, &knob));

    close(&shell, cx);
    assert_eq!(window_at(&shell, cx), None);
}

#[gpui::test]
fn a_played_lane_holds_its_dial_of_the_hornet(cx: &mut TestAppContext) {
    use hornet::idx;
    let (shell, cx, key) = face(cx, Insert::new(FxKind::FetComp));
    held_by_a_lane(&shell, cx, idx::INPUT);
    let before = param(&shell, cx, idx::INPUT);
    drag_up(cx, &format!("fx{key}-knob{}", idx::INPUT), 40.0);
    assert_eq!(param(&shell, cx, idx::INPUT), before);
    drag_up(cx, &format!("fx{key}-knob{}", idx::OUTPUT), 40.0);
    assert!(param(&shell, cx, idx::OUTPUT) > 0.0, "the others turn");
}

#[gpui::test]
fn every_knob_of_the_vortex_turns_its_own_pot_between_zero_and_ten(cx: &mut TestAppContext) {
    use vortex_pulse::idx;
    let fresh = Insert::new(FxKind::VortexPulse);
    let (shell, cx, key) = face(cx, fresh);
    let knob = |i: usize| format!("fx{key}-knob{i}");
    for pot in [idx::LEVEL, idx::TONE, idx::ATTACK, idx::SUSTAIN] {
        reset_to(&shell, cx, fresh);
        drag_up(cx, &knob(pot), 60.0);
        assert!(param(&shell, cx, pot) > fresh.params[pot], "{pot} turned");
        for other in 0..idx::COUNT {
            if other != pot {
                assert_eq!(
                    param(&shell, cx, other),
                    fresh.params[other],
                    "{pot} moved {other}"
                );
            }
        }
    }
    drag_up(cx, &knob(idx::ATTACK), 400.0);
    assert!(param(&shell, cx, idx::ATTACK) <= 10.0);
    drag_up(cx, &knob(idx::ATTACK), -800.0);
    assert!(param(&shell, cx, idx::ATTACK) >= 0.0);
    drag_up(cx, &knob(idx::SUSTAIN), 80.0);
    assert_ne!(param(&shell, cx, idx::SUSTAIN), 5.0);
    double_click(cx, &knob(idx::SUSTAIN));
    assert_eq!(param(&shell, cx, idx::SUSTAIN), 5.0, "back to noon");
}

#[gpui::test]
fn the_vortexs_selector_footswitch_and_cross_work(cx: &mut TestAppContext) {
    use vortex_pulse::idx;
    let (shell, cx, key) = face(cx, Insert::new(FxKind::VortexPulse));
    assert_eq!(param(&shell, cx, idx::VCA), 0.0);
    for (place, part) in [
        ("switch", 1.0),
        ("left", 0.0),
        ("later", 1.0),
        ("1986", 0.0),
        ("right", 1.0),
        ("switch", 0.0),
    ] {
        click(cx, &format!("fx{key}-vca-{place}"));
        assert_eq!(param(&shell, cx, idx::VCA), part, "{place}");
    }
    click(cx, &format!("fx{key}-footswitch"));
    assert!(bypassed(&shell, cx));
    click(cx, &format!("fx{key}-footswitch"));
    assert!(!bypassed(&shell, cx));

    held_by_a_lane(&shell, cx, idx::LEVEL);
    let before = param(&shell, cx, idx::LEVEL);
    drag_up(cx, &format!("fx{key}-knob{}", idx::LEVEL), 60.0);
    assert_eq!(param(&shell, cx, idx::LEVEL), before, "the lane holds it");
    drag_up(cx, &format!("fx{key}-knob{}", idx::TONE), 60.0);
    assert!(param(&shell, cx, idx::TONE) > 5.0);

    close(&shell, cx);
    assert_eq!(window_at(&shell, cx), None);
}

#[gpui::test]
fn the_drawn_faces_take_any_setting(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for kind in [FxKind::FetComp, FxKind::VortexPulse, FxKind::Plumbline] {
        let mut insert = Insert::new(kind);
        insert.params = [f32::NAN; prowave_engine::MAX_FX_PARAMS];
        change(&shell, cx, |s| s.project.tracks[0].inserts = vec![insert]);
        let key = show(&shell, cx, 0, 0);
        assert!(drawn(cx, &format!("fx{key}-body")), "{}", kind.name());
        assert_eq!(window_at(&shell, cx), Some((0, 0)));
    }
}

#[gpui::test]
fn plumblines_keys_lock_a_note_and_its_knobs_turn_and_reset(cx: &mut TestAppContext) {
    // A minor: A B C D E F G are allowed.
    let mut insert = Insert::new(FxKind::Plumbline);
    insert.params[0] = 10.0;
    insert.params[1] = 2.0;
    let (shell, cx, key) = face(cx, insert);
    assert_eq!(params(&shell, cx), insert.params.to_vec(), "only looked at");

    click(cx, &format!("fx{key}-key4"));
    let a_minor = key_scale::mask(10, 2, 0, 0, false);
    assert_eq!(param(&shell, cx, 2) as u16, a_minor ^ (1 << 4), "E locked");
    assert_eq!(param(&shell, cx, 1), key_scale::SCALE_CUSTOM as f32);

    // Retune Speed.
    let speed = format!("fx{key}-knob3");
    drag_up(cx, &speed, 30.0);
    assert!(param(&shell, cx, 3) > 20.0);
    double_click(cx, &speed);
    assert_eq!(
        param(&shell, cx, 3),
        Insert::new(FxKind::Plumbline).params[3]
    );
}
