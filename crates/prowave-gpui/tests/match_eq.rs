//! Match EQ's window, driven as a user drives it, with the sound its tap would deliver handed
//! to the shell (the tests have no audio device).

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::model::{AutoMode, AutoTarget, Insert};
use prowave_engine::FxKind;
use prowave_fx::match_eq::{default_bank, idx, BANDS, CURRENT, CURVE, REFERENCE, UNKNOWN};
use prowave_gpui::shell::Shell;
use support::banks::*;
use support::*;

/// A second of a tone on the strip and another on the side chain.
fn tone(strip: f32, side: f32) -> Vec<[f32; 2]> {
    let wave = |hz: f32, i: usize| (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin() * 0.5;
    (0..48_000)
        .map(|i| [wave(strip, i), wave(side, i)])
        .collect()
}

fn hear(shell: &Entity<Shell>, cx: &mut VisualTestContext, sound: &[[f32; 2]]) {
    shell.update_in(cx, |shell, window, cx| shell.hear(sound, window, cx));
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, name: &str) {
    click(cx, name);
    cx.run_until_parked();
}

fn known(bank: &[f32], at: usize) -> bool {
    bank[at..at + BANDS].iter().any(|v| *v > UNKNOWN + 1.0)
}

fn flat(bank: &[f32]) -> bool {
    bank[CURVE..].iter().all(|v| v.abs() < 0.01)
}

fn open_match(cx: &mut TestAppContext) -> (Entity<Shell>, u32, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    let key = open_face(&shell, cx, Insert::new(FxKind::MatchEq));
    (shell, key, cx)
}

#[gpui::test]
fn the_match_eq_window_draws_and_changes_nothing_by_looking(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_match(cx);
    for part in [
        "display",
        "apply",
        "learn-current",
        "learn-reference",
        "clear",
    ] {
        assert!(drawn(cx, &format!("fx{key}-{part}")), "{part}");
    }
    for param in [idx::SMOOTHING, idx::OUTPUT] {
        assert!(drawn(cx, &format!("fx{key}-knob{param}")), "{param}");
    }
    assert!(drawn(cx, &format!("fx{key}-hint")), "no side chain");
    assert!(!drawn(cx, &format!("fx{key}-frames")), "not learning");
    assert_eq!(insert(&shell, cx), Insert::new(FxKind::MatchEq));
    assert!(!shell.read_with(cx, |shell, _| shell.moving()));
}

#[gpui::test]
fn learning_both_sounds_makes_the_curve(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_match(cx);
    let steps = undo_steps(&shell, cx);
    press(cx, &format!("fx{key}-learn-reference"));
    assert!(shell.read_with(cx, |shell, _| shell.moving()), "it listens");
    hear(&shell, cx, &tone(100.0, 100.0));
    assert!(drawn(cx, &format!("fx{key}-frames")));
    assert!(!known(&bank(&shell, cx), REFERENCE), "kept when it ends");
    // The other button keeps the reference and learns the current sound.
    press(cx, &format!("fx{key}-learn-current"));
    assert!(known(&bank(&shell, cx), REFERENCE));
    assert!(flat(&bank(&shell, cx)), "one is not enough");
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    hear(&shell, cx, &tone(5_000.0, 5_000.0));
    press(cx, &format!("fx{key}-learn-current"));
    let learned = bank(&shell, cx);
    assert!(known(&learned, CURRENT) && !flat(&learned));
    assert!(!drawn(cx, &format!("fx{key}-frames")), "stopped");
    assert_eq!(undo_steps(&shell, cx), steps + 2);

    // Smoothing makes the curve again, in the same step.
    drag_up(cx, &format!("fx{key}-knob{}", idx::SMOOTHING), 100.0);
    cx.run_until_parked();
    assert_ne!(bank(&shell, cx)[CURVE..], learned[CURVE..]);
    assert_eq!(undo_steps(&shell, cx), steps + 3);
    cx.simulate_keystrokes(UNDO);
    cx.run_until_parked();
    assert_eq!(bank(&shell, cx), learned);

    press(cx, &format!("fx{key}-clear"));
    assert_eq!(bank(&shell, cx), default_bank());
}

#[gpui::test]
fn a_side_chain_gives_the_reference(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_match(cx);
    press(cx, &format!("fx{key}-side"));
    choose(cx, &["Bus 1"]);
    assert!(!drawn(cx, &format!("fx{key}-hint")));
    press(cx, &format!("fx{key}-learn-reference"));
    // Silence on the strip: what there is comes from the side chain.
    let side: Vec<[f32; 2]> = tone(440.0, 440.0).iter().map(|f| [0.0, f[1]]).collect();
    hear(&shell, cx, &side);
    press(cx, &format!("fx{key}-learn-reference"));
    assert!(known(&bank(&shell, cx), REFERENCE));
}

#[gpui::test]
fn learning_goes_on_when_the_window_is_opened_again(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_match(cx);
    press(cx, &format!("fx{key}-learn-current"));
    hear(&shell, cx, &tone(300.0, 300.0));
    close_plugin(&shell, cx);
    assert!(!shell.read_with(cx, |shell, _| shell.moving()), "no window");
    change(&shell, cx, |s| s.ui.mixer.fx_window = Some((0, 0)));
    let key = read(&shell, cx, |s| {
        s.ui.mixer.plugin_windows.current().unwrap_or(0)
    });
    assert!(drawn(cx, &format!("fx{key}-frames")));
    press(cx, &format!("fx{key}-learn-current"));
    assert!(known(&bank(&shell, cx), CURRENT));
}

#[gpui::test]
fn apply_is_dragged_and_a_played_lane_holds_smoothing(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_match(cx);
    drag_up(cx, &format!("fx{key}-apply"), -60.0);
    cx.run_until_parked();
    assert!(param(&shell, cx, idx::APPLY) < 100.0);
    let smoothing = AutoTarget::Fx {
        slot: 0,
        param: idx::SMOOTHING as u8,
    };
    change(&shell, cx, |s| {
        s.project.tracks[0].auto.mode = AutoMode::Read;
        s.project.tracks[0].auto.set_point(smoothing, 0.0, 0.25);
    });
    drag_up(cx, &format!("fx{key}-knob{}", idx::SMOOTHING), 40.0);
    assert_eq!(param(&shell, cx, idx::SMOOTHING), 30.0);
}

#[gpui::test]
fn a_short_or_wild_bank_draws_and_takes_no_harm(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for wild in [vec![1.0; 3], vec![f32::MAX; 93], vec![-1e38; 93]] {
        let key = open_face(&shell, cx, with_bank(FxKind::MatchEq, &wild));
        assert!(drawn(cx, &format!("fx{key}-display")));
        press(cx, &format!("fx{key}-learn-current"));
        hear(&shell, cx, &tone(300.0, 300.0));
        press(cx, &format!("fx{key}-learn-current"));
        press(cx, &format!("fx{key}-clear"));
        assert_eq!(bank(&shell, cx), default_bank());
    }
}
