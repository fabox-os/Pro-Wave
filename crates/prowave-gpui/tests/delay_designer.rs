//! Delay Designer's window, driven as a user drives it. The tests named as the egui app's check
//! what those check there.

mod support;

use gpui::{point, px, Entity, Pixels, Point, TestAppContext, VisualTestContext};
use prowave_document::model::{AutoMode, AutoTarget, Insert};
use prowave_engine::FxKind;
use prowave_fx::delay_designer::{bank_of, idx, taps, Tap, MAX_TAPS};
use prowave_gpui::shell::Shell;
use support::banks::*;
use support::lanes::{click_at, double_click_at, drag};
use support::*;

fn list(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<Tap> {
    taps(&bank(shell, cx)).collect()
}

/// Where a tap `time` ms in, `height` up the display, is drawn when the display ends at `span`.
fn spot(cx: &mut VisualTestContext, key: u32, span: f32, time: f32, height: f32) -> Point<Pixels> {
    let area = bounds(cx, &format!("fx{key}-tap-display"));
    let width = area.size.width - px(20.0);
    let tall = area.size.height - px(20.0);
    area.origin
        + point(
            px(10.0) + width * (time / span),
            px(10.0) + tall * (1.0 - height),
        )
}

fn level_height(db: f32) -> f32 {
    (db + 60.0) / 66.0
}

fn open_delay(cx: &mut TestAppContext) -> (Entity<Shell>, u32, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    let key = open_face(&shell, cx, Insert::new(FxKind::DelayDesigner));
    (shell, key, cx)
}

#[gpui::test]
fn the_delay_designer_window_draws_and_changes_nothing_by_looking(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    for part in [
        "tap-display",
        "tap-count",
        "tap-Time",
        "tap-mute",
        "tap-delete",
    ] {
        assert!(drawn(cx, &format!("fx{key}-{part}")), "{part}");
    }
    for param in [
        idx::DRY,
        idx::WET,
        idx::FEEDBACK,
        idx::SPREAD,
        idx::REF_TEMPO,
    ] {
        assert!(drawn(cx, &format!("fx{key}-knob{param}")), "{param}");
    }
    assert!(drawn(cx, &format!("fx{key}-switch{}", idx::SYNC)));
    assert!(drawn(cx, &format!("fx{key}-choice{}", idx::GRID)));
    assert_eq!(insert(&shell, cx), Insert::new(FxKind::DelayDesigner));
    assert_eq!(undo_steps(&shell, cx), 1, "only putting it in");
}

#[gpui::test]
fn clicking_the_display_adds_a_tap_and_a_right_click_removes_it(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    let steps = undo_steps(&shell, cx);
    let at = spot(cx, key, 1_000.0, 620.0, level_height(-24.0));
    click_at(cx, at);
    let taps = list(&shell, cx);
    assert_eq!(taps.len(), 4);
    assert!(
        (taps[3].time_ms - 620.0).abs() <= 3.0,
        "{}",
        taps[3].time_ms
    );
    assert!(
        (taps[3].level_db + 24.0).abs() < 0.5,
        "{}",
        taps[3].level_db
    );
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    cx.simulate_keystrokes(UNDO);
    cx.run_until_parked();
    assert_eq!(list(&shell, cx).len(), 3);
    cx.simulate_keystrokes(REDO);
    cx.run_until_parked();

    let at = spot(
        cx,
        key,
        1_000.0,
        taps[3].time_ms,
        level_height(taps[3].level_db),
    );
    right_click_at(cx, at);
    assert_eq!(list(&shell, cx).len(), 3);
    assert_eq!(undo_steps(&shell, cx), steps + 2);
    // A right click on the empty display does nothing.
    let at = spot(cx, key, 1_000.0, 900.0, 0.2);
    right_click_at(cx, at);
    assert_eq!(list(&shell, cx).len(), 3);
    assert_eq!(undo_steps(&shell, cx), steps + 2);
}

#[gpui::test]
fn a_tap_is_dragged_in_time_and_value_as_one_step(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    let steps = undo_steps(&shell, cx);
    let from = spot(cx, key, 1_000.0, 500.0, level_height(-10.0));
    let to = spot(cx, key, 1_000.0, 400.0, level_height(-30.0));
    drag(cx, from, to);
    let taps = list(&shell, cx);
    assert_eq!(taps.len(), 3, "a drag adds no tap");
    assert!(
        (taps[1].time_ms - 400.0).abs() <= 3.0,
        "{}",
        taps[1].time_ms
    );
    assert!(
        (taps[1].level_db + 30.0).abs() < 0.5,
        "{}",
        taps[1].level_db
    );
    assert_eq!(undo_steps(&shell, cx), steps + 1);

    // The window's own Undo takes it back too.
    click(cx, &format!("fx{key}-undo"));
    assert_eq!(list(&shell, cx)[1].time_ms, 500.0);

    // A drag that starts where there is no tap does nothing.
    let steps = undo_steps(&shell, cx);
    let from = spot(cx, key, 1_000.0, 150.0, 0.2);
    let to = spot(cx, key, 1_000.0, 300.0, 0.6);
    drag(cx, from, to);
    assert_eq!(list(&shell, cx).len(), 3);
    assert_eq!(undo_steps(&shell, cx), steps);
}

#[gpui::test]
fn the_last_tap_dragged_right_stays_under_the_pointer(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    let from = spot(cx, key, 1_000.0, 750.0, level_height(-14.0));
    let to = spot(cx, key, 1_000.0, 990.0, level_height(-14.0));
    drag(cx, from, to);
    let time = list(&shell, cx)[2].time_ms;
    assert!((time - 990.0).abs() <= 3.0, "{time}");
    // Let go, the display makes room for it.
    let at = spot(cx, key, 1_500.0, time, level_height(-14.0));
    right_click_at(cx, at);
    assert_eq!(list(&shell, cx).len(), 2);
}

#[gpui::test]
fn each_view_drags_its_own_value(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    let before = list(&shell, cx);
    click(cx, &format!("fx{key}-view-Pan"));
    cx.run_until_parked();
    let from = spot(cx, key, 1_000.0, 250.0, (-0.6 + 1.0) / 2.0);
    let to = spot(cx, key, 1_000.0, 250.0, 0.9);
    drag(cx, from, to);
    let taps = list(&shell, cx);
    assert!((taps[0].pan - 0.8).abs() < 0.02, "{}", taps[0].pan);
    assert_eq!(taps[0].level_db, before[0].level_db);

    for (view, at, check) in [
        ("Pitch", 0.5, "pitch"),
        ("Cutoff", 1.0, "cutoff"),
        ("Resonance", 0.0, "resonance"),
    ] {
        click(cx, &format!("fx{key}-view-{view}"));
        cx.run_until_parked();
        let from = spot(cx, key, 1_000.0, 500.0, at);
        let to = spot(cx, key, 1_000.0, 500.0, 0.75);
        drag(cx, from, to);
        let t = list(&shell, cx)[1];
        let got = match check {
            "pitch" => (t.pitch, 12.0),
            "cutoff" => (t.low_pass.log10(), (20.0 * 1000f32.powf(0.75)).log10()),
            _ => (t.resonance, 0.75),
        };
        assert!((got.0 - got.1).abs() < 0.05, "{view}: {got:?}");
    }
}

#[gpui::test]
fn the_selected_taps_figures_are_dragged_muted_and_deleted(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    // Select the second tap.
    let at = spot(cx, key, 1_000.0, 500.0, level_height(-10.0));
    click_at(cx, at);
    let steps = undo_steps(&shell, cx);
    assert_eq!(list(&shell, cx).len(), 3, "a click on a tap adds none");
    drag_up(cx, &format!("fx{key}-tap-Level"), 40.0);
    let taps = list(&shell, cx);
    assert!(taps[1].level_db > -10.0, "{}", taps[1].level_db);
    assert_eq!((taps[0].level_db, taps[2].level_db), (-6.0, -14.0));
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    for field in ["Time", "Pan", "Transpose", "HighCut", "LowCut", "Resonance"] {
        let before = list(&shell, cx)[1];
        // High Cut starts at its top.
        let up = if field == "HighCut" { -40.0 } else { 40.0 };
        drag_up(cx, &format!("fx{key}-tap-{field}"), up);
        assert_ne!(list(&shell, cx)[1], before, "{field}");
    }
    assert_eq!(undo_steps(&shell, cx), steps + 7);

    click(cx, &format!("fx{key}-tap-mute"));
    cx.run_until_parked();
    assert!(list(&shell, cx)[1].mute);
    click(cx, &format!("fx{key}-tap-delete"));
    cx.run_until_parked();
    let taps = list(&shell, cx);
    assert_eq!(taps.len(), 2);
    assert_eq!(taps[1].time_ms, 750.0);
    for _ in 0..2 {
        click(cx, &format!("fx{key}-tap-delete"));
        cx.run_until_parked();
    }
    assert!(list(&shell, cx).is_empty());
    assert!(
        drawn(cx, &format!("fx{key}-tap-none")),
        "it says what to do"
    );
    let at = spot(cx, key, 1_000.0, 300.0, 0.5);
    click_at(cx, at);
    assert_eq!(list(&shell, cx).len(), 1);
}

#[gpui::test]
fn a_figure_of_a_tap_is_typed(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    let field = format!("fx{key}-tap-Time");
    let type_in = |cx: &mut VisualTestContext, text: &str, key_name: &str| {
        let at = center(cx, &format!("fx{key}-tap-Time"));
        double_click_at(cx, at);
        cx.run_until_parked();
        cx.simulate_input(text);
        cx.simulate_keystrokes(key_name);
        cx.run_until_parked();
    };
    let steps = undo_steps(&shell, cx);
    type_in(cx, "1234.5", "enter");
    assert_eq!(list(&shell, cx)[0].time_ms, 1234.5);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    assert!(drawn(cx, &field), "the figure is back");
    // Letters are not key commands there, and nonsense changes nothing.
    type_in(cx, "abc r", "enter");
    assert_eq!(list(&shell, cx)[0].time_ms, 1234.5);
    assert!(!read(&shell, cx, |s| s.project.recording));
    type_in(cx, "99999999", "enter");
    assert_eq!(list(&shell, cx)[0].time_ms, 10_000.0, "kept in range");
    type_in(cx, "40", "escape");
    assert_eq!(list(&shell, cx)[0].time_ms, 10_000.0);
    assert_eq!(undo_steps(&shell, cx), steps + 2);
}

#[gpui::test]
fn a_full_display_takes_no_more_taps_and_a_hostile_bank_does_no_harm(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let full = vec![Tap::default(); MAX_TAPS];
    let key = open_face(
        &shell,
        cx,
        with_bank(FxKind::DelayDesigner, &bank_of(&full)),
    );
    let at = spot(cx, key, 1_000.0, 800.0, 0.8);
    click_at(cx, at);
    assert_eq!(list(&shell, cx).len(), MAX_TAPS);

    let wild = [f32::MAX, -f32::MAX, 9.0, 1e30, -5.0, 0.0, 7.0, 3.0, 12.0];
    let key = open_face(&shell, cx, with_bank(FxKind::DelayDesigner, &wild));
    let at = center(cx, &format!("fx{key}-tap-display"));
    click_at(cx, at);
    drag_up(cx, &format!("fx{key}-tap-Level"), 30.0);
    assert!(list(&shell, cx).iter().all(|t| t.time_ms <= 10_000.0));
}

#[gpui::test]
fn its_settings_move_and_a_played_lane_holds_them(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    drag_up(cx, &format!("fx{key}-knob{}", idx::FEEDBACK), 30.0);
    assert!(param(&shell, cx, idx::FEEDBACK) > 20.0);
    click(cx, &format!("fx{key}-switch{}", idx::SYNC));
    cx.run_until_parked();
    assert_eq!(param(&shell, cx, idx::SYNC), 1.0);
    let wet = AutoTarget::Fx {
        slot: 0,
        param: idx::WET as u8,
    };
    change(&shell, cx, |s| {
        s.project.tracks[0].auto.mode = AutoMode::Read;
        s.project.tracks[0].auto.set_point(wet, 0.0, 0.25);
    });
    drag_up(cx, &format!("fx{key}-knob{}", idx::WET), 40.0);
    assert_eq!(param(&shell, cx, idx::WET), 50.0);
}

#[gpui::test]
fn a_window_closed_under_a_drag_keeps_what_it_did_as_one_step(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_delay(cx);
    let steps = undo_steps(&shell, cx);
    let from = spot(cx, key, 1_000.0, 500.0, level_height(-10.0));
    let to = spot(cx, key, 1_000.0, 300.0, level_height(-10.0));
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    close_plugin(&shell, cx);
    cx.run_until_parked();
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    cx.simulate_keystrokes(UNDO);
    cx.run_until_parked();
    assert_eq!(list(&shell, cx)[1].time_ms, 500.0);
}
